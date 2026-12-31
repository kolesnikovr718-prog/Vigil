//! Патчноуты: очистка разметки Steam и сортировка изменений без ИИ.
use serde::Serialize;

#[derive(Debug, PartialEq, Serialize, Clone)]
pub struct Line {
    /// h | li | p
    pub kind: &'static str,
    /// buff | nerf | fix | new | change; пусто для заголовков и обычного текста
    pub tag: &'static str,
    pub text: String,
}

impl Line {
    /// Строка из сохранённого файла. Незнакомые вид и метка становятся обычным текстом.
    pub fn saved(v: &serde_json::Value) -> Self {
        let one = |k: &str, all: &[&'static str], or| all.iter().copied().find(|x| v[k] == *x).unwrap_or(or);
        Self {
            kind: one("kind", &["h", "li", "p"], "p"),
            tag: one("tag", &["buff", "nerf", "fix", "new", "change"], ""),
            text: v["text"].as_str().unwrap_or_default().into(),
        }
    }
}

/// BBCode или HTML из Steam -> чистые строки. Разметка не попадает в интерфейс.
pub fn parse(raw: &str) -> Vec<Line> {
    let mut out: Vec<Line> = vec![];
    let mut kind = "p";
    let mut buf = String::new();
    let flush = |buf: &mut String, kind: &'static str, out: &mut Vec<Line>| {
        let t = decode(buf).split_whitespace().collect::<Vec<_>>().join(" ");
        buf.clear();
        let (kind, t) = match t.strip_prefix(['•', '●', '▪']).or(t.strip_prefix("- ")) {
            Some(r) if kind == "p" => ("li", r.trim().to_string()),
            _ => (kind, t),
        };
        if t.chars().any(char::is_alphanumeric) && !t.contains("{STEAM_CLAN_") {
            let tag = if kind == "li" { classify(&t) } else { "" };
            out.push(Line { kind, tag, text: t });
        }
    };
    let mut rest = raw;
    while let Some(i) = rest.find(['[', '<', '\n']) {
        buf.push_str(&rest[..i]);
        let c = rest.as_bytes()[i];
        if c == b'\n' {
            flush(&mut buf, kind, &mut out);
            if kind == "h" {
                kind = "p";
            }
            rest = &rest[i + 1..];
            continue;
        }
        let close = if c == b'[' { ']' } else { '>' };
        let Some(len) = rest[i..].find(close) else {
            buf.push_str(&rest[i..]);
            rest = "";
            break;
        };
        let tag = &rest[i + 1..i + len];
        let name: String =
            tag.trim_start_matches('/').chars().take_while(|c| c.is_alphanumeric() || *c == '*').collect::<String>().to_lowercase();
        let closing = tag.starts_with('/');
        rest = &rest[i + len + 1..];
        match name.as_str() {
            "h1" | "h2" | "h3" | "h4" | "h5" => {
                flush(&mut buf, kind, &mut out);
                kind = if closing { "p" } else { "h" };
            }
            "*" | "li" => {
                flush(&mut buf, kind, &mut out);
                kind = if closing { "p" } else { "li" };
            }
            "p" if kind == "li" => {} // новый формат Steam кладёт абзац внутрь пункта
            "p" | "br" | "list" | "ul" | "ol" | "olist" | "div" | "hr" | "tr" | "table" => {
                flush(&mut buf, kind, &mut out);
                if name != "br" {
                    kind = "p";
                }
            }
            "img" | "video" | "previewyoutube" | "script" | "style" if !closing => {
                let end = [format!("[/{name}]"), format!("</{name}>")].iter().filter_map(|e| rest.find(e.as_str()).map(|p| p + e.len())).min();
                if let Some(e) = end {
                    rest = &rest[e..];
                }
            }
            "b" | "i" | "u" | "url" | "a" | "strong" | "em" | "span" | "strike" | "s" | "code" | "quote" | "img" | "td" | "th"
            | "c" | "spoiler" | "noparse" | "dynamiclink" => {}
            // Незнакомое в квадратных скобках — это текст игры: «[ MAPS ]», «[QoL]».
            _ if c == b'[' => {
                let t = tag.trim();
                if buf.trim().is_empty() && rest.trim_start_matches([' ', '\r']).starts_with(['\n', '[']) {
                    flush(&mut buf, kind, &mut out);
                    buf.push_str(t);
                    flush(&mut buf, "h", &mut out);
                } else {
                    buf.push_str(&format!("[{t}] "));
                }
            }
            _ => {}
        }
    }
    buf.push_str(rest);
    flush(&mut buf, kind, &mut out);
    out
}

pub fn decode(s: &str) -> String {
    s.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}

/// HTML-описание из ленты -> короткий текст.
pub fn plain(html: &str, max: usize) -> String {
    let t = parse(&decode(html)).into_iter().map(|l| l.text).collect::<Vec<_>>().join(" ");
    if t.chars().count() <= max {
        return t;
    }
    let cut: String = t.chars().take(max).collect();
    format!("{}…", cut.rsplit_once(' ').map_or(cut.as_str(), |x| x.0))
}

