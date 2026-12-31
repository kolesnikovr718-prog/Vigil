//! Дубляж наперёд: если у видео есть субтитры, перевод и голос готовятся заранее,
//! а страница включает их точно по времени видео. Задержки нет, потому что ждать конца фразы не нужно.
use super::ai::{clean_transcript, Ai};
use super::lang;
use super::lanes::{Job, Rank};
use super::speakers::{Cast, Who};
use super::speech::synth_as;
use crate::config::Voice;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// Кусочек субтитров: время в миллисекундах и текст (слово или целая строка).
pub type Piece = (f64, f64, String);

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    /// Секунды от начала видео.
    pub start: f64,
    pub end: f64,
    pub text: String,
    /// Кто говорит, если субтитры это отмечают.
    pub who: usize,
}

const LOOKAHEAD: f64 = 75.0;
/// Пока запаса хватает на столько секунд, неполную порцию не начинаем.
const ENOUGH: f64 = 35.0;
/// Сколько фраз переводить за раз.
const BATCH: usize = 6;
const MAX_SENTENCE: f64 = 8.0;
const MAX_CHARS: usize = 170;

/// Собирает обрывки субтитров в предложения: по отдельным строкам перевод получается бессвязным.
pub fn sentences(pieces: &[Piece], source: &str) -> Vec<Cue> {
    struct Word<'a> {
        start: f64,
        end: f64,
        text: &'a str,
        who: usize,
    }
    let joined = matches!(source, "zh" | "ja"); // эти языки пишутся без пробелов
    let mut words: Vec<Word> = vec![];
    let mut cast = Cast::default();
    for (start, end, text) in pieces {
        let (who, text) = cast.read(text);
        let (start, end) = (start / 1000.0, (end / 1000.0).max(start / 1000.0 + 0.05));
        // Время слов внутри строки распределяем по их длине.
        let total: usize = text.split_whitespace().map(|w| w.chars().count() + 1).sum();
        let mut at = start;
        for w in text.split_whitespace() {
            let len = (end - start) * (w.chars().count() + 1) as f64 / total as f64;
            words.push(Word { start: at, end: at + len, text: w, who });
            at += len;
        }
    }
    words.sort_by(|a, b| a.start.total_cmp(&b.start));

    let mut out: Vec<Cue> = vec![];
    let mut cur: Vec<&Word> = vec![];
    let flush = |cur: &mut Vec<&Word>, n: usize, out: &mut Vec<Cue>| {
        let rest = cur.split_off(n);
        let part = std::mem::replace(cur, rest);
        if let (Some(a), Some(b)) = (part.first(), part.last()) {
            let text = part.iter().map(|w| w.text).collect::<Vec<_>>().join(if joined { "" } else { " " });
            let text = clean_transcript(&text.replace(">>", ""));
            if !text.is_empty() {
                out.push(Cue { start: a.start, end: b.end, text, who: a.who });
            }
        }
    };
    for w in &words {
        if let Some(last) = cur.last() {
            let chars: usize = cur.iter().map(|x| x.text.chars().count() + 1).sum();
            // Слово не звучит дольше этого, даже если следующее началось гораздо позже.
            let spoken = last.end.min(last.start + 0.3 + 0.09 * last.text.chars().count() as f64);
            let gap = w.start - spoken;
            let stop = last.text.trim_end_matches(['"', '»', '”', ')', '」']).ends_with(['.', '!', '?', '…', '。', '！', '？']);
            let long = w.end - cur[0].start > MAX_SENTENCE || chars > MAX_CHARS;
            if gap > 0.9 || w.who != last.who || (stop && (chars > 14 || gap > 0.35)) {
                let n = cur.len();
                flush(&mut cur, n, &mut out);
            } else if long {
                // Длинную фразу лучше разрезать на запятой, чем посреди мысли.
                let comma = cur.iter().rposition(|x| x.text.ends_with([',', ';', ':', '，', '、']));
                let n = comma.map_or(cur.len(), |i| i + 1);
                let n = if n * 3 >= cur.len() { n } else { cur.len() };
                flush(&mut cur, n, &mut out);
            }
        }
        cur.push(w);
    }
    let n = cur.len();
    flush(&mut cur, n, &mut out);
    out
}

