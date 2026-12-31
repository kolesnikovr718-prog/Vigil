//! Двенадцать языков переводчика.

pub struct Lang {
    pub code: &'static str,
    /// Название на самом языке, для интерфейса.
    pub native: &'static str,
    /// Английское название, для моделей.
    pub english: &'static str,
}

const fn l(code: &'static str, native: &'static str, english: &'static str) -> Lang {
    Lang { code, native, english }
}

pub const LANGS: [Lang; 12] = [
    l("en", "English", "English"),
    l("ru", "Русский", "Russian"),
    l("es", "Español", "Spanish"),
    l("pt", "Português", "Portuguese"),
    l("de", "Deutsch", "German"),
    l("fr", "Français", "French"),
    l("it", "Italiano", "Italian"),
    l("pl", "Polski", "Polish"),
    l("tr", "Türkçe", "Turkish"),
    l("zh", "中文", "Chinese"),
    l("ja", "日本語", "Japanese"),
    l("ko", "한국어", "Korean"),
];

pub fn get(code: &str) -> Option<&'static Lang> {
    LANGS.iter().find(|l| l.code == code)
}

pub fn english(code: &str) -> &'static str {
    get(code).map_or("English", |l| l.english)
}

/// Приводит ответ распознавателя ("english", "en-US", "EN") к коду из списка.
pub fn normalize(s: &str) -> Option<&'static str> {
    let s = s.trim().to_lowercase();
    let short = s.split(['-', '_']).next().unwrap_or("");
    LANGS
        .iter()
        .find(|l| l.code == short || l.english.to_lowercase() == s)
        .map(|l| l.code)
}

/// Нужно ли вообще переводить строку: числа, ссылки и текст уже на нужной письменности пропускаем.
pub fn worth_translating(text: &str, target: &str) -> bool {
    let t = text.trim();
    let letters = t.chars().filter(|c| c.is_alphabetic()).count();
    if letters < 2 || t.starts_with("http://") || t.starts_with("https://") {
        return false;
    }
    let count = |f: fn(char) -> bool| t.chars().filter(|c| f(*c)).count();
    let own = match target {
        "ru" => count(|c| ('\u{400}'..='\u{4ff}').contains(&c)),
        "ko" => count(|c| ('\u{ac00}'..='\u{d7a3}').contains(&c)),
        "ja" => {
            // Иероглифы без каны вполне могут быть китайскими.
            if count(|c| ('\u{3040}'..='\u{30ff}').contains(&c)) == 0 {
                return true;
            }
            count(|c| ('\u{3040}'..='\u{30ff}').contains(&c) || ('\u{4e00}'..='\u{9fff}').contains(&c))
        }
        "zh" => {
            if count(|c| ('\u{3040}'..='\u{30ff}').contains(&c)) > 0 {
                return true;
            }
            count(|c| ('\u{4e00}'..='\u{9fff}').contains(&c))
        }
        _ => return true, // латиницу по письменности не различить
    };
    own * 10 < letters * 7
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_names_from_models() {
        assert_eq!(normalize("english"), Some("en"));
        assert_eq!(normalize("pt-BR"), Some("pt"));
        assert_eq!(normalize("Japanese"), Some("ja"));
        assert_eq!(normalize("klingon"), None);
    }

    #[test]
    fn skips_what_needs_no_translation() {
        assert!(!worth_translating("12 345", "ru"));
        assert!(!worth_translating("https://a.b/c", "ru"));
        assert!(!worth_translating("Обновление CS2 вышло", "ru"));
        assert!(worth_translating("Patch is live", "ru"));
        assert!(worth_translating("更新", "ja"));
        assert!(!worth_translating("アップデート更新", "ja"));
        assert!(worth_translating("アップデート更新", "zh"));
    }
}
