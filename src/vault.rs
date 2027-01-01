//! Пароли от сайтов. Файл зашифрован целиком (AES-256-GCM), а ключ от него закрыт средствами системы:
//! DPAPI в Windows, «Связкой ключей» в macOS. На другом компьютере или у другого пользователя файл не откроется.
//!
//! Если ключ не расшифровался, прежний файл не трогаем: человек должен узнать об этом, а не потерять пароли.
use crate::config::{secret, write_atomic};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::{Path, PathBuf};

const HEAD: &[u8] = b"VGLPASS1";
/// Больше записей не бывает у живого человека, а разбор чужого файла должен иметь предел.
pub const MAX: usize = 20_000;

/// Отладочного вывода нет намеренно: пароль не должен попасть в журнал.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Login {
    pub id: String,
    /// Адрес сайта без пути: https://host[:port].
    pub site: String,
    pub user: String,
    pub pass: String,
    pub note: String,
    pub time: i64,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Body {
    logins: Vec<Login>,
    /// Сайты, на которых сохранять не предлагаем.
    never: Vec<String>,
}

pub struct Vault {
    dir: PathBuf,
    key: Option<[u8; 32]>,
    body: Body,
    /// Почему хранилище закрыто. Пока причина есть, ничего не записываем.
    pub trouble: Option<String>,
}

/// Что вышло из файла с паролями.
#[derive(Debug, Default, PartialEq)]
pub struct Sum {
    pub added: usize,
    pub had: usize,
    /// Другой пароль к тому же имени: оставлен тот, что был в Vigil.
    pub other: usize,
    /// Не сайты: приложения, Wi-Fi, пустые строки.
    pub odd: usize,
}

/// Адрес сайта без пути. Незашифрованный сайт остаётся незашифрованным: пароль от него не подойдёт к https и наоборот.
pub fn origin(u: &str) -> Option<String> {
    let u = u.trim();
    let u = if u.contains("://") { u.to_string() } else { format!("https://{u}") };
    let (scheme, rest) = u.split_once("://")?;
    let scheme = scheme.to_lowercase();
    let host = rest.split(['/', '?', '#', '\\']).next()?.rsplit('@').next()?.to_lowercase();
    let name = host.split(':').next()?;
    let good = !name.is_empty() && name.len() < 254 && !name.starts_with('.') && !host.contains(|c: char| c.is_whitespace() || c.is_control() || "\"'<>".contains(c));
    let host = match scheme.as_str() {
        "https" => host.trim_end_matches(":443"),
        "http" => host.trim_end_matches(":80"),
        _ => return None,
    };
    good.then(|| format!("{scheme}://{host}"))
}

fn bare(site: &str) -> (&str, &str) {
    let (scheme, host) = site.split_once("://").unwrap_or(("", site));
    (scheme, host.strip_prefix("www.").unwrap_or(host))
}

/// Тот же сайт: www. не в счёт. Пароль от https никогда не подходит к странице без шифрования.
fn same(a: &str, b: &str) -> bool {
    bare(a) == bare(b)
}

/// Соседний адрес того же сайта: login.example.com и example.com. Общие домены вроде github.io сайтом не считаются.
fn near(a: &str, b: &str) -> bool {
    let (x, y) = (bare(a), bare(b));
    if x.0 != "https" || y.0 != "https" || x.1.contains(':') || y.1.contains(':') {
        return false;
    }
    matches!((psl::domain_str(x.1), psl::domain_str(y.1)), (Some(p), Some(q)) if p == q)
}

impl Vault {
    fn file(dir: &Path) -> PathBuf {
        dir.join("passwords.bin")
    }
    fn lock(dir: &Path) -> PathBuf {
        dir.join("passwords.key")
    }

    pub fn open(dir: &Path) -> Self {
        let mut v = Vault { dir: dir.into(), key: None, body: Body::default(), trouble: None };
        let raw = match std::fs::read(Self::file(dir)) {
            Ok(r) => Some(r),
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(_) => {
                v.trouble = Some("файл с паролями не читается. Возможно, его держит другая программа: перезапустите Vigil".into());
                return v;
            }
        };
        match secret::load_from(&Self::lock(dir)) {
            Ok(Some(k)) => v.key = unhex(&k),
            Ok(None) => {}
            Err(_) => {
                v.trouble = Some(LOST.into());
                return v;
            }
        }
        if let Some(raw) = raw {
            match v.key.and_then(|k| unseal(&k, &raw)).and_then(|b| serde_json::from_slice(&b).ok()) {
                Some(b) => v.body = b,
                None => v.trouble = Some(LOST.into()),
            }
        }
        v
    }

