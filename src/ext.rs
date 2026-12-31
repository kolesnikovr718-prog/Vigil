//! Расширения: разбор манифеста, папки и список. С движком работает `platform`, а решения принимает `App`.
//!
//! WebView2 запускает расширение прямо из его папки и снимает его, если файлы изменились. Поэтому Vigil держит
//! свою копию в `extensions` и меняет её только при обновлении, целиком и с возможностью вернуть прежнюю.
use crate::config::write_atomic;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

const LIST: &str = "extensions.json";
const FILES: usize = 6000;
const BYTES: u64 = 300 << 20;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ext {
    /// Папка внутри `extensions`. Она же имя записи: меняться не может, от неё зависит номер у движка.
    pub dir: String,
    /// Номер, который дал движок; пусто — ещё не установлено.
    pub id: String,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    /// Разрешения, на которые согласился человек.
    pub agreed: Vec<String>,
    pub error: String,
}

/// Что расширение рассказывает о себе и чего просит.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub name: String,
    pub version: String,
    pub about: String,
    pub format: u64,
    pub api: Vec<String>,
    pub sites: Vec<String>,
    /// Может попросить позже.
    pub later: Vec<String>,
    pub notes: Vec<String>,
}

// ---------- манифест ----------

/// Chromium допускает в манифесте комментарии `//`.
fn plain(s: &str) -> String {
    let s = s.trim_start_matches('\u{feff}');
    let (mut out, mut text, mut it) = (String::with_capacity(s.len()), false, s.chars().peekable());
    while let Some(c) = it.next() {
        match c {
            '\\' if text => {
                out.push(c);
                out.extend(it.next());
                continue;
            }
            '"' => text = !text,
            '/' if !text && it.peek() == Some(&'/') => {
                while it.peek().is_some_and(|c| *c != '\n') {
                    it.next();
                }
                continue;
            }
            _ => {}
        }
        out.push(c);
    }
    out
}

fn json_file(p: &Path) -> Result<Value, String> {
    let size = std::fs::metadata(p).map_err(|_| String::new())?.len();
    if size > 4 << 20 {
        return Err("слишком большой".into());
    }
    let raw = std::fs::read(p).map_err(|e| e.to_string())?;
    serde_json::from_str(&plain(&String::from_utf8_lossy(&raw))).map_err(|e| format!("ошибка в строке {}", e.line()))
}

/// Название и описание бывают ссылкой на перевод: `__MSG_имя__`.
fn local(dir: &Path, m: &Value, s: &str) -> String {
    let Some(key) = s.strip_prefix("__MSG_").and_then(|k| k.strip_suffix("__")) else { return s.into() };
    let own = m["default_locale"].as_str().filter(|l| l.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).unwrap_or("en");
    for lang in ["ru", own, "en"] {
        let Ok(v) = json_file(&dir.join("_locales").join(lang).join("messages.json")) else { continue };
        let hit = v.as_object().into_iter().flatten().find(|(k, _)| k.eq_ignore_ascii_case(key)).and_then(|(_, v)| v["message"].as_str());
        if let Some(t) = hit {
            return t.into();
        }
    }
    String::new()
}

fn list(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).map(|s| s.chars().take(200).collect()).collect()
}

fn is_site(s: &str) -> bool {
    s == "<all_urls>" || s.contains("://")
}

pub fn everywhere(s: &str) -> bool {
    let host = s.split_once("://").map(|x| x.1.split('/').next().unwrap_or(""));
    s == "<all_urls>" || matches!(host, Some("*" | "*.*" | "*:*"))
}

