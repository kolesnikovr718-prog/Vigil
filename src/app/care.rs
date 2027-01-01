//! Забота о сайтах и о себе: разрешения, сведения о соединении, упавшие и зависшие страницы,
//! очистка при выходе, трей и эфиры стримеров.
use super::*;
use crate::{care, log, onair};

/// Сайт ждёт ответа на просьбу.
pub(super) struct Plea {
    id: u32,
    tab: u32,
    site: String,
    kind: &'static str,
}

/// Неудачный переход.
pub(super) struct Fail {
    url: String,
    /// offline | dns | refused | timeout | lost | cert | bad
    why: &'static str,
    /// Что было открыто до него.
    was: String,
    /// Идёт новая попытка.
    again: bool,
}

/// Что сейчас показывает карточка.
#[derive(Clone, PartialEq)]
pub(super) enum Card {
    /// Просьба сайта: номер.
    Plea(u32),
    /// Сведения о сайте.
    Info,
    /// Страница не отвечает.
    Hung,
    /// Процесс страницы упал.
    Gone,
    /// Страница не открылась.
    Fail,
    /// Настройка левой панели.
    Side,
    /// Кем войти: подсказка для вкладки в своём окне.
    Login,
    /// Сохранить ли пароль: номер вопроса.
    Save(u32),
    /// Прошлый раз закончился сбоем, или человек сообщает о проблеме.
    Trouble,
}

/// Через сколько после «Подождать» снова спросить о зависшей странице.
const PATIENCE: Duration = Duration::from_secs(20);

/// Адрес сайта без пути: https://host[:port].
pub(super) fn origin(u: &str) -> Option<String> {
    let (scheme, rest) = u.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?.to_lowercase();
    (matches!(scheme, "http" | "https") && !host.is_empty()).then(|| format!("{scheme}://{host}"))
}

impl App {
    // ---------- карточка ----------

    /// Вкладка, о которой карточка: открытая в основном окне или в своём.
    fn card_tab(&self) -> u32 {
        self.card_for.unwrap_or(self.active)
    }

    pub(super) fn card_bounds(&self) -> Rect {
        let id = self.card_tab();
        let r = self.bounds(From::Tab(id));
        if matches!(self.card_now, Some(Card::Gone | Card::Fail)) {
            return r;
        }
        let k = self.loose_window(id).unwrap_or(&self.window).scale_factor();
        let (p, s): (LogicalPosition<f64>, LogicalSize<f64>) = (r.position.to_logical(k), r.size.to_logical(k));
        let (w, h) = self.card_size;
        if self.card_now == Some(Card::Side) {
            let all: LogicalSize<f64> = self.window.inner_size().to_logical(k);
            let (x, y) = self.card_at;
            return Rect {
                position: LogicalPosition::new(x.min(all.width - w - 8.0).max(8.0), y.min(all.height - h - 8.0).max(p.y + 8.0)).into(),
                size: LogicalSize::new(w.min(all.width - 16.0).max(1.0), h.min(s.height - 16.0).max(1.0)).into(),
            };
        }
        if self.card_now == Some(Card::Login) {
            // Под самим полем, а если снизу нет места, то как можно ниже.
            let (x, y) = self.card_at;
            return Rect {
                position: LogicalPosition::new(p.x + x.min(s.width - w - 8.0).max(0.0), p.y + y.min(s.height - h - 8.0).max(0.0)).into(),
                size: LogicalSize::new(w.min(s.width).max(1.0), h.min(s.height).max(1.0)).into(),
            };
        }
        Rect { position: LogicalPosition::new(p.x + 12.0, p.y + 8.0).into(), size: LogicalSize::new(w.min(s.width - 24.0).max(1.0), h.min(s.height - 16.0).max(1.0)).into() }
    }

    pub(super) fn show_card(&mut self, c: Card, tab: Option<u32>) {
        self.card_now = Some(c);
        let was = std::mem::replace(&mut self.card_for, tab);
        if self.card.is_none() {
            self.card = self.build(From::Card, &url::page("card")).ok();
        }
        let to = tab.and_then(|t| self.loose_window(t)).unwrap_or(&self.window);
        if let Some(v) = self.card.as_ref().filter(|_| was != tab) {
            platform::adopt(v, to);
        }
        // Показывается, когда страница карточки сообщит свой размер.
        let mut state = self.card_state();
        if self.tuning() {
            state["fresh"] = json!(true);
        }
        self.push(&self.card, "card", &state);
    }

