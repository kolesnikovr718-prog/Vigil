//! Синхронизация закладок и настроек через сервис Vigil.
//!
//! Для каждой записи помнится версия, о которой договорились с сервером (`base`). Что отличается от неё здесь,
//! то ещё не отправлено; поэтому правки без сети не теряются и отдельная очередь не нужна.
//! Порядок версий задаёт сервер, часы компьютера в нём не участвуют.
//!
//! Правило для правок одной записи с двух устройств:
//! 1. удаление сильнее правки;
//! 2. разные поля складываются (название, адрес и место — отдельные поля);
//! 3. одно и то же поле остаётся таким, каким его первым получил сервер.
use crate::config::{secret, Settings};
use crate::marks::{self, Mark};
use crate::{http, news};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

/// Настройки, которые едут вместе с аккаунтом. Чего здесь нет, того сервис никогда не увидит.
pub const PREFS: [(&str, &str); 15] = [
    ("theme.preset", "тема"),
    ("theme.colors", "свои цвета"),
    ("theme.heading_font", "шрифт заголовков"),
    ("theme.font_size", "размер текста"),
    ("theme.corners", "форма углов"),
    ("theme.compact", "компактный вид"),
    ("theme.motion", "плавные переходы"),
    ("theme.tabs", "место вкладок"),
    ("theme.background_dim", "затемнение фона"),
    ("theme.home_blocks", "блоки домашней страницы"),
    ("voice.target", "язык перевода"),
    ("voice.source", "язык оригинала"),
    ("voice.captions", "вид субтитров"),
    ("voice.rate", "скорость голоса"),
    ("general.search", "поисковик"),
];

const BATCH: usize = 200;
const MARK: &str = "bookmark";
const PREF: &str = "setting";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Base {
    pub seq: i64,
    /// Null — запись удалена.
    pub data: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Op {
    pub op: String,
    pub kind: String,
    pub id: String,
    pub base: i64,
    pub data: Value,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    /// Не вошли.
    #[default]
    Off,
    /// Вошли, но человек ещё не согласился объединить данные.
    Review,
    On,
    /// Сервер больше не принимает вход этого устройства.
    Expired,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Store {
    pub service: String,
    pub account: String,
    pub login: String,
    pub marks: bool,
    pub prefs: bool,
    pub stage: Stage,
    /// Номер входа. Ответ, пришедший после выхода или смены аккаунта, по нему отбрасывается.
    pub session: String,
    rev: u64,
    /// До какого номера получены изменения каждого вида. Нет вида — он ещё ни разу не объединялся.
    cursor: BTreeMap<String, i64>,
    base: BTreeMap<String, Base>,
    /// Удалено здесь, сервер ещё не знает.
    gone: BTreeSet<String>,
    /// Отправлено, но ответа не было. Повторяется с теми же номерами.
    wait: Vec<Op>,
    /// Значения с другого устройства, которых эта версия не понимает: своё не отправляем поверх них.
    odd: BTreeMap<String, Value>,
    /// Не принятые сервером: повторим, когда изменятся.
    refused: BTreeMap<String, Value>,
    pub ok_at: i64,
    pub error: String,
    /// Чьи правки уступили в последних конфликтах.
    pub notes: Vec<String>,
    /// Отпечаток прошлого аккаунта: предупредить, если вошли в другой.
    prior: String,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            service: String::new(), account: String::new(), login: String::new(), marks: true, prefs: true, stage: Stage::Off, session: String::new(), rev: 0,
            cursor: BTreeMap::new(), base: BTreeMap::new(), gone: BTreeSet::new(), wait: vec![], odd: BTreeMap::new(), refused: BTreeMap::new(),
            ok_at: 0, error: String::new(), notes: vec![], prior: String::new(),
        }
    }
}

fn sha(s: &str) -> String {
    Sha256::digest(s).iter().map(|b| format!("{b:02x}")).collect()
}
fn key(kind: &str, id: &str) -> String {
    format!("{kind}/{id}")
}

fn pack(m: &Mark) -> Value {
    json!({"p": m.parent, "o": m.pos, "t": m.title, "u": m.url})
}

/// Сервису не верим на слово: адрес вроде `javascript:` в закладки не попадёт.
fn unpack(id: &str, d: &Value) -> Option<Mark> {
    let s = |k: &str| d[k].as_str().map(String::from);
    let m = Mark { id: id.into(), parent: s("p")?, pos: s("o")?, title: s("t")?, url: s("u")? };
    let low = m.url.to_ascii_lowercase();
    let web = m.url.is_empty() || low.starts_with("https://") || low.starts_with("http://");
    (web && marks::pos_ok(&m.pos) && m.url.len() <= marks::URL && m.title.chars().count() <= marks::TITLE && !id.is_empty()).then_some(m)
}

/// Что изменилось у человека на экране.
#[derive(Default, Debug)]
pub struct Changed {
    pub marks: bool,
    pub prefs: Vec<&'static str>,
}

impl Changed {
    fn any(&self) -> bool {
        self.marks || !self.prefs.is_empty()
    }
    fn add(&mut self, o: Changed) {
        self.marks |= o.marks;
        self.prefs.extend(o.prefs);
        self.prefs.sort_unstable();
        self.prefs.dedup();
    }
}

fn pref(s: &Value, path: &str) -> Value {
    s.pointer(&format!("/{}", path.replace('.', "/"))).cloned().unwrap_or_default()
}

/// Складывает правки. Второе значение: пришлось ли чьей-то уступить.
fn weave(kind: &str, base: Option<&Value>, mine: &Value, theirs: &Value) -> (Value, bool) {
    if mine == theirs {
        return (theirs.clone(), false);
    }
    // Место закладки — папка и порядок вместе: половина чужого переноса не имеет смысла.
    let fields: &[&[&str]] = if kind == MARK { &[&["p", "o"], &["t"], &["u"]] } else { &[&["v"]] };
    let (mut out, mut lost) = (theirs.clone(), false);
    for f in fields {
        let same = |a: &Value, b: &Value| f.iter().all(|k| a[*k] == b[*k]);
        if same(mine, theirs) {
            continue;
        }
        match base {
            Some(b) if same(b, mine) => {}
            Some(b) if same(b, theirs) => f.iter().for_each(|k| out[*k] = mine[*k].clone()),
            _ => lost = true,
        }
    }
    (out, lost)
}