/// Читает расширение. `engine` — старшая часть версии движка, 0 — неизвестна.
pub fn read(dir: &Path, engine: u32) -> Result<Card, String> {
    if !dir.is_dir() {
        return Err("папка расширения не найдена".into());
    }
    let m = json_file(&dir.join("manifest.json")).map_err(|e| match e.as_str() {
        "" => {
            let inner = std::fs::read_dir(dir).ok().into_iter().flatten().flatten().find(|e| e.path().join("manifest.json").is_file());
            match inner {
                Some(e) => format!("в этой папке нет manifest.json. Похоже, нужна папка «{}» внутри неё", e.file_name().to_string_lossy()),
                None => "в этой папке нет manifest.json. Выберите распакованную папку расширения; файлы .crx и .zip сначала распакуйте".into(),
            }
        }
        e => format!("manifest.json повреждён: {e}"),
    })?;
    if !m.is_object() {
        return Err("manifest.json повреждён: это не описание расширения".into());
    }
    let format = m["manifest_version"].as_u64().unwrap_or(0);
    let (name, version) = (m["name"].as_str().unwrap_or("").trim(), m["version"].as_str().unwrap_or("").trim());
    if name.is_empty() || version.is_empty() {
        return Err("manifest.json повреждён: нет названия или версии".into());
    }
    if !version.split('.').all(|p| p.parse::<u32>().is_ok_and(|n| n <= 65535)) || version.split('.').count() > 4 {
        return Err("manifest.json повреждён: версия записана неверно".into());
    }
    if !m["theme"].is_null() || !m["app"].is_null() {
        return Err("это тема или приложение, а не расширение. Vigil их не поддерживает".into());
    }
    if !matches!(format, 2 | 3) {
        return Err(format!("формат расширения {format} движок не поддерживает, нужен Manifest V3"));
    }
    let back = &m["background"];
    if format == 3 && back["service_worker"].is_null() && !back["scripts"].is_null() {
        return Err("это сборка для Firefox. Возьмите версию для Chrome или Edge".into());
    }
    if let Some(need) = m["minimum_chrome_version"].as_str().and_then(|v| v.split('.').next()?.parse::<u32>().ok()).filter(|n| engine > 0 && *n > engine) {
        return Err(format!("расширению нужен движок версии {need}, а установлен {engine}. Обновите Windows или Microsoft Edge WebView2 Runtime"));
    }
    let odd = std::fs::read_dir(dir).ok().into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).find(|n| n.starts_with('_') && !matches!(n.as_str(), "_locales" | "_metadata" | "_platform_specific"));
    if let Some(n) = odd {
        return Err(format!("движок не принимает файлы с именем на подчёркивание: {n}"));
    }
    let mut api = BTreeSet::new();
    let mut sites = BTreeSet::new();
    for p in list(&m["permissions"]).into_iter().chain(list(&m["host_permissions"])) {
        if is_site(&p) { sites.insert(p) } else { api.insert(p) };
    }
    for s in m["content_scripts"].as_array().into_iter().flatten() {
        sites.extend(list(&s["matches"]));
    }
    if !m["devtools_page"].is_null() {
        api.insert("devtools".into());
    }
    let later: BTreeSet<String> = list(&m["optional_permissions"]).into_iter().chain(list(&m["optional_host_permissions"])).filter(|p| !api.contains(p) && !sites.contains(p)).collect();
    let mut notes = vec![];
    if format == 2 {
        notes.push("Старый формат Manifest V2. Microsoft отключает его в Edge, поэтому движок может отказать в установке или выключить расширение позже.".into());
    }
    if ["action", "browser_action", "page_action", "side_panel", "omnibox", "commands", "chrome_url_overrides"].iter().any(|k| !m[*k].is_null()) {
        notes.push("Кнопку, всплывающее окно и свои страницы расширения WebView2 не показывает. Будет работать только то, что оно делает на сайтах само.".into());
    }
    if api.contains("nativeMessaging") {
        notes.push("Просит связь с отдельной программой на компьютере. Без неё часть возможностей может не работать.".into());
    }
    Ok(Card {
        name: Some(local(dir, &m, name)).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "Без названия".into()).chars().take(100).collect(),
        version: version.into(),
        about: local(dir, &m, m["description"].as_str().unwrap_or("")).chars().take(300).collect(),
        format, api: api.into_iter().collect(), sites: sites.into_iter().collect(), later: later.into_iter().collect(), notes,
    })
}

