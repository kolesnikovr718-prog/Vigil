//! Личные данные на диске: проверка при запуске, резервные копии и запись без остановки окна.
use crate::config::write_atomic;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const BACKUP: &str = "backup";

/// Файлы, потеря которых заметна человеку. Остальное (ленты, патчи, цены) скачивается заново.
const PRECIOUS: [&str; 6] = ["settings.json", "history.json", "session.json", "downloads.json", "sync.json", "extensions.json"];

fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let mut tries = 0;
    loop {
        match std::fs::read(path) {
            Ok(b) => return Ok(Some(b)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            // Антивирус или синхронизация держат файл недолго.
            Err(_) if tries < 8 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(60));
            }
            Err(e) => return Err(e),
        }
    }
}

/// Можно ли работать с папкой данных. Если файл есть, но не читается, запускаться нельзя:
/// пустые настройки записались бы поверх настоящих.
pub fn ready(dir: &Path) -> Result<(), String> {
    let place = dir.display();
    let probe = dir.join("probe.tmp");
    std::fs::create_dir_all(dir).and_then(|()| std::fs::write(&probe, [0u8; 4096])).map_err(|e| {
        let why = if full(&e) { "На диске закончилось место. Освободите хотя бы 100 МБ" } else { "Проверьте права на эту папку" };
        format!("Vigil не может сохранять данные в папку\n{place}\n\n{why} и запустите Vigil снова.\n\n{e}")
    })?;
    let _ = std::fs::remove_file(probe);
    for f in PRECIOUS {
        read(&dir.join(f)).map_err(|e| {
            format!("Файл {f} в папке\n{place}\nзанят другой программой или закрыт для чтения.\n\nЧтобы не потерять ваши данные, Vigil не стал запускаться. Закройте другие программы или перезагрузите компьютер и попробуйте снова.\n\n{e}")
        })?;
    }
    Ok(())
}

pub fn full(e: &io::Error) -> bool {
    matches!(e.kind(), io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded)
}

/// Читает файл. Испорченный откладывается в сторону, а вместо него берётся копия с прошлого запуска.
/// Второе значение: что сказать человеку.
pub fn load<T: DeserializeOwned>(dir: &Path, name: &str, what: &str, fix: impl Fn(Value) -> Value) -> (Option<T>, Option<String>) {
    let parse = |raw: &[u8]| serde_json::from_slice::<Value>(raw).ok().and_then(|v| serde_json::from_value(fix(v)).ok());
    let (path, spare) = (dir.join(name), dir.join(BACKUP).join(name));
    let raw = read(&path).ok().flatten();
    if let Some(raw) = &raw {
        if let Some(v) = parse(raw) {
            if std::fs::read(&spare).ok().as_ref() != Some(raw) {
                let _ = write_atomic(&spare, raw);
            }
            return (Some(v), None);
        }
        // Не затираем повреждённый файл: его ещё можно починить вручную.
        let _ = std::fs::rename(&path, dir.join(name.replace(".json", ".broken.json")));
    }
    let old = read(&spare).ok().flatten().and_then(|b| parse(&b));
    match (raw.is_some(), old) {
        (true, Some(v)) => (Some(v), Some(format!("{what}: файл был повреждён, взята копия с прошлого запуска"))),
        (true, None) => (None, Some(format!("{what}: файл был повреждён, копии нет. Испорченный файл сохранён в папке данных"))),
        // Файл пропал, а копия есть: так бывает после сбоя диска или чистильщиков.
        (false, Some(v)) => (Some(v), Some(format!("{what}: файл пропал, взята копия с прошлого запуска"))),
        (false, None) => (None, None),
    }
}

/// Копия файла прежнего издания перед переделкой. Первая копия не перезаписывается: прерванный перенос её не испортит.
pub fn keep_version(dir: &Path, name: &str, version: u32) {
    let to = dir.join(BACKUP).join(name.replace(".json", &format!("-v{version}.json")));
    if to.exists() {
        return;
    }
    if let Ok(Some(raw)) = read(&dir.join(name)) {
        let _ = write_atomic(&to, &raw);
    }
}

