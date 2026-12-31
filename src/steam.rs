//! Связь со Steam: ссылки на клиент и магазин, вход через OpenID и чтение своей библиотеки.
//!
//! Вход подтверждает только SteamID. Читать библиотеку можно лишь с ключом Web API, а он личный: Vigil не содержит
//! ничьего ключа, человек вводит свой. Ключ хранится как и ключ облака, зашифрованным, и уходит только на api.steampowered.com.
use crate::config::{secret, write_atomic};
use crate::{http, news};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

/// AppID из номера или ссылки на страницу игры.
pub fn app_id(s: &str) -> Option<u32> {
    let s = s.trim();
    let n = match s.split_once("://") {
        None => s,
        Some(("https" | "http", r)) => {
            let r = ["store.steampowered.com/app/", "steamcommunity.com/app/", "steamcommunity.com/games/"].iter().find_map(|p| r.strip_prefix(p))?;
            r.split(['/', '?', '#']).next()?
        }
        _ => return None,
    };
    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    n.parse().ok().filter(|n| *n > 0)
}

/// Страница игры в клиенте. Номер подставляется числом, поэтому ничего лишнего в ссылку попасть не может.
pub fn client_link(app: u32) -> String {
    format!("steam://nav/games/details/{app}")
}

// ---------- вход ----------

fn openid() -> String {
    // Подмена адреса доступна только в отладочной сборке, для проверок без сети.
    let test = if cfg!(debug_assertions) { std::env::var("VIGIL_STEAM_LOGIN").ok() } else { None };
    test.unwrap_or_else(|| "https://steamcommunity.com/openid/login".into())
}
/// Сюда Steam возвращает браузер. До сети этот адрес не доходит: переход перехватывает само окно.
const RETURN: &str = "http://vigil.localhost/steam-return";

pub fn login_url(state: &str) -> String {
    let e = crate::url::encode;
    let any = e("http://specs.openid.net/auth/2.0/identifier_select");
    format!(
        "{}?openid.ns={}&openid.mode=checkid_setup&openid.identity={any}&openid.claimed_id={any}&openid.return_to={}&openid.realm={}",
        openid(),
        e("http://specs.openid.net/auth/2.0"),
        e(&format!("{RETURN}?state={state}")),
        e("http://vigil.localhost/"),
    )
}

/// Возврат из Steam: что приписано к нашему адресу.
pub fn returned(u: &str) -> Option<&str> {
    [RETURN, "vigil://localhost/steam-return"].iter().find_map(|p| u.strip_prefix(p)).and_then(|r| r.strip_prefix('?'))
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())).flatten();
        out.push(match hex {
            Some(c) => {
                i += 2;
                c
            }
            None if b[i] == b'+' => b' ',
            None => b[i],
        });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Проверяет ответ Steam по правилам OpenID 2.0 и возвращает SteamID. `ask` спрашивает подтверждение у самого Steam.
fn verify(query: &str, state: &str, ask: impl Fn(&str) -> Result<String, String>) -> Result<String, String> {
    const BAD: &str = "Steam не подтвердил вход, попробуйте ещё раз";
    let q: BTreeMap<String, String> = query.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (decode(k), decode(v))).collect();
    let get = |k: &str| q.get(k).map_or("", String::as_str);
    if get("openid.mode") == "cancel" {
        return Err("вход отменён".into());
    }
    let signed: Vec<&str> = get("openid.signed").split(',').collect();
    let all_signed = ["claimed_id", "identity", "return_to", "response_nonce", "op_endpoint"].iter().all(|k| signed.contains(k));
    if state.is_empty()
        || get("state") != state
        || get("openid.return_to") != format!("{RETURN}?state={state}")
        || get("openid.mode") != "id_res"
        || get("openid.op_endpoint") != openid()
        || get("openid.claimed_id") != get("openid.identity")
        || !all_signed
    {
        return Err(BAD.into());
    }
    let id = ["https://steamcommunity.com/openid/id/", "http://steamcommunity.com/openid/id/"]
        .iter()
        .find_map(|p| get("openid.claimed_id").strip_prefix(p))
        .filter(|i| i.len() == 17 && i.bytes().all(|b| b.is_ascii_digit()))
        .ok_or(BAD)?;
    let e = crate::url::encode;
    let body: Vec<String> = q
        .iter()
        .filter(|(k, _)| k.starts_with("openid."))
        .map(|(k, v)| format!("{}={}", e(k), e(if k == "openid.mode" { "check_authentication" } else { v })))
        .collect();
    if ask(&body.join("&"))?.lines().any(|l| l.trim() == "is_valid:true") { Ok(id.to_string()) } else { Err(BAD.into()) }
}

