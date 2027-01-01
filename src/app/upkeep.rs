//! Обновление браузера и проверка собственных страниц.
use super::*;
use crate::update;

#[derive(Default)]
pub(super) struct Upkeep {
    /// off | none | busy | loading | ready | error
    state: &'static str,
    version: String,
    text: String,
    part: f64,
    next: Option<Instant>,
    /// Поставить и запустить заново при выходе.
    pub(super) again: bool,
}

const DAY: Duration = Duration::from_secs(86_400);

impl App {
    pub(super) fn update_state(&self) -> Value {
        let u = &self.upkeep;
        json!({"on": update::ready(), "state": u.state, "version": u.version, "text": u.text, "part": u.part})
    }

    /// Раз в сутки, если человек не запретил и сейчас не идёт игра.
    pub(super) fn update_tick(&mut self) {
        if !update::ready() || !self.settings.read().unwrap().general.updates {
            return;
        }
        if self.upkeep.next.is_none() {
            self.upkeep.next = Some(self.born + Duration::from_secs(40));
            if let Some(v) = update::waiting(&self.dir) {
                (self.upkeep.state, self.upkeep.version) = ("ready", v);
            }
        }
        if self.upkeep.next.is_some_and(|t| t <= Instant::now()) && !self.load().pause && self.upkeep.state != "ready" {
            self.update_look();
        }
    }

    pub(super) fn update_look(&mut self) {
        if matches!(self.upkeep.state, "busy" | "loading") {
            return;
        }
        self.upkeep.next = Some(Instant::now() + DAY);
        self.upkeep.state = "busy";
        let (dir, p) = (self.dir.clone(), self.proxy.clone());
        std::thread::spawn(move || {
            let say = |state: &'static str, v: &str, text: String, part: f64| {
                let _ = p.send_event(UserEvent::Update(state, v.to_string(), text, part));
            };
            match update::check() {
                Ok(None) => say("none", "", String::new(), 0.0),
                Ok(Some(n)) => {
                    say("loading", &n.version, String::new(), 0.0);
                    match update::fetch(&dir, &n, |got, all| say("loading", &n.version, String::new(), got as f64 / all as f64)) {
                        Ok(()) => say("ready", &n.version, n.notes.clone(), 1.0),
                        Err(e) => say("error", &n.version, e, 0.0),
                    }
                }
                Err(e) => say("error", "", e, 0.0),
            }
        });
        self.broadcast("update", &self.update_state());
    }

    pub(super) fn updated(&mut self, state: &'static str, version: String, text: String, part: f64) {
        let fresh = state == "ready" && self.upkeep.state != "ready";
        if state == "error" {
            log::note("обновление", &text);
        }
        (self.upkeep.state, self.upkeep.version, self.upkeep.text, self.upkeep.part) = (state, version, text, part);
        self.broadcast("update", &self.update_state());
        if fresh {
            let v = self.upkeep.version.clone();
            self.toast(&tongue::f("Готова новая версия Vigil {}", &[&v]), "Она установится, когда вы закроете браузер. Поставить сразу можно в настройках");
        }
    }

    /// Последнее дело перед выходом: всё уже сохранено.
    pub(super) fn update_finish(&self) {
        if self.upkeep.state == "ready" && (self.upkeep.again || self.settings.read().unwrap().general.updates) {
            if let Err(e) = update::apply(&self.dir, self.upkeep.again) {
                log::note("обновление", &e);
                if self.upkeep.again {
                    crate::care::restart();
                }
            }
        }
    }

    // ---------- проверка своих страниц ----------

    /// VIGIL_SELFTEST=файл: браузер сам открывает каждую свою страницу на обоих языках, записывает поломки и закрывается.
    pub(super) fn selftest_start(&mut self) {
        if std::env::var_os("VIGIL_SELFTEST").is_none() || std::env::var_os("VIGIL_DATA").is_none() {
            return;
        }
        let p = self.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            for lang in ["ru", "en"] {
                for wide in [true, false] {
                    for page in PAGES {
                        let _ = p.send_event(UserEvent::Probe(lang, wide, page, false));
                        std::thread::sleep(Duration::from_millis(650));
                        let _ = p.send_event(UserEvent::Probe(lang, wide, page, true));
                        std::thread::sleep(Duration::from_millis(120));
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(500));
            let _ = p.send_event(UserEvent::Probe("", true, "", true));
        });
    }

    pub(super) fn selftest_step(&mut self, lang: &'static str, wide: bool, page: &'static str, look: bool) {
        if lang.is_empty() {
            let r = std::mem::take(&mut *self.faults.lock().unwrap());
            let bad: usize = r.iter().map(|v| v["faults"].as_array().map_or(0, |f| f.len())).sum();
            if let Some(f) = std::env::var_os("VIGIL_SELFTEST") {
                let _ = std::fs::write(f, serde_json::to_vec_pretty(&json!({"checked": r.len(), "wanted": PAGES.len() * 4, "bad": bad, "pages": r.iter().filter(|v| v["faults"].as_array().is_none_or(|f| !f.is_empty())).collect::<Vec<_>>()})).unwrap_or_default());
            }
            let _ = self.proxy.send_event(UserEvent::Leave);
            return;
        }
        if !look {
            if self.settings.read().unwrap().general.lang != lang {
                self.settings.write().unwrap().general.lang = lang.into();
                self.changed("general.lang");
            }
            self.window.set_inner_size(if wide { LogicalSize::new(1280.0, 820.0) } else { LogicalSize::new(680.0, 520.0) });
            if let Some(v) = self.tab(self.active).and_then(|t| t.view.as_ref()) {
                let _ = v.load_url(&url::native(&url::page(page)));
            }
            return;
        }
        let views = [(page, self.tab(self.active).and_then(|t| t.view.as_ref())), ("shell", self.shell.as_ref().filter(|_| page == PAGES[0])), ("side", self.side.as_ref().filter(|_| page == PAGES[0]))];
        for (name, v) in views {
            let Some(v) = v else { continue };
            let (all, name) = (self.faults.clone(), name.to_string());
            let _ = v.evaluate_script_with_callback(include_str!("../../ui/selftest.js"), move |r| {
                // Ответ приходит строкой внутри строки.
                let v: Value = serde_json::from_str::<String>(&r).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(json!(["страница не ответила"]));
                all.lock().unwrap().push(json!({"page": name, "lang": lang, "wide": wide, "faults": v}));
            });
        }
    }
}

const PAGES: [&str; 15] = ["home", "passwords", "settings", "games", "patches", "news", "alerts", "history", "bookmarks", "downloads", "extensions", "import", "profiles", "tasks", "start"];
