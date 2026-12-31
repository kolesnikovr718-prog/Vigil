//! Живой перевод видео и стримов.
//!
//! звук браузера -> фразы -> распознавание -> перевод -> субтитры + голос
//!
//! Каждый шаг в своём потоке, поэтому следующая фраза распознаётся, пока звучит предыдущая.
//! Если компьютер не успевает, выбрасываются самые старые фразы: перевод не отстаёт от эфира.
use super::ai::{shared, Ai};
use super::lanes::{Job, Rank};
use super::segment::{wav, Segmenter, Utterance};
use super::speakers::{Room, Who};
use super::speech::{synth_as, Clip, Speaker};
use super::{capture, lang};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub type Emit = Arc<dyn Fn(Value) + Send + Sync>;

/// Очередь, которая при переполнении теряет старое, а не тормозит новое.
struct Fresh<T> {
    q: Mutex<VecDeque<T>>,
    wake: Condvar,
    cap: usize,
}

impl<T> Fresh<T> {
    fn new(cap: usize) -> Arc<Self> {
        Arc::new(Self { q: Mutex::default(), wake: Condvar::new(), cap })
    }
    /// Возвращает true, если пришлось выбросить старый элемент.
    fn push(&self, v: T) -> bool {
        let mut q = self.q.lock().unwrap();
        q.push_back(v);
        let over = q.len() > self.cap;
        if over {
            q.pop_front();
        }
        self.wake.notify_one();
        over
    }
    fn pop(&self, stop: &AtomicBool) -> Option<T> {
        let mut q = self.q.lock().unwrap();
        loop {
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            if let Some(v) = q.pop_front() {
                return Some(v);
            }
            q = self.wake.wait_timeout(q, Duration::from_millis(100)).unwrap().0;
        }
    }
}

pub struct Live {
    stop: Arc<AtomicBool>,
    /// Во сколько раз поднять захваченный звук, в тысячных.
    gain: Arc<AtomicU32>,
}

/// Тише этого оригинал при переводе на слух не делаем. Windows отдаёт звук уже после регулятора плеера,
/// поэтому в полной тишине распознавать было бы нечего.
pub const LEAST: f32 = 0.05;

struct Line {
    id: u64,
    source: String,
    lang: Option<&'static str>,
    heard_at: Instant,
    who: Who,
}

impl Live {
    pub fn start(ai: Arc<Ai>, speaker: Speaker, pid: u32, emit: Emit) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let gain = Arc::new(AtomicU32::new(1000));
        let phrases = Fresh::<(Utterance, Instant)>::new(3);
        let lines = Fresh::<Line>::new(4);
        ai.warm_up(true);

        // 1. Захват и нарезка
        {
            let (stop, phrases, emit, gain) = (stop.clone(), phrases.clone(), emit.clone(), gain.clone());
            std::thread::spawn(move || {
                let mut seg = Segmenter::default();
                let mut loud = vec![];
                let r = capture::run(pid, &stop, |pcm| {
                    let k = gain.load(Ordering::Relaxed) as f32 / 1000.0;
                    loud.clear();
                    loud.extend(pcm.iter().map(|x| x * k));
                    seg.push(&loud, |u| {
                        if phrases.push((u, Instant::now())) {
                            emit(json!({"kind": "lag"}));
                        }
                    });
                });
                if let Err(e) = r {
                    stop.store(true, Ordering::Relaxed);
                    emit(json!({"kind": "stopped", "error": e}));
                }
            });
        }

        // 2. Распознавание
        {
            let (stop, phrases, lines, emit, ai) = (stop.clone(), phrases, lines.clone(), emit.clone(), ai.clone());
            std::thread::spawn(move || {
                emit(json!({"kind": "status", "text": "Запускаю модель…"}));
                let mut errors = 0;
                let mut last = String::new();
                let mut first = true;
                let mut id = 0;
                let mut room = Room::default();
                let (mut guess, mut sure) = (None, 0u32);
                while let Some((u, at)) = phrases.pop(&stop) {
                    // Устаревшая фраза только увеличит отставание от эфира.
                    if at.elapsed() > Duration::from_secs(4) {
                        emit(json!({"kind": "lag"}));
                        continue;
                    }
                    let mut v = shared(ai.voice());
                    // Язык определяется отдельным проходом. Когда он ясен, проход не нужен,
                    // но раз в 40 фраз проверяем снова: стример мог сменить язык.
                    let auto = v.source == "auto";
                    if let (true, Some(l), true) = (auto, guess, sure >= 3 && sure % 40 != 0) {
                        v.source = String::from(l);
                    }
                    match ai.transcribe(&wav(&u.pcm), &v) {
                        Ok(h) => {
                            errors = 0;
                            if auto && !h.text.is_empty() {
                                sure = if h.lang == guess { sure + 1 } else { 1 };
                                guess = h.lang;
                            }
                            if std::mem::take(&mut first) {
                                emit(json!({"kind": "status", "text": "Слушаю"}));
                            }
                            // Повтор той же строки почти всегда означает зацикливание на шуме.
                            if h.text.is_empty() || h.text == last {
                                continue;
                            }
                            last = h.text.clone();
                            // Считается здесь, а не при озвучке: порядок фраз и сам звук есть только тут.
                            // И только для речи: музыка не должна сойти за ещё одного человека.
                            let who = if v.speakers { room.hear(&u.pcm) } else { Who::default() };
                            id += 1;
                            let same = h.lang.is_some() && h.lang == lang::normalize(&v.target);
                            // Оригинал показываем сразу, перевод придёт к этой же фразе.
                            emit(json!({"kind": "heard", "id": id, "source": h.text, "same": same, "who": who.n}));
                            lines.push(Line { id, source: h.text, lang: h.lang, heard_at: at, who });
                        }
                        Err(e) => {
                            errors += 1;
                            emit(json!({"kind": "error", "text": e}));
                            if errors >= 3 {
                                stop.store(true, Ordering::Relaxed);
                                emit(json!({"kind": "stopped", "error": e}));
                            }
                        }
                    }
                }
            });
        }

