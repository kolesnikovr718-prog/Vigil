//! Граница между сайтами и браузером: что, откуда и с какими аргументами можно просить.
//!
//! Проверка не выполняет команд и не трогает состояние, поэтому её легко проверить тестами.
use crate::url;
use serde_json::Value;

/// Какой из наших областей окна принадлежит страница, приславшая сообщение.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Shell,
    Panel,
    Menu,
    /// Оверлей и второй монитор.
    Stage,
    /// Строка управления отдельного окна.
    Loose,
    /// Карточка с вопросом или сведениями о сайте.
    Card,
    Tab,
}

#[derive(Debug, PartialEq)]
pub enum Pass {
    /// Просьба от помощника на обычном сайте. Прав у неё нет, и содержимому верить нельзя.
    Site(String, Value),
    /// Команда своей страницы: номер ответа, имя, аргументы.
    Own(u64, String, Value),
}

const S: u8 = 1;
const P: u8 = 2;
const M: u8 = 4;
const T: u8 = 8;
const O: u8 = 16;
const L: u8 = 32;
const C: u8 = 64;

/// Тип аргумента: `s` строка, `n` число, `i` целое от нуля, `b` да или нет, `v` любое значение.
/// Знак вопроса: аргумент можно не присылать.
type Args = &'static [(&'static str, &'static str)];

