//! Краткий пересказ найденных изменений и проверка, что в нём не исказились числа, единицы и направление.
use crate::config::{write_atomic, Interest, Voice, Where};
use crate::patch::{classify, Line};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::Mutex;

/// Сколько строк пересказывается за раз; остальные показываются как есть.
pub const MOST: usize = 40;

pub fn hash(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update((p.len() as u64).to_le_bytes());
        h.update(p.as_bytes());
    }
    h.finalize().iter().take(12).map(|b| format!("{b:02x}")).collect()
}

/// Числа по порядку. `1,000` и `1 000` — тысяча, `1,5` — полтора; минус считается, только если это знак числа.
fn numbers(s: &str, spaced: bool) -> Vec<f64> {
    let c: Vec<char> = s.chars().collect();
    let digit = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    let three = |i: usize| digit(i) && digit(i + 1) && digit(i + 2) && !digit(i + 3);
    let (mut out, mut i) = (vec![], 0);
    while i < c.len() {
        if !digit(i) {
            i += 1;
            continue;
        }
        let minus = i > 0 && matches!(c[i - 1], '-' | '−' | '–') && (i == 1 || c[i - 2].is_whitespace() || matches!(c[i - 2], '(' | '/' | ':' | '~'));
        let mut t = String::new();
        // Цифр в текущей группе и сколько групп по три уже было.
        let (mut dot, mut run, mut groups) = (false, 0, 0);
        while i < c.len() {
            if digit(i) {
                t.push(c[i]);
                run += 1;
                i += 1;
            } else if !dot
                && matches!(c[i], ',' | '\u{a0}' | '\u{202f}' | ' ')
                && three(i + 1)
                && (run == 3 || run < 3 && groups == 0)
                && !t.starts_with('0')
                && (c[i] == ',' || spaced)
            {
                (run, groups) = (0, groups + 1);
                i += 1;
            } else if !dot && matches!(c[i], '.' | ',') && digit(i + 1) {
                dot = true;
                t.push('.');
                i += 1;
            } else {
                break;
            }
        }
        if let Ok(n) = t.parse::<f64>() {
            out.push(if minus { -n } else { n });
        }
    }
    out
}

/// Единицы, которые стоят сразу после чисел, приведённые к одному виду.
fn units(s: &str) -> Vec<&'static str> {
    let low = s.to_lowercase().replace(['\u{a0}', '\u{202f}'], " ");
    let c: Vec<char> = low.chars().collect();
    let mut out = vec![];
    for i in 1..c.len() {
        if !c[i - 1].is_ascii_digit() || c[i].is_ascii_digit() {
            continue;
        }
        let rest: String = c[i..].iter().collect();
        let rest = rest.trim_start_matches(' ');
        if rest.starts_with('%') {
            out.push("%");
            continue;
        }
        let w: String = rest.chars().take_while(|c| c.is_alphabetic()).collect();
        // «35 с 33»: предлог, а не секунды.
        let after = rest[w.len()..].trim_start();
        let u = match w.as_str() {
            "s" | "sec" | "secs" | "second" | "seconds" | "сек" | "секунд" | "секунда" | "секунды" | "секунду" => "s",
            "с" if !after.starts_with(|c: char| c.is_ascii_digit() || c == '-') => "s",
            "ms" | "мс" | "millisecond" | "milliseconds" | "миллисекунд" | "миллисекунды" => "ms",
            "min" | "mins" | "minute" | "minutes" | "мин" | "минут" | "минута" | "минуты" | "минуту" => "min",
            "m" | "meter" | "meters" | "metre" | "metres" | "м" | "метр" | "метра" | "метров" => "m",
            "percent" | "процент" | "процента" | "процентов" => "%",
            _ => continue,
        };
        out.push(u);
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Можно ли показать пересказ вместо исходной строки. Сомнение толкуется в пользу исходной.
pub fn faithful(src: &str, out: &str) -> bool {
    let out = out.trim();
    if out.is_empty() || out.chars().count() > src.chars().count() * 3 + 60 {
        return false;
    }
    let same = |a: bool, b: bool| numbers(src, a) == numbers(out, b);
    if !(same(false, false) || same(false, true) || same(true, false) || same(true, true)) || units(src) != units(out) {
        return false;
    }
    // Знает слова только русского и английского; для прочих языков опора на порядок чисел.
    let turned = |a: &str, b: &str| matches!((a, b), ("buff", "nerf") | ("nerf", "buff"));
    !turned(classify(src), classify(out)) && !opposite(src, out)
}

/// «increased» против «снижен»: направление сверяется и там, где чисел нет.
fn opposite(a: &str, b: &str) -> bool {
    let dir = |s: &str| {
        let t = s.to_lowercase();
        let has = |w: &[&str]| w.iter().any(|w| t.contains(w));
        let up = has(&["increas", "raised", "higher", "more ", "увелич", "повыш", "повыс", "возрос", "вырос", "больше"]);
        let down = has(&["decreas", "reduc", "lower", "less ", "уменьш", "сниж", "сниз", "пониж", "сократ", "сокращ", "упал", "меньше"]);
        match (up, down) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => None,
        }
    };
    matches!((dir(a), dir(b)), (Some(x), Some(y)) if x != y)
}

/// Строка для пересказа вместе с заголовком, под которым она стоит: без него «урон с 8 до 10» непонятен.
pub fn fragments(lines: &[Line], picked: &[usize]) -> Vec<(String, String)> {
    picked
        .iter()
        .take(MOST)
        .filter_map(|&i| {
            let head = lines[..i.min(lines.len())].iter().rev().find(|l| l.kind == "h").map_or("", |l| l.text.as_str());
            Some((head.chars().take(80).collect(), lines.get(i)?.text.chars().take(600).collect()))
        })
        .collect()
}

