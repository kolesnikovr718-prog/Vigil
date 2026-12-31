//! Синтез речи и воспроизведение. Звук идёт из процесса браузера, а не страницы,
//! поэтому переводчик не слышит сам себя: он записывает только процессы WebView2.
use super::ai::Ai;
use super::speakers::{cast, Who};
use crate::config::{Voice, Where};
use serde_json::Value;
use std::collections::VecDeque;
use std::io::Cursor;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// Голоса, которые есть у OpenAI: низкие и высокие. У других сервисов имена свои, там голос один.
const CLOUD: [(&str, bool); 6] = [("onyx", false), ("echo", false), ("ash", false), ("nova", true), ("shimmer", true), ("coral", true)];

/// Озвучивает текст, возвращает WAV или MP3.
pub fn synth(ai: &Ai, text: &str, lang: &str, rate: f32, v: &Voice) -> Result<Vec<u8>, String> {
    synth_as(ai, text, lang, rate, v, None)
}

/// То же голосом, который подходит говорящему.
pub fn synth_as(ai: &Ai, text: &str, lang: &str, rate: f32, v: &Voice, who: Option<Who>) -> Result<Vec<u8>, String> {
    let who = who.filter(|_| v.speakers);
    let mine = CLOUD.iter().position(|c| c.0 == v.cloud_tts_voice);
    let other = match (who, mine) {
        (Some(w), Some(i)) if v.tts == Where::Cloud && v.cloud_url.contains("api.openai.com") => {
            Some(Voice { cloud_tts_voice: CLOUD[cast(&CLOUD.map(|c| c.1), i, w).0].0.into(), ..v.clone() })
        }
        _ => None,
    };
    let v = other.as_ref().unwrap_or(v);
    if v.tts == Where::Cloud {
        match ai.cloud_speech(text, rate, v) {
            Ok(w) => return Ok(w),
            Err(e) if !platform::has_voice(lang) => return Err(e),
            Err(_) => {}
        }
    }
    platform::synth(text, lang, rate, v.voices.get(lang).map(String::as_str), who)
}

pub fn voices() -> Value {
    platform::voices()
}

type Callback = Box<dyn FnOnce() + Send>;

pub struct Clip {
    pub audio: Vec<u8>,
    pub on_start: Callback,
}

struct Shared {
    queue: Mutex<VecDeque<(u64, Clip)>>,
    wake: Condvar,
    /// Увеличивается при остановке: клипы прежнего поколения обрываются.
    generation: AtomicU64,
    /// Громкость озвучки в тысячных. Меняется и посреди фразы.
    volume: AtomicU32,
    busy: Mutex<bool>,
}

#[derive(Clone)]
pub struct Speaker(Arc<Shared>);

impl Speaker {
    /// `on_talk(true/false)` вызывается, когда перевод начинает и заканчивает говорить.
    pub fn new(on_talk: impl Fn(bool) + Send + 'static) -> Self {
        let s = Arc::new(Shared {
            queue: Mutex::default(),
            wake: Condvar::new(),
            generation: AtomicU64::new(0),
            volume: AtomicU32::new(1000),
            busy: Mutex::new(false),
        });
        let me = s.clone();
        std::thread::spawn(move || playback(&me, on_talk));
        Self(s)
    }

    pub fn say(&self, c: Clip) {
        let g = self.0.generation.load(Ordering::SeqCst);
        self.0.queue.lock().unwrap().push_back((g, c));
        self.0.wake.notify_all();
    }

    pub fn set_volume(&self, v: f32) {
        self.0.volume.store((v.clamp(0.0, 1.5) * 1000.0) as u32, Ordering::Relaxed);
    }

    /// Сколько клипов ждёт или звучит.
    pub fn backlog(&self) -> usize {
        self.0.queue.lock().unwrap().len() + *self.0.busy.lock().unwrap() as usize
    }

    pub fn stop(&self) {
        self.0.generation.fetch_add(1, Ordering::SeqCst);
        self.0.queue.lock().unwrap().clear();
    }
}

