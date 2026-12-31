//! Подбор изменений «для меня»: какие строки патча касаются того, за чем следит человек.
use crate::config::Interest;
use crate::games::{self, Game};
use crate::patch::Line;
use serde::Serialize;

#[derive(Debug, PartialEq, Clone, Serialize)]
pub struct Hit {
    /// Номер строки в полном тексте.
    pub i: usize,
    /// Какие интересы сработали.
    pub why: Vec<String>,
}

/// Слово текста: непрерывный ряд букв и цифр, строчными, «ё» как «е».
fn words(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut w = String::new();
    for c in s.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() {
            w.push(if c == 'ё' { 'е' } else { c });
        } else if !w.is_empty() {
            out.push(std::mem::take(&mut w));
        }
    }
    if !w.is_empty() {
        out.push(w);
    }
    out
}

/// Состоит ли название из нескольких частей: «AK-47», «ак47», «Anti-Mage». Такие пишут и слитно, и раздельно.
fn compound(w: &[String]) -> bool {
    w.len() > 1 || w[0].chars().any(char::is_numeric) && w[0].chars().any(char::is_alphabetic)
}

/// Окончания русских слов и множественное число английских.
fn same(text: &str, term: &str) -> bool {
    if text == term {
        return true;
    }
    let cyr = |s: &str| s.chars().last().is_some_and(|c| ('а'..='я').contains(&c));
    if !cyr(term) {
        // «Molotovs», «boxes». У коротких названий вроде «Io» хвост означал бы другое слово.
        return term.len() > 2 && text.strip_prefix(term).is_some_and(|r| r == "s" || r == "es");
    }
    const TAILS: [&str; 26] = [
        "", "а", "я", "у", "ю", "ы", "и", "е", "о", "ь", "й", "ом", "ем", "ой", "ей", "ам", "ям", "ах", "ях", "ов", "ев", "ию", "ии", "ами", "ями", "ью",
    ];
    let stem = term.trim_end_matches(['а', 'я', 'о', 'е', 'ы', 'и', 'ь', 'й']);
    stem.chars().count() >= 3 && text.strip_prefix(stem).is_some_and(|r| TAILS.contains(&r))
}

fn found(text: &[String], term: &[String]) -> bool {
    if term.is_empty() {
        return false;
    }
    if text.windows(term.len()).any(|w| w.iter().zip(term).all(|(a, b)| same(a, b))) {
        return true;
    }
    if !compound(term) {
        return false;
    }
    let whole = term.concat();
    (0..text.len()).any(|i| {
        let mut s = String::new();
        for w in &text[i..] {
            s.push_str(w);
            if same(&s, &whole) {
                return true;
            }
            if s.len() > whole.len() + 6 {
                break;
            }
        }
        false
    })
}

/// Все написания интереса: своё, указанные человеком и из словаря игры.
pub fn spellings(x: &Interest, dict: Option<&Game>) -> Vec<String> {
    let mut all: Vec<String> = std::iter::once(&x.name).chain(&x.also).cloned().collect();
    let Some(d) = dict else { return all };
    let mine: Vec<Vec<String>> = all.iter().map(|s| words(s)).collect();
    let known = |s: &str| {
        let w = words(s);
        !w.is_empty() && mine.iter().any(|m| *m == w || !m.is_empty() && m.concat() == w.concat())
    };
    for (_, name, also) in d.names {
        if known(name) || also.iter().any(|a| known(a)) {
            all.push(name.to_string());
            all.extend(also.iter().map(|a| a.to_string()));
        }
    }
    for (a, b) in d.terms {
        if known(a) || known(b) {
            all.push(a.to_string());
            all.push(b.to_string());
        }
    }
    all.sort();
    all.dedup();
    all
}

/// Строка-подзаголовок без разметки: «Axe:» перед списком его изменений.
fn small_head(lines: &[Line], i: usize) -> bool {
    let l = &lines[i];
    l.kind == "p" && l.text.chars().count() <= 48 && !l.text.ends_with(['.', '!', '?']) && lines.get(i + 1).is_some_and(|n| n.kind == "li")
}

/// Находит строки, где назван интерес, и строки под заголовком с его именем.
pub fn select(lines: &[Line], list: &[Interest], dict: Option<&Game>) -> Vec<Hit> {
    if list.is_empty() {
        return vec![];
    }
    let terms: Vec<(&str, Vec<Vec<String>>)> =
        list.iter().map(|x| (x.name.as_str(), spellings(x, dict).iter().map(|s| words(s)).collect())).collect();
    let who = |t: &str| -> Vec<&str> {
        let w = words(t);
        terms.iter().filter(|(_, all)| all.iter().any(|s| found(&w, s))).map(|x| x.0).collect()
    };
    let (mut head, mut sub): (Vec<&str>, Vec<&str>) = (vec![], vec![]);
    let mut out = vec![];
    for (i, l) in lines.iter().enumerate() {
        if l.kind == "h" {
            head = who(&l.text);
            sub.clear();
            continue;
        }
        if small_head(lines, i) {
            sub = who(&l.text);
            continue;
        }
        let mut why = who(&l.text);
        for x in head.iter().chain(&sub) {
            if !why.contains(x) {
                why.push(x);
            }
        }
        if !why.is_empty() {
            out.push(Hit { i, why: why.into_iter().map(String::from).collect() });
        }
    }
    out
}

