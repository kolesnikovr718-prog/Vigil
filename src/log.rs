//! Журнал ошибок. Обычный файл рядом с настройками: сам никуда не отправляется.
//!
//! Адреса, пути к файлам и содержимое страниц сюда не попадают: их вырезает `clean`.
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const LIMIT: u64 = 400_000;

struct Log {
    path: PathBuf,
    start: std::time::Instant,
    /// Последняя строка и сколько раз она повторилась подряд.
    last: (String, u32),
}

static LOG: OnceLock<Mutex<Log>> = OnceLock::new();

pub fn path(dir: &Path) -> PathBuf {
    dir.join("vigil.log")
}

/// Вырезает адреса сайтов, пути и почту.
pub fn clean(s: &str) -> String {
    let word = |w: &str| {
        let l = w.to_lowercase();
        let drive = {
            let t = w.trim_start_matches(['"', '\'', '(', '«', '<', '[']);
            t.len() > 2 && t.as_bytes()[1] == b':' && t.as_bytes()[0].is_ascii_alphabetic() && matches!(t.as_bytes()[2], b'\\' | b'/')
        };
        if l.contains("://") || l.starts_with("www.") {
            "<адрес>".to_string()
        } else if drive || w.starts_with("\\\\") || w.starts_with("/home/") || w.starts_with("/Users/") {
            "<путь>".to_string()
        } else if w.contains('@') && w.contains('.') {
            "<почта>".to_string()
        } else {
            w.to_string()
        }
    };
    let mut out = String::new();
    // Пробелы внутри пути обрывают его раньше времени, поэтому после пути вырезаем и всё до конца имени файла.
    let mut inside = false;
    for w in s.split([' ', '\n', '\r', '\t']) {
        let c = word(w);
        if inside && (w.contains('\\') || w.contains('/')) {
            continue;
        }
        inside = c == "<путь>";
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&c);
    }
    out.chars().take(600).collect()
}

fn stamp() -> String {
    // UTC без лишней библиотеки: дни с 1970 года в дату.
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let (days, s) = (t.div_euclid(86400), t.rem_euclid(86400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y}-{m:02}-{d:02} {:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60)
}

/// Начинает журнал и записывает в него внезапные остановки программы.
pub fn open(dir: &Path, about: &str) {
    let path = path(dir);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > LIMIT) {
        let _ = std::fs::rename(&path, dir.join("vigil.old.log"));
    }
    let _ = LOG.set(Mutex::new(Log { path, start: std::time::Instant::now(), last: Default::default() }));
    note("запуск", about);
    let old = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        let text = i.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| i.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
        let at = i.location().map(|l| format!("{}:{}", l.file().rsplit(['/', '\\']).next().unwrap_or(""), l.line())).unwrap_or_default();
        note("остановка", &format!("{at} {text}"));
        old(i);
    }));
}

pub fn note(kind: &str, text: &str) {
    let Some(l) = LOG.get() else { return };
    // Запись могла упасть в этом же потоке: ждать самих себя нельзя.
    let Ok(mut l) = l.try_lock() else { return };
    let line = format!("{kind}: {}", clean(text));
    if l.last.0 == line {
        l.last.1 += 1;
        // Одна и та же ошибка каждую секунду вытеснила бы всё остальное.
        if !l.last.1.is_power_of_two() {
            return;
        }
    } else {
        l.last = (line.clone(), 1);
    }
    let times = if l.last.1 > 1 { format!(" (раз: {})", l.last.1) } else { String::new() };
    let up = l.start.elapsed().as_secs();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&l.path) {
        let _ = writeln!(f, "{} +{up}с {line}{times}", stamp());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_paths_and_mail_never_reach_the_log() {
        for (a, b) in [
            ("не открылось https://bank.example/private?token=1 сегодня", "не открылось <адрес> сегодня"),
            (r"нет файла C:\Users\Иван Петров\Документы\отчёт.txt", "нет файла <путь>"),
            (r#"ошибка "D:\Игры\a.exe" код 5"#, "ошибка <путь> код 5"),
            ("вход ivan@example.com отклонён", "вход <почта> отклонён"),
            ("нет памяти, код 0x8007000E", "нет памяти, код 0x8007000E"),
            ("vigil://localhost/news.html", "<адрес>"),
        ] {
            assert_eq!(clean(a), b);
        }
    }

    #[test]
    fn date_is_correct_and_log_survives_restart() {
        let s = stamp();
        assert!(s.starts_with("20") && s.len() == 20, "{s}");
        let d = std::env::temp_dir().join(format!("vigil-log-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        open(&d, "1.0");
        for _ in 0..5 {
            note("сбой", "одно и то же https://a/");
        }
        let t = std::fs::read_to_string(path(&d)).unwrap();
        assert!(t.contains("запуск: 1.0") && t.contains("(раз: 4)") && !t.contains("https"), "{t}");
        assert_eq!(t.lines().filter(|l| l.contains("сбой")).count(), 3);
    }
}
