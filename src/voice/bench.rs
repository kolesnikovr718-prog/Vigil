//! Замер локального перевода на этом компьютере. Материал всегда один и тот же, поэтому результаты сравнимы.
use super::ai::Ai;
use super::engines::{cores, Kind};
use super::lanes::Job;
use super::segment;
use super::speech;
use crate::config::{write_atomic, Voice, Where};
use crate::{news, platform};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Instant;

static BUSY: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);

/// Человек включил перевод: он важнее замера.
pub fn interrupt() {
    STOP.store(true, SeqCst);
}

struct Turn;
impl Turn {
    fn take() -> Option<Self> {
        let free = BUSY.compare_exchange(false, true, SeqCst, SeqCst).is_ok();
        free.then(|| {
            STOP.store(false, SeqCst);
            Self
        })
    }
}
impl Drop for Turn {
    fn drop(&mut self) {
        BUSY.store(false, SeqCst);
    }
}

const LINES: [&str; 8] = [
    "The enemy team is pushing mid, drop back and hold the site.",
    "He has one smoke left and no money for the next round.",
    "This boss changes his attack pattern after the second phase.",
    "If you take that build, you will lose too much armor early on.",
    "Wait for the cooldown and then go in together with the tank.",
    "They nerfed the sniper rifle again, and nobody is happy about it.",
    "Look at the minimap, two of them are coming from the river.",
    "That was the cleanest round I have seen in this tournament.",
];

fn median(mut v: Vec<u64>) -> u64 {
    v.sort_unstable();
    v.get(v.len() / 2).copied().unwrap_or(0)
}

fn processor() -> String {
    #[cfg(target_os = "macos")]
    if let Ok(o) = std::process::Command::new("/usr/sbin/sysctl").args(["-n", "machdep.cpu.brand_string"]).output() {
        return String::from_utf8_lossy(&o.stdout).trim().to_string();
    }
    std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_default()
}

/// Один движок: загрузка с нуля, первый ответ, обычный ответ и наибольшая память.
fn measure(ai: &Ai, kind: Kind, work: &mut dyn FnMut(usize) -> Result<(), String>) -> Result<Value, String> {
    let t = Instant::now();
    ai.engines.endpoint(kind)?;
    let load = t.elapsed().as_millis() as u64;
    let mut ms = vec![];
    for i in 0..LINES.len() {
        let t = Instant::now();
        work(i)?;
        ms.push(t.elapsed().as_millis() as u64);
        if STOP.load(SeqCst) {
            return Err("замер прерван: начался перевод".into());
        }
    }
    let first = ms.remove(0);
    let memory = ai.engines.pids().into_iter().map(platform::peak).max().unwrap_or(0);
    Ok(json!({"load": load, "first": first, "usual": median(ms), "memory": memory}))
}

pub fn run(ai: &Ai, dir: &Path, say: impl Fn(&str)) -> Result<Value, String> {
    let Some(_turn) = Turn::take() else { return Err("замер уже идёт".into()) };
    let plan = ai.engines.plan();
    // На Mac речь распознаёт сама система, там меряем только перевод.
    let hears = ai.engines.ready(Kind::Whisper, &plan.quality);
    if ai.engines.system() {
        return Err("замер нужен скачанным моделям, а сейчас выбран перевод macOS".into());
    }
    if !hears && !cfg!(target_os = "macos") || !ai.engines.ready(Kind::Llama, "") {
        return Err("для замера нужны локальные модели: нажмите «Скачать модели»".into());
    }
    let v = Voice { stt: Where::Local, mt: Where::Local, tts: Where::Local, source: "en".into(), ..ai.voice() };
    // Речь читает голос Windows. Если английского голоса нет, вместо неё идёт звук той же длины: скорость от слов не зависит.
    let (mut speech_kind, mut clips) = ("голос", vec![]);
    for l in LINES.iter().filter(|_| hears) {
        clips.push(speech::synth(ai, l, "en", 1.0, &v).ok().and_then(|w| segment::to_speech(&w)).unwrap_or_else(|| {
            speech_kind = "звук";
            segment::wav(&(0..64_000).map(|i| (i as f32 * 0.07).sin() * 0.2).collect::<Vec<_>>())
        }));
    }
    ai.engines.stop_all();
    if hears {
        say("Распознавание речи…");
    }
    let stt = if hears { measure(ai, Kind::Whisper, &mut |i| ai.transcribe_all(&clips[i], &v).map(|_| ()))? } else { Value::Null };
    let run = ai.engines.running();
    ai.engines.stop_all();
    say("Перевод…");
    ai.clear_cache();
    let target = Voice { target: if v.target == "en" { "ru".into() } else { v.target.clone() }, ..v };
    let mt = measure(ai, Kind::Llama, &mut |i| ai.translate_job(&[LINES[i].to_string()], &[], &target, &Job::PLAIN).map(|_| ()))?;
    let run2 = ai.engines.running();
    if ai.engines.plan() != plan {
        return Err("режим сменился во время замера, повторите его".into());
    }
    ai.engines.stop_all();
    ai.clear_cache();
    let r = json!({
        "time": news::now(), "version": env!("CARGO_PKG_VERSION"), "cores": cores(), "cpu": processor(),
        "plan": plan.json(), "speech": speech_kind, "stt": stt, "mt": mt,
        "stt_device": run["stt"]["device"], "mt_device": run2["mt"]["device"], "refused": run2["refused"],
    });
    // Последний замер каждого режима, чтобы их можно было сравнить.
    let mut all = stored(dir).as_array().cloned().unwrap_or_default();
    all.retain(|x| x["plan"]["preset"] != r["plan"]["preset"] || x["plan"]["gpu"] != r["plan"]["gpu"]);
    all.insert(0, r);
    all.truncate(6);
    write_atomic(&dir.join("bench.json"), &serde_json::to_vec_pretty(&all).unwrap_or_default()).map_err(|e| e.to_string())?;
    Ok(json!(all))
}

pub fn stored(dir: &Path) -> Value {
    std::fs::read(dir.join("bench.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(json!([]))
}
