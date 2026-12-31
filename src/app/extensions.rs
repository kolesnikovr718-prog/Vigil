//! Расширения: очередь просьб к движку и страница «Расширения».
use super::*;
use crate::ext::{Card, Ext, Shelf, Staged};
use crate::platform::ExtAsk;
use std::collections::VecDeque;
use std::path::Path;

/// Кому ответить, когда движок закончит.
type Asker = Option<(From, u64)>;

enum Job {
    /// Сверка списка с тем, что движок помнит в профиле.
    Check,
    Add { dir: String, why: Why, card: Option<Card>, ask: Asker },
    Set { dir: String, on: bool, ask: Asker },
    Remove { dir: String, id: String, ask: Asker },
}

#[derive(Clone, Copy, PartialEq)]
enum Why {
    New,
    Update,
    /// Движок забыл расширение или ещё не знает его.
    Again,
}

pub struct Bench {
    shelf: Shelf,
    /// Ждут согласия человека.
    staged: Vec<Staged>,
    queue: VecDeque<Job>,
    now: Option<Job>,
    checked: bool,
}

impl Bench {
    pub fn open(dir: &Path) -> (Self, Option<String>) {
        let (shelf, note) = Shelf::open(dir);
        (Self { shelf, staged: vec![], queue: VecDeque::new(), now: None, checked: false }, note)
    }
}

fn engine() -> u32 {
    wry::webview_version().ok().filter(|_| cfg!(windows)).and_then(|v| v.split('.').next()?.parse().ok()).unwrap_or(0)
}

impl App {
    pub(super) fn ext_tick(&mut self) {
        // Невидимая страница нужна недолго.
        if self.ext.now.is_none() && self.helper.as_ref().is_some_and(|h| h.2.elapsed() > Duration::from_secs(60)) {
            if let Some((id, ..)) = self.helper.take() {
                self.own.remove(&id);
            }
        }
        // Расширения движок включает сам. Сверяемся, когда человек и так открыл сайт, чтобы не держать лишнюю страницу.
        let site = self.tabs.iter().any(|t| !t.private && t.view.is_some() && self.own.get(&t.id) == Some(&false));
        if site && self.shown {
            self.ext_check();
        }
    }

    fn ext_check(&mut self) {
        if !std::mem::replace(&mut self.ext.checked, true) && !self.ext.shelf.list.is_empty() {
            self.ext_do(Job::Check);
        }
    }

    fn ext_do(&mut self, j: Job) {
        self.ext.queue.push_back(j);
        self.ext_next();
    }

    /// Просьбы идут по одной: движок не обещает порядка ответов.
    fn ext_next(&mut self) {
        if self.ext.now.is_some() {
            return;
        }
        let Some(j) = self.ext.queue.pop_front() else { return };
        let ask = match &j {
            Job::Check => ExtAsk::List,
            Job::Add { dir, .. } => ExtAsk::Add(self.ext.shelf.path(dir)),
            Job::Set { dir, on, .. } => ExtAsk::Set(self.ext.shelf.get(dir).map(|e| e.id.clone()).unwrap_or_default(), *on),
            Job::Remove { id, .. } => ExtAsk::Remove(id.clone()),
        };
        self.ext.now = Some(j);
        let p = self.proxy.clone();
        match self.web() {
            Some(v) => platform::extension(v, ask, Box::new(move |r| {
                let _ = p.send_event(UserEvent::Extension(r));
            })),
            None => {
                let _ = p.send_event(UserEvent::Extension(Err("движок не открыл профиль сайтов".into())));
            }
        }
    }

    pub(super) fn ext_answer(&mut self, r: Result<Vec<(String, String, bool)>, String>) {
        let Some(j) = self.ext.now.take() else { return };
        match j {
            Job::Check => {
                if let Ok(real) = r {
                    self.ext_compare(&real);
                }
            }
            Job::Add { dir, why, card, ask } => self.ext_added(dir, why, card, ask, r),
            Job::Set { dir, on, ask } => {
                let r = r.map(|_| {
                    if let Some(e) = self.ext.shelf.get_mut(&dir) {
                        e.enabled = on;
                        // Причину, по которой выключил сам Vigil, человек должен увидеть.
                        if on {
                            e.error.clear();
                        }
                    }
                    Value::Null
                });
                self.ext_tell(ask, r);
            }
            Job::Remove { dir, ask, .. } => {
                let r = r.map(|_| {
                    if !dir.is_empty() {
                        self.ext.shelf.drop_dir(&dir);
                    }
                    Value::Null
                });
                self.ext_tell(ask, r);
            }
        }
        self.ext.shelf.save();
        let v = self.ext_state();
        self.broadcast("extensions", &v);
        self.ext_next();
    }