    /// Открыто ли окошко настройки левой панели: пока оно открыто, панель не прячется.
    pub(super) fn tuning(&self) -> bool {
        self.card_now == Some(Card::Side)
    }

    /// Открывает окошко настройки левой панели или закрывает его.
    pub(super) fn tune_side(&mut self) {
        if self.tuning() {
            self.hide_card();
            return self.card_check();
        }
        if self.side_width() == 0.0 && !self.floats() || self.card_now.is_some() {
            return;
        }
        // Правее самой широкой панели, если хватает места: окошко не закрывает то, что настраивают.
        self.card_at = (520.0 * self.scale(), 150.0 * self.scale());
        self.peek_side(true);
        self.show_card(Card::Side, None);
    }

    pub(super) fn tuned(&self) {
        if self.tuning() {
            self.push(&self.card, "card", &self.card_state());
        }
    }

    pub(super) fn hide_card(&mut self) {
        if self.card_now.take().is_some() {
            if let Some(v) = &self.card {
                let _ = v.set_visible(false);
                if self.card_for.is_some() {
                    platform::adopt(v, &self.window);
                }
            }
            self.card_for = None;
        }
    }

    /// Окно вкладки сейчас исчезнет, карточка в нём не должна исчезнуть вместе с ним.
    pub(super) fn card_leaves(&mut self, tab: u32) {
        if self.card_for == Some(tab) {
            self.hide_card();
        }
    }

    /// Решает, что показать для вкладок, которые сейчас на экране.
    pub(super) fn card_check(&mut self) {
        let shown: Vec<u32> = std::iter::once(self.active).chain(self.loose.iter().map(|l| l.tab())).collect();
        let spot = |me: &Self, id: u32| me.is_loose(id).then_some(id);
        // Сведения о сайте человек открыл сам: их закрывает он или переход на другую вкладку.
        if matches!(self.card_now, Some(Card::Info | Card::Login)) && shown.contains(&self.card_tab()) && self.card_was == self.card_tab() {
            return;
        }
        for id in &shown {
            let Some(t) = self.tab(*id) else { continue };
            let c = match t.broken {
                "gone" => Card::Gone,
                "fail" => Card::Fail,
                "hung" if t.patience.is_none_or(|p| p.elapsed() > PATIENCE) => Card::Hung,
                _ => match self.pleas.iter().find(|p| p.tab == *id) {
                    Some(p) => Card::Plea(p.id),
                    None => match self.offers.iter().find(|o| o.tab == *id) {
                        Some(o) => Card::Save(o.n),
                        None if self.trouble.is_some() && *id == self.active => Card::Trouble,
                        None => continue,
                    },
                },
            };
            let place = spot(self, *id);
            if self.card_now.as_ref() != Some(&c) || self.card_for != place || self.card_was != *id {
                self.card_was = *id;
                self.show_card(c, place);
            }
            return;
        }
        if !self.tuning() {
            self.hide_card();
        }
    }

    pub(super) fn card_state(&self) -> Value {
        if self.tuning() {
            let t = &self.settings.read().unwrap().theme;
            let size: LogicalSize<f64> = self.window.inner_size().to_logical(self.window.scale_factor());
            let k = self.scale();
            return json!({"mode": "tune", "size": t.side_size.clamp(150, 480), "wide": t.side_wide || !t.side, "side": t.side, "grip": t.side_grip.clamp(10, 90), "w": size.width / k, "h": size.height / k});
        }
        let id = self.card_tab();
        let Some(t) = self.tab(id) else { return Value::Null };
        let site = origin(&t.url).unwrap_or_default();
        match &self.card_now {
            None => Value::Null,
            Some(Card::Gone) => json!({"mode": "gone", "title": t.title, "times": t.falls}),
            Some(Card::Hung) => json!({"mode": "hung", "title": t.title}),
            Some(Card::Fail) => match &t.fail {
                Some(f) => json!({"mode": "fail", "why": f.why, "again": f.again, "url": f.url, "host": host(&f.url), "back": self.can_return(id)}),
                None => Value::Null,
            },
            Some(Card::Plea(n)) => match self.pleas.iter().find(|p| p.id == *n) {
                Some(p) => json!({"mode": "plea", "id": p.id, "site": p.site, "kind": p.kind, "private": t.private, "other": p.site != site}),
                None => Value::Null,
            },
            Some(Card::Side) => Value::Null,
            Some(Card::Login) => json!({"mode": "login", "names": self.login_names()}),
            Some(Card::Trouble) => self.trouble.as_ref().map_or(Value::Null, |t| json!({"mode": "trouble", "kind": t.kind, "left": t.left.len(), "kept": self.settings.read().unwrap().general.restore})),
            Some(Card::Save(n)) => match self.offer(*n) {
                Some(o) => json!({"mode": "save", "id": o.n, "site": o.site, "user": o.user, "change": o.change}),
                None => Value::Null,
            },
            Some(Card::Info) => json!({
                "mode": "info", "site": site, "private": t.private, "security": t.security,
                "may": self.site_rules(t.private, &site), "secure": t.url.starts_with("https://"),
            }),
        }
    }

