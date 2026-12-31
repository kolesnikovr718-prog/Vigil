//! Язык интерфейса. Исходные надписи русские, английские лежат в `ui/en.json`: ключ — русская надпись.
//!
//! Свои страницы переводит `ui/tongue.js` по тому же словарю, здесь только то, что показывает сама Windows.
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

pub const BOOK: &str = include_str!("../ui/en.json");

static ENGLISH: AtomicBool = AtomicBool::new(false);

fn book() -> &'static HashMap<String, String> {
    static B: OnceLock<HashMap<String, String>> = OnceLock::new();
    B.get_or_init(|| serde_json::from_str(BOOK).unwrap_or_default())
}

/// `auto` — русский, если Windows на русском, иначе английский.
pub fn set(lang: &str) {
    ENGLISH.store(match lang { "ru" => false, "en" => true, _ => !crate::platform::speaks_russian() }, Ordering::Relaxed);
}

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// Надпись на языке интерфейса. Чего нет в словаре, остаётся как есть.
pub fn t(s: &str) -> &str {
    if english() { book().get(s).map_or(s, |x| x.as_str()) } else { s }
}

/// То же для надписи с местами `{}`.
pub fn f(s: &str, args: &[&str]) -> String {
    let mut parts = t(s).split("{}");
    let mut out = parts.next().unwrap_or_default().to_string();
    for (i, p) in parts.enumerate() {
        out.push_str(args.get(i).copied().unwrap_or_default());
        out.push_str(p);
    }
    out
}

/// Готовая надпись, в которую уже подставлены числа и имена: ищется подходящая строка словаря с местами `{}`.
/// То же делает `ui/tongue.js` для страниц.
pub fn say(s: &str) -> String {
    if english() { look(s, 4) } else { s.to_string() }
}

fn look(s: &str, deep: u8) -> String {
    let core = s.trim();
    let russian = |s: &str| s.chars().any(|c| matches!(c, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё'));
    if deep == 0 || !russian(core) {
        return s.to_string();
    }
    if let Some(x) = book().get(core) {
        return s.replacen(core, x, 1);
    }
    static FORMS: OnceLock<Vec<(Vec<&'static str>, &'static str)>> = OnceLock::new();
    let forms = FORMS.get_or_init(|| {
        let mut v: Vec<_> = book().iter().filter(|(k, _)| k.contains("{}")).map(|(k, x)| (k.split("{}").collect::<Vec<_>>(), x.as_str())).collect();
        // Длинные раньше: короткая надпись не должна съесть чужую. При равной длине порядок постоянный.
        v.sort_by_key(|(p, _)| (std::cmp::Reverse(p.iter().map(|x| x.len()).sum::<usize>()), p.concat()));
        v
    });
    for (parts, to) in forms {
        if let Some(args) = holes(core, parts) {
            let mut out = String::new();
            for (i, p) in to.split("{}").enumerate() {
                if i > 0 {
                    out.push_str(&look(args[i - 1], deep - 1));
                }
                out.push_str(p);
            }
            return s.replacen(core, &out, 1);
        }
    }
    for sep in [". ", ", ", ": "] {
        if core.contains(sep) {
            return core.split(sep).map(|p| look(p, deep - 1)).collect::<Vec<_>>().join(sep);
        }
    }
    s.to_string()
}

/// Что стоит на местах `{}`, если надпись подходит под образец.
fn holes<'a>(s: &'a str, parts: &[&str]) -> Option<Vec<&'a str>> {
    let mut rest = s.strip_prefix(parts[0])?;
    let mut out = vec![];
    for (i, p) in parts[1..].iter().enumerate() {
        let last = i + 2 == parts.len();
        let at = if last { rest.len().checked_sub(p.len()).filter(|_| rest.ends_with(p))? } else { rest.find(p)? };
        out.push(&rest[..at]);
        rest = &rest[at + p.len()..];
    }
    Some(out)
}

/// Скрипты, которые работают на чужих страницах: словаря там нет, поэтому надписи заменяются заранее.
pub fn script(js: &'static str) -> std::borrow::Cow<'static, str> {
    if !english() {
        return js.into();
    }
    let mut out = js.to_string();
    for (ru, en) in book() {
        let quoted = format!("'{ru}'");
        if out.contains(&quoted) {
            out = out.replace(&quoted, &format!("'{}'", en.replace('\'', "\\'")));
        }
    }
    out.into()
}

/// Свои страницы на английском: словарь подключается раньше остальных скриптов.
pub fn page(html: &[u8]) -> Vec<u8> {
    String::from_utf8_lossy(html)
        .replace("<html lang=\"ru\">", "<html lang=\"en\">")
        .replace("<script src=\"/common.js\">", "<script src=\"/tongue.js\"></script><script src=\"/common.js\">")
        .into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ready_phrases_find_their_form() {
        for (ru, en) in [
            ("Harbour Strike: вышел патч", "Harbour Strike: new patch"),
            ("1.2. усилений: 2", "1.2. buffs: 2"),
            ("shroud в эфире", "shroud is live"),
            ("Закладки: файл был повреждён, взята копия с прошлого запуска", "Bookmarks: the file was damaged, the copy from the last launch was used"),
            ("не удалось сохранить: на диске закончилось место", "could not save: the disk is full"),
            ("Цена в Steam, скидка 35%", "Steam price, 35% off"),
            ("Незнакомые слова", "Незнакомые слова"),
        ] {
            assert_eq!(look(ru, 4), en);
        }
    }

    #[test]
    fn dictionary_is_whole() {
        let b: HashMap<String, String> = serde_json::from_str(BOOK).unwrap();
        for (ru, en) in &b {
            assert_eq!(ru.matches("{}").count(), en.matches("{}").count(), "{ru}");
            assert!(!en.trim().is_empty() && !en.chars().any(|c| ('а'..='я').contains(&c.to_ascii_lowercase())), "{ru} -> {en}");
        }
    }
}
