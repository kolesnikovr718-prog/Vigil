//! Список игр: добавление, связь со Steam и правки. Без сети и окон.
//!
//! Записи считаются одной игрой только при равных AppID. Похожее название ничего не доказывает, поэтому решает человек.
use crate::config::{Interest, Title};
use serde_json::{json, Value};

/// Название без знаков, регистра и значков ™®.
fn plain(name: &str) -> String {
    name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

#[derive(Debug, PartialEq)]
pub enum Added {
    New(String),
    /// Игра с этим AppID уже есть, её настройки не тронуты.
    Same(String),
    /// Есть игра с таким названием, но без подтверждения, что это она.
    Alike(String),
}

fn clean(name: &str) -> Result<String, String> {
    let n: String = name.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(80).collect();
    if plain(&n).is_empty() { Err("нужно название игры".into()) } else { Ok(n) }
}

/// Пусто, `steam:<номер>` или `feed:<адрес>`.
fn source(s: &str) -> Result<String, String> {
    let ok = match s.split_once(':') {
        None => s.is_empty(),
        Some(("steam", n)) => n.parse::<u32>().is_ok_and(|n| n > 0),
        Some(("feed", u)) => (u.starts_with("https://") || u.starts_with("http://")) && u.len() < 500 && !u.contains(char::is_whitespace),
        _ => false,
    };
    if ok { Ok(s.to_string()) } else { Err("источник патчей: AppID или адрес ленты, начиная с https://".into()) }
}

/// Похожая запись, с которой можно связать игру. Записи с другим AppID не предлагаются: это точно другая игра.
pub fn alike<'a>(list: &'a [Title], name: &str, app: Option<u32>) -> Option<&'a Title> {
    let n = plain(name);
    list.iter().find(|t| plain(&t.name) == n && (t.steam.is_none() || app.is_none()))
}

/// `sure` — человек уже ответил, что это другая игра.
pub fn add(list: &mut Vec<Title>, name: &str, app: Option<u32>, from: &str, sure: bool) -> Result<Added, String> {
    let name = clean(name)?;
    let from = source(from)?;
    if app == Some(0) {
        return Err("AppID не бывает нулевым".into());
    }
    if let Some(t) = app.and_then(|a| list.iter().find(|t| t.steam == Some(a))) {
        return Ok(Added::Same(t.id.clone()));
    }
    if let Some(t) = alike(list, &name, app).filter(|_| !sure) {
        return Ok(Added::Alike(t.id.clone()));
    }
    let id = format!("{:x}", crate::random_u64());
    let source = if from.is_empty() { app.map_or(String::new(), |a| format!("steam:{a}")) } else { from };
    list.push(Title { id: id.clone(), name, steam: app, source, ..Title::default() });
    Ok(Added::New(id))
}

/// Связывает запись с игрой Steam. Источник патчей меняется, только если его не было или он шёл от прежнего AppID.
pub fn link(list: &mut [Title], id: &str, app: Option<u32>) -> Result<(), String> {
    if let Some(t) = list.iter().find(|t| app.is_some() && t.steam == app && t.id != id) {
        return Err(format!("этот AppID уже у игры «{}»", t.name));
    }
    let t = list.iter_mut().find(|t| t.id == id).ok_or("такой игры нет")?;
    let old = t.steam.map_or(String::new(), |a| format!("steam:{a}"));
    if t.source == old {
        t.source = app.map_or(String::new(), |a| format!("steam:{a}"));
    }
    t.steam = app;
    Ok(())
}

/// Правка присланных полей; остальное остаётся как было.
pub fn update(list: &mut [Title], id: &str, to: &Value) -> Result<(), String> {
    if let Some(a) = to.get("steam") {
        let app = if a.is_null() { None } else { Some(a.as_u64().and_then(|a| u32::try_from(a).ok()).filter(|a| *a > 0).ok_or("неверный AppID")?) };
        link(list, id, app)?;
    }
    let t = list.iter_mut().find(|t| t.id == id).ok_or("такой игры нет")?;
    if let Some(n) = to["name"].as_str() {
        t.name = clean(n)?;
    }
    if let Some(s) = to["source"].as_str() {
        t.source = source(s.trim())?;
    }
    for (k, f) in [("pin", &mut t.pin), ("patches", &mut t.patches), ("news", &mut t.news)] {
        if let Some(b) = to[k].as_bool() {
            *f = b;
        }
    }
    if let Some(p) = to["profile"].as_str() {
        t.profile = p.into();
    }
    if let Some(l) = to["interests"].as_array() {
        t.interests = interests(l);
    }
    Ok(())
}