/// К чему привязан пересказ: версия патча (номер и сами строки), язык, набор интересов и чем пересказано.
pub fn key(gid: &str, parts: &[(String, String)], interests: &[Interest], v: &Voice) -> String {
    let mut want: Vec<String> = interests.iter().map(|x| format!("{}={}", x.name.to_lowercase(), x.also.join("|").to_lowercase())).collect();
    want.sort();
    let text: Vec<String> = parts.iter().map(|(h, t)| format!("{h}\n{t}")).collect();
    let by = if v.mt == Where::Cloud { format!("cloud {} {}", v.cloud_url, v.cloud_mt_model) } else { "local".into() };
    hash(&[gid, &text.join("\n"), &v.target, &want.join("\n"), &by])
}

static FILE: Mutex<()> = Mutex::new(());

fn read(dir: &Path) -> Value {
    std::fs::read(dir.join("digests.json")).ok().and_then(|r| serde_json::from_slice(&r).ok()).filter(Value::is_object).unwrap_or(json!({}))
}

pub fn stored(dir: &Path, key: &str) -> Option<Value> {
    read(dir).get(key).cloned()
}

pub fn store(dir: &Path, key: &str, v: &Value) {
    let _one = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = read(dir);
    all[key] = v.clone();
    let m = all.as_object_mut().unwrap();
    while m.len() > 80 {
        let Some(old) = m.iter().min_by_key(|(_, v)| v["at"].as_i64().unwrap_or(0)).map(|(k, _)| k.clone()) else { break };
        m.remove(&old);
    }
    let _ = write_atomic(&dir.join("digests.json"), all.to_string().as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch;

    #[test]
    fn numbers_units_and_direction_must_survive() {
        for (src, out, ok) in [
            ("Rifle damage increased from 33 to 35", "Урон винтовки вырос с 33 до 35", true),
            ("Rifle damage increased from 33 to 35", "Урон винтовки вырос с 35 до 33", false),
            ("Rifle damage increased from 33 to 35", "Урон винтовки вырос до 36", false),
            ("Rifle damage increased from 33 to 35", "Урон винтовки вырос", false),
            ("Reload time reduced from 2.6s to 2.2s", "Перезарядка быстрее: 2,6 с → 2,2 с", true),
            ("Reload time reduced from 2.6s to 2.2s", "Перезарядка сократилась с 2,6 до 2,2 секунды", true),
            ("Reload time reduced from 2.6s to 2.2s", "Перезарядка сократилась с 2,6 до 2,2 мс", false),
            ("Reload time reduced from 2.6s to 2.2s", "Перезарядка сократилась с 2,6 до 2,2", false),
            ("Bonus reduced from 15% to 10%", "Бонус снижен с 15% до 10%", true),
            ("Bonus reduced from 15% to 10%", "Бонус снижен с 15 до 10", false),
            ("Price: 1,000 -> 1,250", "Цена: 1 000 → 1 250", true),
            ("Price: 1,000 -> 1,250", "Цена: 1000 → 1250", true),
            ("Health regen -5 at night", "Ночью здоровье восстанавливается на −5", true),
            ("Health regen -5 at night", "Ночью здоровье восстанавливается на 5", false),
            ("AK-47 recoil reduced", "Отдача AK-47 снижена", true),
            ("AK-47 recoil reduced", "Отдача AK-47 увеличена", false),
            ("Cooldown 10/9/8s", "Перезарядка 10/9/8 с", true),
            ("Added two maps", "Добавлены две карты", true),
            ("Added two maps", "", false),
            ("Damage increased from 10 to 12", "Obrażenia 10 → 12", true),
        ] {
            assert_eq!(faithful(src, out), ok, "{src} => {out}");
        }
        assert_eq!(numbers("с 10 100 раз", false), [10.0, 100.0]);
        assert_eq!(numbers("0,125 и 12,345,678", false), [0.125, 12345678.0]);
    }

    #[test]
    fn summary_belongs_to_patch_language_and_interests() {
        let l = patch::parse("[h2]Axe[/h2][list][*]Damage increased from 1 to 2[/list]");
        let f = fragments(&l, &[1, 99]);
        assert_eq!(f, [("Axe".to_string(), "Damage increased from 1 to 2".to_string())]);
        let mut v = Voice { target: "ru".into(), ..Voice::default() };
        let axe = Interest { name: "Axe".into(), ..Interest::default() };
        let lion = Interest { name: "Lion".into(), ..Interest::default() };
        let k = key("1", &f, &[axe.clone(), lion.clone()], &v);
        assert_eq!(k, key("1", &f, &[lion, axe.clone()], &v));
        assert_ne!(k, key("1", &f, &[axe.clone()], &v));
        assert_ne!(k, key("2", &f, &[axe.clone()], &v));
        let edited = [("Axe".to_string(), "Damage increased from 1 to 3".to_string())];
        assert_ne!(key("1", &f, &[axe.clone()], &v), key("1", &edited, &[axe.clone()], &v));
        let ru = key("1", &f, &[axe.clone()], &v);
        v.target = "de".into();
        assert_ne!(ru, key("1", &f, &[axe], &v));
        let d = std::env::temp_dir().join(format!("vigil-dig-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        for i in 0..90 {
            store(&d, &format!("k{i}"), &json!({"at": i}));
        }
        assert!(stored(&d, "k5").is_none() && stored(&d, "k89").is_some());
    }
}