fn playback(s: &Shared, on_talk: impl Fn(bool)) {
    let mut sink: Option<rodio::MixerDeviceSink> = None;
    let mut talking = false;
    loop {
        let next = {
            let q = s.queue.lock().unwrap();
            // Короткая задержка: между соседними фразами громкость видео не прыгает.
            let wait = Duration::from_millis(if talking { 350 } else { 5000 });
            let (mut q, _) = s.wake.wait_timeout_while(q, wait, |q| q.is_empty()).unwrap();
            let n = q.pop_front();
            *s.busy.lock().unwrap() = n.is_some();
            n
        };
        let Some((generation, clip)) = next else {
            if talking {
                talking = false;
                on_talk(false);
            } else {
                sink = None; // отпускаем звуковое устройство в простое
            }
            continue;
        };
        if generation == s.generation.load(Ordering::SeqCst) {
            if sink.is_none() {
                sink = rodio::DeviceSinkBuilder::open_default_sink().ok().map(|mut d| {
                    d.log_on_drop(false);
                    d
                });
            }
            if !talking {
                talking = true;
                on_talk(true);
            }
            (clip.on_start)();
            if let (Some(d), Ok(src)) = (&sink, rodio::Decoder::new(Cursor::new(clip.audio))) {
                let p = rodio::Player::connect_new(d.mixer());
                let level = || s.volume.load(Ordering::Relaxed) as f32 / 1000.0;
                p.set_volume(level());
                p.append(src);
                while !p.empty() && generation == s.generation.load(Ordering::SeqCst) {
                    p.set_volume(level());
                    std::thread::sleep(Duration::from_millis(25));
                }
                p.stop();
            }
        }
        *s.busy.lock().unwrap() = false;
    }
}

#[cfg(windows)]
mod platform {
    use super::{cast, Who};
    use crate::voice::lang;
    use serde_json::{json, Value};
    use windows::core::HSTRING;
    use windows::Media::SpeechSynthesis::{SpeechAppendedSilence, SpeechSynthesizer, VoiceGender, VoiceInformation};
    use windows::Storage::Streams::DataReader;

    fn all() -> Vec<VoiceInformation> {
        crate::platform::init_com();
        SpeechSynthesizer::AllVoices().map(|v| v.into_iter().collect()).unwrap_or_default()
    }

    fn code(v: &VoiceInformation) -> Option<&'static str> {
        lang::normalize(&v.Language().ok()?.to_string())
    }

    pub fn has_voice(l: &str) -> bool {
        all().iter().any(|v| code(v) == Some(lang::get(l).map_or("", |x| x.code)))
    }

    pub fn voices() -> Value {
        all()
            .iter()
            .filter_map(|v| {
                Some(json!({"id": v.Id().ok()?.to_string(), "name": v.DisplayName().ok()?.to_string(), "lang": code(v)?}))
            })
            .collect()
    }

    pub fn synth(text: &str, l: &str, rate: f32, id: Option<&str>, who: Option<Who>) -> Result<Vec<u8>, String> {
        let list: Vec<_> = all().into_iter().filter(|v| code(v) == Some(l)).collect();
        let mine = list.iter().position(|v| id.is_some() && v.Id().is_ok_and(|x| x.to_string() == id.unwrap_or(""))).unwrap_or(0);
        let high: Vec<bool> = list.iter().map(|v| v.Gender().is_ok_and(|g| g == VoiceGender::Female)).collect();
        let (n, tone) = who.map_or((mine, 1.0), |w| cast(&high, mine, w));
        let voice = list
            .get(n)
            .ok_or_else(|| {
                format!(
                    "в Windows нет голоса для языка «{}»: добавьте его в «Параметры → Время и язык → Речь»",
                    lang::get(l).map_or(l, |x| x.native)
                )
            })?;
        let run = || -> windows::core::Result<Vec<u8>> {
            let s = SpeechSynthesizer::new()?;
            s.SetVoice(voice)?;
            let o = s.Options()?;
            o.SetSpeakingRate(rate.clamp(0.5, 3.0) as f64)?;
            if tone != 1.0 {
                let _ = o.SetAudioPitch(tone.clamp(0.0, 2.0));
            }
            // Иначе Windows добавляет в конец каждой фразы почти секунду тишины.
            let _ = o.SetAppendedSilence(SpeechAppendedSilence::Min);
            let stream = s.SynthesizeTextToStreamAsync(&HSTRING::from(text))?.join()?;
            let size = stream.Size()? as u32;
            let r = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
            r.LoadAsync(size)?.join()?;
            let mut buf = vec![0u8; size as usize];
            r.ReadBytes(&mut buf)?;
            Ok(buf)
        };
        run().map_err(|e| format!("голос Windows не сработал: {}", e.message()))
    }
}

