//! Кто из любимых стримеров сейчас в эфире.
//!
//! Ключ разработчика и вход не нужны: Twitch отдаёт кадр эфира по открытому адресу, а у молчащего канала
//! вместо него перенаправляет на заглушку. Это недокументированный способ, и Twitch может его изменить.
use crate::config::write_atomic;
use crate::news;
use crate::watch::Notice;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const MOST: usize = 50;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Air {
    pub live: bool,
    /// Когда начался эфир или когда проверяли последний раз.
    pub since: i64,
    /// Сколько проверок подряд канал молчит: короткий обрыв связи у стримера не новый эфир.
    pub quiet: u32,
    /// Последняя проверка не удалась.
    pub unknown: bool,
}

/// Имя канала из имени или адреса.
pub fn login(s: &str) -> Option<String> {
    let s = s.trim();
    let s = s.split_once("://").map_or(s, |x| x.1);
    let s = match s.split_once("twitch.tv/") {
        Some((h, p)) if h.is_empty() || h.ends_with('.') => p,
        _ if s.contains('/') || s.contains('.') => return None,
        _ => s,
    };
    let n = s.split(['/', '?', '#']).next()?.trim_start_matches('@').to_lowercase();
    ((3..=25).contains(&n.len()) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then_some(n)
}

pub fn load(dir: &Path) -> BTreeMap<String, Air> {
    std::fs::read(dir.join("onair.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Новое состояние и нужно ли уведомить. `None` — узнать не вышло.
fn step(was: Option<Air>, now: Option<bool>, time: i64) -> (Air, bool) {
    let old = was.unwrap_or_default();
    match now {
        None => (Air { unknown: true, ..old }, false),
        Some(true) if old.live => (Air { quiet: 0, unknown: false, ..old }, false),
        // О канале, который добавили посреди эфира, человек и так знает.
        Some(true) => (Air { live: true, since: time, quiet: 0, unknown: false }, was.is_some()),
        Some(false) if old.live && old.quiet < 2 => (Air { quiet: old.quiet + 1, unknown: false, ..old }, false),
        Some(false) => (Air { live: false, since: time, quiet: 0, unknown: false }, false),
    }
}

pub fn check(names: &[String], dir: &Path, ask: impl Fn(&str) -> Option<bool>) -> (BTreeMap<String, Air>, Vec<Notice>) {
    let old = load(dir);
    let (mut all, mut news_) = (BTreeMap::new(), vec![]);
    for n in names.iter().take(MOST) {
        let (a, tell) = step(old.get(n).copied(), ask(n), news::now());
        if tell {
            news_.push(Notice { kind: "live".into(), title: format!("{n} в эфире"), text: "Нажмите, чтобы открыть стрим".into(), url: format!("https://www.twitch.tv/{n}"), time: news::now() });
        }
        all.insert(n.clone(), a);
    }
    let _ = write_atomic(&dir.join("onair.json"), &serde_json::to_vec(&all).unwrap_or_default());
    (all, news_)
}

/// Спрашивает Twitch. Кадр не загружается: достаточно заголовка ответа.
pub fn ask(name: &str) -> Option<bool> {
    let r = crate::http::agent()
        .head(format!("https://static-cdn.jtvnw.net/previews-ttv/live_user_{name}-80x45.jpg"))
        .config()
        .max_redirects(0)
        .max_redirects_will_error(false)
        .timeout_global(Some(std::time::Duration::from_secs(12)))
        .build()
        .call()
        .ok()?;
    match r.status().as_u16() {
        200 => Some(true),
        301..=308 | 404 => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_names() {
        for (a, b) in [("Shroud", Some("shroud")), ("https://www.twitch.tv/Shroud?x=1", Some("shroud")), ("twitch.tv/a_b_c/videos", Some("a_b_c")), ("@name1", Some("name1")),
            ("https://youtube.com/@x", None), ("eviltwitch.tv/name", None), ("a b", None), ("", None), ("../etc", None)] {
            assert_eq!(login(a).as_deref(), b, "{a}");
        }
    }

    #[test]
    fn one_notice_per_broadcast() {
        let d = std::env::temp_dir().join(format!("vigil-air-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        let who = vec!["one".to_string()];
        let see = |r: Option<bool>| check(&who, &d, |_| r).1.len();
        assert_eq!(see(Some(true)), 0, "добавили посреди эфира");
        assert_eq!([see(Some(false)), see(Some(true)), see(Some(true))], [0, 0, 0], "короткий обрыв не новый эфир");
        for _ in 0..3 {
            assert_eq!(see(Some(false)), 0);
        }
        assert!(!load(&d)["one"].live);
        assert_eq!(see(None), 0, "нет связи");
        assert_eq!(see(Some(true)), 1);
        assert_eq!(see(Some(true)), 0);
        assert!(check(&[], &d, |_| Some(true)).0.is_empty(), "убранный канал забывается");
    }
}