pub fn finish_login(dir: &Path, query: &str, state: &str) -> Result<(), String> {
    let epoch = epoch();
    let id = verify(query, state, |body| {
        http::post(&openid(), None, "application/x-www-form-urlencoded", body.as_bytes(), 20).map(|r| String::from_utf8_lossy(&r).into_owned())
    })?;
    keep(dir, epoch, |a| *a = Account { id, ..Account::default() })
}

// ---------- данные ----------

/// Что удалось прочитать. «Закрыто» и «ноль» здесь разные вещи.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    /// Ещё не читали.
    #[default]
    Never,
    Open,
    /// Steam ответил, но данных не дал: профиль или сведения об играх закрыты.
    Closed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Owned {
    pub app: u32,
    pub name: String,
    pub minutes: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "lowercase")]
pub enum Trophies {
    Closed,
    /// В игре нет достижений.
    None,
    Some { done: u32, all: u32 },
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Account {
    /// SteamID, подтверждённый входом.
    pub id: String,
    pub access: Access,
    /// Когда библиотека последний раз прочиталась.
    pub at: i64,
    pub games: Vec<Owned>,
    pub trophies: BTreeMap<u32, Trophies>,
}

/// Номер подключения: после отключения ответы, которые ещё были в пути, выбрасываются.
static EPOCH: Mutex<u64> = Mutex::new(0);

fn epoch() -> u64 {
    *EPOCH.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn account(dir: &Path) -> Option<Account> {
    std::fs::read(dir.join("steam.json")).ok().and_then(|r| serde_json::from_slice::<Account>(&r).ok()).filter(|a| !a.id.is_empty())
}

fn keep(dir: &Path, was: u64, f: impl FnOnce(&mut Account)) -> Result<(), String> {
    let now = EPOCH.lock().unwrap_or_else(|e| e.into_inner());
    if *now != was {
        return Err("Steam уже отключён".into());
    }
    let mut a = account(dir).unwrap_or_default();
    f(&mut a);
    write_atomic(&dir.join("steam.json"), &serde_json::to_vec(&a).unwrap_or_default()).map_err(|e| format!("не удалось сохранить: {e}"))
}

/// Забывает вход, ключ и всё, что прочитано из Steam. Список игр хранится отдельно и остаётся.
pub fn disconnect(dir: &Path) -> Result<(), String> {
    let mut e = EPOCH.lock().unwrap_or_else(|e| e.into_inner());
    *e += 1;
    for f in ["steam.json", "steam.key"] {
        match std::fs::remove_file(dir.join(f)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(format!("не удалось удалить {f}: {e}")),
            _ => {}
        }
    }
    Ok(())
}

pub fn set_key(dir: &Path, key: &str) -> Result<(), String> {
    let k = key.trim();
    if !k.is_empty() && !(k.len() == 32 && k.bytes().all(|b| b.is_ascii_hexdigit())) {
        return Err("ключ Steam Web API состоит из 32 знаков: цифр и букв от A до F".into());
    }
    secret::save_to(&dir.join("steam.key"), k).map_err(|e| format!("не удалось сохранить ключ: {e}"))
}

pub fn key(dir: &Path) -> Result<Option<String>, String> {
    secret::load_from(&dir.join("steam.key"))
        .map_err(|_| "сохранённый ключ Steam не расшифровался: он привязан к учётной записи Windows. Введите его заново".into())
}

/// Ключ передаётся в адресе, так требует Steam. Поэтому ошибки чистятся: в интерфейс и журналы он попасть не должен.
fn ask(path: &str, key: &str) -> Result<(u16, Value), String> {
    let (code, body) = http::get_raw(&format!("{}/{path}&key={key}", news::steam_api()), 25).map_err(|e| e.replace(key, "…"))?;
    match code {
        401 | 403 if !body.windows(11).any(|w| w == b"playerstats") => return Err("Steam не принял ключ: проверьте, что он скопирован целиком и не отозван".into()),
        429 => return Err("Steam просит подождать: слишком много запросов".into()),
        500.. => return Err(format!("Steam сейчас не отвечает (код {code})")),
        _ => {}
    }
    serde_json::from_slice(&body).map(|v| (code, v)).map_err(|_| format!("Steam прислал непонятный ответ (код {code})"))
}

/// Пустой `response` означает закрытые данные, `game_count: 0` — пустую библиотеку.
fn parse_owned(v: &Value) -> (Access, Vec<Owned>) {
    let r = &v["response"];
    if r["game_count"].is_null() && r["games"].is_null() {
        return (Access::Closed, vec![]);
    }
    let mut g: Vec<Owned> = r["games"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|g| Some(Owned { app: g["appid"].as_u64()? as u32, name: g["name"].as_str()?.trim().to_string(), minutes: g["playtime_forever"].as_u64().unwrap_or(0) }))
        .filter(|g| g.app > 0 && !g.name.is_empty())
        .collect();
    g.sort_by_key(|g| std::cmp::Reverse(g.minutes));
    (Access::Open, g)
}

fn parse_trophies(v: &Value) -> Option<Trophies> {
    let p = &v["playerstats"];
    if let Some(a) = p["achievements"].as_array().filter(|a| !a.is_empty()) {
        return Some(Trophies::Some { done: a.iter().filter(|x| x["achieved"] == 1).count() as u32, all: a.len() as u32 });
    }
    let e = p["error"].as_str().unwrap_or("").to_lowercase();
    if e.contains("not public") || e.contains("private") {
        return Some(Trophies::Closed);
    }
    (p["success"] == true || e.contains("no stats")).then_some(Trophies::None)
}

/// Читает библиотеку и достижения игр из списка человека. Только по его просьбе, сама не запускается.
pub fn sync(dir: &Path, mine: &[u32]) -> Result<(), String> {
    let epoch = epoch();
    let id = account(dir).ok_or("сначала войдите в Steam")?.id;
    let key = key(dir)?.ok_or("для библиотеки нужен ваш ключ Steam Web API")?;
    let (_, v) = ask(&format!("IPlayerService/GetOwnedGames/v1/?steamid={id}&include_appinfo=true&include_played_free_games=true&format=json"), &key)?;
    let (access, games) = parse_owned(&v);
    let want: Vec<u32> = games.iter().map(|g| g.app).filter(|a| mine.contains(a)).take(60).collect();
    let mut trophies = BTreeMap::new();
    for part in want.chunks(6) {
        std::thread::scope(|s| {
            let hs: Vec<_> = part
                .iter()
                .map(|app| {
                    let path = format!("ISteamUserStats/GetPlayerAchievements/v1/?steamid={id}&appid={app}&format=json");
                    let key = &key;
                    (*app, s.spawn(move || ask(&path, key)))
                })
                .collect();
            for (app, h) in hs {
                if let Some(t) = h.join().ok().and_then(Result::ok).and_then(|(_, v)| parse_trophies(&v)) {
                    trophies.insert(app, t);
                }
            }
        });
    }
    keep(dir, epoch, |a| {
        a.access = access;
        a.at = news::now();
        a.games = games;
        a.trophies = trophies;
    })
}

/// Время и достижения для карточки. Нет подтверждённых данных — нет и цифр.
pub fn about(a: &Account, app: u32) -> Value {
    if a.access != Access::Open {
        return Value::Null;
    }
    // Время можно скрыть отдельно, и тогда Steam шлёт нули для всех игр сразу.
    let hidden = !a.games.is_empty() && a.games.iter().all(|g| g.minutes == 0);
    match a.games.iter().find(|g| g.app == app) {
        None => json!({"owned": false}),
        Some(g) => json!({"owned": true, "minutes": if hidden { Value::Null } else { json!(g.minutes) }, "trophies": a.trophies.get(&app)}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_ids_and_links() {
        for (s, want) in [
            ("730", Some(730)),
            (" https://store.steampowered.com/app/1245620/ELDEN_RING/?l=ru ", Some(1245620)),
            ("https://steamcommunity.com/app/570", Some(570)),
            ("0", None),
            ("-5", None),
            ("7 30", None),
            ("99999999999", None),
            ("https://evil.example/app/730", None),
            ("https://store.steampowered.com.evil.example/app/730", None),
            ("steam://run/730", None),
            ("730//-exec x", None),
            ("Portal 2", None),
        ] {
            assert_eq!(app_id(s), want, "{s}");
        }
        assert_eq!(client_link(730), "steam://nav/games/details/730");
    }

    fn answer(state: &str, id: &str, signed: &str) -> String {
        let e = crate::url::encode;
        format!(
            "state={state}&openid.ns=x&openid.mode=id_res&openid.op_endpoint={}&openid.claimed_id={}&openid.identity={}&openid.return_to={}&openid.response_nonce=n&openid.signed={}&openid.sig=a%2Bb%3D",
            e(&openid()), e(id), e(id), e(&format!("{RETURN}?state={state}")), e(signed)
        )
    }

    #[test]
    fn only_a_confirmed_answer_signs_in() {
        const ID: &str = "https://steamcommunity.com/openid/id/76561197960434622";
        const SIGNED: &str = "signed,op_endpoint,claimed_id,identity,return_to,response_nonce,assoc_handle";
        let yes = |b: &str| {
            assert!(b.contains("openid.mode=check_authentication") && b.contains("openid.sig=a%2Bb%3D") && !b.contains("&state="));
            Ok("ns:http://specs.openid.net/auth/2.0\nis_valid:true\n".to_string())
        };
        assert_eq!(verify(&answer("s1", ID, SIGNED), "s1", yes).as_deref(), Ok("76561197960434622"));
        let never = |_: &str| -> Result<String, String> { panic!("до Steam дойти не должно") };
        assert!(verify(&answer("s1", ID, SIGNED), "s2", never).is_err());
        assert!(verify(&answer("", ID, SIGNED), "", never).is_err());
        assert!(verify(&answer("s1", "https://evil.example/openid/id/76561197960434622", SIGNED), "s1", never).is_err());
        assert!(verify(&answer("s1", ID, "op_endpoint,return_to"), "s1", never).is_err());
        assert!(verify(&answer("s1", ID, SIGNED).replace("steamcommunity.com%2Fopenid%2Flogin", "evil.example%2F"), "s1", never).is_err());
        assert_eq!(verify("openid.mode=cancel", "s1", never), Err("вход отменён".into()));
        assert!(verify(&answer("s1", ID, SIGNED), "s1", |_| Ok("is_valid:false\n".into())).is_err());
        let u = format!("{RETURN}?state=1");
        assert_eq!(returned(&u), Some("state=1"));
        assert_eq!(returned("http://vigil.localhost.evil.example/steam-return?state=1"), None);
        assert!(login_url("ab").contains("return_to=http%3A%2F%2Fvigil.localhost%2Fsteam-return%3Fstate%3Dab"));
    }

    #[test]
    fn closed_is_not_zero() {
        assert_eq!(parse_owned(&json!({"response": {}})).0, Access::Closed);
        assert_eq!(parse_owned(&json!({"response": {"game_count": 0}})), (Access::Open, vec![]));
        let (a, g) = parse_owned(&json!({"response": {"game_count": 2, "games": [{"appid": 5, "name": "A", "playtime_forever": 0}, {"appid": 6, "name": "B", "playtime_forever": 90}]}}));
        let mut acc = Account { id: "1".into(), access: a, games: g, ..Account::default() };
        assert_eq!((about(&acc, 5)["minutes"].as_u64(), about(&acc, 6)["minutes"].as_u64(), about(&acc, 7)["owned"].as_bool()), (Some(0), Some(90), Some(false)));
        // Время скрыто: нули у всех, и показывать их как «не играли» нельзя.
        acc.games[0].minutes = 0;
        assert_eq!(about(&acc, 5), json!({"owned": true, "minutes": null, "trophies": null}));
        acc.access = Access::Closed;
        assert_eq!(about(&acc, 5), Value::Null);
        for (v, want) in [
            (json!({"playerstats": {"success": true, "achievements": [{"achieved": 1}, {"achieved": 0}]}}), Some(Trophies::Some { done: 1, all: 2 })),
            (json!({"playerstats": {"success": true, "achievements": [{"achieved": 0}]}}), Some(Trophies::Some { done: 0, all: 1 })),
            (json!({"playerstats": {"success": false, "error": "Profile is not public"}}), Some(Trophies::Closed)),
            (json!({"playerstats": {"success": false, "error": "Requested app has no stats"}}), Some(Trophies::None)),
            (json!({"x": 1}), None),
        ] {
            assert_eq!(parse_trophies(&v), want);
        }
    }

    #[test]
    fn late_answers_after_disconnect_are_dropped() {
        let d = std::env::temp_dir().join(format!("vigil-steam-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        let was = epoch();
        keep(&d, was, |a| a.id = "76561197960434622".into()).unwrap();
        set_key(&d, "0123456789ABCDEF0123456789abcdef").unwrap();
        assert!(set_key(&d, "короткий").is_err());
        assert!(account(&d).is_some() && key(&d).unwrap().is_some());
        std::fs::write(d.join("settings.json"), "{}").unwrap();
        disconnect(&d).unwrap();
        assert!(keep(&d, was, |a| a.id = "76561197960434622".into()).is_err());
        assert!(account(&d).is_none() && key(&d).unwrap().is_none());
        let left: Vec<_> = std::fs::read_dir(&d).unwrap().map(|f| f.unwrap().file_name()).collect();
        assert_eq!(left, ["settings.json"]);
        assert!(sync(&d, &[]).unwrap_err().contains("войдите"));
    }
}