impl Store {
    fn kinds(&self) -> Vec<&'static str> {
        [(self.marks, MARK), (self.prefs, PREF)].into_iter().filter(|k| k.0).map(|k| k.1).collect()
    }

    /// Закладку удалил сам человек. Только так удаление попадает на сервер: пропажа записи удалением не считается.
    pub fn removed(&mut self, ids: &[String]) {
        if self.stage != Stage::Off {
            self.gone.extend(ids.iter().map(|i| key(MARK, i)).filter(|k| self.base.get(k).is_some_and(|b| !b.data.is_null()) || self.wait.iter().any(|w| key(&w.kind, &w.id) == *k)));
        }
    }

    /// Нынешние записи в порядке, в котором их можно создавать: папка раньше содержимого.
    fn local(&self, s: &Settings) -> Vec<(String, Value)> {
        let mut out = vec![];
        if self.marks {
            out.extend(s.general.bookmarks.iter().map(|m| (key(MARK, &m.id), pack(m))));
        }
        if self.prefs {
            let all = json!(s);
            out.extend(PREFS.iter().map(|(p, _)| (key(PREF, p), json!({"v": pref(&all, p)}))));
        }
        out
    }

    /// Что ещё не отправлено.
    fn pending(&self, s: &Settings) -> Vec<Op> {
        let op = |k: &str, base: i64, data: Value| {
            let (kind, id) = k.split_once('/').unwrap();
            Op { op: marks::new_id(), kind: kind.into(), id: id.into(), base, data }
        };
        let kinds = self.kinds();
        let mut out = vec![];
        for (k, d) in self.local(s) {
            if self.gone.contains(&k) || self.odd.get(&k) == Some(&d) || self.refused.get(&k) == Some(&d) {
                continue;
            }
            match self.base.get(&k) {
                None => out.push(op(&k, 0, d)),
                Some(b) if !b.data.is_null() && b.data != d => out.push(op(&k, b.seq, d)),
                _ => {}
            }
        }
        for k in self.gone.iter().filter(|k| kinds.contains(&k.split('/').next().unwrap_or(""))) {
            if let Some(b) = self.base.get(k).filter(|b| !b.data.is_null()) {
                out.push(op(k, b.seq, Value::Null));
            }
        }
        out
    }

    /// Одинаковые закладки двух компьютеров при первом объединении: свои получают номера с сервера.
    fn twins(&self, s: &mut Settings, items: &[Item]) -> usize {
        let theirs: Vec<Mark> = items.iter().filter_map(|i| unpack(&i.id, &i.data)).collect();
        // Папка узнаётся по названиям на пути, закладка по папке и адресу.
        let who = |all: &[Mark], m: &Mark| (marks::path(all, &m.id), if m.is_folder() { m.title.clone() } else { String::new() }, m.url.clone());
        let known: HashSet<&str> = items.iter().map(|i| i.id.as_str()).collect();
        let own: HashSet<String> = s.general.bookmarks.iter().map(|m| m.id.clone()).collect();
        let mut free: HashMap<_, Vec<String>> = HashMap::new();
        for m in theirs.iter().filter(|m| !own.contains(&m.id)).rev() {
            free.entry(who(&theirs, m)).or_default().push(m.id.clone());
        }
        let mine = s.general.bookmarks.clone();
        let mut renamed: HashMap<String, String> = HashMap::new();
        for m in mine.iter().filter(|m| !known.contains(m.id.as_str())) {
            if let Some(id) = free.get_mut(&who(&mine, m)).and_then(Vec::pop) {
                renamed.insert(m.id.clone(), id);
            }
        }
        for m in &mut s.general.bookmarks {
            for x in [&mut m.id, &mut m.parent] {
                if let Some(id) = renamed.get(x) {
                    x.clone_from(id);
                }
            }
        }
        mine.iter().filter(|m| !m.is_folder() && renamed.contains_key(&m.id)).count()
    }

    /// Принимает записи сервера. Повторная доставка ничего не меняет.
    fn absorb(&mut self, s: &mut Settings, kind: &'static str, items: Vec<Item>) -> Changed {
        let before = self.local(s);
        let mut mine: BTreeMap<String, Value> = before.iter().cloned().collect();
        let names: HashMap<&str, &str> = PREFS.into_iter().collect();
        for i in items {
            let k = key(kind, &i.id);
            let old = self.base.get(&k);
            if old.is_some_and(|b| b.seq >= i.seq) || kind == PREF && !names.contains_key(i.id.as_str()) {
                continue;
            }
            let agreed = old.map(|b| b.data.clone()).filter(|d| !d.is_null());
            if i.data.is_null() {
                if kind == MARK {
                    if let Some(m) = mine.remove(&k).filter(|m| agreed.as_ref().is_some_and(|a| a != m)) {
                        self.note(format!("«{}»: удалено на другом устройстве", m["t"].as_str().unwrap_or("")));
                    }
                }
                self.gone.remove(&k);
            } else if !self.gone.contains(&k) {
                match mine.get(&k) {
                    Some(m) => {
                        let (v, lost) = weave(kind, agreed.as_ref(), m, &i.data);
                        if lost && agreed.is_some() {
                            let name = if kind == MARK { format!("Закладка «{}»", i.data["t"].as_str().unwrap_or("")) } else { format!("Настройка «{}»", names[i.id.as_str()]) };
                            self.note(format!("{name}: осталась правка, пришедшая на сервер первой"));
                        }
                        mine.insert(k.clone(), v);
                    }
                    None => {
                        mine.insert(k.clone(), i.data.clone());
                    }
                }
            }
            self.refused.remove(&k);
            self.base.insert(k, Base { seq: i.seq, data: i.data });
        }
        self.write(s, kind, before, mine)
    }

    fn write(&mut self, s: &mut Settings, kind: &str, before: Vec<(String, Value)>, mine: BTreeMap<String, Value>) -> Changed {
        let mut out = Changed::default();
        if kind == MARK {
            let old = std::mem::take(&mut s.general.bookmarks);
            let mut all: Vec<Mark> = mine.iter().filter_map(|(k, d)| unpack(k.strip_prefix("bookmark/")?, d)).collect();
            // Свои закладки, которые старше нынешних правил, остаются как есть.
            let have: HashSet<String> = all.iter().map(|m| m.id.clone()).collect();
            all.extend(old.iter().filter(|m| mine.contains_key(&key(MARK, &m.id)) && !have.contains(&m.id)).cloned());
            marks::arrange(&mut all);
            out.marks = all != old;
            s.general.bookmarks = all;
        } else {
            let before: HashMap<String, Value> = before.into_iter().collect();
            for (path, _) in PREFS {
                let k = key(PREF, path);
                let (Some(v), Some(b)) = (mine.get(&k), before.get(&k)) else { continue };
                if v == b {
                    continue;
                }
                self.odd.remove(&k);
                match s.set(path, v["v"].clone()) {
                    Ok(()) => out.prefs.push(path),
                    Err(_) => {
                        self.odd.insert(k, b.clone());
                    }
                }
            }
        }
        out
    }

    fn note(&mut self, t: String) {
        self.notes.retain(|n| *n != t);
        self.notes.insert(0, t);
        self.notes.truncate(5);
    }

    /// Пропавшие без удаления записи возвращаются, удалённые на сервере уходят.
    fn mend(&self, s: &mut Settings) -> bool {
        if !self.marks {
            return false;
        }
        let have: HashSet<String> = s.general.bookmarks.iter().map(|m| key(MARK, &m.id)).collect();
        let dead = |k: &str| self.gone.contains(k) || self.base.get(k).is_some_and(|b| b.data.is_null());
        let n = s.general.bookmarks.len();
        s.general.bookmarks.retain(|m| !dead(&key(MARK, &m.id)));
        let back: Vec<Mark> = self.base.iter().filter(|(k, b)| !b.data.is_null() && !have.contains(*k) && !self.gone.contains(*k)).filter_map(|(k, b)| unpack(k.strip_prefix("bookmark/")?, &b.data)).collect();
        let changed = n != s.general.bookmarks.len() || !back.is_empty();
        s.general.bookmarks.extend(back);
        if changed {
            marks::arrange(&mut s.general.bookmarks);
        }
        changed
    }

    /// Ответы сервера на отправленное.
    fn settle(&mut self, s: &mut Settings, ops: &[Op], results: &[Value]) -> Result<Changed, Fault> {
        if results.len() != ops.len() || results.iter().zip(ops).any(|(r, o)| r["op"] != o.op.as_str()) {
            return Err(Fault::Other("сервис ответил непонятно".into()));
        }
        let mut out = Changed::default();
        for (o, r) in ops.iter().zip(results) {
            let k = key(&o.kind, &o.id);
            let kind = if o.kind == MARK { MARK } else { PREF };
            match (r["status"].as_str(), r["seq"].as_i64()) {
                (Some("ok"), Some(seq)) => {
                    if o.data.is_null() {
                        self.gone.remove(&k);
                    }
                    // Пока ответ шёл, могла прийти и более новая версия.
                    if self.base.get(&k).is_none_or(|b| b.seq <= seq) {
                        self.base.insert(k, Base { seq, data: o.data.clone() });
                    }
                }
                (Some("conflict"), _) => {
                    let i = Item::read(&r["item"]).ok_or(Fault::Other("сервис ответил непонятно".into()))?;
                    out.add(self.absorb(s, kind, vec![i]));
                }
                _ => {
                    self.gone.remove(&k);
                    self.refused.insert(k, o.data.clone());
                }
            }
        }
        self.wait.clear();
        Ok(out)
    }

    /// Настройки вернулись из старой копии: своё в них старее, чем то, о чём уже договорились с сервером.
    pub fn check(&mut self, s: &Settings) {
        if self.stage != Stage::Off && s.general.sync_rev < self.rev {
            self.forget();
        }
    }

    fn forget(&mut self) {
        self.base.clear();
        self.cursor.clear();
        self.wait.clear();
        self.odd.clear();
        self.refused.clear();
    }

    pub fn wants(&self, s: &Settings) -> bool {
        self.stage == Stage::On && (!self.wait.is_empty() || !self.pending(s).is_empty())
    }

    /// Новый вход. Тот же аккаунт после истёкшего входа продолжает с прежнего места.
    pub fn enter(&mut self, account: &str, login: &str) {
        if self.account != account {
            self.forget();
            self.gone.clear();
            self.notes.clear();
            self.ok_at = 0;
            self.stage = Stage::Review;
        } else if self.stage == Stage::Expired {
            self.stage = if self.fresh() { Stage::Review } else { Stage::On };
        }
        (self.account, self.login, self.session, self.error) = (account.into(), login.into(), marks::new_id(), String::new());
    }

    /// Есть ли включённый вид данных, который ещё ни разу не объединялся.
    fn fresh(&self) -> bool {
        self.kinds().iter().any(|k| !self.cursor.contains_key(*k))
    }

    pub fn choose(&mut self, what: &str, on: bool) -> Result<(), String> {
        match what {
            "marks" => self.marks = on,
            "prefs" => self.prefs = on,
            _ => return Err("нет такого вида данных".into()),
        }
        // Выключенное больше не отправляется, даже если уже ждало повтора.
        let kinds = self.kinds();
        self.wait.retain(|w| kinds.contains(&w.kind.as_str()));
        if self.stage == Stage::On && self.fresh() {
            self.stage = Stage::Review;
        } else if self.stage == Stage::Review && !self.fresh() {
            self.stage = Stage::On;
        }
        Ok(())
    }

    /// Выход: забывается всё, кроме адреса сервиса и выбора категорий. Сами закладки остаются.
    /// Аккаунт, с которым так и не объединились, прошлым не считается.
    pub fn leave(&mut self) {
        let prior = if self.account.is_empty() || self.cursor.is_empty() { std::mem::take(&mut self.prior) } else { sha(&self.account) };
        *self = Store { service: std::mem::take(&mut self.service), marks: self.marks, prefs: self.prefs, prior, ..Store::default() };
    }

    pub fn other_account(&self) -> bool {
        !self.prior.is_empty() && !self.account.is_empty() && self.prior != sha(&self.account)
    }
}

