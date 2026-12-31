//! Загрузка файла с ограничением скорости. Движки сайтов ограничивать её не умеют, поэтому, пока лимит действует,
//! файл качает сам Vigil: ровным потоком, чтобы в игре не прыгал пинг.
use crate::http;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

/// Байт в секунду на все загрузки вместе. 0 — без ограничения.
static LIMIT: AtomicU64 = AtomicU64::new(0);

pub fn set_limit(bytes: u64) {
    LIMIT.store(bytes, Ordering::Relaxed);
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    /// С точкой впереди cookie действует и на поддоменах.
    pub domain: String,
    pub path: String,
    pub secure: bool,
}

pub struct Order {
    pub url: String,
    pub path: PathBuf,
    pub cookies: Vec<Cookie>,
    pub agent: String,
    pub referer: String,
    /// Размер, который назвал движок; 0 — неизвестен.
    pub size: u64,
}

#[derive(Default)]
struct Hand {
    stop: AtomicBool,
    pause: AtomicBool,
}

static GOING: LazyLock<Mutex<HashMap<u32, Arc<Hand>>>> = LazyLock::new(Default::default);
/// Эти адреса без движка не скачались: в следующий раз их качает он.
static REFUSED: Mutex<Vec<String>> = Mutex::new(vec![]);

/// Взять ли загрузку на себя. Только простые запросы по сети: остальное может повторить лишь сама страница.
pub fn wanted(url: &str, method: &str) -> bool {
    LIMIT.load(Ordering::Relaxed) > 0 && method == "GET" && url.starts_with("http") && !REFUSED.lock().unwrap().iter().any(|u| u == url)
}

/// Эту загрузку ведёт сам Vigil, значит, её можно и приостановить.
pub fn has(id: u32) -> bool {
    GOING.lock().unwrap().contains_key(&id)
}

/// Пауза, продолжение или отмена. `false` — такой загрузки здесь нет.
pub fn control(id: u32, what: &str) -> bool {
    let Some(h) = GOING.lock().unwrap().get(&id).cloned() else { return false };
    match what {
        "pause" => h.pause.store(true, Ordering::Relaxed),
        "resume" => h.pause.store(false, Ordering::Relaxed),
        _ => h.stop.store(true, Ordering::Relaxed),
    }
    true
}

/// `told(скачано, всего, состояние)`.
pub fn start(id: u32, o: Order, told: impl Fn(u64, u64, &'static str) + Send + 'static) {
    let hand = Arc::new(Hand::default());
    GOING.lock().unwrap().insert(id, hand.clone());
    std::thread::spawn(move || {
        let part = part_of(&o.path);
        let begun = AtomicBool::new(false);
        let r = run(&o, &part, &hand, &|a, b, c| {
            begun.fetch_or(a > 0, Ordering::Relaxed);
            told(a, b, c)
        });
        GOING.lock().unwrap().remove(&id);
        match r {
            Ok(n) if fs::rename(&part, &o.path).is_ok() => {
                mark(&o.path);
                told(n, n, "done");
            }
            r => {
                let _ = fs::remove_file(&part);
                let stopped = hand.stop.load(Ordering::Relaxed);
                if !stopped {
                    let mut l = REFUSED.lock().unwrap();
                    l.push(o.url.clone());
                    let extra = l.len().saturating_sub(100);
                    l.drain(..extra);
                }
                let got = r.is_err() && !stopped && !begun.load(Ordering::Relaxed);
                told(0, 0, if stopped { "canceled" } else if got { "refused" } else { "failed" });
            }
        }
    });
}

fn part_of(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".vigil");
    s.into()
}