/// Положение видео, которое присылает страница.
struct Clock {
    at: f64,
    /// Фразы, которые странице снова нужны (перемотка назад, смена настроек).
    done: HashSet<usize>,
    /// Растёт, когда готовое нужно переделать: результаты по прежним настройкам отбрасываются.
    epoch: u64,
}

struct Shared {
    clock: Mutex<Clock>,
    wake: Condvar,
    stop: AtomicBool,
}

pub struct Dub {
    shared: Arc<Shared>,
}

impl Dub {
    /// `emit` получает готовые фразы `{i, start, end, text, source, audio}` и ошибки.
    pub fn start(ai: Arc<Ai>, cues: Vec<Cue>, at: f64, emit: impl Fn(Value) + Send + 'static) -> Self {
        let shared = Arc::new(Shared {
            clock: Mutex::new(Clock { at, done: HashSet::new(), epoch: 0 }),
            wake: Condvar::new(),
            stop: AtomicBool::new(false),
        });
        let s = shared.clone();
        std::thread::spawn(move || work(&ai, &cues, &s, emit));
        Self { shared }
    }

    pub fn tick(&self, at: f64, dropped: &[usize]) {
        let mut c = self.shared.clock.lock().unwrap();
        c.at = at;
        for i in dropped {
            c.done.remove(i);
        }
        self.shared.wake.notify_all();
    }

    /// Сменился голос или язык: всё готовое нужно сделать заново.
    pub fn redo(&self) {
        let mut c = self.shared.clock.lock().unwrap();
        c.done.clear();
        c.epoch += 1;
        drop(c);
        self.shared.wake.notify_all();
    }
}

impl Dub {
    /// Не устарела ли готовая фраза, пока шла к странице.
    pub fn current(&self, clip: &Value) -> bool {
        clip["epoch"].as_u64().is_none_or(|e| e == self.shared.clock.lock().unwrap().epoch)
    }
}

/// Нужна ли ещё фраза при нынешнем положении видео. После перемотки прежние заготовки не нужны.
fn wanted(cue: &Cue, at: f64) -> bool {
    cue.end > at && cue.start < at + LOOKAHEAD + 5.0
}

impl Drop for Dub {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.wake.notify_all();
    }
}

/// Ближайшие неготовые фразы. Сначала поменьше, чтобы первая заговорила быстрее.
/// Когда запас уже есть, фразы копятся до полной порции: иначе каждая уходила бы отдельным запросом,
/// облако получало бы ради неё всю инструкцию заново, а видеокарта не успевала бы отдохнуть.
fn next_batch(cues: &[Cue], c: &Clock) -> Vec<usize> {
    let from = cues.partition_point(|x| x.end < c.at + 0.2);
    let ahead: Vec<usize> =
        (from..cues.len()).take_while(|&i| cues[i].start < c.at + LOOKAHEAD).filter(|i| !c.done.contains(i)).collect();
    let Some(first) = ahead.first().map(|&i| cues[i].start - c.at) else { return ahead };
    if first > ENOUGH && ahead.len() < BATCH {
        return vec![];
    }
    ahead.into_iter().take(if first < 8.0 { 2 } else { BATCH }).collect()
}