/// Команда, области окна, которым она разрешена, и её аргументы. Чего здесь нет, того сделать нельзя.
const COMMANDS: &[(&str, u8, Args)] = &[
    ("state", S | P, &[]),
    ("click", S | M | C, &[]),
    ("tint", S | P | M | C, &[]),
    ("splash.done", S, &[]),
    ("suggest", S, &[("value", "s"), ("x", "n"), ("y", "n"), ("w", "n")]),
    ("suggest.off", S, &[]),
    ("suggest.pick", S | M, &[("n", "i")]),
    ("suggest.at", S, &[("n", "i?")]),
    ("bars", S, &[("on", "b")]),
    ("nav", S | T, &[("value", "s")]),
    ("warm", S | T, &[("value", "s")]),
    ("ready", S, &[]),
    ("painted", S | P | M | T | O | L | C, &[]),
    ("win.min", S, &[]),
    ("win.max", S, &[]),
    ("win.close", S, &[]),
    ("win.drag", S, &[]),
    ("win.top", S, &[]),
    ("tab.new", S, &[]),
    ("tab.close", S | T, &[("tab", "i")]),
    ("tab.select", S | T, &[("tab", "i")]),
    ("tab.move", S, &[("tab", "i"), ("to", "i")]),
    ("tab.tear", S, &[("tab", "i")]),
    ("pin.open", S, &[("id", "i")]),
    ("pin.shut", S, &[("id", "i")]),
    ("pin.tab", S, &[("tab", "i"), ("parent", "i"), ("before", "i")]),
    ("pin.folder", S, &[("value", "s"), ("a", "i?"), ("b", "i?")]),
    ("pin.name", S, &[("id", "i"), ("value", "s")]),
    ("pin.move", S, &[("id", "i"), ("parent", "i"), ("before", "i")]),
    ("pin.fold", S, &[("id", "i"), ("on", "b")]),
    ("side", S | C, &[("value", "s")]),
    ("side.size", S | C, &[("w", "n"), ("done", "b?")]),
    ("side.grip", S | C, &[("y", "n")]),
    ("side.tune", S, &[]),
    ("card.move", C, &[("grab", "b")]),
    ("loose", L, &[]),
    ("loose.do", L, &[("value", "s")]),
    ("loose.nav", L, &[("value", "s")]),
    ("card", C, &[]),
    ("card.size", C, &[("w", "n"), ("h", "n")]),
    ("card.do", C, &[("value", "s"), ("id", "i?")]),
    ("site.info", S | L, &[]),
    ("site.rule", C | T, &[("value", "s"), ("kind", "s"), ("to", "b?")]),
    ("site.forget", T, &[("value", "s")]),
    ("log.open", T, &[]),
    ("air", T, &[]),
    ("recent", T, &[]),
    ("history.words", T, &[("value", "s")]),
    ("past", T, &[]),
    ("past.open", T, &[("time", "i"), ("all", "b?")]),
    ("past.forget", T, &[("time", "i")]),
    ("air.add", T, &[("value", "s")]),
    ("air.off", T, &[("value", "s")]),
    ("tab.mute", S, &[("tab", "i")]),
    ("tab.peek", S, &[("tab", "i"), ("x", "n?"), ("y", "n?")]),
    ("media", S, &[("tab", "i"), ("value", "s"), ("to", "n?")]),
    ("tab.sleep", T, &[("tab", "i")]),
    ("tab.space", T, &[("tab", "i"), ("space", "i")]),
    ("menu", S, &[("kind", "s"), ("tab", "i?"), ("x", "n"), ("y", "n")]),
    ("menu.size", M, &[("w", "n"), ("h", "n")]),
    ("menu.hide", M, &[("back", "b?")]),
    ("menu.items", M, &[]),
    ("menu.pick", M, &[("value", "s")]),
    ("zoom", S | M, &[("to", "n")]),
    ("stop", S, &[]),
    ("popup", S, &[]),
    ("back", S, &[]),
    ("forward", S, &[]),
    ("reload", S, &[]),
    ("bookmark", S, &[]),
    ("shield", S, &[]),
    ("private", S, &[]),
    ("pip", S, &[]),
    ("panel", S | P | M, &[]),
    ("page.open", S | M, &[("value", "s")]),
    ("space.select", S, &[("space", "i")]),
    ("space.new", S, &[("value", "s")]),
    ("space.rename", T, &[("space", "i"), ("value", "s")]),
    ("space.delete", T, &[("space", "i")]),
    ("tasks", T, &[]),
    ("profiles", T, &[]),
    ("profile.use", T, &[("value", "s")]),
    ("profile.usual", T, &[]),
    ("profile.auto", T, &[]),
    ("profile.browse", T, &[]),
    ("ai.bench", T, &[]),
    ("ai.spare", T, &[]),
    ("mac.words", T, &[]),
    ("mac.languages", T, &[]),
    ("update", T, &[]),
    ("update.look", T, &[]),
    ("update.now", T, &[]),
    ("live", S | P | M, &[]),
    ("page", S | P | T, &[]),
    ("read", S | P | T, &[]),
    ("selection", P, &[]),
    ("chat", P, &[]),
    ("level", P | M, &[("which", "s"), ("value", "n"), ("done", "b")]),
    ("ask.yes", P, &[("host", "s?")]),
    ("ask.no", P, &[]),
    ("settings", P | T, &[]),
    ("set", P | T | M, &[("path", "s"), ("to", "v")]),
    ("theme.pick", T, &[("value", "s")]),
    ("theme.reset", T, &[]),
    ("background", T, &[("data", "s?")]),
    ("key.set", T, &[("value", "s")]),
    ("cloud.forget", T, &[]),
    ("models", T, &[]),
    ("voices", T, &[]),
    ("voice.test", T, &[]),
    ("ai.status", P | T, &[]),
    ("ai.install", P | T, &[]),
    ("ai.cancel", P | T, &[]),
    ("downloads", T | M, &[]),
    ("download", T | M, &[("n", "i"), ("time", "n"), ("url", "s"), ("value", "s")]),
    ("downloads.clear", T | M, &[]),
    ("history.list", T, &[("value", "s"), ("skip", "i?")]),
    ("history.forget", T, &[("value", "s")]),
    ("data.clear", T, &[("history", "b"), ("cookies", "b"), ("cache", "b"), ("passwords", "b")]),
    ("default.browser", T, &[]),
    ("logins", T, &[]),
    ("logins.put", T, &[("id", "s"), ("site", "s"), ("user", "s"), ("pass", "s"), ("note", "s")]),
    ("logins.remove", T, &[("value", "s")]),
    ("logins.never", T, &[("value", "s"), ("on", "b")]),
    ("logins.restart", T, &[]),
    ("logins.show", T, &[("value", "s")]),
    ("logins.export", T, &[]),
    ("logins.fresh", T, &[("since", "n")]),
    ("logins.pick", T, &[]),
    ("logins.take", T, &[("value", "s")]),
    ("logins.wipe", T, &[]),
    ("browser.open", T, &[("value", "s")]),
    ("import.list", T, &[]),
    ("import.run", T, &[("value", "s"), ("profile", "s"), ("what", "v")]),
    ("import.html", T, &[("value", "s")]),
    ("notices", T, &[("read", "b?")]),
    ("prices", T, &[]),
    ("news", T, &[("force", "b?")]),
    ("patches", T, &[]),
    ("patch.explain", T, &[("game", "s"), ("text", "s")]),
    ("patch.names", T, &[("value", "s"), ("game", "s")]),
    ("today", T, &[]),
    ("patch.digest", T, &[("value", "s"), ("game", "s"), ("make", "b?")]),
    ("hub", T, &[("force", "b?")]),
    ("game.add", T, &[("value", "s"), ("app", "i?"), ("source", "s?"), ("sure", "b?")]),
    ("game.update", T, &[("value", "s"), ("to", "v")]),
    ("game.remove", T, &[("value", "s")]),
    ("game.hints", T, &[("value", "s")]),
    ("steam.open", T, &[("app", "i")]),
    ("steam.login", T, &[]),
    ("steam.key", T, &[("value", "s")]),
    ("steam.sync", T, &[]),
    ("steam.library", T, &[]),
    ("steam.import", T, &[("items", "v")]),
    ("steam.off", T, &[]),
    ("games.find", T, &[("value", "s")]),
    ("mark.add", T, &[("parent", "s"), ("title", "s"), ("url", "s")]),
    ("mark.edit", T, &[("id", "s"), ("title", "s"), ("url", "s")]),
    ("mark.move", T, &[("id", "s"), ("parent", "s"), ("before", "s")]),
    ("mark.remove", T, &[("id", "s")]),
    ("ext.list", T, &[]),
    ("ext.pick", T, &[("value", "s?")]),
    ("ext.install", T, &[("value", "s")]),
    ("ext.cancel", T, &[("value", "s")]),
    ("ext.set", T, &[("value", "s"), ("on", "b")]),
    ("ext.remove", T, &[("value", "s")]),
    ("stage", T | O, &[]),
    ("stage.open", T | O, &[]),
    ("stage.close", T | O, &[]),
    ("stage.show", T | O, &[("on", "b")]),
    ("stage.end", O, &[]),
    ("stage.touch", O, &[("on", "b")]),
    ("stage.cover", O, &[("on", "b")]),
    ("stage.put", O, &[("spot", "s"), ("tab", "i?"), ("value", "s?")]),
    ("stage.chat", O, &[]),
    ("stage.take", O, &[("spot", "s")]),
    ("stage.drop", O, &[("spot", "s")]),
    ("stage.do", O, &[("spot", "s"), ("value", "s"), ("to", "n?")]),
    ("stage.live", O, &[("spot", "s")]),
    ("stage.tr", O, &[("spot", "s")]),
    ("stage.set", O, &[("value", "s"), ("to", "v")]),
    ("stage.keys", T, &[("show", "s"), ("touch", "s")]),
    ("stage.win", O, &[("value", "s")]),
    ("sync", T, &[]),
    ("sync.service", T, &[("value", "s")]),
    ("sync.login", T, &[("login", "s"), ("password", "s")]),
    ("sync.kind", T, &[("value", "s"), ("on", "b")]),
    ("sync.look", T, &[]),
    ("sync.merge", T, &[]),
    ("sync.now", T, &[]),
    ("sync.off", T, &[]),
];