    fn save(&mut self) -> Result<(), String> {
        if let Some(t) = &self.trouble {
            return Err(t.clone());
        }
        let key = match self.key {
            Some(k) => k,
            None => {
                let mut k = [0; 32];
                SystemRandom::new().fill(&mut k).map_err(|_| "система не дала случайных чисел")?;
                secret::save_to(&Self::lock(&self.dir), &k.iter().map(|b| format!("{b:02x}")).collect::<String>()).map_err(|e| format!("не получилось защитить пароли: {e}"))?;
                self.key = Some(k);
                k
            }
        };
        let body = serde_json::to_vec(&self.body).map_err(|e| e.to_string())?;
        let sealed = seal(&key, body).ok_or("не получилось зашифровать пароли")?;
        write_atomic(&Self::file(&self.dir), &sealed).map_err(|e| format!("пароли не записались: {e}"))
    }

    /// Правка, которая либо записана на диск, либо не случилась вовсе.
    fn change<T>(&mut self, f: impl FnOnce(&mut Body) -> Result<T, String>) -> Result<T, String> {
        if let Some(t) = &self.trouble {
            return Err(t.clone());
        }
        let was = (self.body.logins.clone(), self.body.never.clone());
        let r = f(&mut self.body).and_then(|v| self.save().map(|_| v));
        if r.is_err() {
            (self.body.logins, self.body.never) = was;
        }
        r
    }