    pub(super) fn card_command(&mut self, cmd: &str, a: &Value) -> Result<Value, String> {
        let id = self.card_tab();
        match cmd {
            "card" => return Ok(self.card_state()),
            "card.size" => {
                if self.card_now.is_some() {
                    let k = self.scale();
                    self.card_size = (a["w"].as_f64().unwrap_or(1.0) * k, a["h"].as_f64().unwrap_or(1.0) * k);
                    self.place(From::Card);
                    if let Some(v) = &self.card {
                        platform::raise(v);
                        let _ = v.set_visible(true);
                        platform::raise(v);
                        if matches!(self.card_now, Some(Card::Info | Card::Side)) {
                            let _ = v.focus();
                        }
                    }
                }
            }
            "card.move" => {
                // Положение курсора берём у системы: пока окошко едет, его страница знает своё место с опозданием.
                if let Some((x, y)) = self.cursor().filter(|_| self.tuning()) {
                    if a["grab"] == true {
                        let p: LogicalPosition<f64> = self.card_bounds().position.to_logical(self.window.scale_factor());
                        self.card_grab = (x - p.x, y - p.y);
                    } else {
                        self.card_at = (x - self.card_grab.0, y - self.card_grab.1);
                        self.place(From::Card);
                    }
                }
            }
            "card.do" => match a["value"].as_str().unwrap_or_default() {
                "yes" | "no" | "later" => {
                    let yes = match a["value"].as_str() {
                        Some("yes") => Some(true),
                        Some("no") => Some(false),
                        _ => None,
                    };
                    if let Some(Card::Plea(n)) = self.card_now.clone().filter(|_| a["id"].as_u64().is_some()) {
                        if a["id"].as_u64() == Some(n as u64) {
                            self.answer_plea(n, yes);
                        }
                    }
                    if let Some(Card::Save(n)) = self.card_now.clone().filter(|c| matches!(c, Card::Save(n) if a["id"].as_u64() == Some(*n as u64))) {
                        self.offer_done(n, a["value"].as_str().unwrap_or_default());
                    }
                }
                "login" => {
                    if let Some(l) = self.login_names().get(a["id"].as_u64().unwrap_or(99) as usize).and_then(|l| l["id"].as_str().map(String::from)) {
                        self.hide_card();
                        self.login_pick(&l);
                        if let Some(v) = self.view(From::Tab(id)) {
                            let _ = v.focus();
                        }
                        self.card_check();
                    }
                }
                "wait" => {
                    if let Some(t) = self.tab_mut(id) {
                        t.patience = Some(Instant::now());
                    }
                    self.hide_card();
                }
                "again" => self.reload(id),
                "close" => self.close(id),
                "back" => self.go_back(id),
                "find" => {
                    if let Some(h) = self.tab(id).and_then(|t| t.fail.as_ref()).map(|f| host(&f.url)) {
                        // Точка между словами превратила бы запрос обратно в адрес.
                        let engine = self.settings.read().unwrap().general.search.clone();
                        self.travel(id, &url::resolve(&format!("{} ", h.trim_start_matches("www.").replace('.', " ")), &engine));
                    }
                }
                "tabs" => {
                    for l in self.trouble.as_mut().map(|t| std::mem::take(&mut t.left)).unwrap_or_default() {
                        let new = self.add_tab(l.url, l.title);
                        if let Some(t) = self.tab_mut(new) {
                            t.icon = l.icon;
                        }
                    }
                    self.dirty = true;
                    self.push_state();
                    self.push(&self.card, "card", &self.card_state());
                }
                "hide" if self.card_now == Some(Card::Trouble) => {
                    self.trouble = None;
                    self.hide_card();
                    self.card_check();
                }
                "hide" => {
                    if matches!(self.card_now, Some(Card::Info | Card::Side | Card::Login)) {
                        self.hide_card();
                        self.card_check();
                    }
                }
                _ => return Err("нет такой команды".into()),
            },
            _ => return Err("нет такой команды".into()),
        }
        Ok(Value::Null)
    }

