//! Упал ли Vigil в прошлый раз и отчёт о проблеме.
//!
//! Пока браузер работает, рядом с настройками лежит файл-метка. При обычном закрытии она исчезает, поэтому
//! найденная при запуске метка означает, что прошлый раз закончился сбоем. Отчёт — обычный текстовый файл: он
//! появляется в «Загрузках» только по просьбе человека и сам никуда не отправляется.
use crate::log;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static MARK: OnceLock<PathBuf> = OnceLock::new();
static KEEP: AtomicBool = AtomicBool::new(false);

/// Чем закончился прошлый раз.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Past {
    pub crashed: bool,
    /// Сбой повторяется сразу после запуска: прежние вкладки сами открывать нельзя.
    pub again: bool,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Есть ли в журнале внезапная остановка после последнего запуска. Спрашивать нужно до новой записи о запуске.
pub fn fell(dir: &Path) -> bool {
    let t = std::fs::read(log::path(dir)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    t.lines().rev().take_while(|l| !l.contains(" запуск: Vigil")).any(|l| l.contains(" остановка: "))
}

/// `booted` — когда включили компьютер. Если позже, чем запустили Vigil, его остановило выключение, а не сбой.
fn judge(mark: Option<&str>, fell: bool, booted: Option<u64>) -> (Past, u32) {
    let Some(m) = mark else { return (Past::default(), 0) };
    let mut n = m.split_whitespace().map(|x| x.parse::<u64>().unwrap_or(0));
    let (at, streak) = (n.next().unwrap_or(0), n.next().unwrap_or(0) as u32);
    let crashed = fell || booted.is_some_and(|b| b <= at + 5);
    let streak = if crashed { streak + 1 } else { 0 };
    (Past { crashed, again: streak > 1 }, streak)
}

/// Ставит метку и говорит, что случилось в прошлый раз.
pub fn arm(dir: &Path, fell: bool, booted: Option<u64>) -> Past {
    let p = dir.join("vigil.run");
    let (past, streak) = judge(std::fs::read_to_string(&p).ok().as_deref(), fell, booted);
    let _ = std::fs::write(&p, format!("{} {streak}", now()));
    let _ = MARK.set(p);
    past
}

/// Браузер проработал достаточно долго: следующий сбой не считается повторным.
pub fn steady() {
    if let Some(p) = MARK.get().filter(|p| p.exists()) {
        let _ = std::fs::write(p, format!("{} 0", now()));
    }
}

/// Обычное закрытие.
pub fn disarm() {
    if let Some(p) = MARK.get().filter(|_| !KEEP.load(Ordering::SeqCst)) {
        let _ = std::fs::remove_file(p);
    }
}

/// Закрываемся из-за сбоя движка: метка должна остаться.
pub fn keep() {
    KEEP.store(true, Ordering::SeqCst);
}

/// Текст отчёта. Всё, что собрано, проходит ту же чистку, что и журнал.
pub fn text(dir: &Path, facts: &[(String, String)]) -> String {
    let t = crate::tongue::t;
    let mut out = format!("{}\n{}\n\n{}\n\n\n", t("Отчёт о проблеме Vigil"), t("Паролей, адресов сайтов и названий вкладок здесь нет."), t("Что вы делали, когда всё сломалось? Напишите здесь:"));
    for (k, v) in facts {
        out.push_str(&format!("{}: {}\n", t(k), log::clean(v)));
    }
    out.push_str(&format!("\n{}\n", t("Последние записи журнала")));
    for f in ["vigil.old.log", "vigil.log"] {
        let raw = std::fs::read(dir.join(f)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        let lines: Vec<&str> = raw.lines().collect();
        for l in &lines[lines.len().saturating_sub(if f == "vigil.log" { 300 } else { 60 })..] {
            out.push_str(&log::clean(l));
            out.push('\n');
        }
    }
    // Блокнот Windows так точно поймёт и русские буквы, и строки.
    format!("\u{feff}{}", out.replace('\n', "\r\n"))
}

pub fn save(folder: &Path, text: &str) -> Result<PathBuf, String> {
    let p = (1..1000)
        .map(|n| folder.join(if n == 1 { "Vigil report.txt".into() } else { format!("Vigil report {n}.txt") }))
        .find(|p| !p.exists())
        .ok_or("в папке слишком много таких файлов")?;
    crate::config::write_atomic(&p, text.as_bytes()).map_err(|e| format!("файл не записался: {e}"))?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("vigil-rep-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_crash_is_told_from_closing_and_power_off() {
        let p = |c, a| Past { crashed: c, again: a };
        assert_eq!(judge(None, true, Some(0)).0, p(false, false), "закрыли как обычно");
        assert_eq!(judge(Some("1000 0"), false, Some(500)), (p(true, false), 1), "метка осталась, компьютер не выключали");
        assert_eq!(judge(Some("1000 0"), false, Some(2000)), (p(false, false), 0), "компьютер перезагрузили");
        assert_eq!(judge(Some("1000 0"), false, None).0, p(false, false), "без записи об остановке наугад не пугаем");
        assert_eq!(judge(Some("1000 0"), true, None).0, p(true, false));
        assert_eq!(judge(Some("1000 1"), true, Some(1)), (p(true, true), 2), "второй сбой подряд");
        assert_eq!(judge(Some("мусор"), true, None).0, p(true, false));
    }

    #[test]
    fn only_the_last_run_counts() {
        let d = dir();
        let w = |s: &str| std::fs::write(log::path(&d), s).unwrap();
        assert!(!fell(&d));
        w("2027 +0с запуск: Vigil 1\n2027 +5с остановка: a.rs:1 x\n");
        assert!(fell(&d));
        w("2027 +0с запуск: Vigil 1\n2027 +5с остановка: a.rs:1 x\n2027 +0с запуск: Vigil 1\n2027 +9с страница: не открылась\n");
        assert!(!fell(&d));
    }

    #[test]
    fn report_has_what_helps_and_nothing_private() {
        let d = dir();
        std::fs::write(log::path(&d), "2027 +5с сбой: https://bank.example/?t=1 C:\\Users\\Иван\\a.txt ivan@mail.ru код 7\n").unwrap();
        let t = text(&d, &[("Версия".into(), "1.5.1".into()), ("Папка".into(), "C:\\Users\\Иван\\Vigil".into())]);
        assert!(t.contains("1.5.1") && t.contains("код 7"), "{t}");
        for bad in ["bank", "Иван", "ivan"] {
            assert!(!t.contains(bad), "{bad}: {t}");
        }
        let (a, b) = (save(&d, &t).unwrap(), save(&d, &t).unwrap());
        assert!(a != b && std::fs::read_to_string(a).unwrap() == t);
    }
}