fn work(ai: &Ai, cues: &[Cue], s: &Shared, emit: impl Fn(Value)) {
    let mut errors = 0;
    let stopped = || s.stop.load(Ordering::Relaxed);
    while !stopped() {
        let batch = {
            let mut c = s.clock.lock().unwrap();
            let b = next_batch(cues, &c);
            if b.is_empty() {
                drop(s.wake.wait_timeout(c, Duration::from_millis(500)).unwrap());
                continue;
            }
            c.done.extend(&b);
            (b, c.epoch)
        };
        let (batch, epoch) = batch;
        let v = ai.voice();
        let texts: Vec<String> = batch.iter().map(|&i| cues[i].text.clone()).collect();
        let before: Vec<String> = cues[batch[0].saturating_sub(2)..batch[0]].iter().map(|c| c.text.clone()).collect();
        let ready = match ai.translate_job(&texts, &before, &v, &Job { rank: Rank::Video, gone: &stopped }) {
            Ok(t) => t,
            Err(_) if stopped() => return,
            Err(e) => {
                errors += 1;
                emit(json!({"kind": "error", "text": e, "fatal": errors >= 3}));
                if errors >= 3 {
                    return;
                }
                let mut c = s.clock.lock().unwrap();
                batch.iter().for_each(|i| {
                    c.done.remove(i);
                });
                drop(s.wake.wait_timeout(c, Duration::from_secs(1)).unwrap());
                continue;
            }
        };
        errors = 0;
        for (&i, text) in batch.iter().zip(&ready) {
            if stopped() {
                return;
            }
            {
                let mut c = s.clock.lock().unwrap();
                if c.epoch != epoch {
                    break;
                }
                if !wanted(&cues[i], c.at) {
                    c.done.remove(&i); // вернутся к этому месту — сделаем заново, перевод уже в памяти
                    continue;
                }
            }
            let slot = cues.get(i + 1).map_or(cues[i].end + 1.5, |n| n.start) - cues[i].start;
            let audio = if v.speak {
                match fitted(ai, text, slot, &v, Who::named(cues[i].who)) {
                    Ok(a) => crate::encode64(&a),
                    Err(e) => {
                        emit(json!({"kind": "error", "text": e}));
                        String::new()
                    }
                }
            } else {
                String::new()
            };
            emit(json!({
                "kind": "clip", "epoch": epoch, "i": i, "start": cues[i].start, "end": cues[i].end,
                "text": text, "source": cues[i].text, "audio": audio,
            }));
        }
    }
}

/// Озвучка, которая помещается до следующей фразы: если перевод длиннее оригинала, голос говорит быстрее.
fn fitted(ai: &Ai, text: &str, slot: f64, v: &Voice, who: Who) -> Result<Vec<u8>, String> {
    let first = synth_as(ai, text, &v.target, v.rate, v, Some(who))?;
    let Some(sec) = wav_seconds(&first) else { return Ok(first) };
    let need = sec / slot.max(0.6);
    if need <= 1.04 {
        return Ok(first);
    }
    synth_as(ai, text, &v.target, (v.rate as f64 * need * 1.03).min(v.rate.max(2.1) as f64) as f32, v, Some(who))
}

pub fn wav_seconds(w: &[u8]) -> Option<f64> {
    let u32_at = |i: usize| Some(u32::from_le_bytes(w.get(i..i + 4)?.try_into().ok()?));
    if w.get(..4)? != b"RIFF" {
        return None;
    }
    let (mut i, mut rate) = (12, 0);
    loop {
        let (id, len) = (w.get(i..i + 4)?, u32_at(i + 4)? as usize);
        match id {
            b"fmt " => rate = u32_at(i + 16)?,
            // Потоковые серверы пишут в длину заглушку, поэтому ограничиваем её размером файла.
            b"data" if rate > 0 => return Some(len.min(w.len() - i - 8) as f64 / rate as f64),
            _ => {}
        }
        i = i.checked_add(8 + len + len % 2)?;
    }
}

/// Проверяет и разбирает субтитры, присланные страницей. Странице доверять нельзя.
pub fn parse(v: &Value) -> Vec<Piece> {
    v.as_array()
        .into_iter()
        .flatten()
        .take(60_000)
        .filter_map(|p| {
            let (a, b, t) = (p[0].as_f64()?, p[1].as_f64()?, p[2].as_str()?);
            (a.is_finite() && b.is_finite() && a >= 0.0 && !t.trim().is_empty())
                .then(|| (a, b, t.chars().take(500).collect()))
        })
        .collect()
}