    // ---------- отчёт о проблеме ----------

    /// «Сообщить о проблеме» из меню.
    pub(super) fn ask_trouble(&mut self) {
        self.trouble.get_or_insert(Trouble { kind: "ask", ..Trouble::default() });
        self.card_check();
    }

    /// Собирает файл в «Загрузки». Зовётся только по щелчку человека.
    pub(super) fn save_report(&mut self) -> Result<Value, String> {
        let s = self.settings.read().unwrap().clone();
        let yes = |b: bool| tongue::t(if b { "да" } else { "нет" }).to_string();
        let awake = self.tabs.iter().filter(|t| t.view.is_some()).count();
        let screens: Vec<String> = self.window.available_monitors().map(|m| format!("{}x{} {}%", m.size().width, m.size().height, (m.scale_factor() * 100.0).round())).collect();
        let mut facts: Vec<(String, String)> = vec![
            ("Версия Vigil".into(), env!("CARGO_PKG_VERSION").into()),
            ("Движок сайтов".into(), wry::webview_version().unwrap_or_default()),
        ];
        facts.extend(platform::machine());
        facts.extend([
            ("Мониторы".into(), screens.join(", ")),
            ("Работает минут".into(), (self.born.elapsed().as_secs() / 60).to_string()),
            ("Вкладок всего и загружено".into(), format!("{} / {awake}", self.tabs.len())),
            ("Тема и место вкладок".into(), format!("{}, {}", s.theme.preset, s.theme.tabs)),
            ("Блокировка рекламы".into(), yes(s.perf.adblock)),
            ("Идёт перевод".into(), yes(self.sound.is_some())),
            ("Закрылся из-за сбоя".into(), yes(self.trouble.as_ref().is_some_and(|t| t.kind == "crash"))),
        ]);
        let folder = platform::usual_folders().into_iter().next().ok_or("папка «Загрузки» не нашлась")?;
        let p = crate::report::save(&folder, &crate::report::text(&self.dir, &facts))?;
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
        self.reported = Some(p);
        Ok(json!({"name": name}))
    }

    // ---------- разрешения ----------

    fn site_rules(&self, private: bool, site: &str) -> Value {
        if private {
            json!(self.private_rules.get(site))
        } else {
            json!(self.settings.read().unwrap().general.sites.get(site))
        }
    }

    pub(super) fn plea(&mut self, id: u32, tab: u32, u: &str, kind: &'static str) {
        let Some(site) = origin(u) else { return care::answer(id, Some(false)) };
        let Some(private) = self.tab(tab).map(|t| t.private) else { return care::answer(id, Some(false)) };
        let known = if private {
            self.private_rules.get(&site).and_then(|m| m.get(kind).copied())
        } else {
            self.settings.read().unwrap().general.sites.get(&site).and_then(|m| m.get(kind).copied())
        };
        if known.is_some() {
            return care::answer(id, known);
        }
        self.pleas.push(Plea { id, tab, site, kind });
        // Страница во втором окне или в плавающем: вопрос задаём там, где человек его увидит.
        if self.away(tab) && !self.is_loose(tab) {
            let what = self.pleas.last().map(|p| p.site.clone()).unwrap_or_default();
            self.toast("Сайт просит разрешение", &what);
        }
        self.card_check();
    }

