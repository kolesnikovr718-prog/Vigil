//! Перенос данных из других браузеров. Всё считается на этом компьютере, чужие файлы только читаются: работаем с копией.
//!
//! Переносятся закладки с папками, история с датой последнего посещения и поисковик, если он есть и в Vigil.
//! Cookie, платёжные данные и сеансы не читаются вовсе. Пароли чужой браузер отдаёт только сам, файлом: его разбирает `vault`.
//! Адреса никуда не записываются, кроме данных Vigil.
use crate::config::{Link, Visit};
use crate::marks::{self, Mark};
use crate::patch;
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const MAX_BOOKMARKS: usize = 5000;
pub const MAX_VISITS: usize = 5000;
const DEEP: usize = 20;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Firefox,
    Chromium,
}

#[derive(Debug)]
pub struct Profile {
    /// Имя папки профиля.
    pub id: String,
    pub name: String,
    dir: PathBuf,
}

#[derive(Debug)]
pub struct Source {
    pub id: String,
    pub name: &'static str,
    kind: Kind,
    pub profiles: Vec<Profile>,
}

/// Прочитанное из одного места и сколько записей пришлось пропустить.
#[derive(Debug, Default)]
pub struct Part<T> {
    pub items: Vec<T>,
    /// Не прочитались: повреждены.
    pub bad: usize,
}

/// По каждой выбранной категории: что нашлось или почему не вышло. `None` — категорию не просили.
#[derive(Default, Debug)]
pub struct Found {
    pub bookmarks: Option<Result<Part<Link>, String>>,
    pub history: Option<Result<Part<Visit>, String>>,
    pub search: Option<Result<&'static str, String>>,
}

const FIREFOX: [(&str, &str); 5] = [
    ("Firefox", "Mozilla/Firefox/Profiles"),
    ("LibreWolf", "librewolf/Profiles"),
    ("Waterfox", "Waterfox/Profiles"),
    ("Floorp", "Floorp/Profiles"),
    ("Zen", "zen/Profiles"),
];
const CHROMIUM: [(&str, &str); 6] = [
    ("Chrome", "Google/Chrome/User Data"),
    ("Edge", "Microsoft/Edge/User Data"),
    ("Яндекс Браузер", "Yandex/YandexBrowser/User Data"),
    ("Brave", "BraveSoftware/Brave-Browser/User Data"),
    ("Vivaldi", "Vivaldi/User Data"),
    ("Chromium", "Chromium/User Data"),
];
const OPERA: [(&str, &str); 2] = [("Opera", "Opera Software/Opera Stable"), ("Opera GX", "Opera Software/Opera GX Stable")];

fn changed(p: &Path) -> Option<SystemTime> {
    fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// Папки с профилями, недавние первыми. Профиль узнаётся по любому из файлов.
fn folders(root: &Path, files: &[&str]) -> Vec<PathBuf> {
    let used = |p: &Path| files.iter().filter_map(|f| changed(&p.join(f))).max();
    let inner = fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path());
    let mut v: Vec<(SystemTime, PathBuf)> = std::iter::once(root.to_path_buf()).chain(inner).filter_map(|p| Some((used(&p)?, p))).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    v.into_iter().map(|x| x.1).collect()
}