pub fn same_language(source: Option<&str>, target: &str) -> bool {
    source.and_then(lang::normalize) == lang::normalize(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voice::segment;

    fn words(list: &[(f64, &str)]) -> Vec<Piece> {
        list.iter()
            .enumerate()
            .map(|(i, (t, w))| (*t, list.get(i + 1).map_or(t + 400.0, |n| n.0), w.to_string()))
            .collect()
    }

    #[test]
    fn joins_words_into_sentences() {
        let p = words(&[
            (0.0, "Welcome"), (300.0, " back"), (500.0, " to"), (600.0, " the"), (700.0, " show."), (1300.0, " Today"),
            (1600.0, " we"), (1700.0, " talk"), (1900.0, " about"), (2200.0, " cooking"), (6000.0, " First"), (6300.0, " pasta"),
        ]);
        let c = sentences(&p, "en");
        let t: Vec<_> = c.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(t, ["Welcome back to the show.", "Today we talk about cooking", "First pasta"]);
        assert!((c[1].start - 1.3).abs() < 0.01 && (c[2].start - 6.0).abs() < 0.01);
    }

    #[test]
    fn long_speech_without_punctuation_is_cut_and_nothing_is_lost() {
        let p: Vec<Piece> = (0..200).map(|i| (i as f64 * 250.0, i as f64 * 250.0 + 250.0, format!("w{i}"))).collect();
        let c = sentences(&p, "en");
        assert!(c.iter().all(|c| c.end - c.start <= MAX_SENTENCE + 0.5));
        assert_eq!(c.iter().map(|c| c.text.split(' ').count()).sum::<usize>(), 200);
        assert!(c.windows(2).all(|w| w[0].end <= w[1].start + 0.01));
    }

    #[test]
    fn speakers_named_in_captions_are_split_and_not_read_aloud() {
        let p = vec![(0.0, 1500.0, "ANNA: Where are you".to_string()), (1500.0, 3000.0, "MARK: Almost there".to_string()), (3000.0, 4000.0, "Wait for me.".to_string())];
        let c = sentences(&p, "en");
        assert_eq!(c.iter().map(|c| (c.who, c.text.as_str())).collect::<Vec<_>>(), [(0, "Where are you"), (1, "Almost there Wait for me.")]);
    }

    #[test]
    fn whole_line_captions_and_noise_marks() {
        let p = vec![
            (0.0, 2000.0, "[Music]".to_string()),
            (2000.0, 4000.0, ">> We are going to the".to_string()),
            (4000.0, 6000.0, "harbour tonight. Are you ready?".to_string()),
        ];
        let c = sentences(&p, "en");
        assert_eq!(c[0].text, "We are going to the harbour tonight.");
        assert_eq!(c[1].text, "Are you ready?");
        assert!(c[1].start > 4.5 && c[1].start < 5.5);
        assert_eq!(sentences(&[(0.0, 900.0, "今日は".into()), (900.0, 1800.0, "寒いですね。".into())], "ja")[0].text, "今日は寒いですね。");
    }

    #[test]
    fn prepares_from_current_position() {
        let cues: Vec<Cue> = (0..100).map(|i| Cue { start: i as f64 * 5.0, end: i as f64 * 5.0 + 4.0, text: "x".into(), who: 0 }).collect();
        let mut c = Clock { at: 52.0, done: HashSet::new(), epoch: 0 };
        assert_eq!(next_batch(&cues, &c), [10, 11]);
        c.done.extend([10, 11]);
        assert_eq!(next_batch(&cues, &c).len(), 6);
        c.done.extend(12..40);
        assert!(next_batch(&cues, &c).is_empty());
        c.at = 3.0;
        assert_eq!(next_batch(&cues, &c)[0], 0);
    }

    #[test]
    fn full_reserve_is_topped_up_in_whole_batches() {
        let cues: Vec<Cue> = (0..100).map(|i| Cue { start: i as f64 * 5.0, end: i as f64 * 5.0 + 4.0, text: "x".into(), who: 0 }).collect();
        let mut c = Clock { at: 0.0, done: HashSet::new(), epoch: 0 };
        let mut sizes = vec![];
        // Видео идёт до конца, готовится всё сразу, как только попросят.
        while c.at < 500.0 {
            loop {
                let b = next_batch(&cues, &c);
                if b.is_empty() {
                    break;
                }
                sizes.push(b.len());
                c.done.extend(b);
            }
            assert!(cues.iter().enumerate().all(|(i, x)| x.start < c.at || x.start > c.at + ENOUGH || c.done.contains(&i)), "{}", c.at);
            c.at += 0.5;
        }
        assert_eq!(c.done.len(), 100, "последние фразы тоже переводятся");
        assert!(sizes.len() <= 22, "{sizes:?}");
    }

    fn slow_ai() -> Arc<Ai> {
        let (url, _) = crate::testserver::start(|_, body| {
            std::thread::sleep(Duration::from_millis(150));
            let v: Value = serde_json::from_slice(body).unwrap();
            let items: Value = serde_json::from_str(v["messages"][1]["content"].as_str().unwrap()).unwrap();
            json!({"choices": [{"message": {"content": json!({"items": items["items"]}).to_string()}}]}).to_string()
        });
        let dir = std::env::temp_dir().join(format!("vigil-dub-{}", crate::random_u64()));
        let mut s = crate::config::Settings::default();
        (s.voice.cloud_url, s.voice.cloud_mt_model, s.voice.mt, s.voice.speak) = (url, "m".into(), crate::config::Where::Cloud, false);
        let e = crate::voice::engines::Engines::new(&dir);
        Arc::new(Ai::new(Arc::new(std::sync::RwLock::new(s)), e, dir))
    }

    #[test]
    fn results_for_the_old_position_are_dropped_after_a_seek() {
        let cues: Vec<Cue> =
            (0..100).map(|i| Cue { start: i as f64 * 5.0, end: i as f64 * 5.0 + 4.0, text: format!("phrase number {i}"), who: 0 }).collect();
        let (tx, rx) = std::sync::mpsc::channel();
        let d = Dub::start(slow_ai(), cues, 0.0, move |v| {
            let _ = tx.send(v);
        });
        std::thread::sleep(Duration::from_millis(50)); // перевод начала уже в пути
        d.tick(300.0, &[]);
        let first = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!((first["kind"].as_str(), first["i"].as_u64()), (Some("clip"), Some(60)), "{first}");
        // Вернулись назад: начало готовится заново, а не считается сделанным.
        d.tick(0.0, &[]);
        let back = rx.iter().take(30).find(|v| v["i"] == 0);
        assert!(back.is_some_and(|v| v["source"] == "phrase number 0" && v["start"] == 0.0));
    }

    #[test]
    fn results_with_old_settings_are_not_current() {
        let cues = vec![Cue { start: 0.0, end: 4.0, text: "hello there".into(), who: 0 }];
        let (tx, rx) = std::sync::mpsc::channel();
        let d = Dub::start(slow_ai(), cues, 0.0, move |v| {
            let _ = tx.send(v);
        });
        let old = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(d.current(&old));
        d.redo();
        assert!(!d.current(&old));
        assert!(d.current(&rx.recv_timeout(Duration::from_secs(5)).unwrap()));
    }

    #[test]
    fn reads_wav_length() {
        assert_eq!(wav_seconds(&segment::wav(&vec![0.0; 24_000])), Some(1.5));
        assert_eq!(wav_seconds(b"ID3 mp3"), None);
    }

    #[test]
    fn junk_from_page_is_dropped() {
        let v = json!([[0, 1, "ok"], ["a", 1, "x"], [-5, 1, "x"], [1, 2, "  "], null, [1, 2]]);
        assert_eq!(parse(&v).len(), 1);
    }
}
