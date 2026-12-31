//! Перевод чата Twitch. Сообщения приходят со страницы, здесь они ждут очереди, переводятся и уходят обратно.
//!
//! Чат может идти быстрее любого переводчика, поэтому очередь короткая, а несвежее выбрасывается:
//! лучше перевести то, что сейчас на экране, чем то, что уже уехало вверх. Всё живёт только в памяти.
use super::ai::Ai;
use super::lanes::GONE;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const CAP: usize = 30;
const FRESH: Duration = Duration::from_secs(12);
const BATCH: usize = 6;
const BATCH_CHARS: usize = 900;

struct Job {
    text: String,
    /// Одинаковые сообщения переводятся один раз.
    ids: Vec<u64>,
    at: Instant,
}

#[derive(Default)]
struct Queue {
    wait: VecDeque<Job>,
    flying: Vec<Job>,
}

impl Queue {
    fn push(&mut self, id: u64, text: String, now: Instant) {
        if let Some(j) = self.flying.iter_mut().chain(self.wait.iter_mut()).find(|j| j.text == text) {
            if j.ids.len() < 50 {
                j.ids.push(id);
            }
            j.at = now;
            return;
        }
        self.wait.push_back(Job { text, ids: vec![id], at: now });
        while self.wait.len() > CAP {
            self.wait.pop_front();
        }
    }

    /// Следующая порция, от старых к новым. Устаревшее пропускается.
    fn take(&mut self, now: Instant) -> Vec<String> {
        self.wait.retain(|j| now.saturating_duration_since(j.at) < FRESH);
        let mut size = 0;
        while let Some(j) = self.wait.front() {
            let n = j.text.chars().count();
            if self.flying.len() >= BATCH || size > 0 && size + n > BATCH_CHARS {
                break;
            }
            size += n;
            self.flying.extend(self.wait.pop_front());
        }
        self.flying.iter().map(|j| j.text.clone()).collect()
    }

    fn done(&mut self, out: Vec<String>) -> Vec<(u64, String)> {
        let mut r: Vec<(u64, String)> =
            self.flying.drain(..).zip(out).flat_map(|(j, t)| j.ids.into_iter().map(move |i| (i, t.clone()))).collect();
        r.sort_by_key(|x| x.0);
        r
    }

    /// Перевести не вышло: оригиналы остаются на странице как есть.
    fn failed(&mut self) {
        self.flying.clear();
    }
}

struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
    stop: AtomicBool,
}

/// Перевод чата одной вкладки. Исчезает вместе с ней, и его последние результаты никому не достаются.
pub struct Chat {
    /// Канал, для которого он запущен.
    pub channel: String,
    pub gen: u64,
    /// Что показать в панели: `ok`, `closed` или текст ошибки.
    pub state: String,
    shared: Arc<Shared>,
}

impl Chat {
    /// `lane` общая на все чаты: сколько бы вкладок ни было открыто, модель занята одним чатом,
    /// и переводу видео остаётся место.
    pub fn start(ai: Arc<Ai>, channel: String, gen: u64, lane: Arc<Mutex<()>>, emit: impl Fn(Value) + Send + 'static) -> Self {
        let shared = Arc::new(Shared { queue: Mutex::default(), wake: Condvar::new(), stop: AtomicBool::new(false) });
        let s = shared.clone();
        std::thread::spawn(move || work(&s, &lane, |t, gone| ai.translate_chat(t, gone), emit));
        Self { channel, gen, state: "ok".into(), shared }
    }

    /// Разбирает сообщения со страницы. Доверять их виду нельзя.
    pub fn push(&self, items: &Value) {
        let now = Instant::now();
        let mut q = self.shared.queue.lock().unwrap();
        for i in items.as_array().into_iter().flatten().take(60) {
            if let (Some(id), Some(t)) = (i[0].as_u64(), i[1].as_str()) {
                let t: String = t.trim().chars().take(500).collect();
                if !t.is_empty() {
                    q.push(id, t, now);
                }
            }
        }
        drop(q);
        self.shared.wake.notify_all();
    }
}