fn tail(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn sources() -> Vec<Source> {
    let var = |n: &str| std::env::var_os(n).map(PathBuf::from).unwrap_or_default();
    if cfg!(windows) {
        find(&var("APPDATA"), &var("LOCALAPPDATA"))
    } else if cfg!(target_os = "macos") && std::env::var_os("VIGIL_TEST_BROWSERS").is_none() {
        let d = var("HOME").join("Library/Application Support");
        find(&d, &d)
    } else {
        // Для разработки: те же папки внутри одной.
        let d = var("VIGIL_TEST_BROWSERS");
        find(&d, &d)
    }
}

/// Те же браузеры в macOS держат профили под другими именами.
fn place(base: &Path, path: &str) -> PathBuf {
    const MAC: [(&str, &str); 4] = [
        ("Mozilla/Firefox/Profiles", "Firefox/Profiles"),
        ("Microsoft/Edge/User Data", "Microsoft Edge"),
        ("Opera Software/Opera Stable", "com.operasoftware.Opera"),
        ("Opera Software/Opera GX Stable", "com.operasoftware.OperaGX"),
    ];
    let there = MAC.iter().find(|m| path == m.0).map(|m| m.1).unwrap_or(path.trim_end_matches("/User Data"));
    let p = base.join(there);
    if cfg!(target_os = "macos") && p.is_dir() && !base.join(path).is_dir() { p } else { base.join(path) }
}

fn find(roaming: &Path, local: &Path) -> Vec<Source> {
    let mut out: Vec<Source> = vec![];
    let mut add = |name: &'static str, kind, profiles: Vec<Profile>| {
        if !profiles.is_empty() {
            out.push(Source { id: name.to_lowercase().replace(' ', "-"), name, kind, profiles });
        }
    };
    for (name, path) in FIREFOX {
        let mut dirs = folders(&place(roaming, path), &["places.sqlite"]);
        if name == "Firefox" {
            // Firefox из Microsoft Store держит профиль в своей песочнице.
            for e in fs::read_dir(local.join("Packages")).into_iter().flatten().flatten() {
                if e.file_name().to_string_lossy().starts_with("Mozilla.Firefox") {
                    dirs.extend(folders(&e.path().join("LocalCache/Roaming").join(path), &["places.sqlite"]));
                }
            }
        }
        let one = |d: PathBuf| {
            let id = tail(&d);
            // «x1y2.default-release»: случайная часть человеку ничего не говорит.
            Profile { name: id.split_once('.').map_or(id.as_str(), |x| x.1).to_string(), id, dir: d }
        };
        add(name, Kind::Firefox, dirs.into_iter().map(one).collect());
    }
    let chromium = |root: PathBuf| -> Vec<Profile> {
        // Имена, которые человек дал профилям.
        let state: Value = fs::read(root.join("Local State")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        folders(&root, &["History", "Bookmarks"])
            .into_iter()
            .filter(|d| !matches!(tail(d).as_str(), "System Profile" | "Guest Profile" | "Snapshots"))
            .map(|d| {
                let id = tail(&d);
                let name = state["profile"]["info_cache"][&id]["name"].as_str().filter(|n| !n.trim().is_empty()).unwrap_or(&id).to_string();
                Profile { id, name, dir: d }
            })
            .collect()
    };
    for (name, path) in CHROMIUM {
        add(name, Kind::Chromium, chromium(place(local, path)));
    }
    for (name, path) in OPERA {
        let root = place(roaming, path);
        let mut all = chromium(root.clone());
        // Добавочные профили Opera GX лежат отдельно, каждый в своей папке.
        for e in fs::read_dir(root.join("_side_profiles")).into_iter().flatten().flatten() {
            let id = e.file_name().to_string_lossy().into_owned();
            all.extend(chromium(e.path()).into_iter().next().map(|p| Profile { name: format!("Профиль {}", id.chars().take(6).collect::<String>()), id, dir: p.dir }));
        }
        for p in &mut all {
            if matches!(p.name.as_str(), "Default" | "Opera Stable" | "Opera GX Stable") || p.name.starts_with("com.operasoftware.") {
                p.name = "Основной".into();
            }
        }
        add(name, Kind::Chromium, all);
    }
    out
}

/// Какой это браузер по его программе. Номера те же, что у `Source`.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn browser_id(exe: &str) -> Option<&'static str> {
    let p = exe.to_lowercase().replace('/', "\\");
    let file = p.rsplit('\\').next().unwrap_or("");
    Some(match file {
        "chrome.exe" if p.contains("\\chromium\\") => "chromium",
        "chrome.exe" => "chrome",
        "msedge.exe" => "edge",
        "browser.exe" if p.contains("\\yandex") => "яндекс-браузер",
        "brave.exe" => "brave",
        "vivaldi.exe" => "vivaldi",
        "firefox.exe" => "firefox",
        "librewolf.exe" => "librewolf",
        "waterfox.exe" => "waterfox",
        "floorp.exe" => "floorp",
        "zen.exe" => "zen",
        "opera.exe" | "launcher.exe" if p.contains("\\opera gx") => "opera-gx",
        "opera.exe" => "opera",
        "launcher.exe" if p.contains("\\opera") => "opera",
        _ => return None,
    })
}

/// Всё, откуда можно перенести: найденные профили, установленные браузеры без профиля и обе Opera, даже если их здесь нет.
pub fn list(found: &[Source], installed: &[(String, String)]) -> Value {
    let on = |id: &str| installed.iter().any(|b| b.0 == id);
    let mut out: Vec<Value> = found
        .iter()
        .map(|s| {
            let mut v = s.json();
            v["open"] = json!(on(&s.id));
            v
        })
        .collect();
    let names = FIREFOX.iter().chain(&CHROMIUM).chain(&OPERA).map(|x| x.0).chain(["Safari"]);
    for name in names {
        let id = name.to_lowercase().replace(' ', "-");
        if !found.iter().any(|s| s.id == id) && (on(&id) || name.starts_with("Opera")) {
            out.push(json!({"id": id, "name": name, "profiles": [], "open": on(&id)}));
        }
    }
    json!(out)
}

impl Source {
    /// Что лежит в профиле. Наличие файла ещё не значит, что он прочитается.
    pub fn json(&self) -> Value {
        let has = |p: &Profile, files: &[&str]| files.iter().any(|f| p.dir.join(f).is_file());
        let (marks, history, search): (&[&str], &[&str], &[&str]) = match self.kind {
            Kind::Firefox => (&["places.sqlite"], &["places.sqlite"], &["search.json.mozlz4"]),
            Kind::Chromium => (&["Bookmarks", "AccountBookmarks"], &["History"], &["Secure Preferences", "Preferences"]),
        };
        json!({"id": self.id, "name": self.name, "profiles": self.profiles.iter().map(|p| json!({
            "id": p.id, "name": p.name, "bookmarks": has(p, marks), "history": has(p, history), "search": has(p, search),
        })).collect::<Vec<_>>()})
    }
}

fn web(u: &str) -> bool {
    (u.starts_with("https://") || u.starts_with("http://")) && u.len() < 4000
}

fn trouble(name: &str, what: &str, e: &std::io::Error) -> String {
    if e.kind() == std::io::ErrorKind::NotFound {
        format!("в этом профиле {name} нет файла: {what}")
    } else if crate::store::full(e) {
        "на диске не хватает места, чтобы сделать копию данных другого браузера".into()
    } else {
        format!("{name} не даёт прочитать свои данные. Закройте его полностью и нажмите ещё раз")
    }
}