    fn answer_plea(&mut self, n: u32, yes: Option<bool>) {
        let Some(i) = self.pleas.iter().position(|p| p.id == n) else { return };
        let p = self.pleas.remove(i);
        care::answer(p.id, Some(yes == Some(true)));
        if let Some(yes) = yes {
            let private = self.tab(p.tab).is_none_or(|t| t.private);
            self.rule(private, &p.site, p.kind, Some(yes));
            // Та же просьба могла прийти и из соседней вкладки этого сайта.
            let same: Vec<u32> = self.pleas.iter().filter(|x| x.site == p.site && x.kind == p.kind && self.tab(x.tab).is_some_and(|t| t.private == private)).map(|x| x.id).collect();
            for id in same {
                care::answer(id, Some(yes));
                self.pleas.retain(|x| x.id != id);
            }
        }
        self.card_check();
    }

    fn rule(&mut self, private: bool, site: &str, kind: &str, to: Option<bool>) {
        let change = |m: &mut std::collections::BTreeMap<String, std::collections::BTreeMap<String, bool>>| {
            let r = m.entry(site.to_string()).or_default();
            match to {
                Some(v) => {
                    r.insert(kind.to_string(), v);
                }
                None => {
                    r.remove(kind);
                }
            }
            m.retain(|_, r| !r.is_empty());
        };
        if private {
            change(&mut self.private_rules);
        } else {
            change(&mut self.settings.write().unwrap().general.sites);
            self.persist();
        }
    }

    /// Вкладка закрыта или ушла на другую страницу: отвечать больше некому.
    /// Страница сменилась: сведения о прежнем сайте больше не верны.
    pub(super) fn left_page(&mut self, tab: u32) {
        if let Some(t) = self.tab_mut(tab) {
            (t.broken, t.patience, t.fail) = ("", None, None);
        }
        if self.card_now.is_some() && self.card_was == tab {
            self.hide_card();
            self.card_check();
        }
    }

    pub(super) fn drop_pleas(&mut self, tab: u32) {
        let gone: Vec<u32> = self.pleas.iter().filter(|p| p.tab == tab).map(|p| p.id).collect();
        if !gone.is_empty() {
            for id in gone {
                care::answer(id, None);
            }
            self.pleas.retain(|p| p.tab != tab);
        }
    }

    pub(super) fn site_command(&mut self, from: From, cmd: &str, a: &Value) -> Result<Value, String> {
        match cmd {
            "site.info" => {
                if self.card_now == Some(Card::Info) {
                    self.hide_card();
                    self.card_check();
                    return Ok(Value::Null);
                }
                let id = match from {
                    From::Loose(n) => self.loose.iter().find(|l| l.n() == n).map_or(self.active, |l| l.tab()),
                    _ => self.active,
                };
                if self.tab(id).is_none_or(|t| !t.url.starts_with("http") || matches!(t.broken, "gone" | "fail")) {
                    return Ok(Value::Null);
                }
                if let Some(v) = self.view(From::Tab(id)) {
                    care::secure(v, id, &self.proxy);
                }
                self.card_was = id;
                let place = self.is_loose(id).then_some(id);
                self.show_card(Card::Info, place);
            }
            "site.rule" => {
                let site = a["value"].as_str().unwrap_or_default().to_string();
                let kind = a["kind"].as_str().unwrap_or_default().to_string();
                if !care::KINDS.contains(&kind.as_str()) || origin(&site).as_deref() != Some(&site) {
                    return Err("нет такого разрешения".into());
                }
                let private = from == From::Card && self.tab(self.card_tab()).is_some_and(|t| t.private);
                self.rule(private, &site, &kind, a["to"].as_bool());
                self.push(&self.card, "card", &self.card_state());
            }
            "site.forget" => {
                let site = a["value"].as_str().unwrap_or_default();
                self.settings.write().unwrap().general.sites.remove(site);
                self.persist();
            }
            _ => return Err("нет такой команды".into()),
        }
        Ok(Value::Null)
    }

    pub(super) fn secured(&mut self, id: u32, v: Value) {
        if let Some(t) = self.tab_mut(id) {
            t.security = v;
        }
        if self.card_now == Some(Card::Info) && self.card_tab() == id {
            self.push(&self.card, "card", &self.card_state());
        }
    }

    // ---------- упавшие и зависшие страницы ----------

