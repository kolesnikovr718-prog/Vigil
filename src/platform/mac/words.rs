//! Перевод средствами самой macOS. Он есть с версии 26 и доступен только из Swift, поэтому работает отдельная
//! маленькая программа внутри Vigil.app (см. mac/translate.swift).
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Mutex;
use std::time::{Duration, Instant};

struct Helper {
    child: Child,
    ask: ChildStdin,
    /// Читает отдельный поток: иначе зависший помощник остановил бы перевод навсегда.
    hear: Receiver<String>,
    used: Instant,
    next: u64,
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

static HELPER: Mutex<Option<Helper>> = Mutex::new(None);

fn start() -> Result<Helper, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("vigil-translate");
    let mut child = Command::new(&exe).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| "в этой сборке нет перевода macOS".to_string())?;
    let (ask, out) = (child.stdin.take().ok_or("нет связи с переводом macOS")?, child.stdout.take().ok_or("нет связи с переводом macOS")?);
    let (tx, hear) = channel();
    std::thread::spawn(move || {
        for l in BufReader::new(out).lines().map_while(Result::ok) {
            if tx.send(l).is_err() {
                return;
            }
        }
    });
    Ok(Helper { child, ask, hear, used: Instant::now(), next: 1 })
}

fn talk(mut q: Value) -> Result<Value, String> {
    let mut slot = HELPER.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_none() {
        *slot = Some(start()?);
        // Без дела помощник не нужен: закрываем через три минуты.
        std::thread::spawn(|| loop {
            std::thread::sleep(Duration::from_secs(30));
            let mut s = HELPER.lock().unwrap_or_else(|e| e.into_inner());
            match s.as_ref() {
                Some(h) if h.used.elapsed() < Duration::from_secs(180) => {}
                _ => {
                    *s = None;
                    return;
                }
            }
        });
    }
    let h = slot.as_mut().ok_or("нет связи с переводом macOS")?;
    let id = h.next;
    (h.next, h.used) = (id + 1, Instant::now());
    q["id"] = json!(id);
    let r = writeln!(h.ask, "{q}").and_then(|_| h.ask.flush()).map_err(|e| e.to_string()).and_then(|_| loop {
        let l = h.hear.recv_timeout(Duration::from_secs(40)).map_err(|_| "перевод macOS не ответил".to_string())?;
        let v: Value = serde_json::from_str(&l).unwrap_or_default();
        if v["id"] == id {
            break Ok(v);
        }
    });
    if r.is_err() {
        *slot = None;
    }
    r
}

/// installed | missing | unsupported | old | none
pub fn state(from: &str, to: &str) -> String {
    talk(json!({"op": "status", "from": from, "to": to})).ok().and_then(|v| v["status"].as_str().map(String::from)).unwrap_or_else(|| "none".into())
}

pub fn translate(texts: &[&str], from: &str, to: &str) -> Result<Vec<String>, String> {
    let v = talk(json!({"from": from, "to": to, "texts": texts}))?;
    if let Some(l) = v["texts"].as_array().filter(|l| l.len() == texts.len()) {
        return Ok(l.iter().zip(texts).map(|(t, s)| t.as_str().unwrap_or(s).to_string()).collect());
    }
    Err(match v["error"].as_str().unwrap_or_default() {
        "missing" => "в macOS не скачан язык для перевода: Системные настройки → Основные → Язык и регион → Языки перевода".into(),
        "unsupported" => "macOS не переводит с этого языка".into(),
        "old" => "перевод macOS появился в версии 26, на этом Mac система старше".into(),
        e => format!("перевод macOS не справился: {e}"),
    })
}