struct Item {
    id: String,
    seq: i64,
    data: Value,
}

impl Item {
    fn read(v: &Value) -> Option<Self> {
        let data = v.get("data")?.clone();
        (data.is_null() || data.is_object()).then_some(Self { id: v["id"].as_str()?.into(), seq: v["seq"].as_i64()?, data })
    }
}

#[derive(Debug, PartialEq)]
pub enum Fault {
    /// Связи нет или сервис занят: повторим.
    Later(String),
    Expired,
    /// Сервер восстановили из копии, договорённости больше не действуют.
    Reset,
    Other(String),
    /// Человек вышел или сменил аккаунт, пока шёл обмен.
    Stopped,
}

/// Дорога к сервису. В тестах подменяется, чтобы терять ответы.
pub trait Net {
    fn call(&self, method: &str, path: &str, body: Option<&Value>) -> Result<(u16, Value), String>;
}

pub struct Wire {
    pub service: String,
    pub token: String,
}

impl Net for Wire {
    fn call(&self, method: &str, path: &str, body: Option<&Value>) -> Result<(u16, Value), String> {
        let token = (!self.token.is_empty()).then_some(self.token.as_str());
        let (code, raw) = http::service(method, &format!("{}{path}", self.service), token, body)?;
        Ok((code, serde_json::from_slice(&raw).unwrap_or_default()))
    }
}

fn ask(net: &dyn Net, method: &str, path: &str, body: Option<&Value>) -> Result<Value, Fault> {
    let (code, v) = net.call(method, path, body).map_err(Fault::Later)?;
    match code {
        200 if v.is_object() => Ok(v),
        401 => Err(Fault::Expired),
        409 if v["reset"] == true => Err(Fault::Reset),
        429 | 500.. => Err(Fault::Later(format!("сервис временно не отвечает, код {code}"))),
        _ => Err(Fault::Other(format!("сервис ответил непонятно, код {code}"))),
    }
}

/// Проверяет адрес: только HTTPS, а без него лишь этот компьютер.
pub fn service_url(s: &str) -> Result<String, String> {
    let s = s.trim().trim_end_matches('/');
    let low = s.to_ascii_lowercase();
    let (tls, rest) = match (low.strip_prefix("https://"), low.strip_prefix("http://")) {
        (Some(r), _) => (true, r),
        (_, Some(r)) => (false, r),
        _ => return Err("адрес сервиса начинается с https://".into()),
    };
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty() || s.contains(['@', '?', '#', '\\']) || s.contains(char::is_whitespace) {
        return Err("адрес сервиса записан неверно".into());
    }
    let name = if host.starts_with('[') { host.split_inclusive(']').next().unwrap_or("") } else { host.split(':').next().unwrap_or("") };
    if !tls && !matches!(name, "127.0.0.1" | "localhost" | "[::1]") {
        return Err("нужен адрес с https://. Без шифрования можно подключиться только к сервису на этом же компьютере".into());
    }
    Ok(format!("{}{}", &low[..low.len() - rest.len() + host.len()], &s[low.len() - rest.len() + host.len()..]))
}