    pub(super) fn broken(&mut self, id: u32, what: &'static str) {
        if what == "engine" {
            return self.engine_gone();
        }
        let seen = id == self.active || self.is_loose(id);
        let Some(t) = self.tab_mut(id) else {
            if self.spare.as_ref().is_some_and(|s| s.0 == id) {
                self.spare = None;
            }
            return;
        };
        match what {
            "gone" => {
                t.falls += 1;
                let n = t.falls;
                log::note("страница", &format!("процесс вкладки завершился, раз: {n}"));
                let Some(t) = self.tab_mut(id) else { return };
                // Область мёртвой страницы больше ничего не покажет.
                t.view = None;
                t.trail.slept();
                t.turn();
                (t.loading, t.frozen) = (false, false);
                // Фоновая вкладка просто загрузится заново, когда её откроют.
                t.broken = if seen { "gone" } else { "" };
                if self.sound.as_ref().is_some_and(|s| s.tab == id) {
                    self.stop_sound();
                }
                self.drop_pleas(id);
                if self.pip == Some(id) || self.away(id) && !self.is_loose(id) {
                    if let Some(t) = self.tab_mut(id) {
                        t.broken = "";
                    }
                    self.select(id);
                }
            }
            "hung" => {
                if t.broken.is_empty() {
                    log::note("страница", "вкладка не отвечает");
                    t.broken = "hung";
                }
                // Движок не сообщает, что страница очнулась: спрашиваем её сами.
                let p = self.proxy.clone();
                if let Some(v) = self.view(From::Tab(id)) {
                    let _ = v.evaluate_script_with_callback("1", move |_| {
                        let _ = p.send_event(UserEvent::Broken(id, "alive"));
                    });
                }
            }
            _ => {
                if t.broken != "hung" {
                    return;
                }
                t.broken = "";
                t.patience = None;
            }
        }
        self.card_check();
        self.push_state();
    }

    /// Страница не открылась. Прежняя, если она была, остаётся под карточкой.
    pub(super) fn failed(&mut self, id: u32, u: &str, why: &'static str) {
        if !u.starts_with("http") || url::is_internal(u) {
            return;
        }
        let Some(t) = self.tab_mut(id) else { return };
        t.loading = false;
        let was = match t.fail.take() {
            Some(f) => f.was,
            None => t.url.clone(),
        };
        log::note("страница", &format!("не открылась: {why}"));
        t.url = url::display(u);
        t.title = host(u);
        (t.broken, t.fail) = ("fail", Some(Fail { url: u.to_string(), why, was, again: false }));
        // Область новой вкладки ещё за краем окна: карточке нужно, чтобы она встала на место.
        self.painted(From::Tab(id));
        if self.card_now == Some(Card::Fail) && self.card_was == id {
            self.push(&self.card, "card", &self.card_state());
        }
        self.card_check();
        self.push_state();
    }

    /// Есть ли куда вернуться с неоткрывшейся страницы.
    fn can_return(&self, id: u32) -> bool {
        let Some(t) = self.tab(id) else { return false };
        let kept = t.fail.as_ref().is_some_and(|f| f.was != t.url && !f.was.is_empty());
        kept && cfg!(not(windows)) || t.trail.back().is_some() || t.view.as_ref().is_some_and(|v| v.can_go_back().unwrap_or(false))
    }

    /// «Назад» с неоткрывшейся страницы. В WebKit прежняя всё ещё под карточкой, достаточно убрать карточку.
    pub(super) fn leave_failed(&mut self, id: u32) -> bool {
        let Some(t) = self.tab_mut(id).filter(|t| t.broken == "fail") else { return false };
        let f = t.fail.take();
        t.broken = "";
        self.hide_card();
        let mut done = false;
        if let (Some(f), false, Some(t)) = (f, cfg!(windows), self.tab_mut(id)) {
            let here = t.view.as_ref().and_then(|v| v.url().ok()).map(|u| url::display(&u));
            if f.was != t.url && here.as_deref() == Some(f.was.as_str()) {
                t.url = f.was;
                done = true;
            }
        }
        self.push_state();
        done
    }