fn has(t: &str, words: &[&str]) -> bool {
    words.iter().any(|w| t.contains(w))
}

pub fn classify(text: &str) -> &'static str {
    let t = text.to_lowercase();
    if has(&t, &["fixed", "fixes", "resolved", "no longer", "исправлен", "устранен", "устранён", "починен"]) {
        return "fix";
    }
    if let Some(up) = direction(&t) {
        // Для перезарядки, цены, отдачи и подобного «меньше» значит «лучше».
        let inverse = has(
            &t,
            &[
                "cooldown", "cost", "price", "reload", "draw time", "first draw", "time between", "time to ", "holster", "raise time", "charge time", "recoil", "spread", "delay", "cast time", "cast point", "wind-up",
                "damage taken", "downtime", "перезаряд", "стоимост", "цена", "отдач", "разброс", "задержк", "время применения",
                "получаемый урон",
            ],
        );
        return if up != inverse { "buff" } else { "nerf" };
    }
    if t.starts_with("added") || t.starts_with("new ") || t.starts_with("introduc") || has(&t, &["добавлен", "новый ", "новая ", "новое ", "новые "]) {
        return "new";
    }
    "change"
}

/// Some(true) — значение выросло, Some(false) — снизилось.
fn direction(t: &str) -> Option<bool> {
    // Сами числа надёжнее слов: «from 12 to 10», «12 → 10», «с 12 до 10».
    let tokens: Vec<&str> = t.split_whitespace().collect();
    let num = |s: &str| -> Option<f64> {
        let s = s.trim_matches(|c: char| !c.is_ascii_digit() && c != '-' && c != '.');
        // Прокачка вида 10/15/20 сравнивается по последнему уровню.
        s.rsplit('/').next()?.trim_matches(|c: char| !c.is_ascii_digit() && c != '-').parse().ok()
    };
    for (i, w) in tokens.iter().enumerate() {
        if matches!(*w, "to" | "→" | "->" | "=>" | "до" | ">>>") && i > 0 {
            if let (Some(a), Some(b)) = (num(tokens[i - 1]), tokens.get(i + 1).and_then(|x| num(x))) {
                if a != b {
                    return Some(b > a);
                }
            }
        }
    }
    let up = has(&t, &["increased", "increase ", "buffed", "improved", "raised", "увеличен", "повышен", "усилен", "улучшен"]);
    let down = has(&t, &["decreased", "reduced", "lowered", "nerfed", "уменьшен", "снижен", "ослаблен", "понижен"]);
    match (up, down) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

/// Похож ли заголовок новости на патч.
pub fn is_patch(title: &str) -> bool {
    let t = title.to_lowercase();
    has(
        &t,
        &["patch", "hotfix", "update", "changelog", "release notes", "balance", "патч", "хотфикс", "обновлен", "баланс", "апдейт"],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_inverse_stats() {
        for (t, want) in [
            ("AK-47 damage increased from 35 to 37", "buff"),
            ("Magazine size reduced from 30 to 25", "nerf"),
            ("Fireball cooldown reduced from 12s to 10s", "buff"),
            ("Cooldown changed from 10/9/8 to 12/11/10", "nerf"),
            ("Price: 2900 → 2700", "buff"),
            ("Урон снижен с 50 до 40", "nerf"),
            ("Стоимость увеличена с 100 до 120", "nerf"),
            ("Fixed a crash when reload was increased", "fix"),
            ("First draw (time between pick-up and fire) time increased", "nerf"),
            ("Added a new map", "new"),
            ("Добавлена новая карта", "new"),
            ("Adjusted lighting on Mirage", "change"),
        ] {
            assert_eq!(classify(t), want, "{t}");
        }
    }

    #[test]
    fn steam_markup_becomes_clean_lines() {
        let raw = "[h2]Weapons[/h2][list][*][p]AWP price increased from 4750 to 4900[/p][/*][*]Fixed &quot;ghost&quot; shots[/list]\n[img]{STEAM_CLAN_IMAGE}/x.png[/img][ MAPS ]\n[url=https://x.y]Mirage[/url] looks better";
        let l = parse(raw);
        let got: Vec<_> = l.iter().map(|l| (l.kind, l.tag, l.text.as_str())).collect();
        assert_eq!(
            got,
            [
                ("h", "", "Weapons"),
                ("li", "nerf", "AWP price increased from 4750 to 4900"),
                ("li", "fix", "Fixed \"ghost\" shots"),
                ("h", "", "MAPS"),
                ("p", "", "Mirage looks better"),
            ]
        );
    }

    #[test]
    fn survives_broken_markup() {
        for s in ["[", "<b", "[[[]]]", "[img]no end", "a < b и [c", "", "ё[ж]ё<й>"] {
            parse(s);
        }
        assert_eq!(plain("<p>Раз &amp; два</p><script>x()</script>", 99), "Раз & два");
        assert_eq!(plain("один два три", 9), "один два…");
    }
}
