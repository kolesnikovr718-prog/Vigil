//! Сервис синхронизации Vigil: аккаунты, записи и порядок изменений.
//!
//! Порядок задаёт сервер: у каждого аккаунта свой счётчик, и каждое принятое изменение получает следующий номер.
//! Часам устройств сервер не верит и не спрашивает их.
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tiny_http::{Header, Method, Request, Response, Server};

pub const PROTOCOL: u64 = 1;
/// Что сервер согласен хранить. Всё остальное он отклоняет, даже если клиент ошибётся.
const KINDS: [&str; 2] = ["bookmark", "setting"];
const BODY: u64 = 4 << 20;
const DATA: usize = 16 << 10;
const OPS: usize = 500;
const RECORDS: i64 = 40_000;
const PAGE: i64 = 1000;
/// Ответы на операции помнятся месяц: дольше потерянный ответ не ждут.
const KEEP_OPS: i64 = 30 * 86_400;
const TRIES: u32 = 5;
const LOCK: Duration = Duration::from_secs(60);

type Sql<T> = rusqlite::Result<T>;

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}
fn random() -> String {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).expect("нет источника случайности");
    hex(&b)
}
fn sha(s: &str) -> String {
    hex(&Sha256::digest(s))
}
fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn seal(password: &str) -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("нет источника случайности");
    let salt = SaltString::encode_b64(&b).expect("соль");
    Argon2::default().hash_password(password.as_bytes(), &salt).expect("хеш пароля").to_string()
}
fn matches(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok())
}

pub struct Store {
    db: Mutex<Connection>,
    fails: Mutex<HashMap<String, (u32, Instant)>>,
    /// Проверяется вместо настоящего, когда такого логина нет: иначе по времени ответа их можно перебирать.
    decoy: String,
}

/// Код ответа и тело.
type Reply = (u16, Value);

fn fail(code: u16, why: &str) -> Reply {
    (code, json!({"error": why}))
}