    /// Загружает страницу заново, даже если её процесс упал или завис.
    pub(super) fn reload(&mut self, id: u32) {
        if let Some(f) = self.tab_mut(id).filter(|t| t.view.is_some()).and_then(|t| t.fail.as_mut()) {
            // Карточка остаётся до ответа сайта: пустая страница между попытками только мигала бы.
            f.again = true;
            let u = url::native(&f.url);
            if let Some(t) = self.tab_mut(id) {
                t.loading = true;
            }
            if let Some(v) = self.view(From::Tab(id)) {
                let _ = v.load_url(&u);
            }
            self.push(&self.card, "card", &self.card_state());
            return self.push_state();
        }
        let Some(t) = self.tab(id) else { return };
        match &t.view {
            Some(v) if t.broken.is_empty() => {
                let _ = v.reload();
            }
            _ => self.revive(id),
        }
    }

    /// Создаёт страницу вкладки заново взамен мёртвой.
    pub(super) fn revive(&mut self, id: u32) {
        let Some(t) = self.tab_mut(id) else { return };
        t.broken = "";
        t.patience = None;
        t.view = None;
        t.trail.slept();
        t.turn();
        self.hide_card();
        self.wake(id);
        if self.is_loose(id) {
            if let (Some(v), Some(w)) = (self.view(From::Tab(id)), self.loose_window(id)) {
                platform::adopt(v, w);
                let _ = v.set_visible(true);
            }
            self.place(From::Tab(id));
        } else if id == self.active {
            if let Some(v) = self.view(From::Tab(id)) {
                let _ = v.set_visible(true);
                let _ = v.focus();
            }
            self.lift();
            self.place(From::Tab(id));
        }
        self.card_check();
        self.push_state();
    }

    /// Упал весь движок: ни одна область больше не оживёт. Сохраняем вкладки и запускаемся заново.
    fn engine_gone(&mut self) {
        if std::mem::replace(&mut self.restarting, true) {
            return;
        }
        log::note("движок", "WebView2 завершился, Vigil перезапускается");
        crate::report::keep();
        self.save();
        self.saver.flush(Duration::from_secs(5));
        // Это не выход: после перезапуска человек продолжит с того же места и с теми же входами.
        care::owe(&self.dir, None);
        // Падение сразу после запуска повторилось бы: по кругу не перезапускаемся.
        if self.born.elapsed() > Duration::from_secs(60) {
            care::restart();
        }
        let _ = self.proxy.send_event(UserEvent::Leave);
    }

    // ---------- выход ----------

    /// Начинает закрытие. Возвращает true, если можно выходить сразу.
    pub fn leave(&mut self) -> bool {
        if self.restarting || self.wiping.is_some() {
            return self.restarting;
        }
        let w = self.settings.read().unwrap().general.wipe.clone();
        if w.history {
            self.history.clear();
            self.forget_copies();
            self.forget_past();
            self.closed.clear();
            self.history_dirty = true;
            self.dirty = true;
            self.downloads.clear();
            self.save_downloads();
        }
        if !w.cookies && !w.cache {
            care::owe(&self.dir, None);
            return true;
        }
        self.window.set_visible(false);
        self.loose.iter().for_each(|l| l.hide());
        // Страницы закрываем раньше очистки, иначе они запишут своё заново.
        self.sound = None;
        for t in &mut self.tabs {
            t.view = None;
        }
        self.spare = None;
        let n = Arc::new(AtomicU64::new(0));
        let mut asked = 0;
        // У сайтов и у своих страниц разные профили, чистим оба.
        for own in [true, false] {
            let Some(view) = (if own { self.shell.as_ref() } else { self.web() }) else { continue };
            let n = n.clone();
            let done = move || {
                n.fetch_add(1, Ordering::SeqCst);
            };
            asked += care::wipe(view, w.cookies, w.cache, Box::new(done)) as u64;
        }
        if asked == 0 {
            return true;
        }
        self.wiping = Some((n, asked, Instant::now()));
        false
    }

    /// Закончилась ли очистка. Дольше шести секунд не ждём: доделаем при следующем запуске.
    pub fn left(&self) -> bool {
        let Some((n, want, at)) = &self.wiping else { return false };
        let done = n.load(Ordering::SeqCst) >= *want;
        if done {
            care::owe(&self.dir, None);
        }
        done || at.elapsed() > Duration::from_secs(6)
    }

    pub fn leaving(&self) -> bool {
        self.wiping.is_some()
    }

    /// Долг по очистке на случай, если выйти как положено не получится.
    pub(super) fn owe_wipe(&self) {
        let w = self.settings.read().unwrap().general.wipe.clone();
        care::owe(&self.dir, (w.history || w.cookies || w.cache).then_some(&w));
    }