impl Drop for Chat {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.queue.lock().unwrap().wait.clear();
        self.shared.wake.notify_all();
    }
}

fn work(s: &Shared, lane: &Mutex<()>, translate: impl Fn(&[String], &(dyn Fn() -> bool + Sync)) -> Result<Vec<String>, String>, emit: impl Fn(Value)) {
    let stopped = || s.stop.load(Ordering::SeqCst);
    let mut errors = 0u32;
    while !stopped() {
        {
            let q = s.queue.lock().unwrap();
            if q.wait.is_empty() {
                drop(s.wake.wait_timeout(q, Duration::from_millis(500)).unwrap());
                continue;
            }
        }
        let turn = lane.lock().unwrap_or_else(|e| e.into_inner());
        if stopped() {
            return;
        }
        // Порцию берём, только когда подошла очередь: пока ждали, часть могла устареть.
        let texts = s.queue.lock().unwrap().take(Instant::now());
        if texts.is_empty() {
            continue;
        }
        // Пока видео занимало модель, порция могла устареть: тогда её незачем и начинать.
        let begun = Instant::now();
        let gone = || s.stop.load(Ordering::SeqCst) || begun.elapsed() > FRESH;
        let r = translate(&texts, &gone);
        drop(turn);
        if stopped() {
            return;
        }
        match r {
            Ok(out) => {
                let list = s.queue.lock().unwrap().done(out);
                if std::mem::take(&mut errors) > 0 {
                    emit(json!({"state": "ok"}));
                }
                emit(json!({"list": list}));
            }
            Err(e) if e == GONE => s.queue.lock().unwrap().failed(),
            Err(e) => {
                s.queue.lock().unwrap().failed();
                errors += 1;
                emit(json!({"state": e}));
                // Сети нет или сервер занят: не стучимся в него на каждое сообщение.
                let until = Instant::now() + Duration::from_secs((1u64 << errors.min(4)).min(15));
                while !stopped() && Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
    }
}

/// Для разработки: страница на этом компьютере вместо Twitch. В выпускаемой сборке этого нет.
fn real(u: &str) -> String {
    #[cfg(debug_assertions)]
    if let Some(r) = std::env::var("VIGIL_TEST_TWITCH").ok().and_then(|p| u.strip_prefix(&p)) {
        return format!("https://www.twitch.tv/{r}");
    }
    u.to_string()
}

/// Канал прямого эфира из адреса страницы.
pub fn channel(u: &str) -> Option<String> {
    let u = &real(u);
    const OTHER: [&str; 22] = [
        "directory", "videos", "video", "settings", "subscriptions", "inventory", "drops", "wallet", "search", "downloads", "jobs", "turbo",
        "store", "p", "legal", "login", "signup", "friends", "moderator", "team", "following", "dashboard",
    ];
    let rest = ["https://www.twitch.tv/", "https://twitch.tv/", "https://m.twitch.tv/"].iter().find_map(|p| u.strip_prefix(p))?;
    let path = rest.split(['?', '#']).next()?;
    let mut parts = path.split('/').filter(|p| !p.is_empty());
    let name = match (parts.next()?, parts.next(), parts.next()) {
        ("popout", Some(n), Some("chat")) => n,
        (n, None, None) if !OTHER.contains(&n) => n,
        _ => return None,
    };
    let ok = (2..=25).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    ok.then(|| name.to_lowercase())
}

pub fn is_twitch(u: &str) -> bool {
    let u = &real(u);
    let host = u.strip_prefix("https://").and_then(|r| r.split(['/', '?', '#']).next()).unwrap_or("");
    host == "twitch.tv" || host.ends_with(".twitch.tv")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::sync::mpsc;

    fn shared() -> Arc<Shared> {
        Arc::new(Shared { queue: Mutex::default(), wake: Condvar::new(), stop: AtomicBool::new(false) })
    }

    #[test]
    fn flood_keeps_only_the_newest_messages() {
        let (mut q, now) = (Queue::default(), Instant::now());
        for i in 0..500 {
            q.push(i, format!("message {i}"), now);
        }
        assert_eq!(q.wait.len(), CAP);
        assert_eq!(q.take(now), (470..476).map(|i| format!("message {i}")).collect::<Vec<_>>());
        q.failed();
        assert!(q.take(now + FRESH).is_empty(), "устаревшее не переводится");
        assert!(q.wait.is_empty());
    }

    #[test]
    fn same_text_is_translated_once_and_order_is_kept() {
        let (mut q, now) = (Queue::default(), Instant::now());
        for (i, t) in ["gg", "nice shot", "gg", "gg"].iter().enumerate() {
            q.push(i as u64, t.to_string(), now);
        }
        assert_eq!(q.take(now), ["gg", "nice shot"]);
        q.push(9, "gg".into(), now); // то же самое пришло, пока перевод уже идёт
        assert!(q.wait.is_empty());
        let out = q.done(vec!["хорошая игра".into(), "отличный выстрел".into()]);
        assert_eq!(out.iter().map(|x| x.0).collect::<Vec<_>>(), [0, 1, 2, 3, 9]);
        assert_eq!((out[1].1.as_str(), out[4].1.as_str()), ("отличный выстрел", "хорошая игра"));
    }

    #[test]
    fn nothing_comes_out_after_the_channel_changed() {
        let s = shared();
        s.queue.lock().unwrap().push(1, "hello".into(), Instant::now());
        let (started, wait) = mpsc::channel();
        let sent = Arc::new(AtomicUsize::new(0));
        let (s2, n) = (s.clone(), sent.clone());
        let t = std::thread::spawn(move || {
            let slow = |t: &[String], _: &(dyn Fn() -> bool + Sync)| {
                started.send(()).unwrap();
                std::thread::sleep(Duration::from_millis(150));
                Ok(t.to_vec())
            };
            work(&s2, &Mutex::new(()), slow, |_| {
                n.fetch_add(1, Ordering::SeqCst);
            });
        });
        wait.recv().unwrap();
        s.stop.store(true, Ordering::SeqCst);
        t.join().unwrap();
        assert_eq!(sent.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn many_chats_use_one_lane() {
        let (lane, busy, most) = (Arc::new(Mutex::new(())), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let all: Vec<_> = (0..4).map(|_| shared()).collect();
        let threads: Vec<_> = all
            .iter()
            .map(|s| {
                (0..8).for_each(|i| s.queue.lock().unwrap().push(i, format!("text {i}"), Instant::now()));
                let (s, lane, busy, most) = (s.clone(), lane.clone(), busy.clone(), most.clone());
                std::thread::spawn(move || {
                    let f = |t: &[String], _: &(dyn Fn() -> bool + Sync)| {
                        most.fetch_max(busy.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(5));
                        busy.fetch_sub(1, Ordering::SeqCst);
                        Ok(t.to_vec())
                    };
                    work(&s, &lane, f, |_| ())
                })
            })
            .collect();
        std::thread::sleep(Duration::from_millis(200));
        all.iter().for_each(|s| s.stop.store(true, Ordering::SeqCst));
        threads.into_iter().for_each(|t| t.join().unwrap());
        assert_eq!(most.load(Ordering::SeqCst), 1);
        assert!(all.iter().all(|s| s.queue.lock().unwrap().wait.is_empty()));
    }

    #[test]
    fn only_live_channels() {
        for (u, want) in [
            ("https://www.twitch.tv/Shroud", Some("shroud")),
            ("https://www.twitch.tv/shroud?tt=1", Some("shroud")),
            ("https://www.twitch.tv/popout/shroud/chat?popout=", Some("shroud")),
            ("https://www.twitch.tv/videos/123", None),
            ("https://www.twitch.tv/shroud/clip/x", None),
            ("https://www.twitch.tv/directory", None),
            ("https://www.twitch.tv/", None),
            ("https://www.twitch.tv.evil.example/shroud", None),
            ("https://youtube.com/shroud", None),
        ] {
            assert_eq!(channel(u).as_deref(), want, "{u}");
        }
        assert!(is_twitch("https://clips.twitch.tv/a") && !is_twitch("https://nottwitch.tv/"));
    }
}