    fn ext_tell(&self, ask: Asker, r: Result<Value, String>) {
        if let Some((from, id)) = ask {
            self.reply(from, id, r);
        }
    }

    fn ext_added(&mut self, dir: String, why: Why, card: Option<Card>, ask: Asker, r: Result<Vec<(String, String, bool)>, String>) {
        let got = r.and_then(|l| l.into_iter().next().ok_or("движок не ответил, установилось ли расширение".to_string()));
        match (got, why) {
            (Ok((id, ..)), _) => {
                let old = self.ext.shelf.get(&dir).cloned().unwrap_or(Ext { dir: dir.clone(), enabled: true, ..Ext::default() });
                // Обновление со своим ключом движок знает под другим номером: прежнее надо снять.
                if !old.id.is_empty() && old.id != id {
                    self.ext.queue.push_front(Job::Remove { dir: String::new(), id: old.id.clone(), ask: None });
                }
                let mut e = Ext { id: id.clone(), error: String::new(), ..old };
                if let Some(c) = card {
                    (e.name, e.version, e.agreed) = (c.name.clone(), c.version.clone(), c.asks());
                }
                let off = !e.enabled;
                // Два расширения с одним ключом движок не держит: остаётся последнее.
                let twin: Vec<String> = self.ext.shelf.list.iter().filter(|x| x.id == id && x.dir != dir).map(|x| x.dir.clone()).collect();
                for d in twin {
                    self.ext.shelf.drop_dir(&d);
                }
                self.ext.shelf.list.retain(|x| x.dir != dir);
                self.ext.shelf.list.push(e);
                self.ext.shelf.list.sort_by_key(|e| e.name.to_lowercase());
                self.ext.shelf.settle(&dir);
                if off {
                    // Движок включает всё, что ставит, а человек это выключал.
                    self.ext.queue.push_front(Job::Set { dir, on: false, ask: None });
                }
                self.ext_tell(ask, Ok(Value::Null));
            }
            (Err(e), Why::New) => {
                self.ext.shelf.drop_dir(&dir);
                self.ext_tell(ask, Err(e));
            }
            (Err(e), Why::Update) => {
                let text = if self.ext.shelf.restore(&dir) {
                    self.ext.queue.push_front(Job::Add { dir, why: Why::Again, card: None, ask: None });
                    format!("обновление не установилось, прежняя версия возвращена. Причина: {e}")
                } else {
                    format!("обновление не установилось: {e}")
                };
                self.ext_tell(ask, Err(text));
            }
            (Err(e), Why::Again) => {
                if let Some(x) = self.ext.shelf.get_mut(&dir) {
                    x.error = e;
                }
            }
        }
    }

    /// После запуска: движок мог забыть расширение, а человек — поменять его файлы.
    fn ext_compare(&mut self, real: &[(String, String, bool)]) {
        let engine = engine();
        for e in self.ext.shelf.list.clone() {
            let there = real.iter().find(|r| !e.id.is_empty() && r.0 == e.id);
            let card = ext::read(&self.ext.shelf.path(&e.dir), engine);
            let more = card.as_ref().map(|c| ext::more(&e.agreed, c)).unwrap_or_default();
            let x = self.ext.shelf.get_mut(&e.dir).unwrap();
            match card {
                Err(why) => x.error = why,
                Ok(_) if !more.is_empty() => {
                    // Согласия на новое не было. Уже запущенное с такими файлами выключаем.
                    x.error = format!("файлы расширения изменились, и теперь оно просит больше: {}. Установите его заново, чтобы разрешить", more.join(", "));
                    x.enabled = false;
                    if there.is_some_and(|t| t.2) {
                        self.ext.queue.push_back(Job::Set { dir: e.dir, on: false, ask: None });
                    }
                }
                Ok(c) => {
                    x.version = c.version;
                    x.error.clear();
                    match there {
                        None => self.ext.queue.push_back(Job::Add { dir: e.dir, why: Why::Again, card: None, ask: None }),
                        Some(t) if t.2 != e.enabled => self.ext.queue.push_back(Job::Set { dir: e.dir, on: e.enabled, ask: None }),
                        _ => {}
                    }
                }
            }
        }
    }