/// Открытый браузер держит базу занятой, поэтому читаем снимок.
fn open(db: &Path, tmp: &Path, name: &str, what: &str) -> Result<Connection, String> {
    let _ = fs::remove_dir_all(tmp);
    fs::create_dir_all(tmp).map_err(|e| trouble(name, what, &e))?;
    let copy = tmp.join("db.sqlite");
    fs::copy(db, &copy).map_err(|e| trouble(name, what, &e))?;
    let mut wal = db.as_os_str().to_owned();
    wal.push("-wal");
    if Path::new(&wal).is_file() {
        fs::copy(&wal, tmp.join("db.sqlite-wal")).map_err(|e| trouble(name, what, &e))?;
    }
    // Чтение и запись: иначе SQLite не сможет учесть свежие записи из журнала. Это наша копия.
    Connection::open_with_flags(&copy, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(|_| format!("не удалось прочитать данные {name}"))
}

/// Читает строки по одной: испорченная пропускается, остальные остаются. Ошибка только при незнакомых таблицах.
fn rows<T>(c: &Connection, sql: &str, mut f: impl FnMut(&rusqlite::Row) -> rusqlite::Result<T>) -> rusqlite::Result<Part<T>> {
    let mut q = c.prepare(sql)?;
    let mut r = q.query([])?;
    let mut out = Part { items: vec![], bad: 0 };
    loop {
        match r.next() {
            Ok(Some(row)) => match f(row) {
                Ok(v) => out.items.push(v),
                Err(_) => out.bad += 1,
            },
            Ok(None) => return Ok(out),
            // Повреждена сама база: дальше читать нечего, но прочитанное верно.
            Err(e) if out.items.is_empty() => return Err(e),
            Err(_) => {
                out.bad += 1;
                return Ok(out);
            }
        }
    }
}

const STRANGE: &str = "данные записаны в незнакомом формате или повреждены";
/// Что посоветовать, когда закладки напрямую не читаются.
const BY_FILE: &str = "Сохраните закладки в том браузере в файл HTML и перенесите их файлом";

/// `want` — выбранные категории: bookmarks, history, search.
pub fn read(s: &Source, p: &Profile, want: &[&str], tmp: &Path) -> Found {
    let wants = |k: &str| want.contains(&k);
    let mut f = Found::default();
    match s.kind {
        Kind::Firefox => {
            if wants("bookmarks") || wants("history") {
                match open(&p.dir.join("places.sqlite"), tmp, s.name, "закладки и история") {
                    Ok(c) => {
                        f.bookmarks = wants("bookmarks").then(|| firefox_bookmarks(&c).map_err(|_| STRANGE.into()));
                        f.history = wants("history").then(|| {
                            let sql = "SELECT IFNULL(title,''), url, last_visit_date / 1000000 FROM moz_places WHERE last_visit_date > 0 AND hidden = 0 ORDER BY last_visit_date DESC";
                            visits(&c, sql).map_err(|_| STRANGE.into())
                        });
                    }
                    Err(e) => {
                        f.bookmarks = wants("bookmarks").then(|| Err(e.clone()));
                        f.history = wants("history").then_some(Err(e));
                    }
                }
            }
            f.search = wants("search").then(|| firefox_search(&p.dir));
        }
        Kind::Chromium => {
            f.bookmarks = wants("bookmarks").then(|| chromium_bookmarks(&p.dir, s.name));
            f.history = wants("history").then(|| {
                let c = open(&p.dir.join("History"), tmp, s.name, "история")?;
                // Время здесь считается в микросекундах от 1601 года.
                let sql = "SELECT IFNULL(title,''), url, last_visit_time / 1000000 - 11644473600 FROM urls WHERE hidden = 0 AND last_visit_time > 0 ORDER BY last_visit_time DESC";
                visits(&c, sql).map_err(|_| STRANGE.into())
            });
            f.search = wants("search").then(|| chromium_search(&p.dir));
        }
    }
    let _ = fs::remove_dir_all(tmp);
    let _ = tmp.parent().map(fs::remove_dir); // общая папка уходит, когда опустела
    if let Some(Err(e)) = &mut f.bookmarks {
        *e = format!("{e}. {BY_FILE}");
    }
    f
}

fn visits(c: &Connection, sql: &str) -> rusqlite::Result<Part<Visit>> {
    // Больше предела не поместится, но с запасом: часть адресов может оказаться служебной.
    rows(c, &format!("{sql} LIMIT {}", MAX_VISITS * 2), |r| Ok(Visit { title: r.get(0)?, url: r.get(1)?, time: r.get(2)? }))
}

fn firefox_bookmarks(c: &Connection) -> rusqlite::Result<Part<Link>> {
    struct Dir {
        up: i64,
        title: String,
        guid: String,
    }
    let dirs: HashMap<i64, Dir> = rows(c, "SELECT id, parent, IFNULL(title,''), IFNULL(guid,'') FROM moz_bookmarks WHERE type = 2", |r| {
        Ok((r.get(0)?, Dir { up: r.get(1)?, title: r.get(2)?, guid: r.get(3)? }))
    })?
    .items
    .into_iter()
    .collect();
    // Путь папки или None, если это метки: они повторяют те же адреса без названий.
    let path = |mut id: i64| -> Option<Vec<String>> {
        let mut v = vec![];
        for _ in 0..DEEP {
            let Some(d) = dirs.get(&id) else { break };
            match d.guid.as_str() {
                "tags________" => return None,
                "root________" | "toolbar_____" => break,
                "menu________" => v.push("Меню закладок".to_string()),
                "unfiled_____" => v.push("Другие закладки".into()),
                "mobile______" => v.push("Мобильные закладки".into()),
                _ => v.push(d.title.clone()),
            }
            id = d.up;
        }
        v.reverse();
        Some(v)
    };
    let raw = rows(
        c,
        "SELECT IFNULL(b.title,''), p.url, b.parent FROM moz_bookmarks b JOIN moz_places p ON b.fk = p.id WHERE b.type = 1
         ORDER BY b.parent <> IFNULL((SELECT id FROM moz_bookmarks WHERE guid = 'toolbar_____'), -1), b.parent, b.position",
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?)),
    )?;
    let items = raw.items.into_iter().filter_map(|(title, url, up)| Some(Link { title, url, folder: path(up)? })).collect();
    Ok(Part { items, bad: raw.bad })
}