/// Человеческое название разрешения. Незнакомые показываются как есть.
fn meaning(p: &str) -> &'static str {
    match p {
        "tabs" => "Видеть адреса и названия открытых вкладок",
        "history" => "Читать и менять историю",
        "bookmarks" => "Читать и менять закладки движка (не закладки Vigil)",
        "cookies" => "Читать и менять cookie доступных ему сайтов",
        "webRequest" => "Следить за запросами доступных ему сайтов",
        "webRequestBlocking" => "Менять и блокировать запросы доступных ему сайтов",
        "declarativeNetRequest" | "declarativeNetRequestWithHostAccess" => "Блокировать и перенаправлять запросы по своим правилам",
        "scripting" => "Запускать свой код на доступных ему сайтах",
        "downloads" => "Управлять загрузками",
        "clipboardRead" => "Читать буфер обмена",
        "clipboardWrite" => "Менять буфер обмена",
        "nativeMessaging" => "Обмениваться данными с программами на компьютере",
        "debugger" => "Полностью управлять страницами, как инструменты разработчика",
        "management" => "Управлять другими расширениями",
        "proxy" => "Менять настройки прокси",
        "privacy" => "Менять настройки приватности движка",
        "geolocation" => "Узнавать местоположение",
        "desktopCapture" | "tabCapture" => "Записывать экран или вкладку",
        "identity" => "Узнавать учётную запись",
        "notifications" => "Показывать уведомления",
        "storage" | "unlimitedStorage" => "Хранить свои данные",
        "activeTab" => "Доступ к открытой странице после нажатия на расширение",
        "alarms" => "Запускаться по расписанию",
        "contextMenus" => "Добавлять пункты в меню страницы",
        "webNavigation" => "Видеть переходы между страницами",
        "devtools" => "Дополнять инструменты разработчика",
        "topSites" => "Видеть часто посещаемые сайты",
        "browsingData" => "Удалять данные браузера",
        "contentSettings" => "Менять разрешения сайтов",
        _ => "",
    }
}

impl Card {
    /// Всё, на что соглашаются при установке.
    pub fn asks(&self) -> Vec<String> {
        self.api.iter().chain(&self.sites).cloned().collect()
    }

    pub fn json(&self) -> Value {
        json!({
            "name": self.name, "version": self.version, "about": self.about,
            "api": self.api.iter().map(|p| json!([p, meaning(p)])).collect::<Vec<_>>(),
            "everywhere": self.sites.iter().any(|s| everywhere(s)), "sites": self.sites,
            "later": self.later.iter().map(|p| json!([p, if is_site(p) { "Доступ к сайтам" } else { meaning(p) }])).collect::<Vec<_>>(),
            "notes": self.notes,
        })
    }
}

/// Просьбы, на которые человек ещё не соглашался. Доступ ко всем сайтам покрывает доступ к отдельным.
pub fn more(agreed: &[String], card: &Card) -> Vec<String> {
    let all = agreed.iter().any(|s| s == "<all_urls>" || s == "*://*/*");
    card.asks().into_iter().filter(|p| !agreed.contains(p) && !(all && is_site(p))).collect()
}

// ---------- папки ----------

fn copy(from: &Path, to: &Path, left: &mut (usize, u64)) -> Result<(), String> {
    let e = |e: io::Error| format!("не удалось скопировать расширение: {e}");
    std::fs::create_dir_all(to).map_err(e)?;
    for x in std::fs::read_dir(from).map_err(e)? {
        let x = x.map_err(e)?;
        let kind = x.file_type().map_err(e)?;
        // Ссылка могла бы увести за пределы папки.
        if kind.is_symlink() {
            return Err(format!("внутри расширения есть ссылка на другой файл: {}", x.file_name().to_string_lossy()));
        }
        // Подпись магазина: у распакованного расширения она ничего не значит, а движок на неё ругается.
        if x.file_name() == "_metadata" {
            continue;
        }
        let to = to.join(x.file_name());
        if kind.is_dir() {
            copy(&x.path(), &to, left)?;
        } else {
            let size = x.metadata().map_err(e)?.len();
            if left.0 == 0 || left.1 < size {
                return Err("папка слишком большая для расширения. Проверьте, что выбрана нужная".into());
            }
            *left = (left.0 - 1, left.1 - size);
            std::fs::copy(x.path(), &to).map_err(e)?;
        }
    }
    Ok(())
}

/// Подготовленная копия, которая ждёт согласия человека.
#[derive(Clone, Debug)]
pub struct Staged {
    pub token: String,
    pub card: Card,
    /// Какое расширение обновляем.
    pub to: Option<String>,
}

pub struct Shelf {
    root: PathBuf,
    file: PathBuf,
    pub list: Vec<Ext>,
}