    // ---------- трей ----------

    /// Крестик основного окна. Возвращает true, если окно спряталось, а не закрывается.
    pub fn tuck(&mut self) -> bool {
        if !self.settings.read().unwrap().general.tray || self.tucked {
            return false;
        }
        if self.video_fullscreen {
            self.set_video_fullscreen(false);
        }
        self.hide_card();
        self.hide_menu(false);
        self.tucked = true;
        self.window.set_visible(false);
        // Закрытое окно не должно звучать.
        for t in self.tabs.iter().filter(|t| !self.away(t.id)) {
            if let Some(v) = &t.view {
                let _ = v.evaluate_script("for(const m of document.querySelectorAll('video,audio'))m.pause()");
                let _ = v.set_visible(false);
            }
        }
        if let Some(id) = self.sound.as_ref().map(|s| s.tab).filter(|t| !self.away(*t)) {
            let _ = id;
            self.stop_sound();
        }
        if !std::mem::replace(&mut self.settings.write().unwrap().general.tray_known, true) {
            self.toast("Vigil остался в трее", "Он сообщит о патчах, скидках и эфирах. Закрыть совсем: правая кнопка по значку");
            self.persist();
        }
        true
    }

    /// Показывает основное окно, откуда бы его ни позвали.
    pub(super) fn show_main(&mut self) {
        if std::mem::take(&mut self.tucked) {
            self.window.set_visible(true);
            if let Some(v) = self.view(From::Tab(self.active)) {
                platform::thaw(v);
                let _ = v.set_visible(true);
            }
            if let Some(t) = self.tab(self.active).filter(|t| t.view.is_none() && t.broken.is_empty()).map(|t| t.id) {
                self.select(t);
            }
            self.layout();
        }
        self.window.set_minimized(false);
        self.window.set_focus();
    }

    pub(super) fn set_tray(&self) {
        care::tray(&self.window, self.settings.read().unwrap().general.tray, &self.proxy);
    }

    pub(super) fn tray_pick(&mut self, what: &str) {
        match what {
            "private" => {
                self.show_main();
                self.key(Key::Private);
            }
            "quit" => {
                let _ = self.proxy.send_event(UserEvent::Leave);
            }
            _ => self.show_main(),
        }
    }

    // ---------- эфиры ----------

    pub(super) fn air_tick(&mut self) {
        if self.air_at > Instant::now() {
            return;
        }
        self.air_at = Instant::now() + Duration::from_secs(120);
        let names = self.settings.read().unwrap().news.streamers.clone();
        if names.is_empty() {
            return;
        }
        let (dir, p) = (self.dir.clone(), self.proxy.clone());
        std::thread::spawn(move || {
            let (all, n) = onair::check(&names, &dir, onair::ask);
            let _ = p.send_event(UserEvent::Fresh("onair", json!(all)));
            if !n.is_empty() {
                let _ = p.send_event(UserEvent::Notices(n));
            }
        });
    }

    pub(super) fn air_command(&mut self, cmd: &str, a: &Value) -> Result<Value, String> {
        let text = a["value"].as_str().unwrap_or_default();
        match cmd {
            "air" => {}
            "air.add" => {
                let n = onair::login(text).ok_or("нужно имя канала Twitch или ссылка на него")?;
                let l = &mut self.settings.write().unwrap().news.streamers;
                if l.len() >= onair::MOST {
                    return Err("каналов слишком много".into());
                }
                if !l.contains(&n) {
                    l.push(n);
                }
            }
            _ => self.settings.write().unwrap().news.streamers.retain(|n| n != text),
        }
        if cmd != "air" {
            self.persist();
            self.air_at = Instant::now();
        }
        Ok(json!({"names": self.settings.read().unwrap().news.streamers, "state": onair::load(&self.dir), "games": self.channels}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn site_is_named_without_path_and_login() {
        for (a, b) in [("https://a.b/c?d#e", Some("https://a.b")), ("http://user:x@A.b:8080/", Some("http://a.b:8080")), ("vigil://localhost/x", None), ("about:blank", None), ("https://", None)] {
            assert_eq!(origin(a).as_deref(), b, "{a}");
        }
    }
}
