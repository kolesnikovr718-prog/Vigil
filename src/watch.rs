//! Фоновые проверки: новые патчи и скидки в Steam.
use crate::config::{write_atomic, News, Title, Wish};
use crate::{http, news};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Notice {
    /// patch | sale
    pub kind: String,
    pub title: String,
    pub text: String,
    pub url: String,
    pub time: i64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Seen {
    /// Источники, чьи патчи уже просмотрены хотя бы раз: о старых не уведомляем.
    /// До 0.9 здесь были номера Steam.
    games: Vec<Value>,
    gids: Vec<String>,
    /// Цена, о которой уже сообщили.
    prices: HashMap<u32, i64>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Price {
    pub now: i64,
    pub was: i64,
    pub off: i64,
    pub text: String,
}

/// Ответ Steam: {"730":{"success":true,"data":[]}}. У бесплатных игр цены нет.
pub fn parse_prices(v: &Value) -> HashMap<u32, Price> {
    v.as_object()
        .into_iter()
        .flatten()
        .filter_map(|(id, x)| {
            let p = &x["data"]["price_overview"];
            Some((id.parse().ok()?, Price {
                now: p["final"].as_i64()?,
                was: p["initial"].as_i64().unwrap_or(0),
                off: p["discount_percent"].as_i64().unwrap_or(0),
                text: p["final_formatted"].as_str().unwrap_or_default().into(),
            }))
        })
        .collect()
}

pub fn prices(wishes: &[Wish], country: &str) -> Result<HashMap<u32, Price>, String> {
    if wishes.is_empty() {
        return Ok(HashMap::new());
    }
    let ids: Vec<String> = wishes.iter().map(|w| w.id.to_string()).collect();
    let cc: String = country.chars().filter(char::is_ascii_alphabetic).take(2).collect();
    let base = if cfg!(debug_assertions) { std::env::var("VIGIL_STEAM_API").ok() } else { None };
    let url = format!(
        "{}/api/appdetails?appids={}&filters=price_overview&cc={cc}",
        base.as_deref().unwrap_or("https://store.steampowered.com"),
        ids.join(",")
    );
    http::get_json(&url, None).map(|v| parse_prices(&v))
}

/// Подходит ли цена под желание. Порог 0 означает «любая скидка».
fn good(w: &Wish, p: &Price) -> bool {
    if w.below == 0 { p.off > 0 } else { p.now <= w.below as i64 * 100 }
}

fn sales(wishes: &[Wish], found: &HashMap<u32, Price>, seen: &mut Seen) -> Vec<Notice> {
    let mut out = vec![];
    for w in wishes {
        let Some(p) = found.get(&w.id) else { continue };
        if !good(w, p) {
            seen.prices.remove(&w.id); // скидка кончилась: о следующей сообщим снова
        } else if seen.prices.insert(w.id, p.now) != Some(p.now) {
            let off = if p.off > 0 { format!(", скидка {}%", p.off) } else { String::new() };
            out.push(Notice {
                kind: "sale".into(),
                title: format!("{}: {}", w.name, p.text),
                text: format!("Цена в Steam{off}"),
                url: format!("https://store.steampowered.com/app/{}/", w.id),
                time: news::now(),
            });
        }
    }
    out
}

/// О каждом патче сообщаем один раз, что бы ни случилось с интересами. `ready` — источники, которые ответили.
fn fresh_patches(items: &[Value], ready: &[String], games: &[Title], seen: &mut Seen) -> Vec<Notice> {
    for g in seen.games.iter_mut() {
        if let Some(app) = g.as_u64() {
            *g = json!(format!("steam:{app}"));
        }
    }
    // Отписался и подписался снова: старое не вываливаем.
    seen.games.retain(|s| games.iter().any(|g| g.patches && *s == g.source));
    let known = seen.games.clone();
    let mut out = vec![];
    for p in items {
        let gid = p["gid"].to_string().replace('"', "");
        let source = games.iter().find(|g| p["hub"] == g.id).map_or("", |g| g.source.as_str());
        if seen.gids.contains(&gid) {
            continue;
        }
        seen.gids.push(gid.clone());
        if known.iter().any(|k| k == source) {
            let n = |k: &str| p[k].as_u64().unwrap_or(0);
            let mut parts = vec![];
            for (k, t) in [("buffs", "усилений"), ("nerfs", "ослаблений"), ("fixes", "исправлений"), ("added", "новинок")] {
                if n(k) > 0 {
                    parts.push(format!("{t}: {}", n(k)));
                }
            }
            let mine = p["mine"].as_array().map_or(&[][..], |a| a);
            if !mine.is_empty() {
                let mut why: Vec<&str> = mine.iter().flat_map(|m| m["why"].as_array().into_iter().flatten()).filter_map(|w| w.as_str()).collect();
                why.sort_unstable();
                why.dedup();
                let more = if why.len() > 3 { " и другое" } else { "" };
                parts = vec![format!("Для вас изменений: {} ({}{more})", mine.len(), why[..why.len().min(3)].join(", "))];
            }
            out.push(Notice {
                kind: "patch".into(),
                title: format!("{}: вышел патч", p["game"].as_str().unwrap_or_default()),
                text: format!("{}{}{}", p["title"].as_str().unwrap_or_default(), if parts.is_empty() { "" } else { ". " }, parts.join(", ")),
                url: format!("vigil://localhost/patches.html#{gid}"),
                time: p["time"].as_i64().unwrap_or_else(news::now),
            });
        }
    }
    for s in ready {
        if !seen.games.iter().any(|g| g == s) {
            seen.games.push(json!(s));
        }
    }
    let extra = seen.gids.len().saturating_sub(4000);
    seen.gids.drain(..extra);
    out
}

pub fn check(cfg: &News, dir: &Path) -> Vec<Notice> {
    let path = dir.join("watch.json");
    let mut seen: Seen = std::fs::read(&path).ok().and_then(|r| serde_json::from_slice(&r).ok()).unwrap_or_default();
    let mut out = vec![];
    if cfg.notify_patches && !cfg.games.is_empty() {
        news::refresh_sources(&cfg.games, dir, false);
        let have = news::load_sources(dir);
        let ready: Vec<String> = cfg.games.iter().filter(|g| g.patches && have.get(&g.source).is_some_and(|s| s["at"].as_i64() > Some(0))).map(|g| g.source.clone()).collect();
        let v = news::patches(&cfg.games, dir);
        out.extend(fresh_patches(v["items"].as_array().map_or(&[], |a| a), &ready, &cfg.games, &mut seen));
    }
    if let Ok(p) = prices(&cfg.wishes, &cfg.country) {
        out.extend(sales(&cfg.wishes, &p, &mut seen));
    }
    let _ = write_atomic(&path, &serde_json::to_vec(&seen).unwrap_or_default());
    out
}

pub fn stored(dir: &Path) -> (Vec<Notice>, usize) {
    let v: Value = std::fs::read(dir.join("notices.json")).ok().and_then(|r| serde_json::from_slice(&r).ok()).unwrap_or_default();
    (serde_json::from_value(v["list"].clone()).unwrap_or_default(), v["unread"].as_u64().unwrap_or(0) as usize)
}

pub fn store(dir: &Path, list: &[Notice], unread: usize) {
    let _ = write_atomic(&dir.join("notices.json"), json!({"list": list, "unread": unread}).to_string().as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wish(below: u32) -> Vec<Wish> {
        vec![Wish { id: 5, name: "Игра".into(), below }]
    }
    fn price(now: i64, off: i64) -> HashMap<u32, Price> {
        parse_prices(&json!({"5": {"success": true, "data": {"price_overview":
            {"final": now, "initial": 359900, "discount_percent": off, "final_formatted": "2339 руб."}}}, "730": {"success": true, "data": []}}))
    }

    #[test]
    fn tells_about_each_sale_once() {
        let mut s = Seen::default();
        assert_eq!(price(1, 1).len(), 1);
        assert!(sales(&wish(0), &price(359900, 0), &mut s).is_empty());
        let n = sales(&wish(0), &price(233900, 35), &mut s);
        assert_eq!(n[0].title, "Игра: 2339 руб.");
        assert!(sales(&wish(0), &price(233900, 35), &mut s).is_empty());
        assert_eq!(sales(&wish(0), &price(180000, 50), &mut s).len(), 1);
        sales(&wish(0), &price(359900, 0), &mut s);
        assert_eq!(sales(&wish(0), &price(180000, 50), &mut s).len(), 1);
    }

    #[test]
    fn price_limit() {
        let mut s = Seen::default();
        assert!(sales(&wish(2000), &price(233900, 35), &mut s).is_empty());
        assert_eq!(sales(&wish(2339), &price(233900, 35), &mut s).len(), 1);
    }

    fn game(id: &str, source: &str) -> Title {
        Title { id: id.into(), name: "G".into(), source: source.into(), ..Title::default() }
    }
    fn patch(gid: &str, hub: &str) -> Value {
        json!({"gid": gid, "hub": hub, "game": "G", "title": "1.2", "buffs": 2, "time": 9})
    }

    #[test]
    fn old_patches_are_silent() {
        let g = [game("a", "steam:1"), game("b", "steam:2")];
        let r = ["steam:1".to_string(), "steam:2".to_string()];
        let mut s = Seen::default();
        assert!(fresh_patches(&[patch("a", "a"), patch("b", "a")], &r[..1], &g, &mut s).is_empty());
        let n = fresh_patches(&[patch("c", "a"), patch("a", "a"), patch("z", "b")], &r, &g, &mut s);
        assert_eq!(n.len(), 1);
        assert_eq!((n[0].text.as_str(), n[0].url.as_str()), ("1.2. усилений: 2", "vigil://localhost/patches.html#c"));
        assert_eq!(fresh_patches(&[patch("y", "b")], &r, &g, &mut s).len(), 1);
    }

    #[test]
    fn one_patch_is_announced_once_whatever_the_interests() {
        let g = [game("a", "steam:1"), game("twin", "steam:1")];
        let r = ["steam:1".to_string()];
        // Список просмотренного от 0.8 продолжает действовать.
        let mut s: Seen = serde_json::from_value(json!({"games": [1], "gids": ["old"]})).unwrap();
        let mut p = patch("new", "a");
        p["mine"] = json!([{"i": 0, "why": ["AWP"]}, {"i": 3, "why": ["AWP", "дым"]}]);
        let n = fresh_patches(&[p, patch("new", "twin"), patch("old", "a")], &r, &g, &mut s);
        assert_eq!(n.len(), 1);
        assert_eq!(n[0].text, "1.2. Для вас изменений: 2 (AWP, дым)");
        // Интересы поменялись, патч тот же.
        let mut p = patch("new", "a");
        p["mine"] = json!([{"i": 1, "why": ["Mirage"]}]);
        assert!(fresh_patches(&[p], &r, &g, &mut s).is_empty());
        // Отписка и новая подписка не поднимают пропущенное.
        fresh_patches(&[], &[], &[], &mut s);
        assert!(fresh_patches(&[patch("missed", "a")], &r, &g, &mut s).is_empty());
        assert_eq!(fresh_patches(&[patch("next", "a")], &r, &g, &mut s).len(), 1);
    }
}
