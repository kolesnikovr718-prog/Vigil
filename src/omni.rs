//! Подсказки адресной строки: открытые вкладки, закладки, история и ответ на пример. Всё считается на месте,
//! набранное никуда не отправляется.
use serde::Serialize;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Row {
    /// calc | find | go | tab | mark | past
    pub kind: &'static str,
    pub title: String,
    pub sub: String,
    pub url: String,
    pub icon: String,
    pub tab: u32,
}

/// Откуда берутся подсказки: название и адрес, самые свежие первыми.
pub struct Known<'a> {
    pub tabs: Vec<(u32, &'a str, &'a str)>,
    pub marks: Vec<(&'a str, &'a str)>,
    pub past: Vec<(&'a str, &'a str)>,
}

const MOST: usize = 8;

/// Адрес без схемы и www: так его набирают.
fn bare(u: &str) -> &str {
    let u = u.split_once("://").map_or(u, |x| x.1);
    u.strip_prefix("www.").unwrap_or(u)
}

/// То же самое, набранное в другой раскладке: «нщгегиу» вместо youtube и наоборот.
pub fn swapped(s: &str) -> String {
    const EN: &str = "qwertyuiop[]asdfghjkl;'zxcvbnm,.";
    const RU: &str = "йцукенгшщзхъфывапролджэячсмитьбю";
    s.chars()
        .map(|c| {
            let at = |a: &str, b: &str| a.chars().position(|x| x == c).and_then(|i| b.chars().nth(i));
            at(EN, RU).or_else(|| at(RU, EN)).unwrap_or(c)
        })
        .collect()
}

/// Насколько страница подходит к набранному; 0 — не подходит.
fn fit(words: &[&str], typed: &str, title: &str, url: &str) -> u32 {
    let (t, u) = (title.to_lowercase(), url.to_lowercase());
    let b = bare(&u);
    if words.is_empty() || !words.iter().all(|w| t.contains(w) || b.contains(w)) {
        return 0;
    }
    let host = b.split('/').next().unwrap_or("");
    let mut n = 10;
    if b.starts_with(typed) {
        n += 100;
    }
    if t.starts_with(typed) {
        n += 60;
    }
    n += words.iter().filter(|w| t.split(|c: char| !c.is_alphanumeric()).any(|x| x.starts_with(**w))).count() as u32 * 15;
    if words.iter().any(|w| host.contains(w)) {
        n += 25;
    }
    // Главная страница сайта полезнее одной из его глубин.
    if b.trim_end_matches('/') == host {
        n += 12;
    }
    n
}

/// `engine` — название поиска, `to` — куда приведёт набранное, `comma` — дробная часть через запятую.
pub fn rows(typed: &str, engine: &str, to: &str, comma: bool, known: &Known) -> Vec<Row> {
    let typed = typed.trim();
    let low = typed.to_lowercase();
    let low = bare(&low);
    if low.is_empty() {
        return known.past.iter().take(6).map(|(t, u)| Row { kind: "past", title: name(t, u), url: u.to_string(), ..Row::default() }).collect();
    }
    let mut out = vec![];
    if let Some(n) = sum(typed) {
        out.push(Row { kind: "calc", title: show(n, comma), sub: typed.into(), ..Row::default() });
    }
    let search = to.contains(&crate::url::encode(typed)) && typed.split_once("://").is_none() && bare(to) != low;
    out.push(if search {
        Row { kind: "find", title: typed.into(), sub: engine.into(), url: to.into(), ..Row::default() }
    } else {
        Row { kind: "go", title: bare(to).into(), url: to.into(), ..Row::default() }
    });
    let mut found = gather(low, known);
    if found.is_empty() {
        found = gather(&swapped(low), known);
    }
    // Адрес, который уже есть среди находок, второй раз не показываем.
    let same = |a: &str, b: &str| bare(a).trim_end_matches('/') == bare(b).trim_end_matches('/');
    if found.iter().any(|r| r.kind != "tab" && same(&r.url, to)) {
        out.retain(|r| r.kind != "go");
    }
    out.extend(found);
    out.truncate(MOST);
    out
}

fn name(title: &str, url: &str) -> String {
    if title.trim().is_empty() { bare(url).trim_end_matches('/').to_string() } else { title.to_string() }
}