fn run(o: &Order, part: &Path, hand: &Hand, told: &dyn Fn(u64, u64, &'static str)) -> Result<u64, String> {
    let (mut done, mut total, mut lost) = (0u64, o.size, 0);
    let mut dst = fs::File::create(part).map_err(|e| e.to_string())?;
    loop {
        match piece(o, &mut dst, &mut done, &mut total, hand, told) {
            Ok(()) => return if total == 0 || done == total { Ok(done) } else { Err("файл пришёл не целиком".into()) },
            Err(e) if hand.stop.load(Ordering::Relaxed) || done == 0 || lost > 5 => return Err(e),
            Err(_) => {
                lost += 1;
                std::thread::sleep(Duration::from_secs(lost));
            }
        }
    }
}

fn piece(o: &Order, dst: &mut fs::File, done: &mut u64, total: &mut u64, hand: &Hand, told: &dyn Fn(u64, u64, &'static str)) -> Result<(), String> {
    let mut url = o.url.clone();
    // Перенаправления проходим сами: cookie одного сайта не должны уйти другому.
    let mut res = None;
    for _ in 0..12 {
        let mut r = http::agent().get(&url).config().max_redirects(0).max_redirects_will_error(false).build().header("accept", "*/*").header("accept-encoding", "identity");
        let c = cookie_line(&o.cookies, &url);
        if !c.is_empty() {
            r = r.header("cookie", c);
        }
        if !o.agent.is_empty() {
            r = r.header("user-agent", &o.agent);
        }
        if !o.referer.is_empty() {
            r = r.header("referer", &o.referer);
        }
        if *done > 0 {
            r = r.header("range", format!("bytes={done}-"));
        }
        let got = r.call().map_err(|e| e.to_string())?;
        if (300..400).contains(&got.status().as_u16()) {
            let to = got.headers().get("location").and_then(|l| l.to_str().ok()).ok_or("перенаправление без адреса")?;
            url = join(&url, to).ok_or("непонятное перенаправление")?;
            continue;
        }
        res = Some(got);
        break;
    }
    let mut res = res.ok_or("слишком много перенаправлений")?;
    let head = |n: &str| res.headers().get(n).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let code = res.status().as_u16();
    if code != if *done > 0 { 206 } else { 200 } || *done > 0 && !head("content-range").starts_with(&format!("bytes {done}-")) {
        return Err(format!("сайт ответил кодом {code}"));
    }
    if *done == 0 {
        let size = head("content-length").parse::<u64>().unwrap_or(0);
        let page = head("content-type").starts_with("text/html") && !o.path.extension().is_some_and(|e| e.to_string_lossy().starts_with("htm"));
        // Вместо файла пришла страница входа или что-то другого размера: пусть качает движок.
        if page || o.size > 0 && size > 0 && size != o.size {
            return Err("пришёл не тот файл".into());
        }
        *total = size;
    }
    let mut src = res.body_mut().as_reader();
    let (mut buf, mut last) = (vec![0u8; 64 << 10], Instant::now());
    let mut pace = Pace::new();
    told(*done, *total, "going");
    loop {
        if hand.stop.load(Ordering::Relaxed) {
            return Err("отменено".into());
        }
        if hand.pause.load(Ordering::Relaxed) {
            told(*done, *total, "paused");
            while hand.pause.load(Ordering::Relaxed) && !hand.stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(100));
            }
            told(*done, *total, "going");
            pace = Pace::new();
            continue;
        }
        let limit = LIMIT.load(Ordering::Relaxed);
        let share = if limit == 0 { 0 } else { (limit / GOING.lock().unwrap().len().max(1) as u64).max(1024) };
        // Мелкие порции: крупная заняла бы канал рывком.
        let most = if share == 0 { buf.len() } else { (share as usize / 40).clamp(1024, buf.len()) };
        let n = src.read(&mut buf[..most]).map_err(|e| e.to_string())?;
        if n == 0 {
            dst.sync_all().map_err(|e| e.to_string())?;
            return Ok(());
        }
        dst.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        *done += n as u64;
        std::thread::sleep(pace.wait(n as u64, share, Instant::now()));
        if last.elapsed() > Duration::from_millis(300) {
            last = Instant::now();
            told(*done, *total, "going");
        }
    }
}

/// Сколько подождать после порции, чтобы держать скорость.
struct Pace {
    /// К этому времени уже полученное укладывается в лимит.
    due: Instant,
}

impl Pace {
    fn new() -> Self {
        Self { due: Instant::now() }
    }

    fn wait(&mut self, bytes: u64, limit: u64, now: Instant) -> Duration {
        if limit == 0 {
            self.due = now;
            return Duration::ZERO;
        }
        // Отставание сети не копится: иначе после затишья файл хлынул бы без ограничения.
        self.due = self.due.max(now.checked_sub(Duration::from_millis(100)).unwrap_or(now)) + Duration::from_secs_f64(bytes as f64 / limit as f64);
        self.due.saturating_duration_since(now)
    }
}

fn parts(url: &str) -> Option<(&str, &str, &str)> {
    let (scheme, rest) = url.split_once("://")?;
    let (host, path) = rest.find(['/', '?', '#']).map_or((rest, "/"), |i| (&rest[..i], &rest[i..]));
    Some((scheme, host, path))
}

fn join(base: &str, to: &str) -> Option<String> {
    let (scheme, host, path) = parts(base)?;
    let full = if to.starts_with("https://") || to.starts_with("http://") {
        to.to_string()
    } else if let Some(r) = to.strip_prefix("//") {
        format!("{scheme}://{r}")
    } else if to.starts_with('/') {
        format!("{scheme}://{host}{to}")
    } else if to.contains("://") {
        return None;
    } else {
        let dir = path.split(['?', '#']).next()?.rsplit_once('/').map_or("", |x| x.0);
        format!("{scheme}://{host}{dir}/{to}")
    };
    Some(full)
}