    /// Откладывает нечитаемый файл и начинает с пустого.
    pub fn restart(&mut self) -> Result<(), String> {
        if self.trouble.is_none() {
            return Err("хранилище в порядке".into());
        }
        let keep = |p: PathBuf| match std::fs::rename(&p, p.with_extension(format!("old-{:x}", crate::random_u64()))) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(format!("прежний файл не убрался: {e}")),
            _ => Ok(()),
        };
        keep(Self::file(&self.dir))?;
        keep(Self::lock(&self.dir))?;
        *self = Self::open(&self.dir.clone());
        Ok(())
    }

    pub fn all(&self) -> &[Login] {
        &self.body.logins
    }
    pub fn never(&self) -> &[String] {
        &self.body.never
    }
    pub fn get(&self, id: &str) -> Option<&Login> {
        self.body.logins.iter().find(|l| l.id == id)
    }

    /// Что предложить на этой странице: сначала записи самого адреса, затем соседних адресов того же сайта.
    pub fn fits(&self, site: &str) -> Vec<&Login> {
        let mut v: Vec<&Login> = self.body.logins.iter().filter(|l| same(&l.site, site)).collect();
        v.sort_by_key(|l| std::cmp::Reverse(l.time));
        let more: Vec<&Login> = self.body.logins.iter().filter(|l| !same(&l.site, site) && near(&l.site, site)).filter(|l| !v.iter().any(|x| x.user == l.user && x.pass == l.pass)).collect();
        v.extend(more);
        v
    }

    /// Что делать с отправленной формой: None — спрашивать не о чем, Some(true) — пароль сменился.
    pub fn news(&self, site: &str, user: &str, pass: &str) -> Option<bool> {
        if self.trouble.is_some() || pass.is_empty() || self.body.never.iter().any(|n| same(n, site)) {
            return None;
        }
        let here = self.fits(site);
        if here.iter().any(|l| l.pass == pass && (l.user == user || user.is_empty())) {
            return None;
        }
        Some(self.twin(site, user).is_some())
    }

    /// Запись, которую заменит новый пароль.
    fn twin(&self, site: &str, user: &str) -> Option<&Login> {
        let mut here = self.body.logins.iter().filter(|l| same(&l.site, site));
        if user.is_empty() {
            // Смена пароля: имени в форме нет. Ясно, чей он, только если запись одна.
            let one = here.next()?;
            return here.next().is_none().then_some(one);
        }
        here.find(|l| l.user.eq_ignore_ascii_case(user))
    }

    /// Запоминает вход с сайта: новый или с новым паролем.
    pub fn keep(&mut self, site: &str, user: &str, pass: &str, now: i64) -> Result<(), String> {
        let id = self.twin(site, user).map(|l| l.id.clone());
        match id {
            Some(id) => self.change(|b| {
                if let Some(l) = b.logins.iter_mut().find(|l| l.id == id) {
                    (l.pass, l.time) = (pass.into(), now);
                }
                Ok(())
            }),
            None => self.put("", site, user, pass, "", now).map(|_| ()),
        }
    }

    /// Правка или новая запись со страницы «Пароли». Пустой пароль при правке значит «прежний».
    pub fn put(&mut self, id: &str, site: &str, user: &str, pass: &str, note: &str, now: i64) -> Result<String, String> {
        let site = origin(site).filter(|s| s.contains('.') || s.contains("localhost")).ok_or("нужен адрес сайта, например steamcommunity.com")?;
        let (user, note) = (cut(user.trim(), 300), cut(note, 2000));
        if pass.len() > 2000 {
            return Err("пароль слишком длинный".into());
        }
        if id.is_empty() && pass.is_empty() {
            return Err("нужен пароль".into());
        }
        if self.body.logins.iter().any(|l| l.id != id && same(&l.site, &site) && l.user == user) {
            return Err("такая запись уже есть: тот же сайт и то же имя".into());
        }
        self.change(|b| {
            if id.is_empty() {
                if b.logins.len() >= MAX {
                    return Err(format!("помещается до {MAX} паролей"));
                }
                let id = format!("{:016x}", crate::random_u64());
                b.logins.push(Login { id: id.clone(), site, user, pass: pass.into(), note, time: now });
                return Ok(id);
            }
            let l = b.logins.iter_mut().find(|l| l.id == id).ok_or("этой записи уже нет")?;
            (l.site, l.user, l.note, l.time) = (site, user, note, now);
            if !pass.is_empty() {
                l.pass = pass.into();
            }
            Ok(id.into())
        })
    }

    pub fn remove(&mut self, id: &str) -> Result<(), String> {
        self.change(|b| {
            b.logins.retain(|l| l.id != id);
            Ok(())
        })
    }

    pub fn clear(&mut self) -> Result<(), String> {
        if self.trouble.is_none() && self.body.logins.is_empty() && self.body.never.is_empty() {
            return Ok(());
        }
        self.change(|b| {
            *b = Body::default();
            Ok(())
        })
    }

    pub fn hush(&mut self, site: &str, on: bool) -> Result<(), String> {
        self.change(|b| {
            b.never.retain(|n| !same(n, site));
            if on {
                b.never.push(site.into());
            }
            Ok(())
        })
    }

    /// Складывает пароли из другого браузера. Свои записи никогда не заменяются.
    pub fn import(&mut self, rows: Vec<Login>, odd: usize, now: i64) -> Result<Sum, String> {
        self.change(|b| {
            let mut s = Sum { odd, ..Default::default() };
            let mut have: std::collections::HashMap<(String, String), String> = b.logins.iter().map(|l| ((key(&l.site), l.user.clone()), l.pass.clone())).collect();
            for mut l in rows {
                let k = (key(&l.site), l.user.clone());
                match have.get(&k) {
                    Some(p) if *p == l.pass => s.had += 1,
                    Some(_) => s.other += 1,
                    None if b.logins.len() >= MAX => s.odd += 1,
                    None => {
                        have.insert(k, l.pass.clone());
                        (l.id, l.time) = (format!("{:016x}", crate::random_u64()), now);
                        b.logins.push(l);
                        s.added += 1;
                    }
                }
            }
            Ok(s)
        })
    }

    /// Файл, который поймёт любой браузер.
    pub fn csv(&self) -> String {
        let q = |s: &str| if s.contains([',', '"', '\n', '\r']) || s.starts_with(' ') || s.ends_with(' ') { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
        let mut out = String::from("name,url,username,password,note\r\n");
        for l in &self.body.logins {
            let row = [bare(&l.site).1, &format!("{}/", l.site), &l.user, &l.pass, &l.note].map(q);
            out.push_str(&row.join(","));
            out.push_str("\r\n");
        }
        out
    }
}