fn gather(low: &str, known: &Known) -> Vec<Row> {
    let words: Vec<&str> = low.split_whitespace().collect();
    let mut all: Vec<(u32, Row)> = vec![];
    let mut add = |bonus: u32, row: Row| {
        let n = fit(&words, low, &row.title, &row.url);
        if n > 0 && !all.iter().any(|(_, r)| r.url == row.url) {
            all.push((n + bonus, row));
        }
    };
    for (id, t, u) in &known.tabs {
        add(70, Row { kind: "tab", title: name(t, u), url: u.to_string(), tab: *id, ..Row::default() });
    }
    for (t, u) in &known.marks {
        add(35, Row { kind: "mark", title: name(t, u), url: u.to_string(), ..Row::default() });
    }
    let total = known.past.len().max(1);
    for (i, (t, u)) in known.past.iter().enumerate() {
        add(((total - i) * 30 / total) as u32, Row { kind: "past", title: name(t, u), url: u.to_string(), ..Row::default() });
    }
    all.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    let mut tabs = 0;
    all.into_iter()
        .map(|x| x.1)
        // Десяток открытых вкладок одного сайта не должен вытеснить остальное.
        .filter(|r| {
            tabs += (r.kind == "tab") as u32;
            r.kind != "tab" || tabs <= 3
        })
        .take(MOST)
        .collect()
}

/// Ответ без хвоста вроде 0.30000000000000004.
fn show(n: f64, comma: bool) -> String {
    let s = format!("{n:.8}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    let s = if s == "-0" { "0" } else { s };
    if comma { s.replace('.', ",") } else { s.to_string() }
}

/// Считает пример: + - * / ^, скобки, проценты и «15% от 200». Всё остальное не пример.
pub fn sum(text: &str) -> Option<f64> {
    if text.chars().count() > 120 {
        return None;
    }
    let t = text.to_lowercase().trim().trim_end_matches('=').replace(" от ", "*").replace(" of ", "*");
    let mut s: Vec<char> = vec![];
    for c in t.chars().filter(|c| !c.is_whitespace() && *c != '\u{a0}') {
        s.push(match c {
            '×' | 'х' | 'x' | '·' => '*',
            '÷' | ':' => '/',
            '−' | '–' => '-',
            ',' => '.',
            '0'..='9' | '.' | '+' | '-' | '*' | '/' | '^' | '%' | '(' | ')' => c,
            _ => return None,
        });
    }
    // Число само по себе, телефон и дата примерами не считаются.
    let ops = s.iter().filter(|c| "+-*/^%".contains(**c)).count();
    let dashes = s.iter().filter(|c| **c == '-').count();
    if ops == 0 || s.first() == Some(&'+') || dashes >= 2 && dashes == ops && !text.contains(' ') || ops == 2 && s.iter().filter(|c| **c == '/').count() == 2 && !text.contains(' ') {
        return None;
    }
    let mut p = Parse { s: &s, at: 0, deep: 0, ops: 0 };
    let (n, _) = p.add()?;
    (p.at == s.len() && p.ops > 0 && n.is_finite() && n.abs() < 1e15).then_some(n)
}

struct Parse<'a> {
    s: &'a [char],
    at: usize,
    deep: u8,
    ops: u8,
}

/// Число и признак, что это процент сам по себе: «200 + 15%» прибавляет долю от двухсот.
type Part = Option<(f64, bool)>;