fn chromium_bookmarks(dir: &Path, name: &str) -> Result<Part<Link>, String> {
    let mut out = Part::default();
    let mut found = false;
    // Второй файл появляется, когда закладки хранятся в аккаунте Google.
    for file in ["Bookmarks", "AccountBookmarks"] {
        let raw = match fs::read(dir.join(file)) {
            Ok(r) => r,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(trouble(name, "закладки", &e)),
        };
        let v: Value = serde_json::from_slice(&raw).map_err(|_| STRANGE)?;
        let roots = v["roots"].as_object().ok_or(STRANGE)?;
        found = true;
        for (key, label) in [("bookmark_bar", ""), ("other", "Другие закладки"), ("synced", "Мобильные закладки"), ("custom_root", "Другие закладки")] {
            let Some(root) = roots.get(key) else { continue };
            let mut path = if label.is_empty() { vec![] } else { vec![label.to_string()] };
            // У Opera корень устроен глубже: внутри лежат обычные папки без пометки «папка».
            for x in root["children"].as_array().into_iter().flatten().chain(root.as_object().into_iter().flatten().filter(|(k, _)| key == "custom_root" && *k != "children").map(|x| x.1)) {
                walk(x, &mut path, &mut out);
            }
        }
    }
    if found { Ok(out) } else { Err(format!("в этом профиле {name} нет закладок")) }
}

fn walk(v: &Value, path: &mut Vec<String>, out: &mut Part<Link>) {
    match (v["type"].as_str(), v["url"].as_str()) {
        (Some("url"), Some(u)) => out.items.push(Link { title: v["name"].as_str().unwrap_or_default().into(), url: u.into(), folder: path.clone() }),
        (Some("folder"), _) if path.len() < DEEP => {
            path.push(v["name"].as_str().unwrap_or_default().into());
            for x in v["children"].as_array().into_iter().flatten() {
                walk(x, path, out);
            }
            path.pop();
        }
        // Служебные поля корня, а не записи.
        _ if !v.is_object() || v["type"].is_null() && v["url"].is_null() => {}
        _ => out.bad += 1,
    }
}

// ---------- поисковик ----------

/// Поисковик Vigil, который соответствует адресу или имени чужого.
fn engine(s: &str) -> Option<&'static str> {
    let s = s.to_lowercase();
    let host = s.split_once("://").map_or(s.as_str(), |x| x.1).split(['/', '?', '@']).next().unwrap_or("").to_string();
    let host = host.trim_start_matches("www.");
    if host.starts_with("google") || s.contains("{google:baseurl}") {
        Some("google")
    } else if host.starts_with("yandex") || host == "ya.ru" {
        Some("yandex")
    } else if host.starts_with("duckduckgo") || host == "ddg" {
        Some("duckduckgo")
    } else if host.starts_with("bing") {
        Some("bing")
    } else {
        None
    }
}

fn picked(name: &str, by: &str) -> Result<&'static str, String> {
    engine(by).ok_or_else(|| format!("выбран «{}», а в Vigil есть только Google, Яндекс, DuckDuckGo и Bing", name.chars().take(60).collect::<String>()))
}

const SILENT: &str = "поисковик не менялся, а какой он, браузер не записывает";

fn chromium_search(dir: &Path) -> Result<&'static str, String> {
    let mut seen = false;
    for file in ["Secure Preferences", "Preferences"] {
        let Ok(raw) = fs::read(dir.join(file)) else { continue };
        let Ok(v) = serde_json::from_slice::<Value>(&raw) else { continue };
        seen = true;
        let t = &v["default_search_provider_data"]["template_url_data"];
        if let Some(u) = t["url"].as_str() {
            return picked(t["short_name"].as_str().unwrap_or(u), u);
        }
    }
    Err(if seen { SILENT } else { "настройки этого профиля не читаются" }.into())
}

fn firefox_search(dir: &Path) -> Result<&'static str, String> {
    let raw = fs::read(dir.join("search.json.mozlz4")).map_err(|_| "в этом профиле нет настроек поиска")?;
    let v: Value = raw
        .strip_prefix(b"mozLz40\0")
        .and_then(|r| {
            let n = u32::from_le_bytes(r.get(..4)?.try_into().ok()?) as usize;
            unlz4(&r[4..], n)
        })
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or("настройки поиска записаны в незнакомом формате")?;
    let m = &v["metaData"];
    let id = [&m["defaultEngineId"], &m["current"], &m["appDefaultEngineId"], &m["appDefaultEngine"]].into_iter().find_map(|x| x.as_str().filter(|s| !s.is_empty())).ok_or(SILENT)?;
    let name = v["engines"].as_array().into_iter().flatten().find(|e| e["id"] == id).and_then(|e| e["_name"].as_str()).unwrap_or(id);
    engine(id).map_or_else(|| picked(name, name), Ok)
}

/// Распаковка одного блока LZ4. Любая несообразность даёт None.
fn unlz4(b: &[u8], size: usize) -> Option<Vec<u8>> {
    if size > 64 << 20 {
        return None;
    }
    let mut out: Vec<u8> = Vec::with_capacity(size);
    let mut i = 0;
    let more = |i: &mut usize, mut n: usize| -> Option<usize> {
        if n == 15 {
            loop {
                let x = *b.get(*i)?;
                *i += 1;
                n += x as usize;
                if x != 255 {
                    break;
                }
            }
        }
        Some(n)
    };
    while i < b.len() {
        let t = b[i];
        i += 1;
        let n = more(&mut i, (t >> 4) as usize)?;
        out.extend_from_slice(b.get(i..i.checked_add(n)?)?);
        i += n;
        if i == b.len() {
            break;
        }
        let back = u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?]) as usize;
        i += 2;
        let n = more(&mut i, (t & 15) as usize)? + 4;
        if back == 0 || back > out.len() || out.len() + n > size {
            return None;
        }
        for _ in 0..n {
            out.push(out[out.len() - back]);
        }
    }
    (out.len() == size).then_some(out)
}