/// Что может попросить наш помощник на чужой странице. Сайт способен подделать любую из этих просьб.
const SITE: &[(&str, Args)] = &[
    ("tr.batch", &[("batch", "i"), ("texts", "v")]),
    ("ad.ids", &[("c", "v"), ("i", "v")]),
    ("link.bg", &[]),
    ("login.at", &[("x", "n"), ("y", "n")]),
    ("login.off", &[]),
    ("login.sent", &[("user", "s"), ("pass", "s"), ("old", "s?")]),
    ("media", &[("on", "b"), ("loud", "b"), ("long", "b"), ("title", "s"), ("by", "s"), ("volume", "n"), ("game", "s?")]),
    ("chat.lines", &[("gen", "i"), ("items", "v")]),
    ("chat.state", &[("gen", "i"), ("state", "s")]),
    ("stage.video", &[("paused", "b"), ("volume", "n"), ("muted", "b")]),
    ("pip.drag", &[]),
    ("pip.back", &[]),
    ("pip.close", &[]),
    ("dub.wait", &[("gen", "i")]),
    ("dub.none", &[("gen", "i")]),
    ("dub.changed", &[("gen", "i")]),
    ("dub.cues", &[("gen", "i"), ("pieces", "v")]),
    ("dub.tick", &[("gen", "i"), ("t", "v?")]),
];