pub fn hello(service: &str) -> Result<(), String> {
    let (code, v) = Wire { service: service.into(), token: String::new() }.call("GET", "/v1/hello", None)?;
    match (code, v["service"].as_str(), v["protocol"].as_u64()) {
        (200, Some("vigil-sync"), Some(1)) => Ok(()),
        (200, Some("vigil-sync"), _) => Err("сервис и браузер разных версий: обновите один из них".into()),
        _ => Err("по этому адресу нет сервиса синхронизации Vigil".into()),
    }
}

/// Возвращает токен, номер аккаунта и логин.
pub fn login(service: &str, login: &str, password: &str) -> Result<(String, String, String), String> {
    let body = json!({"login": login, "password": password, "device": if cfg!(windows) { "Windows" } else if cfg!(target_os = "macos") { "Mac" } else { "Linux" }});
    let (code, v) = Wire { service: service.into(), token: String::new() }.call("POST", "/v1/login", Some(&body))?;
    let s = |k: &str| v[k].as_str().filter(|x| !x.is_empty()).map(String::from);
    match (code, s("token"), s("account")) {
        (200, Some(t), Some(a)) => Ok((t, a, s("login").unwrap_or_else(|| login.into()))),
        (401, ..) => Err("неверный логин или пароль".into()),
        (429, ..) => Err("слишком много попыток, подождите минуту".into()),
        _ => Err(format!("сервис не пустил, код {code}")),
    }
}

/// Одно устройство: договорённости, настройки и то, как их записать на диск.
pub struct Side<'a> {
    pub store: &'a Mutex<Store>,
    pub settings: &'a RwLock<Settings>,
    /// Настройки пишутся раньше договорённостей: после сбоя между ними изменения просто придут ещё раз.
    pub save: &'a dyn Fn(Option<&Settings>, &Store),
}

impl Side<'_> {
    /// Меняет обе части разом. Окно в это время не может изменить ни ту, ни другую.
    fn step<T>(&self, session: &str, f: impl FnOnce(&mut Store, &mut Settings) -> Result<(T, bool), Fault>) -> Result<T, Fault> {
        let mut st = self.store.lock().unwrap();
        if st.session != session {
            return Err(Fault::Stopped);
        }
        let mut s = self.settings.write().unwrap();
        let (v, changed) = f(&mut st, &mut s)?;
        if changed {
            st.rev = st.rev.max(s.general.sync_rev) + 1;
            s.general.sync_rev = st.rev;
        }
        (self.save)(changed.then_some(&*s), &st);
        Ok(v)
    }

    /// То же для обмена: он идёт, только пока человек на него согласен.
    fn live<T>(&self, session: &str, f: impl FnOnce(&mut Store, &mut Settings) -> Result<(T, bool), Fault>) -> Result<T, Fault> {
        self.step(session, |st, s| if st.stage == Stage::On { f(st, s) } else { Err(Fault::Stopped) })
    }

    fn pull(&self, session: &str, net: &dyn Net) -> Result<Vec<(&'static str, Vec<Item>, i64)>, Fault> {
        let plan: Vec<(&'static str, i64)> = {
            let st = self.store.lock().unwrap();
            if st.session != session {
                return Err(Fault::Stopped);
            }
            st.kinds().into_iter().map(|k| (k, st.cursor.get(k).copied().unwrap_or(0))).collect()
        };
        let mut out = vec![];
        for (kind, mut since) in plan {
            let mut items = vec![];
            // Все страницы сразу: закладка не должна прийти раньше своей папки.
            loop {
                let v = ask(net, "GET", &format!("/v1/changes?kind={kind}&since={since}"), None)?;
                let (Some(list), Some(next)) = (v["items"].as_array(), v["next"].as_i64()) else { return Err(Fault::Other("сервис ответил непонятно".into())) };
                items.extend(list.iter().filter_map(Item::read));
                let more = v["more"] == true && next > since;
                since = next;
                if !more {
                    break;
                }
            }
            out.push((kind, items, since));
        }
        Ok(out)
    }

    /// Полный обмен. Что изменилось на этом устройстве, сообщает в `seen` сразу, даже если потом связь оборвётся.
    pub fn exchange(&self, session: &str, net: &dyn Net, seen: &mut Changed) -> Result<(), Fault> {
        for _ in 0..100 {
            // Прошлая отправка могла дойти, а ответ нет. Сначала узнаём её судьбу теми же операциями.
            let ops = self.live(session, |st, _| Ok((st.wait.clone(), false)))?;
            if !ops.is_empty() {
                self.send(session, net, &ops, seen)?;
            }
            for (kind, items, next) in self.pull(session, net)? {
                let c = self.live(session, |st, s| {
                    if kind == MARK && !st.cursor.contains_key(MARK) {
                        st.twins(s, &items);
                    }
                    let first = !st.cursor.contains_key(kind);
                    let had = st.cursor.insert(kind.into(), next);
                    let mut c = st.absorb(s, kind, items);
                    c.marks |= st.mend(s);
                    let any = first || had != Some(next) || c.any();
                    Ok((c, any))
                })?;
                seen.add(c);
            }
            let ops = self.live(session, |st, s| {
                let mut ops = st.pending(s);
                if ops.is_empty() {
                    (st.ok_at, st.error) = (news::now(), String::new());
                }
                ops.truncate(BATCH);
                st.wait.clone_from(&ops);
                Ok((ops, false))
            })?;
            if ops.is_empty() {
                return Ok(());
            }
            self.send(session, net, &ops, seen)?;
        }
        Err(Fault::Later("данные меняются быстрее, чем идёт обмен".into()))
    }

    fn send(&self, session: &str, net: &dyn Net, ops: &[Op], seen: &mut Changed) -> Result<(), Fault> {
        let v = ask(net, "POST", "/v1/push", Some(&json!({"ops": ops})))?;
        let results = v["results"].as_array().cloned().unwrap_or_default();
        let c = self.live(session, |st, s| st.settle(s, ops, &results).map(|c| (c, true)))?;
        seen.add(c);
        Ok(())
    }

    /// Что произойдёт при объединении. Ничего не меняет и не отправляет.
    pub fn preview(&self, session: &str, net: &dyn Net) -> Result<Value, Fault> {
        let got = self.pull(session, net)?;
        let (mut st, mut s) = (self.store.lock().unwrap().clone(), self.settings.read().unwrap().clone());
        let old = s.clone();
        let mut twins = 0;
        let mut out = Map::new();
        let mut prefs = vec![];
        for (kind, items, next) in got {
            if kind == MARK && !st.cursor.contains_key(MARK) {
                twins = st.twins(&mut s, &items);
            }
            st.cursor.insert(kind.into(), next);
            prefs.extend(st.absorb(&mut s, kind, items).prefs);
        }
        let links = |l: &[Mark]| l.iter().filter(|m| !m.is_folder()).count();
        let live = |k: &str| st.base.get(k).is_some_and(|b| !b.data.is_null());
        let ops = st.pending(&s);
        let theirs = st.base.iter().filter(|(k, b)| k.starts_with("bookmark/") && b.data["u"].as_str().is_some_and(|u| !u.is_empty())).count();
        let both = twins + links(&old.general.bookmarks.iter().filter(|m| live(&key(MARK, &m.id))).cloned().collect::<Vec<_>>());
        let drop = links(&old.general.bookmarks.iter().filter(|m| st.base.get(&key(MARK, &m.id)).is_some_and(|b| b.data.is_null())).cloned().collect::<Vec<_>>());
        for (k, v) in [
            ("server", theirs),
            ("here", links(&old.general.bookmarks)),
            ("after", links(&s.general.bookmarks)),
            ("send", ops.iter().filter(|o| o.kind == MARK && o.base == 0 && o.data["u"] != "").count()),
            ("same", both),
            ("drop", drop),
        ] {
            out.insert(k.into(), json!(v));
        }
        let names: HashMap<&str, &str> = PREFS.into_iter().collect();
        out.insert("prefs".into(), json!(prefs.iter().map(|p| names[p]).collect::<Vec<_>>()));
        out.insert("prefs_send".into(), json!(ops.iter().filter(|o| o.kind == PREF).count()));
        out.insert("other".into(), json!(st.other_account()));
        Ok(Value::Object(out))
    }

    /// Записывает, чем закончился обмен.
    pub fn finish(&self, session: &str, r: &Result<(), Fault>) {
        let _ = self.step(session, |st, _| {
            match r {
                Ok(()) | Err(Fault::Stopped) => {}
                Err(Fault::Later(e) | Fault::Other(e)) => st.error.clone_from(e),
                Err(Fault::Expired) => (st.stage, st.error) = (Stage::Expired, "вход больше не действует, войдите снова".into()),
                Err(Fault::Reset) => {
                    st.forget();
                    (st.stage, st.error) = (Stage::Review, "сервис восстановлен из старой копии, данные нужно объединить заново".into());
                }
            }
            Ok(((), false))
        });
    }
}