fn interests(l: &[Value]) -> Vec<Interest> {
    let word = |v: &Value| v.as_str().map(|s| s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect::<String>()).filter(|s| !plain(s).is_empty());
    let mut out: Vec<Interest> = vec![];
    for x in l {
        let Some(name) = word(&x["name"]) else { continue };
        if out.len() >= 80 || out.iter().any(|o| plain(&o.name) == plain(&name)) {
            continue;
        }
        let kind = x["kind"].as_str().filter(|k| ["hero", "class", "weapon", "item", "mode"].contains(k)).unwrap_or("term");
        let also = x["also"].as_array().into_iter().flatten().filter_map(word).take(8).collect();
        out.push(Interest { kind: kind.into(), name, also });
    }
    out
}

/// Игра библиотеки для списка импорта: уже добавлена, похожа на добавленную или новая.
pub fn compare(list: &[Title], app: u32, name: &str) -> Value {
    if let Some(t) = list.iter().find(|t| t.steam == Some(app)) {
        return json!({"is": "have", "id": t.id});
    }
    match alike(list, name, Some(app)) {
        Some(t) => json!({"is": "alike", "id": t.id, "name": t.name}),
        None => json!({"is": "new"}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list() -> Vec<Title> {
        let mut l = vec![];
        add(&mut l, "Counter-Strike 2", Some(730), "", false).unwrap();
        add(&mut l, "Minecraft", None, "feed:https://a.b/rss", false).unwrap();
        l
    }

    #[test]
    fn only_the_app_id_proves_it_is_the_same_game() {
        let mut l = list();
        let id = l[0].id.clone();
        assert_eq!(l[0].source, "steam:730");
        assert_eq!(add(&mut l, "CS2 под другим именем", Some(730), "", false), Ok(Added::Same(id)));
        // Название совпало, номера у записи нет: спрашиваем.
        let mc = l[1].id.clone();
        assert_eq!(add(&mut l, "MINECRAFT™", Some(5), "", false), Ok(Added::Alike(mc.clone())));
        assert_eq!(l.len(), 2);
        assert!(matches!(add(&mut l, "Minecraft", Some(5), "", true), Ok(Added::New(_))));
        // Одно имя, разные AppID: это разные игры, вопросов нет.
        assert!(matches!(add(&mut l, "Counter Strike 2", Some(731), "", false), Ok(Added::New(_))));
        assert!(link(&mut l, &mc, Some(730)).unwrap_err().contains("Counter-Strike 2"));
    }

    #[test]
    fn linking_keeps_everything_the_user_set() {
        let mut l = list();
        let id = l[1].id.clone();
        update(&mut l, &id, &json!({"profile": "p1", "pin": true, "interests": [{"kind": "item", "name": "Кирка", "also": ["pickaxe", ""]}, {"name": "кирка"}, {"name": "!!"}]})).unwrap();
        link(&mut l, &id, Some(42)).unwrap();
        let t = &l[1];
        assert_eq!((t.id.as_str(), t.steam, t.source.as_str(), t.profile.as_str(), t.pin), (id.as_str(), Some(42), "feed:https://a.b/rss", "p1", true));
        assert_eq!((t.interests.len(), t.interests[0].also.len()), (1, 1));
        // Повторный импорт: запись узнаётся и не меняется.
        let before = l.clone();
        assert_eq!(compare(&l, 42, "Другое имя")["is"], "have");
        assert_eq!(add(&mut l, "Другое имя", Some(42), "", false), Ok(Added::Same(id.clone())));
        assert_eq!(l, before);
        // Без Steam источник от него исчезает, свой остаётся.
        let cs = l[0].id.clone();
        update(&mut l, &cs, &json!({"steam": null})).unwrap();
        update(&mut l, &id, &json!({"steam": null})).unwrap();
        assert_eq!((l[0].steam, l[0].source.as_str(), l[1].source.as_str()), (None, "", "feed:https://a.b/rss"));
    }

    #[test]
    fn nonsense_is_refused() {
        let mut l = list();
        let id = l[0].id.clone();
        assert!(add(&mut l, " ™ ", None, "", false).is_err());
        assert!(add(&mut l, "A", Some(0), "", false).is_err());
        for s in ["file:///etc", "feed:javascript:1", "steam:0", "steam:x", "steam:7 7"] {
            assert!(update(&mut l, &id, &json!({"source": s})).is_err(), "{s}");
        }
        assert!(update(&mut l, "нет", &json!({"pin": true})).is_err());
        assert!(update(&mut l, &id, &json!({"steam": -1})).is_err());
        assert_eq!(l[0].source, "steam:730");
    }
}