fn rename(a: &Path, b: &Path) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match std::fs::rename(a, b) {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied && tries < 10 => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            r => return r,
        }
    }
}

impl Shelf {
    /// Второе значение: что сказать человеку. Папки прежних версий попадают в список включёнными, как и работали.
    pub fn open(dir: &Path) -> (Self, Option<String>) {
        let (root, file) = (dir.join("extensions"), dir.join(LIST));
        let first = !file.exists() && !dir.join("backup").join(LIST).exists();
        let (list, note) = crate::store::load(dir, LIST, "Список расширений", |v| v);
        let mut s = Self { root, file, list: list.unwrap_or_default() };
        for e in std::fs::read_dir(&s.root).ok().into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with(".new-") {
                let _ = std::fs::remove_dir_all(e.path());
            } else if let Some(own) = name.strip_prefix(".old-") {
                // Обновление прервалось: есть новая копия — она уже на месте, нет — возвращаем прежнюю.
                if s.root.join(own).exists() { let _ = std::fs::remove_dir_all(e.path()); } else { let _ = rename(&e.path(), &s.root.join(own)); }
            } else if name.starts_with(".gone-") {
                let _ = std::fs::remove_dir_all(e.path());
            } else if first && e.path().is_dir() && !name.starts_with('.') {
                s.list.push(match read(&e.path(), 0) {
                    Ok(c) => Ext { dir: name, name: c.name.clone(), version: c.version.clone(), enabled: true, agreed: c.asks(), ..Ext::default() },
                    Err(error) => Ext { name: name.clone(), dir: name, enabled: true, error, ..Ext::default() },
                });
            }
        }
        s.list.sort_by_key(|e| e.name.to_lowercase());
        if first && s.root.is_dir() {
            s.save();
        }
        (s, note)
    }

    pub fn save(&self) {
        let _ = write_atomic(&self.file, &serde_json::to_vec_pretty(&self.list).unwrap_or_default());
    }

    pub fn root(&self) -> PathBuf {
        self.root.clone()
    }
    pub fn path(&self, dir: &str) -> PathBuf {
        self.root.join(dir)
    }
    pub fn get(&self, dir: &str) -> Option<&Ext> {
        self.list.iter().find(|e| e.dir == dir)
    }
    pub fn get_mut(&mut self, dir: &str) -> Option<&mut Ext> {
        self.list.iter_mut().find(|e| e.dir == dir)
    }

    /// Ставит подготовленную копию на место. Прежняя остаётся рядом до ответа движка.
    pub fn place(&mut self, s: &Staged) -> Result<String, String> {
        let new = self.root.join(format!(".new-{}", s.token));
        let bad = |e: io::Error| format!("папка расширения занята другой программой: {e}");
        let dir = s.to.clone().unwrap_or_else(|| format!("x{}", &s.token[..12]));
        let (at, old) = (self.root.join(&dir), self.root.join(format!(".old-{dir}")));
        if s.to.is_some() {
            let _ = std::fs::remove_dir_all(&old);
            rename(&at, &old).map_err(bad)?;
        }
        if let Err(e) = rename(&new, &at) {
            if s.to.is_some() {
                let _ = rename(&old, &at);
            }
            return Err(bad(e));
        }
        Ok(dir)
    }

    /// Движок принял обновление: прежняя копия не нужна.
    pub fn settle(&self, dir: &str) {
        let _ = std::fs::remove_dir_all(self.root.join(format!(".old-{dir}")));
    }

    /// Движок отказался: возвращаем прежнюю копию. false — вернуть нечего.
    pub fn restore(&self, dir: &str) -> bool {
        let (at, old) = (self.root.join(dir), self.root.join(format!(".old-{dir}")));
        old.is_dir() && std::fs::remove_dir_all(&at).is_ok() && rename(&old, &at).is_ok()
    }

    pub fn drop_dir(&mut self, dir: &str) {
        self.list.retain(|e| e.dir != dir);
        // Файлы может держать движок: переименованная папка удалится при следующем запуске.
        let gone = self.root.join(format!(".gone-{dir}-{:x}", crate::random_u64()));
        let _ = if rename(&self.root.join(dir), &gone).is_ok() { std::fs::remove_dir_all(&gone) } else { std::fs::remove_dir_all(self.root.join(dir)) };
        self.save();
    }
}

