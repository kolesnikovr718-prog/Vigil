//! Новостные ленты и патчи отслеживаемых игр.
use crate::config::{write_atomic, Feed, News, Title};
use crate::{games, http, interest, patch};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::path::Path;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Item {
    pub title: String,
    pub url: String,
    pub source: String,
    pub image: String,
    pub text: String,
    pub time: i64,
    pub patch: bool,
}

fn http_url(u: &str) -> Option<String> {
    (u.starts_with("https://") || u.starts_with("http://")).then(|| u.to_string())
}

pub fn parse_feed(raw: &[u8], source: &str) -> Result<Vec<Item>, String> {
    let feed = feed_rs::parser::parse(raw).map_err(|e| format!("{source}: лента не читается: {e}"))?;
    Ok(feed
        .entries
        .into_iter()
        .take(40)
        .filter_map(|e| {
            let title = patch::plain(&e.title?.content, 300);
            let url = e.links.iter().find_map(|l| http_url(&l.href))?;
            let pics = e.media.iter().flat_map(|m| {
                let t = m.thumbnails.iter().map(|t| t.image.uri.clone());
                let c = m.content.iter().filter(|c| c.content_type.as_ref().is_none_or(|t| t.ty() == "image"));
                c.filter_map(|c| c.url.as_ref().map(|u| u.to_string())).chain(t)
            });
            let image = pics
                .chain(e.links.iter().filter(|l| l.media_type.as_deref().is_some_and(|t| t.starts_with("image"))).map(|l| l.href.clone()))
                .find_map(|u| http_url(&u))
                .unwrap_or_default();
            let text = e.summary.map(|s| s.content).or(e.content.and_then(|c| c.body)).unwrap_or_default();
            Some(Item {
                patch: patch::is_patch(&title),
                text: patch::plain(&text, 260),
                time: e.published.or(e.updated).map_or(0, |d| d.timestamp().as_second()),
                source: source.into(),
                title,
                url,
                image,
            })
        })
        .collect())
}

/// Загружает все ленты параллельно. Ошибка одной ленты не мешает остальным.
pub fn refresh(cfg: &News, dir: &Path) -> Value {
    let on: Vec<&Feed> = cfg.feeds.iter().filter(|f| f.on).collect();
    let results: Vec<Result<Vec<Item>, String>> = std::thread::scope(|s| {
        let hs: Vec<_> = on
            .iter()
            .map(|f| s.spawn(|| http::get(&f.url, None, 15).map_err(|e| format!("{}: {e}", f.name)).and_then(|r| parse_feed(&r, &f.name))))
            .collect();
        hs.into_iter().map(|h| h.join().unwrap_or_else(|_| Err("сбой при чтении ленты".into()))).collect()
    });
    let mut errors = vec![];
    let mut items = vec![];
    for r in results {
        match r {
            Ok(v) => items.extend(v),
            Err(e) => errors.push(e),
        }
    }
    items.sort_by_key(|i| std::cmp::Reverse(i.time));
    let mut seen = std::collections::HashSet::new();
    items.retain(|i| seen.insert(i.url.clone()));
    items.truncate(120);
    if items.is_empty() {
        // Без сети показываем прошлую загрузку.
        let mut old = cached(dir, "news");
        old["errors"] = json!(errors);
        return old;
    }
    let v = json!({"items": items, "errors": errors, "at": now()});
    let _ = write_atomic(&dir.join("news.json"), v.to_string().as_bytes());
    v
}

