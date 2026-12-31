//! Синхронизация внутри браузера: когда начинать обмен, что показать и что записать.
use super::*;
use crate::marks::Mark;
use crate::sync::{self, Changed, Side, Stage, Store, Wire};
use std::path::Path;

pub struct Sync {
    store: Arc<Mutex<Store>>,
    settings: Arc<RwLock<Settings>>,
    saver: Arc<Saver>,
    dir: PathBuf,
    busy: Arc<AtomicBool>,
    next: Instant,
    tries: usize,
}

const EVERY: Duration = Duration::from_secs(300);
/// Сколько ждать после неудач подряд.
const RETRY: [u64; 5] = [10, 30, 60, 180, 300];

impl Sync {
    pub fn open(dir: &Path, settings: Arc<RwLock<Settings>>, saver: Arc<Saver>) -> (Self, Option<String>) {
        let (store, note) = store::load::<Store>(dir, "sync.json", "Синхронизация", |v| v);
        let mut store = store.unwrap_or_default();
        store.check(&settings.read().unwrap());
        if matches!(store.stage, Stage::On | Stage::Review) && sync::token(dir).is_none() {
            store.stage = Stage::Expired;
            store.error = "вход не сохранился на этом компьютере, войдите снова".into();
        }
        let me = Self { store: Arc::new(Mutex::new(store)), settings, saver, dir: dir.into(), busy: Arc::default(), next: Instant::now() + Duration::from_secs(5), tries: 0 };
        (me, note)
    }

    fn save(&self, st: &Store) {
        self.saver.put("sync.json", serde_json::to_vec(st).unwrap_or_default());
    }

    /// Меняет закладки. Возвращённые номера считаются удалёнными человеком.
    /// Порядок замков везде один: договорённости, затем настройки.
    pub fn edit(&self, f: impl FnOnce(&mut Vec<Mark>) -> Vec<String>) {
        let mut st = self.store.lock().unwrap();
        let gone = f(&mut self.settings.write().unwrap().general.bookmarks);
        if !gone.is_empty() && st.stage != Stage::Off {
            st.removed(&gone);
            self.save(&st);
        }
    }

    /// Здесь что-то изменилось: отправим через пару секунд, одним разом.
    pub fn soon(&mut self) {
        let st = self.store.lock().unwrap();
        if self.tries == 0 && st.stage == Stage::On && st.wants(&self.settings.read().unwrap()) {
            self.next = self.next.min(Instant::now() + Duration::from_secs(2));
        }
    }

    fn start(&self, proxy: &EventLoopProxy<UserEvent>) {
        if self.busy.swap(true, Ordering::SeqCst) {
            return;
        }
        let (store, settings, saver, dir, busy, p) = (self.store.clone(), self.settings.clone(), self.saver.clone(), self.dir.clone(), self.busy.clone(), proxy.clone());
        std::thread::spawn(move || {
            let mut seen = Changed::default();
            let (service, session) = {
                let s = store.lock().unwrap();
                (s.service.clone(), s.session.clone())
            };
            let save = |s: Option<&Settings>, st: &Store| {
                if let Some(s) = s {
                    saver.put("settings.json", serde_json::to_vec_pretty(s).unwrap_or_default());
                }
                saver.put("sync.json", serde_json::to_vec(st).unwrap_or_default());
            };
            let side = Side { store: &store, settings: &settings, save: &save };
            let r = match sync::token(&dir) {
                Some(token) => side.exchange(&session, &Wire { service, token }, &mut seen),
                None => Err(sync::Fault::Expired),
            };
            side.finish(&session, &r);
            busy.store(false, Ordering::SeqCst);
            let _ = p.send_event(UserEvent::Synced(seen, r.is_ok()));
        });
    }

    pub fn state(&self) -> Value {
        let s = self.store.lock().unwrap();
        json!({
            "service": s.service, "login": s.login, "stage": s.stage, "marks": s.marks, "prefs": s.prefs, "ok_at": s.ok_at, "error": s.error, "notes": s.notes,
            "busy": self.busy.load(Ordering::SeqCst), "waiting": s.wants(&self.settings.read().unwrap()),
            "names": sync::PREFS.iter().map(|p| p.1).collect::<Vec<_>>(),
        })
    }
}

impl App {
    pub(super) fn sync_tick(&mut self) {
        let on = self.sync.store.lock().unwrap().stage == Stage::On;
        if on && self.shown && Instant::now() >= self.sync.next {
            self.sync.next = Instant::now() + EVERY;
            self.sync.start(&self.proxy);
            self.sync_show();
        }
    }

    fn sync_show(&self) {
        self.broadcast("sync", &self.sync.state());
    }

    pub(super) fn synced(&mut self, c: Changed, ok: bool) {
        if ok {
            self.sync.tries = 0;
            self.sync.next = Instant::now() + EVERY;
        } else {
            self.sync.next = Instant::now() + Duration::from_secs(RETRY[self.sync.tries.min(RETRY.len() - 1)]);
            self.sync.tries += 1;
        }
        for path in &c.prefs {
            self.changed(path);
        }
        if c.marks && c.prefs.is_empty() {
            self.persist();
        }
        if c.marks {
            self.push_state();
        }
        self.sync.soon(); // пока шёл обмен, человек мог что-то поменять
        self.sync_show();
    }