/// Копирует выбранную папку к себе и читает уже копию: показанное и установленное не разойдутся.
pub fn stage(root: &Path, from: &Path, engine: u32, to: Option<String>) -> Result<Staged, String> {
    read(from, engine)?;
    if from.canonicalize().ok().zip(root.canonicalize().ok()).is_some_and(|(f, r)| r.starts_with(&f)) {
        return Err("эта папка содержит данные самого Vigil".into());
    }
    let token = crate::marks::new_id();
    let at = root.join(format!(".new-{token}"));
    let r = copy(from, &at, &mut (FILES, BYTES)).and_then(|()| read(&at, engine));
    match r {
        Ok(card) => Ok(Staged { token, card, to }),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&at);
            Err(e)
        }
    }
}

pub fn cancel(root: &Path, token: &str) {
    if token.chars().all(|c| c.is_ascii_hexdigit()) && !token.is_empty() {
        let _ = std::fs::remove_dir_all(root.join(format!(".new-{token}")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("vigil-ext-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn make(d: &Path, m: &str) -> PathBuf {
        std::fs::create_dir_all(d.join("js")).unwrap();
        std::fs::write(d.join("manifest.json"), m).unwrap();
        std::fs::write(d.join("js/a.js"), "1").unwrap();
        d.into()
    }

    #[test]
    fn manifest_tells_everything_it_asks_for() {
        let d = make(&dir(), "\u{feff}{ // комментарий\n\"manifest_version\":3,\"name\":\"__MSG_appName__\",\"version\":\"1.2.3\",\"default_locale\":\"en\",\"description\":\"http://x // не комментарий\",
            \"permissions\":[\"storage\",\"scripting\",\"новое\"],\"host_permissions\":[\"https://*.twitch.tv/*\"],\"optional_permissions\":[\"history\"],\"optional_host_permissions\":[\"<all_urls>\"],
            \"content_scripts\":[{\"matches\":[\"*://*/*\"],\"js\":[\"js/a.js\"]}],\"action\":{},\"background\":{\"service_worker\":\"js/a.js\"}}");
        for (l, t) in [("en", "Name"), ("ru", "Имя")] {
            std::fs::create_dir_all(d.join("_locales").join(l)).unwrap();
            std::fs::write(d.join("_locales").join(l).join("messages.json"), format!("{{\"appname\":{{\"message\":\"{t}\"}}}}")).unwrap();
        }
        let c = read(&d, 145).unwrap();
        assert_eq!((c.name.as_str(), c.version.as_str(), c.about.as_str()), ("Имя", "1.2.3", "http://x // не комментарий"));
        assert_eq!((c.api.clone(), c.sites.clone()), (vec!["scripting".to_string(), "storage".into(), "новое".into()], vec!["*://*/*".to_string(), "https://*.twitch.tv/*".into()]));
        assert_eq!((c.later.len(), c.notes.len(), c.json()["everywhere"].as_bool()), (2, 1, Some(true)));
        assert_eq!(more(&["storage".into(), "<all_urls>".into()], &c), ["scripting", "новое"]);
        assert!(everywhere("<all_urls>") && everywhere("https://*/*") && !everywhere("https://*.a.b/*"));
    }

    #[test]
    fn broken_and_foreign_manifests_are_explained() {
        let v3 = |rest: &str| format!("{{\"manifest_version\":3,\"name\":\"n\",\"version\":\"1\"{rest}}}");
        for (m, want) in [
            ("{\"name\":", "повреждён"), ("[]", "повреждён"), ("{\"manifest_version\":3,\"version\":\"1\"}", "названия"), ("{\"manifest_version\":3,\"name\":\"n\",\"version\":\"1.x\"}", "версия"),
            ("{\"manifest_version\":1,\"name\":\"n\",\"version\":\"1\"}", "не поддерживает"), (&v3(",\"theme\":{}"), "тема"), (&v3(",\"background\":{\"scripts\":[\"a\"]}"), "Firefox"),
            (&v3(",\"minimum_chrome_version\":\"999.0\""), "999"),
        ] {
            let e = read(&make(&dir(), m), 145).unwrap_err();
            assert!(e.contains(want), "{m}: {e}");
        }
        let d = dir();
        assert!(read(&d, 0).unwrap_err().contains("распакуйте"));
        make(&d.join("внутри"), &v3(""));
        assert!(read(&d, 0).unwrap_err().contains("«внутри»"));
        std::fs::write(d.join("внутри/_secret"), "").unwrap();
        assert!(read(&d.join("внутри"), 0).unwrap_err().contains("_secret"));
        assert!(!read(&make(&dir(), "{\"manifest_version\":2,\"name\":\"n\",\"version\":\"1\"}"), 0).unwrap().notes.is_empty());
    }

    const OLD: &str = "{\"manifest_version\":3,\"name\":\"n\",\"version\":\"1\"}";
    const NEW: &str = "{\"manifest_version\":3,\"name\":\"n\",\"version\":\"2\",\"permissions\":[\"tabs\"]}";

    #[test]
    fn folders_of_1_0_are_kept_enabled() {
        let d = dir();
        make(&d.join("extensions/good"), OLD);
        make(&d.join("extensions/bad"), "{");
        std::fs::write(d.join("extensions/readme.txt"), "").unwrap();
        let (s, _) = Shelf::open(&d);
        assert_eq!(s.list.iter().map(|e| (e.dir.as_str(), e.enabled, e.error.is_empty())).collect::<Vec<_>>(), [("bad", true, false), ("good", true, true)]);
        // Дальше решает список: подложенная позже папка сама не включится.
        make(&d.join("extensions/later"), OLD);
        let (mut s, _) = Shelf::open(&d);
        assert_eq!(s.list.len(), 2);
        s.get_mut("good").unwrap().enabled = false;
        s.save();
        assert!(!Shelf::open(&d).0.get("good").unwrap().enabled);
        assert!(d.join("extensions/later").is_dir());
    }

    #[test]
    fn failed_update_returns_the_old_version() {
        let d = dir();
        let (mut s, _) = Shelf::open(&d);
        let first = stage(&s.root(), &make(&dir(), OLD), 0, None).unwrap();
        let own = s.place(&first).unwrap();
        s.list.push(Ext { dir: own.clone(), ..Ext::default() });
        let v = |s: &Shelf| read(&s.path(&own), 0).unwrap().version;
        let up = stage(&s.root(), &make(&dir(), NEW), 0, Some(own.clone())).unwrap();
        assert_eq!(more(&[], &up.card), ["tabs"]);
        s.place(&up).unwrap();
        assert_eq!(v(&s), "2");
        assert!(s.restore(&own));
        assert_eq!(v(&s), "1");
        // Повреждённое обновление до рабочей копии даже не доходит.
        assert!(stage(&s.root(), &make(&dir(), "{"), 0, Some(own.clone())).is_err());
        // Питание пропало между двумя переименованиями.
        std::fs::rename(s.path(&own), s.path(&format!(".old-{own}"))).unwrap();
        s.save();
        let (mut s, _) = Shelf::open(&d);
        assert_eq!(v(&s), "1");
        let up = stage(&s.root(), &make(&dir(), NEW), 0, Some(own.clone())).unwrap();
        s.place(&up).unwrap();
        s.settle(&own);
        assert_eq!((v(&s).as_str(), s.restore(&own)), ("2", false));
        s.drop_dir(&own);
        assert!(s.list.is_empty() && std::fs::read_dir(s.root()).unwrap().next().is_none());
    }

    #[test]
    fn cancelled_and_dangerous_copies_leave_nothing() {
        let d = dir();
        let (s, _) = Shelf::open(&d);
        let from = make(&dir(), OLD);
        std::fs::create_dir_all(from.join("_metadata")).unwrap();
        let st = stage(&s.root(), &from, 0, None).unwrap();
        assert!(!s.path(&format!(".new-{}/_metadata", st.token)).exists());
        cancel(&s.root(), "../../x");
        cancel(&s.root(), &st.token);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("/etc/passwd", from.join("link")).unwrap();
            assert!(stage(&s.root(), &from, 0, None).unwrap_err().contains("ссылка"));
        }
        assert!(std::fs::read_dir(s.root()).unwrap().next().is_none());
        make(&d, OLD);
        assert!(stage(&s.root(), &d, 0, None).unwrap_err().contains("самого Vigil"));
    }
}