fn key(site: &str) -> String {
    let (a, b) = bare(site);
    format!("{a}://{b}")
}

const LOST: &str = "пароли не расшифровались: они привязаны к учётной записи компьютера, на котором сохранены. Файл не тронут";

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn unhex(s: &str) -> Option<[u8; 32]> {
    let v: Option<Vec<u8>> = (0..s.len() / 2).map(|i| s.get(i * 2..i * 2 + 2).and_then(|b| u8::from_str_radix(b, 16).ok())).collect();
    v?.try_into().ok()
}

fn cipher(key: &[u8; 32]) -> Option<LessSafeKey> {
    Some(LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).ok()?))
}

fn seal(key: &[u8; 32], mut data: Vec<u8>) -> Option<Vec<u8>> {
    let mut n = [0; 12];
    SystemRandom::new().fill(&mut n).ok()?;
    cipher(key)?.seal_in_place_append_tag(Nonce::assume_unique_for_key(n), Aad::from(HEAD), &mut data).ok()?;
    Some([HEAD, &n, &data].concat())
}

fn unseal(key: &[u8; 32], raw: &[u8]) -> Option<Vec<u8>> {
    let rest = raw.strip_prefix(HEAD)?;
    let (n, data) = rest.split_at_checked(12)?;
    let mut data = data.to_vec();
    let len = cipher(key)?.open_in_place(Nonce::assume_unique_for_key(n.try_into().ok()?), Aad::from(HEAD), &mut data).ok()?.len();
    data.truncate(len);
    Some(data)
}

// ---------- файл из другого браузера ----------