        // 3. Перевод и озвучка
        {
            let stop = stop.clone();
            std::thread::spawn(move || {
                let mut context: VecDeque<String> = VecDeque::new();
                let mut errors = 0;
                while let Some(l) = lines.pop(&stop) {
                    let v = shared(ai.voice());
                    let same = l.lang == lang::normalize(&v.target);
                    let text = if same {
                        l.source.clone()
                    } else {
                        let ctx: Vec<String> = context.iter().cloned().collect();
                        match ai.translate_job(std::slice::from_ref(&l.source), &ctx, &v, &Job { rank: Rank::Video, gone: &|| stop.load(Ordering::Relaxed) }) {
                            Ok(mut t) => {
                                errors = 0;
                                t.remove(0)
                            }
                            Err(_) if stop.load(Ordering::Relaxed) => break,
                            Err(e) => {
                                errors += 1;
                                emit(json!({"kind": "error", "text": e}));
                                if errors >= 3 {
                                    stop.store(true, Ordering::Relaxed);
                                    emit(json!({"kind": "stopped", "error": e}));
                                }
                                continue;
                            }
                        }
                    };
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    context.push_back(l.source.clone());
                    if context.len() > 3 {
                        context.pop_front();
                    }
                    let ms = l.heard_at.elapsed().as_millis() as u64;
                    emit(json!({"kind": "line", "id": l.id, "source": l.source, "text": text, "lang": l.lang, "same": same, "ms": ms}));
                    // Речь уже на нужном языке: второй голос только мешал бы.
                    if !v.speak || same {
                        continue;
                    }
                    let backlog = speaker.backlog();
                    if backlog >= 3 {
                        emit(json!({"kind": "lag"}));
                        continue; // субтитры уже показаны, а голос догонит на следующей фразе
                    }
                    match synth_as(&ai, &text, &v.target, catch_up(v.rate, backlog), &v, Some(l.who)) {
                        // Пока готовился голос, перевод могли остановить.
                        Ok(_) if stop.load(Ordering::Relaxed) => break,
                        Ok(audio) => speaker.say(Clip { audio, on_start: Box::new(|| ()) }),
                        Err(e) => emit(json!({"kind": "error", "text": e})),
                    }
                }
                speaker.stop();
            });
        }
        Self { stop, gain }
    }

    /// Сообщает, насколько убавлен оригинал: захваченный звук поднимается обратно, и тихая речь не теряется.
    pub fn hears_at(&self, level: f32) {
        self.gain.store((1000.0 / level.clamp(LEAST, 1.0)) as u32, Ordering::Relaxed);
    }

    pub fn running(&self) -> bool {
        !self.stop.load(Ordering::Relaxed)
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// Чем больше фраз ждёт озвучки, тем быстрее говорит голос.
fn catch_up(rate: f32, backlog: usize) -> f32 {
    (rate + 0.2 * backlog as f32).min(rate.max(1.8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quietest_original_is_still_recognized() {
        // Речь обычной громкости при регуляторе на пределе: после подъёма нарезка находит фразу целиком.
        let level = LEAST;
        let speech: Vec<f32> = (0..32_000).map(|i| (i as f32 * 0.09).sin() * 0.06 * level).collect();
        let quiet = vec![0.0f32; 16_000];
        let cut = |k: f32| {
            let (mut s, mut n) = (Segmenter::default(), 0);
            for part in [&quiet, &speech, &quiet] {
                s.push(&part.iter().map(|x| x * k).collect::<Vec<_>>(), |_| n += 1);
            }
            n
        };
        assert_eq!(cut(1.0 / level), 1);
        assert_eq!(cut(1.0), 0, "без подъёма такая речь терялась бы");
    }

    #[test]
    fn queue_drops_oldest() {
        let q = Fresh::new(2);
        let stop = AtomicBool::new(false);
        assert!(!q.push(1) && !q.push(2));
        assert!(q.push(3));
        assert_eq!((q.pop(&stop), q.pop(&stop)), (Some(2), Some(3)));
        stop.store(true, Ordering::Relaxed);
        assert_eq!(q.pop(&stop), None);
    }

    #[test]
    fn voice_speeds_up_only_when_behind() {
        assert_eq!(catch_up(1.15, 0), 1.15);
        assert!(catch_up(1.15, 2) > 1.5);
        assert_eq!(catch_up(1.15, 9), 1.8);
        assert_eq!(catch_up(2.0, 5), 2.0);
    }
}