/// Заголовок Cookie для этого адреса: только те, которые отправил бы сам движок.
fn cookie_line(all: &[Cookie], url: &str) -> String {
    let Some((scheme, host, path)) = parts(url) else { return String::new() };
    let host = host.rsplit('@').next().unwrap_or(host).split(':').next().unwrap_or("").to_lowercase();
    let path = path.split(['?', '#']).next().unwrap_or("/");
    let fits = |c: &&Cookie| {
        let d = c.domain.to_lowercase();
        let site = match d.strip_prefix('.') {
            Some(d) => host == d || host.ends_with(&format!(".{d}")),
            None => host == d,
        };
        let under = c.path.is_empty() || c.path == "/" || path == c.path || path.strip_prefix(c.path.as_str()).is_some_and(|r| c.path.ends_with('/') || r.starts_with('/'));
        site && under && (!c.secure || scheme == "https") && !c.name.contains(['\r', '\n', ';']) && !c.value.contains(['\r', '\n', ';'])
    };
    all.iter().filter(fits).map(|c| format!("{}={}", c.name, c.value)).collect::<Vec<_>>().join("; ")
}

/// Система должна знать, что файл из интернета: перед первым запуском она его проверит.
fn mark(p: &Path) {
    #[cfg(windows)]
    {
        let mut s = p.as_os_str().to_owned();
        s.push(":Zone.Identifier");
        let _ = fs::write(s, "[ZoneTransfer]\r\nZoneId=3\r\n");
    }
    #[cfg(target_os = "macos")]
    {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = std::process::Command::new("/usr/bin/xattr").args(["-w", "com.apple.quarantine", &format!("0081;{now:x};Vigil;")]).arg(p).status();
    }
    #[cfg(target_os = "linux")]
    let _ = p;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    fn cookie(name: &str, domain: &str, path: &str, secure: bool) -> Cookie {
        Cookie { name: name.into(), value: "1".into(), domain: domain.into(), path: path.into(), secure }
    }

    #[test]
    fn cookies_never_reach_another_site() {
        let all = [cookie("a", ".site.com", "/", true), cookie("b", "site.com", "/", false), cookie("c", ".site.com", "/files", false), cookie("d", "evil.com", "/", false)];
        for (url, want) in [
            ("https://site.com/files/x.zip", "a=1; b=1; c=1"), ("https://cdn.site.com/filesx", "a=1"), ("http://site.com/", "b=1"),
            ("https://notsite.com/files", ""), ("https://site.com.evil.org/", ""), ("https://site.com:8443/files?x", "a=1; b=1; c=1"), ("https://site.com@evil.com/", "d=1"),
        ] {
            assert_eq!(cookie_line(&all, url), want, "{url}");
        }
    }

    #[test]
    fn redirects_are_joined() {
        for (to, want) in [("/b", "https://a.com/b"), ("//c.com/x", "https://c.com/x"), ("d.zip", "https://a.com/dir/d.zip"), ("http://e.com/", "http://e.com/")] {
            assert_eq!(join("https://a.com/dir/f?q=/1", to).as_deref(), Some(want));
        }
        assert_eq!(join("https://a.com/", "file:///etc/passwd"), None);
    }

    #[test]
    fn pace_holds_the_limit_without_saving_up() {
        let mut p = Pace::new();
        let t = Instant::now();
        assert!((p.wait(1000, 10_000, t).as_millis() as i64 - 100).abs() < 3);
        assert!((p.wait(1000, 10_000, t).as_millis() as i64 - 200).abs() < 3);
        // После долгого молчания сети запас не больше десятой доли секунды.
        assert!(p.wait(5000, 10_000, t + Duration::from_secs(60)).as_millis() >= 399);
        assert_eq!(p.wait(5000, 0, t), Duration::ZERO);
    }

    #[test]
    fn file_arrives_whole_at_the_given_speed() {
        let body = "x".repeat(40_000);
        let b2 = body.clone();
        let (url, _) = crate::testserver::start(move |_, _| b2.clone());
        let dir = std::env::temp_dir().join(format!("vigil-fetch-{}", crate::random_u64()));
        fs::create_dir_all(&dir).unwrap();
        let order = |url: String, size| Order { url, path: dir.join("f.bin"), cookies: vec![], agent: String::new(), referer: String::new(), size };
        set_limit(100_000);
        let (tx, rx) = channel();
        let t = Instant::now();
        start(9001, order(url.clone(), 0), move |g, _, s| { let _ = tx.send((g, s)); });
        let end = rx.iter().find(|x| x.1 != "going").unwrap();
        let took = t.elapsed();
        assert_eq!(end, (40_000, "done"));
        assert_eq!(fs::read_to_string(dir.join("f.bin")).unwrap(), body);
        assert!(took > Duration::from_millis(250), "слишком быстро: {took:?}");
        // Размер не тот, что назвал движок: файл не наш, и в другой раз его качает движок.
        assert!(wanted(&url, "GET") && !wanted(&url, "POST"));
        let (tx, rx) = channel();
        start(9002, order(url.clone(), 5), move |g, _, s| { let _ = tx.send((g, s)); });
        assert_eq!(rx.iter().find(|x| x.1 != "going").unwrap().1, "refused");
        assert!(!wanted(&url, "GET"));
        set_limit(0);
        assert!(!wanted("https://a.com/x", "GET"));
    }
}