impl Store {
    /// `:memory:` держит всё в памяти.
    pub fn open(path: &Path) -> Sql<Self> {
        let db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(5))?;
        db.pragma_update(None, "journal_mode", "wal")?;
        db.pragma_update(None, "synchronous", "full")?;
        db.pragma_update(None, "foreign_keys", true)?;
        db.execute_batch(
            "create table if not exists accounts(id text primary key, login text not null unique, hash text not null, seq integer not null default 0);
             create table if not exists tokens(hash text primary key, account text not null references accounts(id) on delete cascade, device text not null, made integer not null);
             create table if not exists records(account text not null references accounts(id) on delete cascade, kind text not null, id text not null,
                seq integer not null, data text, primary key(account, kind, id)) without rowid;
             create index if not exists by_seq on records(account, kind, seq);
             create table if not exists ops(account text not null references accounts(id) on delete cascade, op text not null, result text not null, at integer not null,
                primary key(account, op)) without rowid;
             create index if not exists by_age on ops(at);",
        )?;
        Ok(Self { db: Mutex::new(db), fails: Mutex::default(), decoy: seal("нет такого") })
    }

    // ---------- аккаунты ----------

    pub fn add_user(&self, login: &str, password: &str) -> Result<(), String> {
        let login = login.trim().to_lowercase();
        if login.is_empty() || login.chars().count() > 64 || login.contains(char::is_whitespace) {
            return Err("логин: до 64 знаков, без пробелов".into());
        }
        good_password(password)?;
        let n = self.db.lock().unwrap().execute("insert or ignore into accounts(id, login, hash) values(?, ?, ?)", params![random(), login, seal(password)]).map_err(|e| e.to_string())?;
        if n == 1 { Ok(()) } else { Err("такой логин уже есть".into()) }
    }

    /// Новый пароль заодно выводит из аккаунта все устройства.
    pub fn set_password(&self, login: &str, password: &str) -> Result<(), String> {
        good_password(password)?;
        let db = self.db.lock().unwrap();
        let login = login.trim().to_lowercase();
        let n = db.execute("update accounts set hash = ? where login = ?", params![seal(password), login]).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("такого логина нет".into());
        }
        db.execute("delete from tokens where account = (select id from accounts where login = ?)", [login]).map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn remove_user(&self, login: &str) -> Result<(), String> {
        let n = self.db.lock().unwrap().execute("delete from accounts where login = ?", [login.trim().to_lowercase()]).map_err(|e| e.to_string())?;
        if n == 1 { Ok(()) } else { Err("такого логина нет".into()) }
    }

    fn login(&self, b: &Value) -> Sql<Reply> {
        let (Some(login), Some(pass)) = (b["login"].as_str(), b["password"].as_str()) else { return Ok(fail(400, "нужны логин и пароль")) };
        let login: String = login.trim().to_lowercase().chars().take(64).collect();
        {
            let mut f = self.fails.lock().unwrap();
            f.retain(|_, v| v.1.elapsed() < LOCK);
            // Счётчик растёт до проверки пароля: одновременные попытки его не обойдут.
            let n = f.entry(login.clone()).or_insert((0, Instant::now()));
            if n.0 >= TRIES {
                return Ok(fail(429, "слишком много попыток, подождите минуту"));
            }
            *n = (n.0 + 1, Instant::now());
        }
        let found: Option<(String, String)> = self.db.lock().unwrap().query_row("select id, hash from accounts where login = ?", [&login], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
        let good = matches(pass, found.as_ref().map_or(&self.decoy, |f| &f.1));
        let Some((id, _)) = found.filter(|_| good) else { return Ok(fail(401, "неверный логин или пароль")) };
        self.fails.lock().unwrap().remove(&login);
        let token = random();
        let device: String = b["device"].as_str().unwrap_or("").chars().take(64).collect();
        self.db.lock().unwrap().execute("insert into tokens values(?, ?, ?, ?)", params![sha(&token), id, device, now()])?;
        Ok((200, json!({"token": token, "account": id, "login": login})))
    }

    fn account(&self, token: &str) -> Sql<Option<String>> {
        self.db.lock().unwrap().query_row("select account from tokens where hash = ?", [sha(token)], |r| r.get(0)).optional()
    }

    // ---------- записи ----------

    fn changes(&self, account: &str, kind: &str, since: i64) -> Sql<Reply> {
        if !KINDS.contains(&kind) {
            return Ok(fail(400, "неизвестный вид данных"));
        }
        let db = self.db.lock().unwrap();
        let head: i64 = db.query_row("select seq from accounts where id = ?", [account], |r| r.get(0))?;
        if since > head {
            // Клиент знает больше сервера: базу восстановили из старой копии.
            return Ok((409, json!({"error": "сервер восстановлен из копии", "reset": true})));
        }
        let mut q = db.prepare_cached("select id, seq, data from records where account = ? and kind = ? and seq > ? order by seq limit ?")?;
        let mut items: Vec<Value> = q.query_map(params![account, kind, since, PAGE + 1], |r| Ok(item(&r.get::<_, String>(0)?, r.get(1)?, r.get(2)?)))?.collect::<Sql<_>>()?;
        let more = items.len() as i64 > PAGE;
        items.truncate(PAGE as usize);
        let next = if more { items.last().map_or(json!(head), |i| i["seq"].clone()) } else { json!(head) };
        Ok((200, json!({"items": items, "next": next, "more": more})))
    }

    fn push(&self, account: &str, body: &Value) -> Sql<Reply> {
        let Some(ops) = body["ops"].as_array().filter(|o| o.len() <= OPS) else { return Ok(fail(400, "нужен список не длиннее 500 операций")) };
        let mut db = self.db.lock().unwrap();
        // Всё одной транзакцией: сбой посреди пачки не оставит её принятой наполовину.
        let t = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        t.execute("delete from ops where at < ?", [now() - KEEP_OPS])?;
        let mut count: i64 = t.query_row("select count(*) from records where account = ?", [account], |r| r.get(0))?;
        let mut out = vec![];
        for o in ops {
            let Some(op) = o["op"].as_str().filter(|s| (8..=64).contains(&s.len())) else {
                out.push(json!({"status": "bad", "why": "нет номера операции"}));
                continue;
            };
            // Операция уже приходила, но ответ до клиента не дошёл: отвечаем так же и ничего не меняем.
            let had: Option<String> = t.query_row("select result from ops where account = ? and op = ?", [account, op], |r| r.get(0)).optional()?;
            if let Some(r) = had {
                out.push(serde_json::from_str(&r).unwrap_or_default());
                continue;
            }
            let mut r = apply(&t, account, o, &mut count)?;
            r["op"] = json!(op);
            t.execute("insert into ops values(?, ?, ?, ?)", params![account, op, r.to_string(), now()])?;
            out.push(r);
        }
        t.commit()?;
        Ok((200, json!({"results": out})))
    }

    // ---------- запросы ----------

    pub fn answer(&self, method: &str, path: &str, query: &str, token: Option<&str>, body: &[u8]) -> Reply {
        self.route(method, path, query, token, body).unwrap_or_else(|e| {
            eprintln!("ошибка базы: {:?}", e.sqlite_error_code());
            fail(500, "сервис не смог обратиться к своей базе")
        })
    }

    fn route(&self, method: &str, path: &str, query: &str, token: Option<&str>, body: &[u8]) -> Sql<Reply> {
        let json = || serde_json::from_slice::<Value>(body).ok().filter(Value::is_object);
        match (method, path) {
            ("GET", "/v1/hello") => return Ok((200, json!({"service": "vigil-sync", "protocol": PROTOCOL}))),
            ("POST", "/v1/login") => return json().map_or(Ok(fail(400, "запрос не разобран")), |b| self.login(&b)),
            _ => {}
        }
        // Чей это аккаунт, решает только токен. Номеров аккаунтов в запросах нет.
        let Some(account) = (match token { Some(t) => self.account(t)?, None => None }) else { return Ok(fail(401, "войдите снова")) };
        match (method, path) {
            ("GET", "/v1/changes") => {
                let q: HashMap<&str, &str> = query.split('&').filter_map(|p| p.split_once('=')).collect();
                let since = q.get("since").and_then(|s| s.parse().ok()).filter(|s| *s >= 0).unwrap_or(0);
                self.changes(&account, q.get("kind").unwrap_or(&""), since)
            }
            ("POST", "/v1/push") => json().map_or(Ok(fail(400, "запрос не разобран")), |b| self.push(&account, &b)),
            ("POST", "/v1/logout") => {
                self.db.lock().unwrap().execute("delete from tokens where hash = ?", [sha(token.unwrap_or_default())])?;
                Ok((200, json!({})))
            }
            _ => Ok(fail(404, "нет такого адреса")),
        }
    }
}