struct Shared {
    /// Что ещё не записано; более новое заменяет прежнее.
    wait: Mutex<(BTreeMap<&'static str, Vec<u8>>, bool)>,
    wake: Condvar,
}

/// Пишет файлы в своём потоке: диск может задуматься, а окно ждать не должно.
pub struct Saver(Arc<Shared>);

impl Saver {
    pub fn new(dir: PathBuf, failed: impl Fn(Option<String>) + Send + 'static) -> Self {
        let s = Arc::new(Shared { wait: Mutex::default(), wake: Condvar::new() });
        let me = s.clone();
        std::thread::spawn(move || {
            let mut bad = false;
            loop {
                let (name, data) = {
                    let mut w = me.wait.lock().unwrap();
                    loop {
                        if let Some(x) = w.0.pop_first() {
                            w.1 = true;
                            break x;
                        }
                        w.1 = false;
                        me.wake.notify_all();
                        w = me.wake.wait(w).unwrap();
                    }
                };
                match write_atomic(&dir.join(name), &data) {
                    Ok(()) => {
                        if std::mem::take(&mut bad) {
                            failed(None);
                        }
                    }
                    Err(e) => {
                        if !std::mem::replace(&mut bad, true) {
                            let why = if full(&e) { "на диске закончилось место".into() } else { e.to_string() };
                            failed(Some(format!("Данные не сохраняются: {why}")));
                        }
                        let mut w = me.wait.lock().unwrap();
                        // Не вышло: попробуем ещё раз, если за это время не появилось более новое.
                        w.0.entry(name).or_insert(data);
                        w.1 = false;
                        me.wake.notify_all();
                        drop(me.wake.wait_timeout(w, Duration::from_secs(5)));
                    }
                }
            }
        });
        Self(s)
    }

    pub fn put(&self, name: &'static str, data: Vec<u8>) {
        // Пустота означает, что данные не удалось собрать: прежний файл лучше.
        if !data.is_empty() {
            self.0.wait.lock().unwrap().0.insert(name, data);
            self.0.wake.notify_all();
        }
    }

    /// Ждёт, пока всё запишется. Нужна перед выходом.
    pub fn flush(&self, limit: Duration) -> bool {
        let end = Instant::now() + limit;
        let mut w = self.0.wait.lock().unwrap();
        while !w.0.is_empty() || w.1 {
            let Some(left) = end.checked_duration_since(Instant::now()) else { return false };
            w = self.0.wake.wait_timeout(w, left).unwrap().0;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("vigil-store-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn get(d: &Path) -> (Option<Vec<u32>>, Option<String>) {
        load(d, "history.json", "История", |v| v)
    }

    #[test]
    fn damaged_file_is_replaced_by_the_last_good_copy() {
        let d = dir();
        assert_eq!(get(&d), (None, None));
        std::fs::write(d.join("history.json"), "[1,2]").unwrap();
        assert_eq!(get(&d), (Some(vec![1, 2]), None));
        // Обрыв питания: файл из нулей.
        std::fs::write(d.join("history.json"), [0u8; 64]).unwrap();
        let (v, note) = get(&d);
        assert_eq!(v, Some(vec![1, 2]));
        assert!(note.unwrap().contains("повреждён"));
        assert_eq!(std::fs::read(d.join("history.broken.json")).unwrap(), [0u8; 64]);
        // Копия не портится, сколько бы раз запуск ни прерывался.
        assert_eq!(get(&d).0, Some(vec![1, 2]));
        assert_eq!(get(&d).0, Some(vec![1, 2]));
    }

    #[test]
    fn first_copy_of_an_old_version_is_never_overwritten() {
        let d = dir();
        std::fs::write(d.join("settings.json"), "старое").unwrap();
        keep_version(&d, "settings.json", 9);
        std::fs::write(d.join("settings.json"), "наполовину новое").unwrap();
        keep_version(&d, "settings.json", 9);
        assert_eq!(std::fs::read_to_string(d.join("backup/settings-v9.json")).unwrap(), "старое");
    }

    #[test]
    fn saver_writes_the_latest_and_reports_trouble_once() {
        let d = dir();
        let said = Arc::new(Mutex::new(vec![]));
        let s2 = said.clone();
        let s = Saver::new(d.clone(), move |e| s2.lock().unwrap().push(e));
        for i in 0..200 {
            s.put("session.json", json!(i).to_string().into_bytes());
        }
        s.put("session.json", vec![]);
        assert!(s.flush(Duration::from_secs(5)));
        assert_eq!(std::fs::read_to_string(d.join("session.json")).unwrap(), "199");
        assert!(said.lock().unwrap().is_empty());
        // На месте файла папка: записать нельзя.
        std::fs::create_dir_all(d.join("history.json/x")).unwrap();
        s.put("history.json", b"[]".to_vec());
        assert!(!s.flush(Duration::from_millis(400)));
        std::fs::remove_dir_all(d.join("history.json")).unwrap();
        s.put("history.json", b"[7]".to_vec());
        assert!(s.flush(Duration::from_secs(12)));
        assert_eq!(std::fs::read_to_string(d.join("history.json")).unwrap(), "[7]");
        let said = said.lock().unwrap();
        assert!(said.len() == 2 && said[0].is_some() && said[1].is_none());
    }

    #[test]
    fn unreadable_data_stops_the_start() {
        let d = dir();
        assert!(ready(&d).is_ok());
        std::fs::create_dir_all(d.join("settings.json")).unwrap();
        assert!(ready(&d).unwrap_err().contains("settings.json"));
        let f = d.join("file");
        std::fs::write(&f, "x").unwrap();
        assert!(ready(&f.join("in")).is_err());
    }
}