    pub(super) fn sync_service(&mut self, from: From, id: u64, r: Result<String, String>) {
        let r = r.and_then(|u| {
            let mut st = self.sync.store.lock().unwrap();
            if st.stage != Stage::Off {
                return Err("сначала выйдите из аккаунта".into());
            }
            st.service = u;
            self.sync.save(&st);
            Ok(Value::Null)
        });
        self.reply(from, id, r);
        self.sync_show();
    }

    pub(super) fn sync_entered(&mut self, from: From, id: u64, r: Result<(String, String, String, String), String>) {
        let r = r.and_then(|(service, token, account, login)| {
            let mut st = self.sync.store.lock().unwrap();
            if st.service != service || matches!(st.stage, Stage::On | Stage::Review) {
                return Err("вход уже не нужен".into());
            }
            sync::keep_token(&self.dir, &token)?;
            st.enter(&account, &login);
            self.sync.save(&st);
            Ok(Value::Null)
        });
        (self.sync.next, self.sync.tries) = (Instant::now(), 0);
        self.reply(from, id, r);
        self.sync_show();
    }

    pub(super) fn sync_command(&mut self, from: From, id: u64, cmd: &str, a: &Value) -> Option<Result<Value, String>> {
        let text = a["value"].as_str().unwrap_or_default().to_string();
        let p = self.proxy.clone();
        match cmd {
            "sync" => return Some(Ok(self.sync.state())),
            "sync.service" => {
                if text.trim().is_empty() {
                    self.sync_service(from, id, Ok(String::new()));
                    return None;
                }
                std::thread::spawn(move || {
                    let r = sync::service_url(&text).and_then(|u| sync::hello(&u).map(|()| u));
                    let _ = p.send_event(UserEvent::SyncService(from, id, r));
                });
                return None;
            }
            "sync.login" => {
                let service = self.sync.store.lock().unwrap().service.clone();
                if service.is_empty() {
                    return Some(Err("сначала укажите адрес сервиса".into()));
                }
                let (login, password) = (a["login"].as_str().unwrap_or_default().to_string(), a["password"].as_str().unwrap_or_default().to_string());
                std::thread::spawn(move || {
                    let r = sync::login(&service, &login, &password).map(|(t, acc, l)| (service, t, acc, l));
                    let _ = p.send_event(UserEvent::SyncLogin(from, id, r));
                });
                return None;
            }
            "sync.kind" => {
                let mut st = self.sync.store.lock().unwrap();
                if let Err(e) = st.choose(&text, a["on"] == true) {
                    return Some(Err(e));
                }
                self.sync.save(&st);
                self.sync.next = Instant::now() + Duration::from_secs(1);
            }
            "sync.look" => {
                let (store, settings, dir) = (self.sync.store.clone(), self.settings.clone(), self.dir.clone());
                self.task(from, id, move || {
                    let (service, session) = {
                        let s = store.lock().unwrap();
                        (s.service.clone(), s.session.clone())
                    };
                    let token = sync::token(&dir).ok_or("войдите снова")?;
                    let side = Side { store: &store, settings: &settings, save: &|_, _| {} };
                    side.preview(&session, &Wire { service, token }).map_err(|f| match f {
                        sync::Fault::Later(e) | sync::Fault::Other(e) => e,
                        _ => "войдите снова".into(),
                    })
                });
                return None;
            }
            "sync.merge" => {
                let mut st = self.sync.store.lock().unwrap();
                if st.stage != Stage::Review {
                    return Some(Err("объединять уже нечего".into()));
                }
                st.stage = Stage::On;
                self.sync.save(&st);
                drop(st);
                (self.sync.next, self.sync.tries) = (Instant::now(), 0);
                self.sync_tick();
            }
            "sync.now" => {
                (self.sync.next, self.sync.tries) = (Instant::now(), 0);
                self.sync_tick();
            }
            "sync.off" => {
                let token = sync::token(&self.dir);
                let service = {
                    let mut st = self.sync.store.lock().unwrap();
                    let service = st.service.clone();
                    st.leave();
                    self.sync.save(&st);
                    service
                };
                if let Err(e) = sync::keep_token(&self.dir, "") {
                    return Some(Err(e));
                }
                for f in ["backup/sync.json", "sync.broken.json"] {
                    let _ = std::fs::remove_file(self.dir.join(f));
                }
                // Просим сервер забыть это устройство. Без связи вход всё равно закончен: токена здесь больше нет.
                if let Some(token) = token {
                    std::thread::spawn(move || {
                        let _ = sync::Net::call(&Wire { service, token }, "POST", "/v1/logout", None);
                    });
                }
            }
            _ => return Some(Err("неизвестная команда".into())),
        }
        self.sync_show();
        Some(Ok(Value::Null))
    }
}