const SITE_MAX: usize = 12 << 20;
const OWN_MAX: usize = 24 << 20; // фоновая картинка в base64

fn fits(v: &Value, kind: &str) -> bool {
    let (kind, optional) = kind.strip_suffix('?').map_or((kind, false), |k| (k, true));
    if v.is_null() {
        return optional || kind == "v";
    }
    match kind {
        "s" => v.is_string(),
        "n" => v.as_f64().is_some_and(f64::is_finite),
        "i" => v.as_u64().is_some(),
        "b" => v.is_boolean(),
        _ => true,
    }
}

fn valid(args: &Value, want: Args) -> bool {
    (args.is_object() || args.is_null() && want.iter().all(|w| w.1.ends_with('?')))
        && want.iter().all(|(name, kind)| match args.get(name) {
            Some(v) => fits(v, kind),
            None => kind.ends_with('?'),
        })
}

/// `source` — адрес документа, приславшего сообщение. Его сообщает движок, страница подменить его не может.
pub fn check(place: Place, source: &str, body: &str) -> Result<Pass, &'static str> {
    if body.len() > OWN_MAX {
        return Err("сообщение слишком длинное");
    }
    let mut m: Value = serde_json::from_str(body).map_err(|_| "не разобрать сообщение")?;
    let cmd = m["cmd"].as_str().ok_or("нет команды")?.to_string();
    if !url::is_internal(source) {
        if place != Place::Tab {
            return Err("чужая страница в области браузера");
        }
        let (_, want) = SITE.iter().find(|c| c.0 == cmd).ok_or("сайту это нельзя")?;
        if body.len() > SITE_MAX || !valid(&m, want) {
            return Err("неверные аргументы");
        }
        return Ok(Pass::Site(cmd, m));
    }
    // Помощники работают и на своих страницах: там переводят новости и патчи.
    if let (Place::Tab, Some((_, want))) = (place, SITE.iter().find(|c| c.0 == cmd)) {
        return if valid(&m, want) { Ok(Pass::Site(cmd, m)) } else { Err("неверные аргументы") };
    }
    let bit = match place {
        Place::Shell => S,
        Place::Panel => P,
        Place::Menu => M,
        Place::Tab => T,
        Place::Stage => O,
        Place::Loose => L,
        Place::Card => C,
    };
    let (_, who, want) = COMMANDS.iter().find(|c| c.0 == cmd).ok_or("неизвестная команда")?;
    if who & bit == 0 {
        return Err("этой части окна такая команда не положена");
    }
    let id = m["id"].as_u64().ok_or("нет номера")?;
    let args = m["args"].take();
    if !valid(&args, want) {
        return Err("неверные аргументы");
    }
    Ok(Pass::Own(id, cmd, args))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HOME: &str = if cfg!(windows) { "http://vigil.localhost/home.html" } else { "vigil://localhost/home.html" };

    fn own(place: Place, cmd: &str, args: Value) -> Result<Pass, &'static str> {
        check(place, HOME, &json!({"id": 1, "cmd": cmd, "args": args}).to_string())
    }

    #[test]
    fn sites_cannot_run_browser_commands() {
        for (cmd, ..) in COMMANDS {
            let body = json!({"id": 1, "cmd": cmd, "args": {"path": "voice.cloud_url", "to": "x", "value": "x", "tab": 1}}).to_string();
            for site in [
                "https://evil.example/",
                "https://vigil.localhost/",
                "http://vigil.localhost:81/home.html",
                "http://vigil.localhost.evil.example/",
                "http://vigil.localhost@evil.example/",
                "http://sub.vigil.localhost/",
                "about:blank",
                "data:text/html,x",
                "",
            ] {
                assert!(check(Place::Tab, site, &body).is_err(), "{cmd} с {site}");
                assert!(check(Place::Shell, site, &body).is_err(), "{cmd} в панели с {site}");
            }
        }
    }

    #[test]
    fn helpers_on_sites_still_work_but_only_with_proper_arguments() {
        let site = "https://www.youtube.com/watch?v=1";
        let ok = |m: Value| matches!(check(Place::Tab, site, &m.to_string()), Ok(Pass::Site(..)));
        assert!(ok(json!({"cmd": "link.bg"})));
        assert!(ok(json!({"cmd": "dub.tick", "gen": 3, "t": 1.5})));
        assert!(!ok(json!({"cmd": "dub.tick", "gen": "3"})));
        assert!(!ok(json!({"cmd": "dub.cues", "gen": 3})));
        assert!(!ok(json!({"cmd": "tr.batch", "batch": -1, "texts": []})));
        assert!(!ok(json!({"cmd": "dub.unknown", "gen": 3})));
        assert!(!ok(json!(["cmd"])));
        // Панель никогда не показывает сайты, значит и помощников там быть не может.
        assert!(check(Place::Panel, site, r#"{"cmd":"link.bg"}"#).is_err());
    }

    #[test]
    fn unknown_commands_and_bad_arguments_are_refused() {
        assert!(own(Place::Shell, "tab.select", json!({"tab": 2})).is_ok());
        assert_eq!(own(Place::Shell, "tab.selekt", json!({"tab": 2})), Err("неизвестная команда"));
        for bad in [json!({}), json!(null), json!({"tab": "2"}), json!({"tab": -1}), json!({"tab": 1.5}), json!([2])] {
            assert_eq!(own(Place::Shell, "tab.select", bad.clone()), Err("неверные аргументы"), "{bad}");
        }
        assert!(own(Place::Menu, "menu.hide", json!({})).is_ok());
        assert!(own(Place::Menu, "menu.hide", json!({"back": 1})).is_err());
        assert!(check(Place::Shell, HOME, r#"{"cmd":"state","args":{}}"#).is_err());
        assert!(check(Place::Shell, HOME, "{").is_err());
    }

    #[test]
    fn each_part_of_the_window_has_its_own_rights() {
        assert!(own(Place::Tab, "key.set", json!({"value": "k"})).is_ok());
        assert!(own(Place::Menu, "key.set", json!({"value": "k"})).is_err());
        assert!(own(Place::Tab, "win.close", json!({})).is_err());
        assert!(own(Place::Tab, "ask.yes", json!({})).is_err(), "согласие даётся только в панели");
        assert!(own(Place::Card, "card.do", json!({"value": "yes", "id": 1})).is_ok());
        assert!(own(Place::Tab, "card.do", json!({"value": "yes", "id": 1})).is_err(), "разрешение даётся только в карточке");
        assert!(own(Place::Loose, "loose.do", json!({"value": "close"})).is_ok());
        assert!(own(Place::Loose, "tab.close", json!({"tab": 1})).is_err());
    }
}