fn good_password(p: &str) -> Result<(), String> {
    if (10..=200).contains(&p.chars().count()) { Ok(()) } else { Err("пароль: от 10 до 200 знаков".into()) }
}

/// Без данных — запись удалена.
fn item(id: &str, seq: i64, data: Option<String>) -> Value {
    json!({"id": id, "seq": seq, "data": data.and_then(|d| serde_json::from_str::<Value>(&d).ok())})
}

/// `base` — номер версии, которую клиент видел последней. Если запись с тех пор изменилась, решает клиент:
/// он получает нынешнюю версию, складывает правки и присылает новую операцию.
fn apply(t: &rusqlite::Transaction, account: &str, o: &Value, count: &mut i64) -> Sql<Value> {
    let bad = |why: &str| Ok(json!({"status": "bad", "why": why}));
    let (Some(kind), Some(id), Some(base)) = (o["kind"].as_str(), o["id"].as_str(), o["base"].as_i64()) else { return bad("операция не разобрана") };
    if !KINDS.contains(&kind) || id.is_empty() || id.len() > 100 {
        return bad("неизвестный вид данных");
    }
    let data = match &o["data"] {
        Value::Null => None,
        d @ Value::Object(_) => Some(d.to_string()),
        _ => return bad("данные не разобраны"),
    };
    if data.as_ref().is_some_and(|d| d.len() > DATA) {
        return bad("запись слишком длинная");
    }
    let old: Option<(i64, Option<String>)> =
        t.query_row("select seq, data from records where account = ? and kind = ? and id = ?", [account, kind, id], |r| Ok((r.get(0)?, r.get(1)?))).optional()?;
    if let Some((seq, had)) = &old {
        if *had == data {
            return Ok(json!({"status": "ok", "seq": seq}));
        }
        // Удалённое не возвращается: номер записи второй раз не используется.
        if *seq != base || had.is_none() {
            return Ok(json!({"status": "conflict", "item": item(id, *seq, had.clone())}));
        }
    } else {
        if *count >= RECORDS {
            return bad("в аккаунте больше нет места");
        }
        *count += 1;
    }
    let seq: i64 = t.query_row("update accounts set seq = seq + 1 where id = ? returning seq", [account], |r| r.get(0))?;
    t.execute("insert or replace into records values(?, ?, ?, ?, ?)", params![account, kind, id, seq, data])?;
    Ok(json!({"status": "ok", "seq": seq}))
}