pub fn cached(dir: &Path, kind: &str) -> Value {
    std::fs::read(dir.join(format!("{kind}.json")))
        .ok()
        .and_then(|r| serde_json::from_slice(&r).ok())
        .unwrap_or_else(|| json!({"items": [], "errors": [], "at": 0}))
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn entry(gid: String, title: String, url: &str, time: i64, patch: bool, raw: &str) -> Value {
    let lines = if patch { patch::parse(raw) } else { vec![] };
    let count = |k: &str| lines.iter().filter(|l| l.tag == k).count();
    json!({
        "gid": gid, "patch": patch, "title": title, "url": url, "time": time,
        "buffs": count("buff"), "nerfs": count("nerf"), "fixes": count("fix"), "added": count("new"),
        "lines": lines,
    })
}

pub fn parse_steam(v: &Value) -> Vec<Value> {
    v["appnews"]["newsitems"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| {
            let title = patch::plain(n["title"].as_str()?, 200);
            let tagged = n["tags"].as_array().is_some_and(|t| t.iter().any(|x| x == "patchnotes"));
            let is = tagged || patch::is_patch(&title);
            let gid = n["gid"].to_string().replace('"', "");
            Some(entry(gid, title, &http_url(n["url"].as_str()?)?, n["date"].as_i64().unwrap_or(0), is, n["contents"].as_str().unwrap_or("")))
        })
        .collect()
}

/// Лента с патчами игры, которой нет в Steam. Версия в заголовке («1.2.3») тоже считается патчем.
fn parse_patch_feed(raw: &[u8]) -> Result<Vec<Value>, String> {
    let feed = feed_rs::parser::parse(raw).map_err(|e| format!("лента не читается: {e}"))?;
    let version = |t: &str| {
        t.split_whitespace().any(|w| {
            let w = w.trim_start_matches(['v', 'V']);
            w.contains('.') && w.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        })
    };
    Ok(feed
        .entries
        .into_iter()
        .take(12)
        .filter_map(|e| {
            let title = patch::plain(&e.title?.content, 200);
            let url = e.links.iter().find_map(|l| http_url(&l.href))?;
            let body = e.content.and_then(|c| c.body).or(e.summary.map(|s| s.content)).unwrap_or_default();
            let is = patch::is_patch(&title) || version(&title);
            Some(entry(crate::digest::hash(&[&e.id, &url]), title, &url, e.published.or(e.updated).map_or(0, |d| d.timestamp().as_second()), is, &body))
        })
        .collect())
}

pub fn steam_api() -> String {
    // Подмена адреса доступна только в отладочной сборке, для проверок без сети.
    let test = if cfg!(debug_assertions) { std::env::var("VIGIL_STEAM_API").ok() } else { None };
    test.unwrap_or_else(|| "https://api.steampowered.com".into())
}

// ---------- источники патчей ----------

/// Чаще этого источник сам не опрашивается.
const FRESH: i64 = 900;

/// Сохранённое по каждому источнику: `{"at": последний успех, "tried": последняя попытка, "error", "items"}`.
pub fn load_sources(dir: &Path) -> Map<String, Value> {
    let v: Value = std::fs::read(dir.join("patches.json")).ok().and_then(|r| serde_json::from_slice(&r).ok()).unwrap_or_default();
    if let Some(m) = v["sources"].as_object() {
        return m.clone();
    }
    // Файл версий до 0.9: один список на все игры. Без сети он ещё пригодится.
    let mut out = Map::new();
    for i in v["items"].as_array().into_iter().flatten() {
        let Some(app) = i["app"].as_u64() else { continue };
        let e = out.entry(format!("steam:{app}")).or_insert_with(|| json!({"at": v["at"], "tried": 0, "error": "", "items": []}));
        e["items"].as_array_mut().unwrap().push(i.clone());
    }
    out
}

fn followed(g: &Title) -> bool {
    !g.source.is_empty() && (g.patches || g.news)
}

/// Какие источники пора спросить.
pub fn due(games: &[Title], dir: &Path, force: bool) -> Vec<String> {
    let have = load_sources(dir);
    let mut v: Vec<String> = games
        .iter()
        .filter(|g| followed(g) && (force || have.get(&g.source).is_none_or(|s| now() - s["tried"].as_i64().unwrap_or(0) >= FRESH)))
        .map(|g| g.source.clone())
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Есть ли игры, о которых ещё ничего не известно: их показывать рано.
pub fn missing(games: &[Title], dir: &Path) -> bool {
    let have = load_sources(dir);
    games.iter().any(|g| followed(g) && !have.contains_key(&g.source))
}

fn ask(source: &str) -> Result<Vec<Value>, String> {
    match source.split_once(':') {
        Some(("steam", app)) if app.parse::<u32>().is_ok() => {
            let base = steam_api();
            let url = format!("{base}/ISteamNews/GetNewsForApp/v2/?appid={app}&count=12&feeds=steam_community_announcements&format=json");
            http::get_json(&url, None).map(|v| parse_steam(&v))
        }
        Some(("feed", u)) if http_url(u).is_some() => http::get(u, None, 15).and_then(|r| parse_patch_feed(&r)),
        _ => Err("неизвестный источник".into()),
    }
}

/// Спрашивает источники и дописывает ответы к сохранённому. Недоступный источник прежних патчей не теряет.
pub fn refresh_sources(games: &[Title], dir: &Path, force: bool) {
    let list = due(games, dir, force);
    let got: Vec<(String, Result<Vec<Value>, String>)> = std::thread::scope(|s| {
        // По восемь за раз: после импорта библиотеки игр может быть много.
        let mut out = vec![];
        for part in list.chunks(8) {
            let hs: Vec<_> = part.iter().map(|k| (k, s.spawn(move || ask(k)))).collect();
            out.extend(hs.into_iter().map(|(k, h)| (k.clone(), h.join().unwrap_or_else(|_| Err("сбой".into())))));
        }
        out
    });
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = load_sources(dir);
    for (k, r) in got {
        let e = all.entry(k).or_insert_with(|| json!({"at": 0, "items": []}));
        e["tried"] = json!(now());
        match r {
            Ok(items) => {
                e["at"] = json!(now());
                e["error"] = json!("");
                e["items"] = json!(items);
            }
            Err(t) => e["error"] = json!(t),
        }
    }
    all.retain(|k, _| games.iter().any(|g| g.source == *k));
    let _ = write_atomic(&dir.join("patches.json"), json!({"sources": all}).to_string().as_bytes());
}

/// Патчи всех игр, за которыми следит человек, вместе с тем, что касается его интересов.
pub fn patches(games: &[Title], dir: &Path) -> Value {
    let have = load_sources(dir);
    let (mut items, mut errors, mut at) = (vec![], vec![], 0);
    for g in games.iter().filter(|g| g.patches && !g.source.is_empty()) {
        let Some(s) = have.get(&g.source) else { continue };
        at = at.max(s["at"].as_i64().unwrap_or(0));
        if let Some(e) = s["error"].as_str().filter(|e| !e.is_empty()) {
            errors.push(format!("{}: {e}", g.name));
        }
        items.extend(s["items"].as_array().into_iter().flatten().filter(|i| i["patch"] == true).map(|i| of_game(i, g)));
    }
    items.sort_by_key(|i| std::cmp::Reverse(i["time"].as_i64().unwrap_or(0)));
    let about: Vec<Value> = games.iter().filter(|g| g.patches).map(|g| json!({"id": g.id, "name": g.name, "interests": g.interests.len()})).collect();
    json!({"items": items, "errors": errors, "at": at, "games": about})
}

pub fn lines(item: &Value) -> Vec<patch::Line> {
    item["lines"].as_array().into_iter().flatten().map(patch::Line::saved).collect()
}

fn of_game(i: &Value, g: &Title) -> Value {
    let mut i = i.clone();
    i["game"] = json!(g.name);
    i["hub"] = json!(g.id);
    i["app"] = json!(g.steam);
    i["mine"] = json!(interest::select(&lines(&i), &g.interests, games::detect(&g.name)));
    i
}

/// Состояние игры для карточки: последний патч, новости, свежесть и доступность источника.
pub fn status(g: &Title, have: &Map<String, Value>, feeds: &Value) -> Value {
    let s = have.get(&g.source);
    let items = || s.and_then(|s| s["items"].as_array()).into_iter().flatten();
    let last = if g.patches { items().filter(|i| i["patch"] == true).max_by_key(|i| i["time"].as_i64()).map(|i| of_game(i, g)) } else { None };
    let failed = s.and_then(|s| s["error"].as_str()).filter(|e| !e.is_empty());
    let state = match (&g.source, s, failed) {
        (k, ..) if k.is_empty() => "none",
        _ if !followed(g) => "off",
        (_, None, _) => "wait",
        (_, _, Some(_)) => "error",
        _ if last.is_none() => "empty",
        _ => "ok",
    };
    let mut news: Vec<Value> = vec![];
    if g.news {
        let short = |i: &Value| json!({"title": i["title"], "url": i["url"], "time": i["time"], "source": i["source"]});
        news.extend(items().filter(|i| i["patch"] != true).map(short));
        let d = games::detect(&g.name);
        let name = g.name.to_lowercase();
        let about = |t: &str| {
            let t = t.to_lowercase();
            games::has_word(&t, &name) || d.is_some_and(|d| d.called(&t))
        };
        news.extend(feeds["items"].as_array().into_iter().flatten().filter(|i| about(i["title"].as_str().unwrap_or(""))).map(short));
        news.sort_by_key(|i| std::cmp::Reverse(i["time"].as_i64().unwrap_or(0)));
        news.truncate(6);
    }
    json!({"state": state, "at": s.map(|s| s["at"].clone()), "error": failed, "last": last.map(|mut l| {
        l["lines"] = Value::Null;
        l
    }), "news": news})
}

/// Ищет игру в магазине по названию, номеру AppID или ссылке на её страницу.
pub fn find_games(term: &str) -> Result<Value, String> {
    if let Some(app) = crate::steam::app_id(term) {
        let base = if cfg!(debug_assertions) { std::env::var("VIGIL_STEAM_API").ok() } else { None };
        let v = http::get_json(&format!("{}/api/appdetails?appids={app}&filters=basic&l=english", base.as_deref().unwrap_or("https://store.steampowered.com")), None)?;
        let d = &v[app.to_string()]["data"];
        return Ok(match d["name"].as_str() {
            Some(n) => json!([{"id": app, "name": n, "type": d["type"]}]),
            None => json!([]),
        });
    }
    let url = format!("https://store.steampowered.com/api/storesearch/?term={}&l=english&cc=US", crate::url::encode(term));
    let v = http::get_json(&url, None)?;
    Ok(v["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["type"] == "app")
        .map(|i| json!({"id": i["id"], "name": i["name"]}))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_rss_with_enclosure() {
        let xml = r#"<?xml version="1.0"?><rss version="2.0"><channel><title>t</title><link>https://a.b</link><description>d</description>
        <item><title>Вышел патч 1.2 &amp;amp; ещё</title><link>https://a.b/1</link><description>&lt;p&gt;Текст&lt;/p&gt;</description>
        <pubDate>Wed, 30 Dec 2026 19:01:16 +0300</pubDate><enclosure url="https://a.b/1.jpg" length="" type="image/jpg"/></item>
        <item><title>Плохая ссылка</title><link>javascript:alert(1)</link></item></channel></rss>"#;
        let v = parse_feed(xml.as_bytes(), "S").unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].title, "Вышел патч 1.2 & ещё");
        assert_eq!(v[0].image, "https://a.b/1.jpg");
        assert_eq!((v[0].text.as_str(), v[0].patch, v[0].time), ("Текст", true, 1798646476));
    }

    fn title(id: &str, source: &str) -> Title {
        Title { id: id.into(), name: format!("Игра {id}"), source: source.into(), ..Title::default() }
    }

    fn folder() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("vigil-news-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn steam_items_are_counted() {
        let v = json!({"appnews": {"newsitems": [{"gid": "1", "title": "Release Notes", "url": "https://u", "date": 5, "tags": ["patchnotes"],
            "contents": "[list][*]Damage increased from 1 to 2[*]Fixed crash[/list]"}, {"gid": "2", "title": "x", "url": "javascript:1"}]}});
        let r = parse_steam(&v);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0]["buffs"].as_u64(), r[0]["fixes"].as_u64(), r[0]["patch"].as_bool()), (Some(1), Some(1), Some(true)));
    }

    #[test]
    fn broken_source_keeps_saved_patches_and_says_so() {
        let xml = r#"<rss version="2.0"><channel><title>t</title><link>https://a.b</link><description>d</description>
            <item><guid>1</guid><title>v1.4.2</title><link>https://a.b/1</link><description>&lt;ul&gt;&lt;li&gt;Bow damage increased from 5 to 6&lt;/li&gt;&lt;/ul&gt;</description></item>
            <item><guid>2</guid><title>Meet the team</title><link>https://a.b/2</link></item></channel></rss>"#;
        let down = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let d2 = down.clone();
        let (base, hits) = crate::testserver::start(move |_, _| if d2.load(std::sync::atomic::Ordering::SeqCst) { "нет".into() } else { xml.into() });
        let (d, src) = (folder(), format!("feed:{base}/rss"));
        // Один источник на две записи спрашивается один раз.
        let games = [title("a", &src), title("b", &src), title("c", "")];
        assert!(missing(&games, &d));
        refresh_sources(&games, &d, false);
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
        let v = patches(&games, &d);
        assert_eq!((v["items"].as_array().unwrap().len(), v["items"][0]["buffs"].as_u64()), (2, Some(1)));
        // Повторно до срока не спрашивается, по просьбе спрашивается.
        refresh_sources(&games, &d, false);
        assert_eq!(hits.load(std::sync::atomic::Ordering::SeqCst), 1);
        down.store(true, std::sync::atomic::Ordering::SeqCst);
        let at = load_sources(&d)[&src]["at"].clone();
        refresh_sources(&games, &d, true);
        let have = load_sources(&d);
        assert_eq!((have[&src]["at"].clone(), have[&src]["items"].as_array().unwrap().len()), (at, 2));
        let s = status(&games[0], &have, &json!({}));
        assert_eq!((s["state"].as_str(), s["last"]["title"].as_str()), (Some("error"), Some("v1.4.2")));
        assert_eq!(status(&games[2], &have, &json!({}))["state"], "none");
        assert_eq!(status(&title("x", "steam:9"), &have, &json!({}))["state"], "wait");
    }

    #[test]
    fn patches_saved_by_0_8_are_still_readable() {
        let d = folder();
        let old = json!({"at": 77, "games": [{"id": 730, "name": "CS2"}], "errors": [], "items": [
            {"gid": "5", "app": 730, "game": "CS2", "patch": true, "title": "T", "url": "https://u", "time": 9, "lines": [{"kind": "li", "tag": "buff", "text": "AWP damage increased from 1 to 2"}]}]});
        std::fs::write(d.join("patches.json"), old.to_string()).unwrap();
        let mut g = title("a", "steam:730");
        g.name = "Counter-Strike 2".into();
        g.interests = vec![crate::config::Interest { kind: "weapon".into(), name: "AWP".into(), also: vec![] }];
        let v = patches(&[g], &d);
        assert_eq!((v["at"].as_i64(), v["items"][0]["gid"].as_str(), v["items"][0]["mine"][0]["why"][0].as_str()), (Some(77), Some("5"), Some("AWP")));
    }

    #[test]
    fn news_about_the_game_only() {
        let mut g = title("a", "steam:730");
        (g.name, g.news) = ("Counter-Strike 2".into(), true);
        let feeds = json!({"items": [{"title": "Турнир по CS2 завершён", "time": 2}, {"title": "Вышла Dota 2", "time": 3}]});
        let have = Map::from_iter([("steam:730".to_string(), json!({"at": 1, "error": "", "items": [{"title": "Blog", "patch": false, "time": 1}]}))]);
        let s = status(&g, &have, &feeds);
        assert_eq!(s["state"], "empty");
        let t: Vec<_> = s["news"].as_array().unwrap().iter().map(|n| n["title"].as_str().unwrap()).collect();
        assert_eq!(t, ["Турнир по CS2 завершён", "Blog"]);
    }
}