/// Для разработки не под Windows: вместо речи короткий тихий сигнал нужной длины.
#[cfg(not(any(windows, target_os = "macos")))]
mod platform {
    use super::Who;
    use crate::voice::segment;
    use serde_json::{json, Value};

    pub fn has_voice(_: &str) -> bool {
        true
    }
    pub fn voices() -> Value {
        json!([{"id": "dev", "name": "Тестовый сигнал", "lang": "ru"}])
    }
    pub fn synth(text: &str, _: &str, rate: f32, _: Option<&str>, who: Option<Who>) -> Result<Vec<u8>, String> {
        let n = (text.chars().count() as f32 * 0.06 / rate * segment::RATE as f32) as usize;
        let pcm: Vec<f32> = (0..n).map(|i| (i as f32 * (0.1 + 0.03 * who.map_or(0, |w| w.n) as f32)).sin() * 0.05).collect();
        Ok(segment::wav(&pcm))
    }
}

/// Голоса macOS через системную команду `say`.
#[cfg(target_os = "macos")]
mod platform {
    use super::Who;
    use crate::voice::lang;
    use serde_json::{json, Value};
    use std::io::Write;
    use std::process::{Command, Stdio};
    use std::sync::OnceLock;

    /// «Milena              ru_RU    # Здравствуйте!» — имя и язык.
    pub fn parse(list: &str) -> Vec<(String, &'static str)> {
        list.lines()
            .filter_map(|l| {
                let (name, code) = l.split('#').next()?.trim().rsplit_once(char::is_whitespace)?;
                Some((name.trim().to_string(), lang::normalize(code)?))
            })
            .collect()
    }

    fn all() -> &'static [(String, &'static str)] {
        static ALL: OnceLock<Vec<(String, &'static str)>> = OnceLock::new();
        ALL.get_or_init(|| {
            let out = Command::new("/usr/bin/say").args(["-v", "?"]).output().map(|o| o.stdout).unwrap_or_default();
            let mut v = parse(&String::from_utf8_lossy(&out));
            // Среди английских много шуточных голосов: обычный ставим первым.
            v.sort_by_key(|x| x.0 != "Samantha");
            v
        })
    }

    pub fn has_voice(l: &str) -> bool {
        all().iter().any(|v| v.1 == l)
    }
    pub fn voices() -> Value {
        all().iter().map(|(n, l)| json!({"id": n, "name": n, "lang": l})).collect()
    }
    pub fn synth(text: &str, l: &str, rate: f32, id: Option<&str>, _: Option<Who>) -> Result<Vec<u8>, String> {
        let mine = all().iter().filter(|v| v.1 == l);
        let voice = mine.clone().find(|v| Some(v.0.as_str()) == id).or_else(|| mine.clone().next()).ok_or_else(|| {
            format!("в macOS нет голоса для языка «{}»: добавьте его в «Системные настройки → Универсальный доступ → Устный контент»", lang::get(l).map_or(l, |x| x.native))
        })?;
        let at = std::env::temp_dir().join(format!("vigil-say-{:016x}.wav", crate::random_u64()));
        let run = || -> std::io::Result<Vec<u8>> {
            let words = ((180.0 * rate) as u32).to_string();
            let mut c = Command::new("/usr/bin/say")
                .args(["-v", &voice.0, "-r", &words, "--file-format=WAVE", "--data-format=LEI16@22050", "-f", "-", "-o"])
                .arg(&at)
                .stdin(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?;
            if let Some(mut i) = c.stdin.take() {
                i.write_all(text.as_bytes())?;
            }
            c.wait()?;
            std::fs::read(&at)
        };
        let r = run();
        let _ = std::fs::remove_file(&at);
        r.map_err(|e| format!("голос macOS не ответил: {e}"))
    }

    #[test]
    fn reads_the_list_of_system_voices() {
        let v = parse("Milena              ru_RU    # Привет!\nEddy (German (Germany)) de_DE    # Hallo!\nKlingon   tlh_XX  # x");
        assert_eq!(v, [("Milena".to_string(), "ru"), ("Eddy (German (Germany))".to_string(), "de")]);
    }

    #[test]
    fn speaks_through_the_system() {
        let Some((_, l)) = all().first() else { return };
        let w = synth("one two three", l, 1.0, None, None).unwrap();
        assert!(crate::voice::dub::wav_seconds(&w).unwrap() > 0.3);
    }
}