impl Parse<'_> {
    fn eat(&mut self, any: &str) -> Option<char> {
        let c = self.s.get(self.at).copied().filter(|c| any.contains(*c))?;
        self.at += 1;
        self.ops = self.ops.saturating_add(!"()".contains(c) as u8);
        Some(c)
    }
    fn add(&mut self) -> Part {
        let (mut a, mut pure) = self.mul()?;
        while let Some(op) = self.eat("+-") {
            let (b, percent) = self.mul()?;
            let b = if percent { a * b } else { b };
            a = if op == '+' { a + b } else { a - b };
            pure = false;
        }
        Some((a, pure))
    }
    fn mul(&mut self) -> Part {
        let (mut a, mut pure) = self.pow()?;
        while let Some(op) = self.eat("*/") {
            let (b, _) = self.pow()?;
            a = if op == '*' { a * b } else { a / b };
            pure = false;
        }
        Some((a, pure))
    }
    fn pow(&mut self) -> Part {
        if self.eat("-").is_some() {
            self.deep += 1;
            let r = if self.deep > 40 { None } else { self.pow() };
            self.deep -= 1;
            return r.map(|(n, p)| (-n, p));
        }
        let (a, p) = self.unit()?;
        if self.eat("^").is_some() {
            self.deep += 1;
            let r = if self.deep > 40 { None } else { self.pow() };
            self.deep -= 1;
            return r.map(|(n, _)| (a.powf(n), false));
        }
        Some((a, p))
    }
    fn unit(&mut self) -> Part {
        let n = if self.eat("(").is_some() {
            self.deep += 1;
            if self.deep > 40 {
                return None;
            }
            let n = self.add()?.0;
            self.deep -= 1;
            self.eat(")")?;
            n
        } else {
            let from = self.at;
            while self.s.get(self.at).is_some_and(|c| c.is_ascii_digit() || *c == '.') {
                self.at += 1;
            }
            self.s[from..self.at].iter().collect::<String>().parse().ok()?
        };
        Some(if self.eat("%").is_some() { (n / 100.0, true) } else { (n, false) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_are_counted_and_ordinary_text_is_not() {
        let ok = |s: &str, n: f64| assert!((sum(s).unwrap_or(f64::NAN) - n).abs() < 1e-9, "{s} = {:?}", sum(s));
        ok("2+2*2", 6.0);
        ok("(2+2)*2=", 8.0);
        ok("1 000 / 4", 250.0);
        ok("2,5 х 4", 10.0);
        ok("15% от 200", 30.0);
        ok("200 + 15%", 230.0);
        ok("200 - 10%", 180.0);
        ok("2^3^2", 512.0);
        ok("-3 + 5", 2.0);
        for s in ["", "42", "youtube", "127.0.0.1", "8-800-555-35-35", "31/12/2026", "1/0", "2+", "(2+3", "+79990001122", "c++", "1.2.3+4"] {
            assert_eq!(sum(s), None, "{s}");
        }
        assert_eq!(sum(&"(".repeat(119)), None);
        assert_eq!((show(0.1 + 0.2, true), show(-0.0, false), show(1e6, true)), ("0,3".into(), "0".into(), "1000000".into()));
    }

    fn known() -> Known<'static> {
        Known {
            tabs: vec![(7, "Dota 2 на Twitch", "https://www.twitch.tv/directory/dota")],
            marks: vec![("Liquipedia", "https://liquipedia.net/dota2/")],
            past: vec![("YouTube", "https://www.youtube.com/"), ("Матч", "https://www.youtube.com/watch?v=1"), ("Dota 2 на Twitch", "https://www.twitch.tv/directory/dota"), ("", "https://steamdb.info/")],
        }
    }

    #[test]
    fn open_tabs_come_first_and_nothing_repeats() {
        let r = rows("dota", "Google", "https://www.google.com/search?q=dota", true, &known());
        assert_eq!(r.iter().map(|r| r.kind).collect::<Vec<_>>(), ["find", "tab", "mark"]);
        assert_eq!((r[1].tab, r[0].sub.as_str()), (7, "Google"));
        let r = rows("you", "Google", "https://www.google.com/search?q=you", true, &known());
        assert_eq!(r[1].url, "https://www.youtube.com/", "главная страница важнее");
        // Адрес целиком: одна строка вместо двух одинаковых.
        let r = rows("youtube.com", "Google", "https://youtube.com", true, &known());
        assert_eq!((r[0].kind, r[0].url.as_str()), ("past", "https://www.youtube.com/"));
        let r = rows("new.example", "Google", "https://new.example", true, &known());
        assert_eq!((r.len(), r[0].kind, r[0].title.as_str()), (1, "go", "new.example"));
    }

    #[test]
    fn wrong_layout_and_empty_field_help_too() {
        assert_eq!((swapped("нщгегиу"), swapped("ghbdtn")), ("youtube".into(), "привет".into()));
        let r = rows("нщгегиу", "Google", "https://www.google.com/search?q=x", true, &known());
        assert!(r.iter().any(|r| r.url == "https://www.youtube.com/"));
        let r = rows(" ", "Google", "", true, &known());
        assert!(r.iter().all(|r| r.kind == "past") && r[3].title == "steamdb.info");
        assert_eq!(rows("9*9", "Google", "https://www.google.com/search?q=9%2A9", true, &known())[0].title, "81");
    }
}