    fn ext_state(&self) -> Value {
        let list: Vec<Value> = self.ext.shelf.list.iter().map(|e| {
            let card = ext::read(&self.ext.shelf.path(&e.dir), 0).map(|c| c.json()).unwrap_or(Value::Null);
            json!({"dir": e.dir, "id": e.id, "name": e.name, "version": e.version, "on": e.enabled, "error": e.error, "card": card})
        }).collect();
        json!({"list": list, "busy": self.ext.now.is_some()})
    }

    pub(super) fn ext_staged(&mut self, from: From, id: u64, r: Result<Option<Staged>, String>) {
        let r = r.map(|s| {
            let Some(s) = s else { return Value::Null };
            let old = s.to.as_ref().and_then(|d| self.ext.shelf.get(d));
            let mut v = s.card.json();
            v["token"] = json!(s.token);
            if let Some(o) = old {
                v["was"] = json!(o.version);
                v["more"] = json!(ext::more(&o.agreed, &s.card));
            }
            self.ext.staged.push(s);
            v
        });
        self.reply(from, id, r);
    }

    pub(super) fn ext_command(&mut self, from: From, id: u64, cmd: &str, a: &Value) -> Option<Result<Value, String>> {
        let text = a["value"].as_str().unwrap_or_default().to_string();
        let known = self.ext.shelf.get(&text).is_some();
        let gone = || Some(Err("этого расширения уже нет в списке".to_string()));
        match cmd {
            "ext.list" => {
                self.ext_check();
                Some(Ok(self.ext_state()))
            }
            "ext.pick" => {
                if !text.is_empty() && !known {
                    return gone();
                }
                let (p, root) = (self.proxy.clone(), self.ext.shelf.root());
                let to = (!text.is_empty()).then_some(text);
                std::thread::spawn(move || {
                    let r = match platform::pick_folder(crate::tongue::t("Выберите папку расширения")) {
                        Some(f) => ext::stage(&root, Path::new(&f), engine(), to).map(Some),
                        None => Ok(None),
                    };
                    let _ = p.send_event(UserEvent::Staged(from, id, r));
                });
                None
            }
            "ext.cancel" => {
                self.ext.staged.retain(|s| s.token != text);
                ext::cancel(&self.ext.shelf.root(), &text);
                Some(Ok(Value::Null))
            }
            "ext.install" => {
                let Some(i) = self.ext.staged.iter().position(|s| s.token == text) else { return Some(Err("копия расширения не сохранилась, выберите папку ещё раз".into())) };
                let s = self.ext.staged.remove(i);
                if s.to.as_ref().is_some_and(|d| self.ext.shelf.get(d).is_none()) {
                    ext::cancel(&self.ext.shelf.root(), &s.token);
                    return gone();
                }
                match self.ext.shelf.place(&s) {
                    Ok(dir) => {
                        let why = if s.to.is_some() { Why::Update } else { Why::New };
                        self.ext_do(Job::Add { dir, why, card: Some(s.card), ask: Some((from, id)) });
                        None
                    }
                    Err(e) => {
                        ext::cancel(&self.ext.shelf.root(), &s.token);
                        Some(Err(e))
                    }
                }
            }
            _ if !known => gone(),
            "ext.set" => {
                let e = self.ext.shelf.get(&text).unwrap();
                if a["on"] == true {
                    // Включить можно только то, на что уже согласились.
                    let new = match ext::read(&self.ext.shelf.path(&text), engine()) {
                        Ok(c) => ext::more(&e.agreed, &c),
                        Err(why) => return Some(Err(why)),
                    };
                    if !new.is_empty() {
                        return Some(Err(format!("расширение просит больше, чем было разрешено: {}. Установите его заново", new.join(", "))));
                    }
                }
                self.ext_do(Job::Set { dir: text, on: a["on"] == true, ask: Some((from, id)) });
                None
            }
            "ext.remove" => {
                let real = self.ext.shelf.get(&text).unwrap().id.clone();
                self.ext_do(Job::Remove { dir: text, id: real, ask: Some((from, id)) });
                None
            }
            _ => gone(),
        }
    }
}