fn respond(store: &Store, mut r: Request) {
    let started = Instant::now();
    let method = r.method().clone();
    let full = r.url().to_string();
    let (path, query) = full.split_once('?').unwrap_or((&full, ""));
    let token = r.headers().iter().find(|h| h.field.equiv("authorization")).and_then(|h| h.value.as_str().strip_prefix("Bearer ").map(String::from));
    let mut body = vec![];
    let read = r.as_reader().take(BODY + 1).read_to_end(&mut body);
    let (code, v) = match read {
        Err(_) => fail(400, "запрос оборвался"),
        Ok(_) if body.len() as u64 > BODY => fail(413, "запрос слишком большой"),
        Ok(_) if !matches!(method, Method::Get | Method::Post) => fail(405, "нельзя"),
        Ok(_) => store.answer(method.as_str(), path, query, token.as_deref(), &body),
    };
    // В журнал идут только адрес, код и время: ни токенов, ни логинов, ни закладок.
    let shown = if path.starts_with("/v1/") && path.len() < 20 { path } else { "?" };
    println!("{} {method} {shown} {code} {} мс", now(), started.elapsed().as_millis());
    let head = |k: &str, v: &str| Header::from_bytes(k, v).unwrap();
    let out = Response::from_string(v.to_string())
        .with_status_code(code)
        .with_header(head("content-type", "application/json; charset=utf-8"))
        .with_header(head("cache-control", "no-store"))
        .with_header(head("x-content-type-options", "nosniff"));
    let _ = r.respond(out);
}