// ---------- файл HTML ----------

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let low = tag.to_ascii_lowercase();
    let mut from = 0;
    loop {
        let i = from + low[from..].find(name)?;
        from = i + name.len();
        let rest = tag[from..].trim_start();
        if !low[..i].ends_with(|c: char| c.is_whitespace()) || !rest.starts_with('=') {
            continue;
        }
        let v = rest[1..].trim_start();
        return match v.chars().next() {
            Some(q @ ('"' | '\'')) => v[1..].split(q).next(),
            _ => v.split(|c: char| c.is_whitespace()).next(),
        };
    }
}

fn text(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    // Числовые обозначения вроде &#1055; или &#x41f;, которых не знает общий разбор.
    while let Some(i) = rest.find("&#") {
        out.push_str(&rest[..i]);
        let code = rest[i + 2..].split_once(';').filter(|c| c.0.len() < 8).and_then(|(c, after)| {
            let n = c.strip_prefix(['x', 'X']).map_or_else(|| c.parse().ok(), |h| u32::from_str_radix(h, 16).ok())?;
            Some((char::from_u32(n)?, after))
        });
        match code {
            Some((c, after)) => {
                out.push(c);
                rest = after;
            }
            None => {
                out.push_str("&#");
                rest = &rest[i + 2..];
            }
        }
    }
    out.push_str(rest);
    patch::decode(&out).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Файл закладок, который умеют сохранять все браузеры. Папки сохраняются, панель закладок попадает наверх.
pub fn html(s: &str) -> Result<Part<Link>, String> {
    let low = s.to_ascii_lowercase();
    if !low.contains("<dl") || !low.contains("<a ") {
        return Err("это не файл закладок. В другом браузере откройте диспетчер закладок и выберите «Экспорт» в HTML".into());
    }
    let mut out = Part::default();
    // None — уровень без имени: сам файл или панель закладок.
    let (mut stack, mut next): (Vec<Option<String>>, Option<Option<String>>) = (vec![], None);
    let mut at = 0;
    while let Some(i) = low[at..].find('<').map(|i| i + at) {
        // Кавычки в адресе могут содержать «>».
        let mut quote = None;
        let end = s[i..].char_indices().find(|(_, c)| {
            match (quote, c) {
                (None, '"' | '\'') => quote = Some(*c),
                (Some(q), c) if q == *c => quote = None,
                (None, '>') => return true,
                _ => {}
            }
            false
        });
        let Some(end) = end.map(|e| i + e.0) else { break };
        let tag = &s[i + 1..end];
        let name = tag.split(|c: char| c.is_whitespace()).next().unwrap_or("").to_ascii_lowercase();
        at = end + 1;
        match name.as_str() {
            "h3" => {
                let close = low[at..].find("</h3").map_or(at, |c| at + c);
                let bar = attr(tag, "personal_toolbar_folder").is_some_and(|v| v.eq_ignore_ascii_case("true"));
                next = Some((!bar).then(|| text(&s[at..close])));
                at = close;
            }
            "dl" => stack.push(next.take().unwrap_or(None)),
            "/dl" => {
                stack.pop();
            }
            "a" => {
                let close = low[at..].find("</a").map(|c| at + c);
                match (attr(tag, "href"), close) {
                    (Some(u), Some(close)) => {
                        out.items.push(Link { title: text(&s[at..close]), url: text(u), folder: stack.iter().flatten().take(DEEP).cloned().collect() });
                        at = close;
                    }
                    _ => out.bad += 1,
                }
            }
            _ => {}
        }
    }
    Ok(out)
}

// ---------- сложение ----------

/// Добавляет найденное к своему и рассказывает, что вышло. Своё остаётся на месте и никогда не вытесняется.
pub fn merge(f: Found, now: i64, bookmarks: &mut Vec<Mark>, history: &mut Vec<Visit>, search: &mut String) -> Value {
    let mut out = serde_json::Map::new();
    if let Some(r) = f.bookmarks {
        let v = r.map(|p| {
            let have: HashSet<String> = bookmarks.iter().filter(|b| !b.is_folder()).map(|b| b.url.clone()).collect();
            let (mut added, mut had, mut odd, mut over) = (0, 0, 0, 0);
            // Один адрес может лежать в двух папках источника: это его строение, а не повтор.
            let mut seen: HashSet<(String, Vec<String>)> = HashSet::new();
            let mut new = vec![];
            for mut b in p.items {
                if !web(&b.url) {
                    odd += 1;
                    continue;
                }
                b.title = b.title.trim().chars().take(200).collect();
                if b.title.is_empty() {
                    b.title = b.url.clone();
                }
                for x in &mut b.folder {
                    *x = x.trim().chars().take(100).collect();
                    if x.is_empty() {
                        *x = "Без названия".into();
                    }
                }
                if have.contains(&b.url) || !seen.insert((b.url.clone(), b.folder.clone())) {
                    had += 1;
                } else if have.len() + new.len() >= MAX_BOOKMARKS {
                    over += 1;
                } else {
                    new.push(b);
                    added += 1;
                }
            }
            marks::append(bookmarks, new, |_, _, _| marks::new_id());
            json!({"added": added, "had": had, "odd": odd, "over": over, "bad": p.bad})
        });
        out.insert("bookmarks".into(), v.unwrap_or_else(|e| json!({"error": e})));
    }
    if let Some(r) = f.history {
        let v = r.map(|p| {
            let mut have: HashSet<String> = history.iter().map(|h| h.url.clone()).collect();
            let (mut added, mut had, mut odd, mut over) = (0, 0, 0, 0);
            let mut new = p.items;
            new.sort_by_key(|v| std::cmp::Reverse(v.time));
            for mut v in new {
                if !web(&v.url) {
                    odd += 1;
                } else if have.contains(&v.url) {
                    had += 1;
                } else if history.len() >= MAX_VISITS {
                    over += 1;
                } else {
                    v.title = v.title.chars().take(200).collect();
                    // Часы другого компьютера могли спешить.
                    v.time = v.time.clamp(0, now);
                    have.insert(v.url.clone());
                    history.push(v);
                    added += 1;
                }
            }
            history.sort_by_key(|h| std::cmp::Reverse(h.time));
            json!({"added": added, "had": had, "odd": odd, "over": over, "bad": p.bad})
        });
        out.insert("history".into(), v.unwrap_or_else(|e| json!({"error": e})));
    }
    if let Some(r) = f.search {
        let v = r.map(|e| {
            let same = search == e;
            *search = e.into();
            json!({"value": e, "same": same})
        });
        out.insert("search".into(), v.unwrap_or_else(|e| json!({"error": e})));
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opera_is_found_in_every_layout_and_offered_even_without_a_profile() {
        let d = dir();
        let put = |p: &str| {
            fs::create_dir_all(d.join(p)).unwrap();
            fs::write(d.join(p).join("Bookmarks"), r#"{"roots":{}}"#).unwrap();
        };
        put("Opera Software/Opera Stable/Default");
        put("Opera Software/Opera GX Stable");
        put("Opera Software/Opera GX Stable/_side_profiles/1a2b3c4d5e/Default");
        let all = find(&d, &d);
        let names = |id: &str| all.iter().find(|s| s.id == id).unwrap().profiles.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        assert_eq!((names("opera"), names("opera-gx")), (vec!["Основной".to_string()], vec!["Основной".into(), "Профиль 1a2b3c".into()]));
        let v = list(&[], &[("chrome".into(), "c".into()), ("opera-gx".into(), "o".into())]);
        let ids: Vec<(&str, bool)> = v.as_array().unwrap().iter().map(|x| (x["id"].as_str().unwrap(), x["open"] == true)).collect();
        assert_eq!(ids, [("chrome", true), ("opera", false), ("opera-gx", true)]);
        for (exe, id) in [(r"C:\Users\A\AppData\Local\Programs\Opera GX\opera.exe", "opera-gx"), (r"C:\Program Files\Opera\launcher.exe", "opera"), (r"C:\Program Files\Google\Chrome\Application\chrome.exe", "chrome"), (r"C:\X\Yandex\YandexBrowser\Application\browser.exe", "яндекс-браузер")] {
            assert_eq!(browser_id(exe), Some(id));
        }
        assert!(browser_id(r"C:\Vigil\Vigil.exe").is_none());
    }

    fn dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("vigil-imp-{}", crate::random_u64()));
        fs::create_dir_all(&d).unwrap();
        d
    }
    fn paths(p: &Part<Link>) -> Vec<String> {
        p.items.iter().map(|b| format!("{}|{}", b.folder.join("/"), b.title)).collect()
    }
    const ALL: [&str; 3] = ["bookmarks", "history", "search"];

    /// Сжатие без сжатия: один кусок как есть.
    fn mozlz4(json: &str) -> Vec<u8> {
        let mut v = b"mozLz40\0".to_vec();
        v.extend((json.len() as u32).to_le_bytes());
        let mut n = json.len();
        v.push(if n < 15 { (n as u8) << 4 } else { 0xf0 });
        if n >= 15 {
            n -= 15;
            while n >= 255 {
                v.push(255);
                n -= 255;
            }
            v.push(n as u8);
        }
        v.extend(json.as_bytes());
        v
    }

    fn firefox(p: &Path) -> Connection {
        fs::create_dir_all(p).unwrap();
        // Соединение не закрываем: журнал остаётся на диске, как у запущенного Firefox.
        let c = Connection::open(p.join("places.sqlite")).unwrap();
        c.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE moz_places(id INTEGER PRIMARY KEY, url, title, hidden INT DEFAULT 0, last_visit_date INT);
             CREATE TABLE moz_bookmarks(id INTEGER PRIMARY KEY, type INT, fk INT, parent INT, position INT, title, guid TEXT);
             INSERT INTO moz_places VALUES(1,'https://a.example/','A',0,1798600000000000),(2,'https://b.example/',NULL,0,NULL),
               (3,'place:sort=8','x',0,NULL),(4,'https://hidden.example/','h',1,1798600000000000),(5,x'ff00','битая',0,1798600000000001);
             INSERT INTO moz_bookmarks VALUES(1,2,NULL,0,0,'','root________'),(2,2,NULL,1,0,'menu','menu________'),
               (3,2,NULL,1,1,'toolbar','toolbar_____'),(4,2,NULL,1,2,'tags','tags________'),(5,2,NULL,4,0,'игры','t1'),
               (6,1,1,2,0,'Моя А','b1'),(7,1,2,3,0,'Моя Б','b2'),(8,1,1,5,0,NULL,'b3'),(9,1,3,2,1,'умная','b4'),
               (10,2,NULL,3,1,'Гайды','f1'),(11,2,NULL,10,0,'CS','f2'),(12,1,1,11,0,'Глубоко','b5');",
        )
        .unwrap();
        c
    }

    #[test]
    fn takes_firefox_even_while_it_runs() {
        let d = dir();
        let c = firefox(&d.join("Mozilla/Firefox/Profiles/x1.default-release"));
        let c2 = firefox(&d.join("Mozilla/Firefox/Profiles/y2.Работа"));
        let p = d.join("Mozilla/Firefox/Profiles/x1.default-release");
        fs::write(p.join("search.json.mozlz4"), mozlz4(r#"{"version":10,"engines":[{"id":"ddg@search.mozilla.orgdefault","_name":"DuckDuckGo"}],"metaData":{"defaultEngineId":"ddg@search.mozilla.orgdefault"}}"#)).unwrap();
        let before = fs::read(p.join("places.sqlite")).unwrap();
        let s = find(&d, &d);
        assert_eq!((s.len(), s[0].name, s[0].profiles.len()), (1, "Firefox", 2));
        let mut names: Vec<_> = s[0].profiles.iter().map(|p| p.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!(names, ["default-release", "Работа"]);
        let prof = s[0].profiles.iter().find(|p| p.name == "default-release").unwrap();
        let f = read(&s[0], prof, &ALL, &d.join("tmp"));
        let b = f.bookmarks.unwrap().unwrap();
        assert_eq!(paths(&b), ["|Моя Б", "Меню закладок|Моя А", "Меню закладок|умная", "Гайды/CS|Глубоко"]);
        // Одна строка с испорченным адресом не мешает остальным.
        let h = f.history.unwrap().unwrap();
        assert_eq!((h.items.len(), h.bad, h.items[0].url.as_str(), h.items[0].time), (1, 1, "https://a.example/", 1798600000));
        assert_eq!(f.search, Some(Ok("duckduckgo")));
        // Чужой файл не изменился, наша копия удалена.
        assert_eq!(fs::read(p.join("places.sqlite")).unwrap(), before);
        assert!(!d.join("tmp").exists());
        // Что не просили, то не читается.
        let f = read(&s[0], prof, &["search"], &d.join("tmp"));
        assert!(f.bookmarks.is_none() && f.history.is_none());
        drop((c, c2));
    }

    fn chrome(p: &Path) {
        fs::create_dir_all(p).unwrap();
        let c = Connection::open(p.join("History")).unwrap();
        c.execute_batch(
            "CREATE TABLE urls(id INTEGER PRIMARY KEY, url TEXT, title TEXT, last_visit_time INT, hidden INT);
             INSERT INTO urls VALUES(1,'https://a.example/','A',13443073600000000,0),(2,'chrome://settings','S',13443073600000000,0);",
        )
        .unwrap();
        fs::write(p.join("Bookmarks"), r#"{"roots":{"bookmark_bar":{"type":"folder","name":"Bar","children":[{"type":"url","name":"Раз","url":"https://1.example/"},
            {"type":"folder","name":"Игры","children":[{"type":"url","name":"JS","url":"javascript:alert(1)"},{"type":"url","name":"Два","url":"https://2.example/"},{"type":"url","name":"битая"}]}]},
            "other":{"type":"folder","name":"Other","children":[{"type":"url","name":"Раз ещё","url":"https://1.example/"}]}},"version":1}"#).unwrap();
        fs::write(p.join("Preferences"), r#"{"default_search_provider_data":{"template_url_data":{"short_name":"Яндекс","url":"https://yandex.ru/search/?text={searchTerms}"}}}"#).unwrap();
    }

    #[test]
    fn takes_chromium_profiles_with_their_names() {
        let d = dir();
        let root = d.join("Google/Chrome/User Data");
        chrome(&root.join("Default"));
        chrome(&root.join("Profile 3"));
        fs::create_dir_all(root.join("System Profile")).unwrap();
        fs::write(root.join("System Profile/History"), "x").unwrap();
        fs::write(root.join("Local State"), r#"{"profile":{"info_cache":{"Default":{"name":"Маша"},"Profile 3":{"name":"Стрим"}}}}"#).unwrap();
        let s = find(&d, &d);
        let mut names: Vec<_> = s[0].profiles.iter().map(|p| p.name.as_str()).collect();
        names.sort_unstable();
        assert_eq!((s[0].id.as_str(), names), ("chrome", vec!["Маша", "Стрим"]));
        let f = read(&s[0], &s[0].profiles[0], &ALL, &d.join("tmp"));
        let b = f.bookmarks.unwrap().unwrap();
        assert_eq!((paths(&b), b.bad), (vec!["|Раз".to_string(), "Игры|JS".into(), "Игры|Два".into(), "Другие закладки|Раз ещё".into()], 1));
        assert_eq!(f.history.unwrap().unwrap().items.iter().map(|v| v.time).collect::<Vec<_>>(), [1798600000, 1798600000]);
        assert_eq!(f.search, Some(Ok("yandex")));
    }

    #[test]
    fn one_broken_part_does_not_stop_the_others() {
        let d = dir();
        let p = d.join("Microsoft/Edge/User Data/Default");
        chrome(&p);
        fs::write(p.join("Bookmarks"), "{обрыв").unwrap();
        fs::write(p.join("Preferences"), "{}").unwrap();
        let s = find(&d, &d);
        let f = read(&s[0], &s[0].profiles[0], &ALL, &d.join("tmp"));
        let (mut b, mut h, mut e) = (vec![], vec![], "google".to_string());
        let r = merge(f, 1798700000, &mut b, &mut h, &mut e);
        assert!(r["bookmarks"]["error"].as_str().unwrap().contains("HTML"));
        assert_eq!((r["history"]["added"].as_u64(), r["history"]["odd"].as_u64()), (Some(1), Some(1)));
        assert!(r["search"]["error"].is_string() && e == "google");
        // Чужая база вовсе не база.
        fs::write(p.join("History"), "not a database at all, just text that is long enough to be read").unwrap();
        assert!(read(&s[0], &s[0].profiles[0], &["history"], &d.join("tmp")).history.unwrap().is_err());
        fs::remove_file(p.join("History")).unwrap();
        assert!(read(&s[0], &s[0].profiles[0], &["history"], &d.join("tmp")).history.unwrap().unwrap_err().contains("нет файла"));
    }

    const FILE: &str = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8"><TITLE>Bookmarks</TITLE><H1>Bookmarks</H1>
<DL><p>
    <DT><H3 ADD_DATE="1" PERSONAL_TOOLBAR_FOLDER="true">Панель</H3>
    <DL><p>
        <DT><A HREF="https://a.example/?x=1&amp;y=2" ADD_DATE="1700000000" ICON="data:image/png;base64,iVBO=">A &amp; &#1041;</A>
        <DT><H3>Игры &lt;3</H3>
        <DL><p>
            <DT><H3>CS / Dota</H3>
            <DL><p><DT><A HREF='https://b.example/'>Б > В</A></DL><p>
            <DT><A HREF="javascript:void(0)">js</A>
        </DL><p>
    </DL><p>
    <DT><H3>Пустая</H3>
    <DL><p></DL><p>
    <DT><A TITLE="href=x" HREF=https://c.example/>В</A>
    <DT><A>без адреса</A>
</DL>"#;

    #[test]
    fn html_file_keeps_folders() {
        let p = html(FILE).unwrap();
        assert_eq!(paths(&p), ["|A & Б", "Игры <3/CS / Dota|Б > В", "Игры <3|js", "|В"]);
        assert_eq!((p.items[0].url.as_str(), p.items[3].url.as_str(), p.bad), ("https://a.example/?x=1&y=2", "https://c.example/", 1));
        assert!(html("<html><body>Привет</body></html>").is_err());
        // Обрезанный файл отдаёт то, что успело сохраниться.
        for i in (0..FILE.len()).filter(|i| FILE.is_char_boundary(*i)) {
            let _ = html(&FILE[..i]);
        }
    }

    #[test]
    fn repeated_import_adds_nothing_and_loses_nothing() {
        let l = |u: &str| Link { title: "своя".into(), url: u.into(), folder: vec!["Моё".into()] };
        let v = |u: &str, time| Visit { title: "t".into(), url: u.into(), time };
        let mut b = vec![];
        marks::append(&mut b, vec![l("https://c.example/")], marks::steady());
        let (mut h, mut s) = (vec![v("https://a/", 100)], "bing".to_string());
        let f = || Found {
            bookmarks: Some(html(FILE)),
            history: Some(Ok(Part { items: vec![v("https://a/", 5), v("https://b/", 200), v("https://будущее/", 9_000)], bad: 2 })),
            search: Some(Ok("google")),
        };
        let r = merge(f(), 1000, &mut b, &mut h, &mut s);
        assert_eq!(r["bookmarks"], json!({"added": 2, "had": 1, "odd": 1, "over": 0, "bad": 1}));
        assert_eq!(r["history"], json!({"added": 2, "had": 1, "odd": 0, "over": 0, "bad": 2}));
        assert_eq!((b[0].title.as_str(), b[1].title.as_str(), s.as_str()), ("Моё", "своя", "google"));
        assert_eq!(h.iter().map(|x| x.time).collect::<Vec<_>>(), [1000, 200, 100]);
        let (b1, h1) = (json!(b), json!(h));
        let r = merge(f(), 1000, &mut b, &mut h, &mut s);
        assert_eq!((r["bookmarks"]["added"].as_u64(), r["bookmarks"]["had"].as_u64(), r["history"]["added"].as_u64()), (Some(0), Some(3), Some(0)));
        assert_eq!((json!(b), json!(h)), (b1, h1));
    }

    #[test]
    fn full_lists_never_push_out_own_records() {
        let mut h: Vec<Visit> = (0..MAX_VISITS as i64 - 1).map(|i| Visit { title: String::new(), url: format!("https://own/{i}"), time: i }).collect();
        let new = (0..10).map(|i| Visit { title: String::new(), url: format!("https://new/{i}"), time: 1_000_000 + i }).collect();
        let r = merge(Found { history: Some(Ok(Part { items: new, bad: 0 })), ..Found::default() }, 2_000_000, &mut vec![], &mut h, &mut String::new());
        assert_eq!((r["history"]["added"].as_u64(), r["history"]["over"].as_u64(), h.len()), (Some(1), Some(9), MAX_VISITS));
        assert_eq!(h[0].url, "https://new/9");
        assert_eq!(h.iter().filter(|v| v.url.starts_with("https://own/")).count(), MAX_VISITS - 1);
    }

    #[test]
    fn lz4_and_engines() {
        // «abcabcabcabc»: буквы и ссылка назад на них же.
        assert_eq!(unlz4(&[0x35, b'a', b'b', b'c', 3, 0], 12).as_deref(), Some(&b"abcabcabcabc"[..]));
        for bad in [&[0x35, b'a'][..], &[0x35, b'a', b'b', b'c', 9, 0], &[0xf0], &[0x35, b'a', b'b', b'c', 0, 0]] {
            assert_eq!(unlz4(bad, 12), None);
        }
        for (s, want) in [
            ("{google:baseURL}search?q=%s", Some("google")),
            ("https://www.google.com/search?q=%s", Some("google")),
            ("google@search.mozilla.orgdefault", Some("google")),
            ("https://ya.ru/search?text=x", Some("yandex")),
            ("https://www.bing.com/search", Some("bing")),
            ("https://evil.example/?u=https://google.com", None),
            ("Ecosia", None),
        ] {
            assert_eq!(engine(s), want, "{s}");
        }
    }
}