/// О ком или о чём строка: ближайший подзаголовок, заголовок или имя, названное в ней первым. Номера строк и имён словаря.
pub fn about(lines: &[Line], dict: &Game) -> Vec<(usize, usize)> {
    let terms: Vec<Vec<Vec<String>>> = dict.names.iter().map(|(_, n, also)| std::iter::once(n).chain(*also).map(|s| words(s)).collect()).collect();
    let who = |t: &str| -> Option<usize> {
        let w = words(t);
        // Самое раннее упоминание, а из начавшихся вместе самое длинное.
        (0..w.len()).find_map(|at| {
            terms.iter().enumerate().filter(|(i, _)| dict.names[*i].0 != "mode").filter_map(|(i, all)| {
                let n = all.iter().filter(|s| !s.is_empty() && w.len() >= at + s.len() && found(&w[at..at + s.len()], s)).map(|s| s.concat().len()).max()?;
                Some((n, i))
            }).max_by_key(|x| x.0).map(|x| x.1)
        })
    };
    let (mut head, mut sub) = (None, None);
    let mut out = vec![];
    for (i, l) in lines.iter().enumerate() {
        if l.kind == "h" {
            (head, sub) = (who(&l.text), None);
        } else if small_head(lines, i) {
            sub = who(&l.text);
        } else if let Some(n) = sub.or(head).or_else(|| who(&l.text)) {
            out.push((i, n));
        }
    }
    out
}

/// Подсказки для карточки игры: имена из словаря и общие термины.
pub fn hints(game: &str) -> Vec<(&'static str, &'static str, String)> {
    let Some(d) = games::detect(game) else { return vec![] };
    let names = d.names.iter().map(|(k, n, also)| (*k, *n, also.first().map_or(String::new(), |s| s.to_string())));
    names.chain(d.terms.iter().map(|(a, b)| ("term", *a, b.to_string()))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch;

    fn want(names: &[&str]) -> Vec<Interest> {
        names.iter().map(|n| Interest { kind: "term".into(), name: n.to_string(), also: vec![] }).collect()
    }
    fn hit(text: &str, term: &str, game: &str) -> bool {
        !select(&patch::parse(&format!("[list][*]{text}[/list]")), &want(&[term]), games::get(game)).is_empty()
    }

    #[test]
    fn spelling_variants_and_translations() {
        for (text, term, game) in [
            ("AK-47 damage increased from 35 to 37", "ak47", "cs2"),
            ("Урон АК-47 повышен", "AK-47", "cs2"),
            ("Ak 47: recoil reduced", "AK-47", "cs2"),
            ("Fixed smokes on Mirage", "дым", "cs2"),
            ("Перезарядка молотова уменьшена", "molotov", "cs2"),
            ("Anti-Mage: Mana Break", "antimage", "dota2"),
            ("Урон Рошана снижен с 100 до 90", "roshan", "dota2"),
            ("Щёлочь", "щелочь", ""),
        ] {
            assert!(hit(text, term, game), "{term} в «{text}»");
        }
    }

    #[test]
    fn similar_words_do_not_match() {
        for (text, term, game) in [
            ("Fixed an animation glitch", "Ana", "overwatch"),
            ("Added an adjustable timer", "Ana", "overwatch"),
            ("M4A1-S price reduced", "M4", ""),
            ("Ashen one", "Ash", ""),
            ("Added three new trees", "Io", "dota2"),
            ("Пикап стал быстрее", "пик", "cs2"),
            ("Result screen", "ult", "dota2"),
            ("", "AWP", "cs2"),
        ] {
            assert!(!hit(text, term, game), "{term} в «{text}»");
        }
        assert!(select(&patch::parse("[list][*]x[/list]"), &want(&["", "-"]), None).is_empty());
    }

    #[test]
    fn lines_under_a_heading_belong_to_it() {
        let l = patch::parse("[h2]Axe[/h2][list][*]Battle Hunger damage increased from 8 to 10[*]Movement speed reduced from 315 to 310[/list]\nLion:\n[list][*]Finger of Death cooldown reduced from 100 to 90[/list][h2]Maps[/h2][list][*]Axe statue added[*]New trees[/list]");
        let h = select(&l, &want(&["Axe", "Lion"]), games::get("dota2"));
        let got: Vec<_> = h.iter().map(|h| (l[h.i].text.split(' ').next().unwrap(), h.why.join())).collect();
        assert_eq!(got, [("Battle", "Axe".into()), ("Movement", "Axe".into()), ("Finger", "Lion,Axe".to_string()), ("Axe", "Axe".into())].map(|x: (&str, String)| x));
    }

    trait Join {
        fn join(&self) -> String;
    }
    impl Join for Vec<String> {
        fn join(&self) -> String {
            let mut v = self.clone();
            v.sort_by_key(|x| x != "Lion");
            v.as_slice().join(",")
        }
    }

    #[test]
    fn every_line_finds_its_hero() {
        let d = games::detect("Dota 2").unwrap();
        let l = |kind: &'static str, text: &str| Line { kind: kind.into(), tag: "".into(), text: text.into() };
        let lines = [
            l("h", "Axe"), l("li", "Berserker's Call cooldown reduced from 12 to 10"), l("h", "General"), l("p", "Shadow Fiend:"),
            l("li", "Base damage increased by 2"), l("h", "Items"), l("li", "Blink Dagger cost increased from 2200 to 2250"), l("li", "Fixed a rare crash"),
        ];
        let got: Vec<_> = about(&lines, d).into_iter().map(|(i, n)| (i, d.names[n].1)).collect();
        assert_eq!(got, [(1, "Axe"), (4, "Shadow Fiend"), (6, "Blink Dagger")]);
    }
}