/// Запускает приём запросов и возвращает адрес. Порт 0 — любой свободный.
pub fn serve(store: Arc<Store>, listen: &str) -> Result<(Arc<Server>, Vec<std::thread::JoinHandle<()>>), String> {
    let server = Arc::new(Server::http(listen).map_err(|e| format!("не удалось занять {listen}: {e}"))?);
    let threads = (0..4)
        .map(|_| {
            let (server, store) = (server.clone(), store.clone());
            std::thread::spawn(move || {
                while let Ok(r) = server.recv() {
                    respond(&store, r);
                }
            })
        })
        .collect();
    Ok((server, threads))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> Store {
        let s = Store::open(Path::new(":memory:")).unwrap();
        s.add_user("Аня", "длинный пароль").unwrap();
        s.add_user("boris", "другой пароль").unwrap();
        s
    }
    fn login(s: &Store, who: &str, p: &str) -> String {
        let (code, v) = s.answer("POST", "/v1/login", "", None, json!({"login": who, "password": p}).to_string().as_bytes());
        assert_eq!(code, 200, "{v}");
        v["token"].as_str().unwrap().into()
    }
    fn push(s: &Store, t: &str, op: &str, id: &str, base: i64, data: Value) -> Value {
        let b = json!({"ops": [{"op": op, "kind": "bookmark", "id": id, "base": base, "data": data}]});
        s.answer("POST", "/v1/push", "", Some(t), b.to_string().as_bytes()).1["results"][0].clone()
    }
    fn pull(s: &Store, t: &str, since: i64) -> Value {
        s.answer("GET", "/v1/changes", &format!("kind=bookmark&since={since}"), Some(t), b"").1
    }

    #[test]
    fn repeated_operation_changes_nothing() {
        let s = store();
        let t = login(&s, "аня", "длинный пароль");
        let a = push(&s, &t, "op-000001", "x", 0, json!({"t": "1"}));
        assert_eq!((a["status"].as_str(), a["seq"].as_i64()), (Some("ok"), Some(1)));
        push(&s, &t, "op-000002", "x", 1, json!({"t": "2"}));
        assert_eq!(push(&s, &t, "op-000001", "x", 0, json!({"t": "1"})), a, "ответ тот же");
        let p = pull(&s, &t, 0);
        assert_eq!((p["items"][0]["data"]["t"].as_str(), p["next"].as_i64(), p["items"].as_array().unwrap().len()), (Some("2"), Some(2), 1));
    }

    #[test]
    fn stale_version_is_refused_and_deleted_stays_deleted() {
        let s = store();
        let t = login(&s, "аня", "длинный пароль");
        push(&s, &t, "op-000001", "x", 0, json!({"t": "1"}));
        push(&s, &t, "op-000002", "x", 1, json!({"t": "2"}));
        let r = push(&s, &t, "op-000003", "x", 1, json!({"t": "3"}));
        assert_eq!((r["status"].as_str(), r["item"]["data"]["t"].as_str()), (Some("conflict"), Some("2")));
        push(&s, &t, "op-000004", "x", 2, Value::Null);
        for (op, base) in [("op-000005", 0), ("op-000006", 1), ("op-000007", 3)] {
            let r = push(&s, &t, op, "x", base, json!({"t": "назад"}));
            assert_eq!((r["status"].as_str(), r["item"]["data"].is_null()), (Some("conflict"), true));
        }
        assert_eq!(pull(&s, &t, 2)["items"], json!([{"id": "x", "seq": 3, "data": null}]));
        assert_eq!(push(&s, &t, "op-000008", "x", 1, Value::Null)["status"], "ok", "удалить удалённое можно");
    }

    #[test]
    fn accounts_do_not_see_each_other() {
        let s = store();
        let (a, b) = (login(&s, "аня", "длинный пароль"), login(&s, "BORIS", "другой пароль"));
        push(&s, &a, "op-000001", "x", 0, json!({"t": "Анина"}));
        assert_eq!(pull(&s, &b, 0)["items"], json!([]));
        // Те же номера операции и записи в другом аккаунте независимы.
        assert_eq!(push(&s, &b, "op-000001", "x", 0, json!({"t": "Борина"}))["seq"], 1);
        assert_eq!(pull(&s, &a, 0)["items"][0]["data"]["t"], "Анина");
        for t in [None, Some(""), Some("чужой")] {
            assert_eq!(s.answer("GET", "/v1/changes", "kind=bookmark", t, b"").0, 401);
            assert_eq!(s.answer("POST", "/v1/push", "", t, b"{\"ops\":[]}").0, 401);
        }
        s.answer("POST", "/v1/logout", "", Some(&a), b"");
        assert_eq!(s.answer("GET", "/v1/changes", "kind=bookmark", Some(&a), b"").0, 401);
        s.set_password("boris", "совсем новый пароль").unwrap();
        assert_eq!(s.answer("GET", "/v1/changes", "kind=bookmark", Some(&b), b"").0, 401);
    }

    #[test]
    fn rubbish_is_refused() {
        let s = store();
        let t = login(&s, "аня", "длинный пароль");
        for o in [json!({}), json!({"op": "op-000001", "kind": "history", "id": "x", "base": 0, "data": {}}), json!({"op": "op-000002", "kind": "bookmark", "id": "x", "base": 0, "data": "s"}),
            json!({"op": "op-000003", "kind": "bookmark", "id": "x", "base": 0, "data": {"t": "я".repeat(DATA)}})] {
            let r = s.answer("POST", "/v1/push", "", Some(&t), json!({"ops": [o]}).to_string().as_bytes()).1;
            assert_eq!(r["results"][0]["status"], "bad", "{r}");
        }
        assert_eq!(pull(&s, &t, 0)["next"], 0);
        assert_eq!(s.answer("GET", "/v1/changes", "kind=bookmark&since=5", Some(&t), b"").0, 409);
        assert_eq!(s.answer("POST", "/v1/push", "", Some(&t), b"[").0, 400);
        assert!(s.add_user("аня", "длинный пароль").is_err() && s.add_user("new", "коротко").is_err());
    }

    #[test]
    fn password_guessing_is_slowed_down() {
        let s = store();
        let go = |who: &str, p: &str| s.answer("POST", "/v1/login", "", None, json!({"login": who, "password": p}).to_string().as_bytes()).0;
        for _ in 0..TRIES {
            assert_eq!(go("аня", "мимо"), 401);
        }
        assert_eq!(go("аня", "длинный пароль"), 429);
        assert_eq!(go("boris", "другой пароль"), 200);
        assert_eq!(go("никто", "x"), 401);
    }

    #[test]
    fn long_lists_come_in_pages() {
        let s = store();
        let t = login(&s, "аня", "длинный пароль");
        for part in 0..5 {
            let ops: Vec<Value> = (0..OPS).map(|i| json!({"op": format!("op-{part}-{i:05}"), "kind": "bookmark", "id": format!("{part}-{i}"), "base": 0, "data": {"t": i}})).collect();
            assert_eq!(s.answer("POST", "/v1/push", "", Some(&t), json!({"ops": ops}).to_string().as_bytes()).0, 200);
        }
        let (mut since, mut got) = (0, 0);
        loop {
            let p = pull(&s, &t, since);
            got += p["items"].as_array().unwrap().len();
            since = p["next"].as_i64().unwrap();
            if p["more"] != true {
                break;
            }
        }
        assert_eq!((got, since), (2500, 2500));
    }
}