fn token_path(dir: &Path) -> PathBuf {
    dir.join("sync.key")
}

/// Токен хранится там же и так же, как остальные ключи: зашифрованным для этого пользователя Windows.
pub fn token(dir: &Path) -> Option<String> {
    secret::load_from(&token_path(dir)).ok().flatten()
}
pub fn keep_token(dir: &Path, t: &str) -> Result<(), String> {
    secret::save_to(&token_path(dir), t).map_err(|e| format!("вход не сохранился: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::sync::Arc;
    use vigil_sync::Store as Server;

    /// Устройство со своей папкой данных. Связь можно оборвать до запроса или потерять ответ на него.
    struct Pc {
        store: Mutex<Store>,
        settings: RwLock<Settings>,
        server: Arc<Server>,
        token: RefCell<String>,
        offline: Cell<bool>,
        /// Сколько ответов на отправку потерять.
        lose: Cell<u32>,
        sent: RefCell<Vec<String>>,
        disk: RefCell<(Value, Value)>,
    }

    impl Net for Pc {
        fn call(&self, method: &str, path: &str, body: Option<&Value>) -> Result<(u16, Value), String> {
            if self.offline.get() {
                return Err("нет связи".into());
            }
            let raw = body.map(Value::to_string).unwrap_or_default();
            self.sent.borrow_mut().push(format!("{method} {path} {raw}"));
            let (p, q) = path.split_once('?').unwrap_or((path, ""));
            let r = self.server.answer(method, p, q, Some(&self.token.borrow()), raw.as_bytes());
            if p == "/v1/push" && self.lose.get() > 0 {
                self.lose.set(self.lose.get() - 1);
                return Err("ответ потерян".into());
            }
            Ok(r)
        }
    }

    fn server() -> Arc<Server> {
        let s = Server::open(Path::new(":memory:")).unwrap();
        s.add_user("a", "пароль первого").unwrap();
        s.add_user("b", "пароль второго").unwrap();
        Arc::new(s)
    }

    impl Pc {
        fn new(server: &Arc<Server>) -> Self {
            let mut s = Settings::default();
            s.general.bookmarks.clear();
            Self { store: Mutex::default(), settings: RwLock::new(s), server: server.clone(), token: RefCell::default(), offline: Cell::new(false), lose: Cell::new(0), sent: RefCell::default(), disk: RefCell::default() }
        }
        fn save(&self, s: Option<&Settings>, st: &Store) {
            let mut d = self.disk.borrow_mut();
            if let Some(s) = s {
                d.0 = json!(s);
            }
            d.1 = json!(st);
        }
        fn with<T>(&self, f: impl FnOnce(&Side, &str) -> T) -> T {
            let save = |s: Option<&Settings>, st: &Store| self.save(s, st);
            let session = self.store.lock().unwrap().session.clone();
            f(&Side { store: &self.store, settings: &self.settings, save: &save }, &session)
        }
        fn enter(&self, who: &str, pass: &str) -> Value {
            let (code, v) = self.server.answer("POST", "/v1/login", "", None, json!({"login": who, "password": pass}).to_string().as_bytes());
            assert_eq!(code, 200);
            *self.token.borrow_mut() = v["token"].as_str().unwrap().into();
            self.store.lock().unwrap().enter(v["account"].as_str().unwrap(), who);
            self.with(|s, id| s.preview(id, self)).unwrap()
        }
        fn agree(&self) {
            self.store.lock().unwrap().stage = Stage::On;
            self.go().unwrap();
        }
        fn go(&self) -> Result<Changed, Fault> {
            let mut c = Changed::default();
            let r = self.with(|s, id| {
                let r = s.exchange(id, self, &mut c);
                s.finish(id, &r);
                r
            });
            r.map(|()| c)
        }
        fn add(&self, dir: &str, t: &str, folder: bool) -> String {
            let mut s = self.settings.write().unwrap();
            marks::add(&mut s.general.bookmarks, dir, t, &if folder { String::new() } else { format!("https://{t}/") }).unwrap()
        }
        fn edit(&self, id: &str, t: &str, u: &str) {
            marks::edit(&mut self.settings.write().unwrap().general.bookmarks, id, t, u).unwrap();
        }
        fn shift(&self, id: &str, dir: &str, before: &str) {
            marks::shift(&mut self.settings.write().unwrap().general.bookmarks, id, dir, before).unwrap();
        }
        fn del(&self, id: &str) {
            let ids = marks::remove(&mut self.settings.write().unwrap().general.bookmarks, id);
            self.store.lock().unwrap().removed(&ids);
        }
        fn set(&self, p: &str, v: Value) {
            self.settings.write().unwrap().set(p, v).unwrap();
        }
        fn tree(&self) -> Vec<String> {
            let s = self.settings.read().unwrap();
            let all = &s.general.bookmarks;
            all.iter().map(|m| { let mut p = marks::path(all, &m.id); p.push(m.title.clone()); p.join("/") }).collect()
        }
        fn marks(&self) -> Vec<Mark> {
            self.settings.read().unwrap().general.bookmarks.clone()
        }
        /// Перезапуск: всё читается с диска.
        fn restart(&self) {
            let d = self.disk.borrow().clone();
            let s: Settings = serde_json::from_value(d.0).unwrap();
            let mut st: Store = serde_json::from_value(d.1).unwrap();
            st.check(&s);
            *self.settings.write().unwrap() = s;
            *self.store.lock().unwrap() = st;
        }
    }

    /// Два компьютера в одном аккаунте с папкой «Игры» и закладками x, y.
    fn pair() -> (Arc<Server>, Pc, Pc, [String; 3]) {
        let srv = server();
        let (a, b) = (Pc::new(&srv), Pc::new(&srv));
        let dir = a.add("", "Игры", true);
        let (x, y) = (a.add(&dir, "x", false), a.add("", "y", false));
        a.enter("a", "пароль первого");
        a.agree();
        b.enter("a", "пароль первого");
        b.agree();
        assert_eq!(b.tree(), ["Игры", "Игры/x", "y"]);
        assert_eq!(a.marks(), b.marks());
        (srv, a, b, [dir, x, y])
    }
    fn both(a: &Pc, b: &Pc) {
        for p in [a, b, a, b] {
            p.go().unwrap();
        }
        assert_eq!(a.marks(), b.marks());
        for p in [a, b] {
            p.sent.borrow_mut().clear();
            assert!(!p.go().unwrap().any());
            assert!(p.sent.borrow().iter().all(|r| r.starts_with("GET")), "отправлять больше нечего");
        }
    }

    #[test]
    fn first_merge_is_shown_and_makes_no_twins() {
        let srv = server();
        let (a, b) = (Pc::new(&srv), Pc::new(&srv));
        let d = a.add("", "Игры", true);
        for t in ["x", "y"] {
            a.add(&d, t, false);
        }
        a.add("", "z", false);
        a.set("theme.preset", json!("voron"));
        let p = a.enter("a", "пароль первого");
        assert_eq!((p["server"].as_u64(), p["send"].as_u64(), p["same"].as_u64(), p["after"].as_u64()), (Some(0), Some(3), Some(0), Some(3)));
        assert!(a.sent.borrow().iter().all(|r| r.starts_with("GET")), "до согласия ничего не отправлено");
        a.agree();
        // На втором та же папка с другим номером, одна общая закладка и одна своя.
        let d = b.add("", "Игры", true);
        b.add(&d, "своя", false);
        b.add(&d, "x", false);
        let old = b.marks();
        let p = b.enter("a", "пароль первого");
        assert_eq!(b.marks(), old, "просмотр ничего не меняет");
        assert_eq!((p["server"].as_u64(), p["here"].as_u64(), p["same"].as_u64(), p["send"].as_u64(), p["after"].as_u64()), (Some(3), Some(2), Some(1), Some(1), Some(4)));
        assert_eq!(p["prefs"], json!(["тема"]));
        b.agree();
        both(&a, &b);
        let mut t = a.tree();
        t.sort();
        assert_eq!(t, ["z", "Игры", "Игры/x", "Игры/y", "Игры/своя"]);
        assert_eq!(b.settings.read().unwrap().theme.preset, "voron");
        // Выход и повторный вход в тот же аккаунт повторов тоже не создают.
        b.store.lock().unwrap().leave();
        let p = b.enter("a", "пароль первого");
        assert_eq!((p["same"].as_u64(), p["send"].as_u64(), p["drop"].as_u64(), p["other"].as_bool()), (Some(4), Some(0), Some(0), Some(false)));
        b.agree();
        both(&a, &b);
        assert_eq!(a.tree().len(), 5);
    }

    #[test]
    fn new_computers_share_the_starting_bookmarks() {
        let srv = server();
        let (a, b) = (Pc::new(&srv), Pc::new(&srv));
        for p in [&a, &b] {
            *p.settings.write().unwrap() = Settings::default();
            p.enter("a", "пароль первого");
            p.agree();
        }
        both(&a, &b);
        assert_eq!(a.marks().len(), 5);
    }

    #[test]
    fn folders_order_names_and_deletions_travel() {
        let (_, a, b, [dir, x, y]) = pair();
        let sub = a.add(&dir, "Dota", true);
        a.shift(&x, &sub, "");
        a.shift(&dir, "", "");
        a.go().unwrap();
        b.go().unwrap();
        assert_eq!(b.tree(), ["y", "Игры", "Игры/Dota", "Игры/Dota/x"]);
        b.edit(&x, "Новое имя", "https://new/");
        b.edit(&dir, "Шутеры", "");
        b.del(&y);
        both(&a, &b);
        assert_eq!(a.tree(), ["Шутеры", "Шутеры/Dota", "Шутеры/Dota/Новое имя"]);
        b.del(&dir);
        both(&a, &b);
        assert!(a.tree().is_empty());
    }

    #[test]
    fn different_edits_of_one_bookmark_are_both_kept() {
        let (_, a, b, [dir, x, y]) = pair();
        a.offline.set(true);
        a.edit(&x, "имя с первого", "https://x/");
        assert_eq!(a.go().unwrap_err(), Fault::Later("нет связи".into()));
        a.restart_after(&x);
        b.shift(&x, "", &y);
        b.edit(&y, "y", "https://y/новое");
        b.go().unwrap();
        a.offline.set(false);
        both(&a, &b);
        let m = a.marks().into_iter().find(|m| m.id == x).unwrap();
        assert_eq!((m.title.as_str(), m.parent.as_str()), ("имя с первого", ""));
        assert!(a.store.lock().unwrap().notes.is_empty(), "спора не было");
        let _ = dir;
    }

    impl Pc {
        fn restart_after(&self, _: &str) {
            // Правку сохраняет сам браузер, ещё до обмена.
            self.disk.borrow_mut().0 = json!(*self.settings.read().unwrap());
            self.restart();
        }
    }

    #[test]
    fn same_field_goes_to_the_first_one_on_the_server() {
        for a_first in [true, false] {
            let (_, a, b, [_, x, _]) = pair();
            a.edit(&x, "от A", "https://x/");
            b.edit(&x, "от B", "https://x/");
            let (one, two, want) = if a_first { (&a, &b, "от A") } else { (&b, &a, "от B") };
            one.go().unwrap();
            two.go().unwrap();
            both(&a, &b);
            assert_eq!(a.marks().iter().find(|m| m.id == x).unwrap().title, want);
            assert!(two.store.lock().unwrap().notes[0].contains("первой"));
            assert!(one.store.lock().unwrap().notes.is_empty());
        }
    }

    #[test]
    fn deletion_beats_an_edit_on_either_side() {
        for a_first in [true, false] {
            let (_, a, b, [_, x, _]) = pair();
            a.del(&x);
            b.edit(&x, "правка", "https://x/");
            let (one, two) = if a_first { (&a, &b) } else { (&b, &a) };
            one.go().unwrap();
            two.go().unwrap();
            both(&a, &b);
            assert_eq!(a.tree(), ["Игры", "y"]);
        }
    }

    #[test]
    fn bookmark_added_to_a_deleted_folder_is_not_lost() {
        let (_, a, b, [dir, ..]) = pair();
        a.del(&dir);
        b.add(&dir, "новая", false);
        a.go().unwrap();
        both(&b, &a);
        let mut t = a.tree();
        t.sort();
        assert_eq!(t, ["y", "новая"]);
    }

    #[test]
    fn folders_put_into_each_other_come_apart() {
        let (_, a, b, [dir, ..]) = pair();
        let two = a.add("", "Вторая", true);
        both(&a, &b);
        a.shift(&dir, &two, "");
        b.shift(&two, &dir, "");
        both(&a, &b);
        assert_eq!(a.tree().len(), 4);
    }

    #[test]
    fn lost_reply_neither_repeats_nor_loses() {
        let (srv, a, b, [_, x, _]) = pair();
        a.lose.set(1);
        a.add("", "новая", false);
        a.edit(&x, "первая правка", "https://x/");
        assert!(a.go().is_err());
        // Ответа не было, а человек уже поправил ещё раз и перезапустил браузер.
        a.edit(&x, "вторая правка", "https://x/");
        a.restart_after(&x);
        a.sent.borrow_mut().clear();
        a.go().unwrap();
        assert!(a.sent.borrow()[0].starts_with("POST /v1/push"), "сначала судьба прошлой отправки");
        both(&a, &b);
        assert_eq!(b.tree().iter().filter(|t| *t == "новая").count(), 1);
        assert_eq!(b.marks().iter().find(|m| m.id == x).unwrap().title, "вторая правка");
        assert!(a.store.lock().unwrap().notes.is_empty());
        // Все изменения приходят ещё раз с самого начала.
        let old = b.marks();
        b.store.lock().unwrap().cursor = BTreeMap::from([(MARK.into(), 0), (PREF.into(), 0)]);
        assert!(!b.go().unwrap().any());
        assert_eq!(b.marks(), old);
        let _ = srv;
    }

    #[test]
    fn stale_copy_does_not_bring_deleted_back() {
        let (_, a, b, [_, x, y]) = pair();
        let copy = b.disk.borrow().0.clone();
        let whole = b.disk.borrow().clone();
        a.del(&x);
        a.edit(&y, "новое имя", "https://y/");
        both(&a, &b);
        // Вернулся только файл настроек, а договорённости новые.
        b.disk.borrow_mut().0 = copy.clone();
        b.restart();
        assert_eq!(b.tree(), ["Игры", "Игры/x", "y"]);
        both(&b, &a);
        assert_eq!(b.tree(), ["Игры", "новое имя"]);
        // Вернулась вся папка целиком.
        *b.disk.borrow_mut() = whole;
        b.restart();
        both(&b, &a);
        assert_eq!(b.tree(), ["Игры", "новое имя"]);
        // Копия без входа: та же закладка подключается заново.
        let c = Pc::new(&a.server);
        *c.settings.write().unwrap() = serde_json::from_value(copy).unwrap();
        let p = c.enter("a", "пароль первого");
        assert_eq!((p["drop"].as_u64(), p["send"].as_u64()), (Some(1), Some(0)));
        c.agree();
        both(&c, &a);
        assert_eq!(c.tree(), ["Игры", "новое имя"]);
    }

    #[test]
    fn missing_record_is_not_a_deletion() {
        let (_, a, b, _) = pair();
        a.settings.write().unwrap().general.bookmarks.clear();
        both(&a, &b);
        assert_eq!(a.tree(), ["Игры", "Игры/x", "y"]);
    }

    #[test]
    fn only_listed_data_leaves_the_computer() {
        let srv = server();
        let a = Pc::new(&srv);
        a.add("", "x", false);
        for (p, v) in [("voice.cloud_url", json!("https://SECRET-url")), ("theme.custom_css", json!("SECRET")), ("voice.glossary", json!([["SECRET", "x"]])), ("perf.profiles", json!([{"path": "C:\\SECRET.exe"}])),
            ("perf.never_sleep", json!(["SECRET.ru"])), ("perf.adblock_off", json!(["SECRET.ru"])), ("general.zoom", json!({"SECRET.ru": 1.5})), ("news.games", json!([{"id": "SECRET"}])), ("news.wishes", json!([{"id": 1, "name": "SECRET"}])),
            ("voice.cloud_consent", json!({"host": "SECRET", "kinds": []})), ("theme.preset", json!("sklep"))] {
            a.set(p, v);
        }
        a.enter("a", "пароль первого");
        a.agree();
        let all = a.sent.borrow().join("\n");
        assert!(all.contains("sklep") && all.contains("https://x/"));
        assert!(!all.contains("SECRET"), "{all}");
        let mut ids: Vec<String> = a.sent.borrow().iter().filter_map(|r| r.strip_prefix("POST /v1/push ")).flat_map(|r| serde_json::from_str::<Value>(r).unwrap()["ops"].as_array().unwrap().clone()).filter(|o| o["kind"] == PREF).map(|o| o["id"].as_str().unwrap().to_string()).collect();
        ids.sort();
        let mut want: Vec<String> = PREFS.iter().map(|p| p.0.to_string()).collect();
        want.sort();
        assert_eq!(ids, want);
        // Выключенный вид данных не ходит ни в одну сторону.
        a.store.lock().unwrap().choose("prefs", false).unwrap();
        a.set("theme.preset", json!("messa"));
        a.sent.borrow_mut().clear();
        a.go().unwrap();
        assert!(!a.sent.borrow().join("").contains("setting"));
    }

    #[test]
    fn every_listed_setting_exists_and_is_not_secret() {
        let s = json!(Settings::default());
        for (p, _) in PREFS {
            assert!(s.pointer(&format!("/{}", p.replace('.', "/"))).is_some(), "{p}");
            assert!(!["cloud", "key", "path", "css", "profiles", "scale", "gpu", "preset_ai"].iter().any(|x| p.contains(x)), "{p}");
        }
    }

    #[test]
    fn settings_merge_and_bad_values_are_ignored() {
        let (srv, a, b, _) = pair();
        a.set("voice.captions", json!("both"));
        b.set("theme.font_size", json!(20));
        both(&a, &b);
        for p in [&a, &b] {
            let s = p.settings.read().unwrap();
            assert_eq!((s.voice.captions.as_str(), s.theme.font_size), ("both", 20));
        }
        // Будущая версия прислала то, чего мы не понимаем, и подозрительную закладку.
        let ops = json!({"ops": [{"op": "future-1", "kind": "setting", "id": "theme.font_size", "base": seq(&srv, &a, PREF, "theme.font_size"), "data": {"v": "крупный"}}, {"op": "future-2", "kind": "setting", "id": "general.passwords", "base": 0, "data": {"v": false}},
            {"op": "future-3", "kind": "bookmark", "id": "evil", "base": 0, "data": {"p": "", "o": "V", "t": "e", "u": "javascript:alert(1)"}}]});
        assert_eq!(srv.answer("POST", "/v1/push", "", Some(&a.token.borrow()), ops.to_string().as_bytes()).1["results"][0]["status"], "ok");
        both(&a, &b);
        let s = a.settings.read().unwrap();
        assert!(s.general.passwords && s.theme.font_size == 20 && !s.general.bookmarks.iter().any(|m| m.id == "evil"));
    }

    fn seq(srv: &Server, a: &Pc, kind: &str, id: &str) -> i64 {
        let v = srv.answer("GET", "/v1/changes", &format!("kind={kind}&since=0"), Some(&a.token.borrow()), b"").1;
        v["items"].as_array().unwrap().iter().find(|i| i["id"] == id).unwrap()["seq"].as_i64().unwrap()
    }

    #[test]
    fn leaving_stops_everything_and_accounts_do_not_mix() {
        let (srv, a, _, [_, x, _]) = pair();
        let session = a.store.lock().unwrap().session.clone();
        a.add("", "личное", false);
        a.store.lock().unwrap().leave();
        assert_eq!(a.tree().len(), 4, "закладки остались");
        assert!(!a.store.lock().unwrap().wants(&a.settings.read().unwrap()));
        // Обмен, начатый до выхода, дальше не идёт и ничего не отправляет.
        a.sent.borrow_mut().clear();
        let r = a.with(|s, _| s.exchange(&session, &a, &mut Changed::default()));
        assert_eq!((r, a.sent.borrow().len()), (Err(Fault::Stopped), 0));
        // Другой аккаунт: сначала вопрос с предупреждением, потом отправка.
        let p = a.enter("b", "пароль второго");
        assert_eq!((p["other"].as_bool(), p["send"].as_u64(), p["server"].as_u64()), (Some(true), Some(3), Some(0)));
        assert_eq!(a.go().unwrap_err(), Fault::Stopped, "без согласия обмена нет");
        assert!(a.sent.borrow().iter().all(|r| r.starts_with("GET")));
        a.agree();
        a.del(&x);
        a.go().unwrap();
        // Удаление во втором аккаунте не задело первый.
        let c = Pc::new(&srv);
        c.enter("a", "пароль первого");
        c.agree();
        assert_eq!(c.tree(), ["Игры", "Игры/x", "y"]);
    }

    #[test]
    fn expired_login_continues_and_reset_server_asks_again() {
        let (srv, a, b, [_, x, _]) = pair();
        srv.set_password("a", "совсем другой").unwrap();
        a.edit(&x, "без входа", "https://x/");
        assert_eq!(a.go().unwrap_err(), Fault::Expired);
        assert_eq!(a.store.lock().unwrap().stage, Stage::Expired);
        a.enter("a", "совсем другой");
        assert_eq!(a.store.lock().unwrap().stage, Stage::On);
        a.go().unwrap();
        b.enter("a", "совсем другой");
        b.store.lock().unwrap().stage = Stage::On;
        both(&a, &b);
        assert_eq!(b.marks().iter().find(|m| m.id == x).unwrap().title, "без входа");
        a.store.lock().unwrap().cursor.insert(MARK.into(), 9999);
        assert_eq!(a.go().unwrap_err(), Fault::Reset);
        assert_eq!(a.store.lock().unwrap().stage, Stage::Review);
        a.agree();
        both(&a, &b);
    }

    #[test]
    fn turning_on_a_new_category_asks_first() {
        let srv = server();
        let a = Pc::new(&srv);
        a.store.lock().unwrap().prefs = false;
        a.enter("a", "пароль первого");
        a.agree();
        let mut st = a.store.lock().unwrap();
        st.choose("prefs", true).unwrap();
        assert_eq!(st.stage, Stage::Review);
        st.choose("prefs", false).unwrap();
        assert_eq!(st.stage, Stage::On);
    }

    #[test]
    fn two_devices_in_random_order_always_agree() {
        for round in 0..30u64 {
            let (_, a, b, _) = pair();
            let mut n = round.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
            let mut rnd = |m: usize| {
                n ^= n << 13;
                n ^= n >> 7;
                n ^= n << 17;
                (n % m as u64) as usize
            };
            for step in 0..60 {
                let p = if rnd(2) == 0 { &a } else { &b };
                let all = p.marks();
                let pick = |i: usize| all.get(i % all.len().max(1)).map(|m| m.id.clone()).unwrap_or_default();
                let dirs: Vec<String> = all.iter().filter(|m| m.is_folder()).map(|m| m.id.clone()).chain([String::new()]).collect();
                let (i, d) = (pick(rnd(99)), dirs[rnd(dirs.len())].clone());
                match rnd(8) {
                    0 | 1 => { p.add(&d, &format!("n{step}"), rnd(3) == 0); }
                    2 if !i.is_empty() => p.del(&i),
                    3 | 4 if !i.is_empty() => { let _ = marks::shift(&mut p.settings.write().unwrap().general.bookmarks, &i, &d, ""); }
                    5 if !i.is_empty() => { let _ = marks::edit(&mut p.settings.write().unwrap().general.bookmarks, &i, &format!("e{step}"), "https://e/"); }
                    6 => p.lose.set(1),
                    _ => { let _ = p.go(); }
                }
            }
            a.lose.set(0);
            b.lose.set(0);
            both(&a, &b);
            let m = a.marks();
            assert_eq!(m.iter().map(|m| &m.id).collect::<HashSet<_>>().len(), m.len());
        }
    }

    #[test]
    fn address_must_be_encrypted_or_local() {
        assert_eq!(service_url(" HTTPS://Sync.Example/Dir/ ").unwrap(), "https://sync.example/Dir");
        assert_eq!(service_url("http://127.0.0.1:8787").unwrap(), "http://127.0.0.1:8787");
        assert!(service_url("http://[::1]:1").is_ok() && service_url("http://localhost").is_ok());
        for bad in ["http://sync.example", "http://192.168.0.2:8787", "http://127.0.0.1.evil.example", "http://localhost@evil/", "ftp://x", "", "https://", "https://a b"] {
            assert!(service_url(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn works_over_a_real_connection_and_tells_when_it_is_gone() {
        let (srv, _threads) = vigil_sync::serve(server(), "127.0.0.1:0").unwrap();
        let url = service_url(&format!("http://{}", srv.server_addr())).unwrap();
        hello(&url).unwrap();
        assert!(login(&url, "a", "мимо").unwrap_err().contains("неверный"));
        let (token, account, who) = login(&url, "A", "пароль первого").unwrap();
        let st = Mutex::new(Store::default());
        st.lock().unwrap().enter(&account, &who);
        st.lock().unwrap().stage = Stage::On;
        let session = st.lock().unwrap().session.clone();
        let settings = RwLock::new(Settings::default());
        let side = Side { store: &st, settings: &settings, save: &|_, _| {} };
        side.exchange(&session, &Wire { service: url.clone(), token }, &mut Changed::default()).unwrap();
        assert!(!st.lock().unwrap().wants(&settings.read().unwrap()));
        let r = side.exchange(&session, &Wire { service: url, token: "0123abcd".into() }, &mut Changed::default());
        assert_eq!(r, Err(Fault::Expired));
        assert!(matches!(side.exchange(&session, &Wire { service: "http://127.0.0.1:1".into(), token: String::new() }, &mut Changed::default()), Err(Fault::Later(e)) if e.starts_with("нет связи")));
    }
}