/// Разбор CSV: кавычки, переводы строк внутри значений, запятая или точка с запятой.
fn table(s: &str) -> Vec<Vec<String>> {
    let s = s.trim_start_matches('\u{feff}');
    let first = s.lines().next().unwrap_or("");
    let by = if first.matches(';').count() > first.matches(',').count() { ';' } else { ',' };
    let (mut out, mut row, mut cell, mut inside) = (vec![], vec![], String::new(), false);
    let mut c = s.chars().peekable();
    while let Some(x) = c.next() {
        match x {
            '"' if inside && c.peek() == Some(&'"') => {
                c.next();
                cell.push('"');
            }
            '"' if inside => inside = false,
            '"' if cell.is_empty() => inside = true,
            x if inside => cell.push(x),
            x if x == by => row.push(std::mem::take(&mut cell)),
            '\r' if c.peek() == Some(&'\n') => {}
            '\n' | '\r' => {
                row.push(std::mem::take(&mut cell));
                out.push(std::mem::take(&mut row));
            }
            x => cell.push(x),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        out.push(row);
    }
    out.retain(|r| r.iter().any(|x| !x.is_empty()));
    out
}

const NOT_IT: &str = "это не файл с паролями. Нужен CSV, который сохраняет сам браузер: в нём есть столбцы с адресом, именем и паролем";

/// Столбцы ищем по названиям: порядок и состав у браузеров разные.
/// Возвращает записи и сколько строк оказались не про сайты.
pub fn read_csv(s: &str) -> Result<(Vec<Login>, usize), String> {
    let t = table(s);
    let head: Vec<String> = t.first().ok_or(NOT_IT)?.iter().map(|h| h.trim().to_lowercase()).collect();
    let col = |names: &[&str]| names.iter().find_map(|n| head.iter().position(|h| h == n));
    let url = col(&["url", "login_uri", "website", "web site", "origin", "hostname"]).ok_or(NOT_IT)?;
    let pass = col(&["password", "login_password"]).ok_or(NOT_IT)?;
    let user = col(&["username", "login_username", "user", "login"]).ok_or(NOT_IT)?;
    let note = col(&["note", "notes", "comment"]);
    let (mut out, mut odd) = (vec![], 0);
    for r in &t[1..] {
        let get = |i: usize| r.get(i).map_or("", |s| s.as_str());
        let p = get(pass);
        match origin(get(url)).filter(|_| get(url).contains("://") || get(url).contains('.')) {
            Some(site) if !p.is_empty() && p.len() <= 2000 && out.len() < MAX => out.push(Login { site, user: cut(get(user), 300), pass: p.into(), note: cut(note.map_or("", get), 2000), ..Default::default() }),
            _ => odd += 1,
        }
    }
    Ok((out, odd))
}

/// Похож ли файл на выгрузку паролей. Читается только первая строка.
pub fn looks_right(path: &Path) -> bool {
    use std::io::Read;
    let mut b = vec![0; 400];
    let n = std::fs::File::open(path).and_then(|mut f| f.read(&mut b)).unwrap_or(0);
    let s = String::from_utf8_lossy(&b[..n]).trim_start_matches('\u{feff}').to_lowercase();
    let first = s.lines().next().unwrap_or("");
    first.contains("url") && first.contains("password") && (first.contains("username") || first.contains("login"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("vigil-vault-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn survives_a_restart_and_leaves_nothing_readable() {
        let d = dir();
        let mut v = Vault::open(&d);
        v.keep("https://steamcommunity.com", "gordon", "crowbar-1998", 1).unwrap();
        v.hush("https://bank.example", true).unwrap();
        let raw = std::fs::read(Vault::file(&d)).unwrap();
        for s in ["gordon", "crowbar", "steam", "bank"] {
            assert!(!raw.windows(s.len()).any(|w| w == s.as_bytes()), "{s} видно в файле");
        }
        let v = Vault::open(&d);
        assert!(v.trouble.is_none() && v.all().len() == 1 && v.all()[0].pass == "crowbar-1998" && v.never().len() == 1);
    }

    #[test]
    fn a_foreign_key_never_costs_the_passwords() {
        let d = dir();
        let mut v = Vault::open(&d);
        v.keep("https://a.com", "u", "p", 1).unwrap();
        let raw = std::fs::read(Vault::file(&d)).unwrap();
        // Другой ключ, пропавший ключ и повреждённый файл: записывать поверх нельзя.
        secret::save_to(&Vault::lock(&d), &"ab".repeat(32)).unwrap();
        let mut v = Vault::open(&d);
        assert!(v.trouble.is_some() && v.all().is_empty());
        assert!(v.keep("https://b.com", "u", "p", 1).is_err() && v.clear().is_err() && v.fits("https://a.com").is_empty());
        assert_eq!(std::fs::read(Vault::file(&d)).unwrap(), raw);
        std::fs::remove_file(Vault::lock(&d)).unwrap();
        let mut v = Vault::open(&d);
        assert!(v.trouble.is_some());
        v.restart().unwrap();
        v.keep("https://b.com", "u", "p", 1).unwrap();
        assert!(Vault::open(&d).trouble.is_none());
        assert!(std::fs::read_dir(&d).unwrap().flatten().any(|f| std::fs::read(f.path()).unwrap() == raw), "прежний файл отложен, а не стёрт");
    }

    #[test]
    fn a_password_goes_only_to_its_site() {
        let mut v = Vault::open(&dir());
        v.keep("https://www.reddit.com", "a", "1", 1).unwrap();
        v.keep("https://login.example.co.uk", "b", "2", 1).unwrap();
        v.keep("https://me.github.io", "c", "3", 1).unwrap();
        v.keep("http://old.site.ru", "d", "4", 1).unwrap();
        let users = |s: &str| v.fits(s).iter().map(|l| l.user.clone()).collect::<String>();
        assert_eq!(users("https://reddit.com"), "a");
        assert_eq!(users("https://example.co.uk"), "b", "соседний адрес того же сайта");
        for bad in ["https://reddit.com.evil.ru", "https://evilreddit.com", "http://www.reddit.com", "https://reddit.com:8443", "https://other.co.uk", "https://you.github.io", "https://github.io", "https://old.site.ru", ""] {
            assert_eq!(users(bad), "", "{bad}");
        }
    }

    #[test]
    fn asks_only_about_something_new() {
        let mut v = Vault::open(&dir());
        let s = "https://a.com";
        assert_eq!(v.news(s, "u", "1"), Some(false));
        v.keep(s, "u", "1", 1).unwrap();
        assert_eq!((v.news(s, "u", "1"), v.news(s, "", "1"), v.news(s, "u", "2"), v.news(s, "w", "2"), v.news(s, "u", "")), (None, None, Some(true), Some(false), None));
        // Смена пароля без имени в форме меняет единственную запись, а из двух наугад не выбирает.
        v.keep(s, "", "2", 2).unwrap();
        assert!(v.all().len() == 1 && v.all()[0].pass == "2");
        v.keep(s, "w", "3", 3).unwrap();
        assert_eq!(v.news(s, "", "9"), Some(false));
        v.hush(s, true).unwrap();
        assert_eq!(v.news("https://www.a.com", "z", "5"), None);
    }

    #[test]
    fn reads_files_of_every_browser() {
        let one = |s: &str| {
            let (v, odd) = read_csv(s).unwrap();
            (v.iter().map(|l| format!("{}|{}|{}|{}", l.site, l.user, l.pass, l.note)).collect::<Vec<_>>(), odd)
        };
        // Chrome, Edge, Opera, Opera GX, Brave, Vivaldi.
        assert_eq!(
            one("name,url,username,password,note\nsteam,https://store.steampowered.com/login?x=1,gaben,\"a,b\"\"c\",\"две\nстроки\"\napp,android://x@com.app/,u,p,\nx,https://a.com/,u,,\n"),
            (vec!["https://store.steampowered.com|gaben|a,b\"c|две\nстроки".to_string()], 2)
        );
        // Firefox.
        assert_eq!(one("\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\",\"timeLastUsed\",\"timePasswordChanged\"\r\n\"https://accounts.firefox.com\",\"me\",\" пробел \",\"\",\"https://x\",\"{1}\",\"1\",\"1\",\"1\"\r\n"), (vec!["https://accounts.firefox.com|me| пробел |".into()], 0));
        // Яндекс, Safari и Excel, который заменил запятые.
        assert_eq!(one("\u{feff}url,username,password,comment,tags\nhttps://ya.ru,u,p,к,\n").0, ["https://ya.ru|u|p|к"]);
        assert_eq!(one("Title,URL,Username,Password,Notes,OTPAuth\nA,https://a.com/,u,p,,\n").0, ["https://a.com|u|p|"]);
        assert_eq!(one("name;url;username;password\nA;https://a.com/;u;p,1\n").0, ["https://a.com|u|p,1|"]);
        for bad in ["", "url,title\nhttps://a.com,A\n", "<html></html>", "name,url,username\n"] {
            assert!(read_csv(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn import_adds_and_never_replaces() {
        let d = dir();
        let mut v = Vault::open(&d);
        v.keep("https://www.a.com", "u", "мой", 1).unwrap();
        let file = "url,username,password\nhttps://a.com/x,u,чужой\nhttps://b.com,u,1\nhttps://b.com/login,u,1\nhttps://b.com,w,2\n";
        let (rows, odd) = read_csv(file).unwrap();
        assert_eq!(v.import(rows, odd, 5).unwrap(), Sum { added: 2, had: 1, other: 1, odd: 0 });
        assert_eq!(v.fits("https://a.com")[0].pass, "мой");
        let (rows, _) = read_csv(file).unwrap();
        assert_eq!(v.import(rows, 0, 6).unwrap().added, 0, "второй раз копий не создаёт");
        // Своя выгрузка читается обратно без потерь.
        v.put("", "c.com", "запятая, и \"кавычки\"", " п\nр ", "", 7).unwrap();
        let (back, odd) = read_csv(&v.csv()).unwrap();
        assert_eq!(odd, 0);
        assert!(v.all().iter().zip(&back).all(|(a, b)| a.site == b.site && a.user == b.user && a.pass == b.pass) && back.len() == 4);
    }

    #[test]
    fn edits_are_checked() {
        let mut v = Vault::open(&dir());
        assert!(v.put("", "не адрес", "u", "p", "", 1).is_err() && v.put("", "javascript://a.com", "u", "p", "", 1).is_err() && v.put("", "a.com", "u", "", "", 1).is_err());
        let id = v.put("", "a.com/login", "u", "p", "", 1).unwrap();
        assert!(v.put("", "https://www.a.com", "u", "q", "", 1).is_err(), "повтор");
        v.put(&id, "a.com", "u2", "", "заметка", 2).unwrap();
        let l = v.get(&id).unwrap();
        assert!(l.user == "u2" && l.pass == "p" && l.site == "https://a.com" && l.note == "заметка");
        v.remove(&id).unwrap();
        assert!(v.all().is_empty());
    }
}
