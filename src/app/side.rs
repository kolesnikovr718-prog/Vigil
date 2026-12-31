//! Боковая панель закрепов и полоса вкладок снизу.
use super::*;
use crate::pins;

/// Ширина панели: со всеми названиями и только со значками.
const WIDE: f64 = 224.0;
const SLIM: f64 = 58.0;

impl App {
    /// top | bottom | left
    pub(super) fn layout_kind(&self) -> &'static str {
        match self.settings.read().unwrap().theme.tabs.as_str() {
            "left" => "left",
            "bottom" => "bottom",
            _ => "top",
        }
    }

    /// Отдельная панель нужна, только когда вкладки не сбоку: иначе закрепы стоят над ними.
    pub(super) fn side_width(&self) -> f64 {
        let t = &self.settings.read().unwrap().theme;
        if t.tabs == "left" || !t.side || self.video_fullscreen {
            return 0.0;
        }
        (if t.side_wide { WIDE } else { SLIM }) * self.scale()
    }

    /// Видны ли закрепы: тогда их вкладки не повторяются в полосе.
    pub(super) fn pins_shown(&self) -> bool {
        let t = &self.settings.read().unwrap().theme;
        t.tabs == "left" || t.side
    }

    /// Живёт ли вкладка в панели закрепов, а не в полосе.
    pub(super) fn in_side(&self, t: &Tab) -> bool {
        t.pin > 0 && self.pins_shown() && self.pins.iter().any(|p| p.id == t.pin)
    }

    pub(super) fn pins_state(&self) -> Value {
        json!(self
            .pins
            .iter()
            .map(|p| {
                let t = self.tabs.iter().find(|t| t.pin == p.id && t.view.is_some()).or_else(|| self.tabs.iter().find(|t| t.pin == p.id));
                json!({
                    "id": p.id, "parent": p.parent, "folder": p.folder, "open": p.open, "title": p.title, "url": p.url,
                    "icon": t.map(|t| t.icon.as_str()).filter(|i| !i.is_empty()).unwrap_or(&p.icon),
                    "tab": t.map(|t| t.id), "awake": t.is_some_and(|t| t.view.is_some()), "loading": t.is_some_and(|t| t.loading),
                    "on": t.is_some_and(|t| t.id == self.active), "muted": t.is_some_and(|t| t.muted),
                    "live": t.is_some_and(|t| self.sound.as_ref().is_some_and(|s| s.tab == t.id)),
                    "away": t.is_some_and(|t| self.away(t.id)),
                })
            })
            .collect::<Vec<_>>())
    }

    pub(super) fn save_pins(&self) {
        self.saver.put("pins.json", serde_json::to_vec(&self.pins).unwrap_or_default());
    }

    /// Создаёт области, которые нужны нынешнему расположению, и убирает лишние.
    pub(super) fn sides(&mut self) {
        let (kind, w) = (self.layout_kind(), self.side_width());
        if kind == "bottom" && self.strip.is_none() {
            self.strip = self.build(From::Strip, &url::page("strip")).ok();
        } else if kind != "bottom" {
            self.strip = None;
        }
        if w > 0.0 && self.side.is_none() {
            self.side = self.build(From::Side, &url::page("side")).ok();
        } else if w == 0.0 && !self.video_fullscreen && !self.sliding(From::Tab(self.active)) {
            self.side = None;
        }
    }

    /// Меняет панель плавно: она стоит на месте, а страница съезжает с неё или наезжает обратно.
    /// Двигается одна область, и её размер за всё движение меняется один раз, поэтому рывков нет.
    pub(super) fn set_side(&mut self, on: bool, wide: bool) {
        let was = self.side_width();
        {
            let t = &mut self.settings.write().unwrap().theme;
            (t.side, t.side_wide) = (on, wide);
        }
        self.persist();
        let now = self.side_width();
        let id = self.active;
        if now > 0.0 {
            self.sides();
        }
        if was == now || !self.shown || self.layout_kind() == "left" {
            self.layout();
            return self.push_state();
        }
        if let Some(v) = &self.side {
            let _ = v.set_visible(true);
        }
        // При открытии панель сразу получает новую ширину, при закрытии прежнюю сохраняет до конца.
        if now > was {
            self.place(From::Side);
        }
        self.hide_menu(false);
        self.settle();
        self.slides.retain(|s| s.who != From::Tab(id));
        let ms = if self.motion() { 300.0 } else { 1.0 };
        self.slides.push(Slide { who: From::Tab(id), from: was - now, to: 0.0, at: Instant::now(), ms, moving: false, stay: true });
        self.lift();
        if now < was {
            // Страница заранее получает полную ширину: справа не мелькнёт пустая полоса.
            self.place(From::Tab(id));
        }
        self.frames.run(true);
        self.push_state();
    }

    /// Порядок слоёв: закрепы под страницей, полосы и панель переводчика над ней.
    pub(super) fn lift(&self) {
        if let Some(v) = self.view(From::Tab(self.active)).filter(|_| !self.away(self.active)) {
            platform::raise(v);
        }
        for v in [&self.panel, &self.shell, &self.strip, &self.card].into_iter().flatten() {
            platform::raise(v);
        }
    }

    /// Страница доехала.
    pub(super) fn side_settled(&mut self) {
        if self.side_width() == 0.0 && !self.video_fullscreen {
            self.side = None;
        } else {
            self.place(From::Side);
        }
        if self.card.is_some() {
            self.place(From::Card);
        }
    }

    /// Открывает закреп: его вкладку или новую.
    pub(super) fn open_pin(&mut self, id: u32) {
        let Some(p) = self.pins.iter().find(|p| p.id == id && !p.folder).cloned() else { return };
        if let Some(t) = self.tabs.iter().find(|t| t.pin == id).map(|t| t.id) {
            let space = self.space;
            if let Some(t) = self.tab_mut(t) {
                // Закрепы общие для всех пространств.
                t.space = space;
            }
            return self.select(t);
        }
        let t = self.add_tab(p.url, p.title);
        if let Some(t) = self.tab_mut(t) {
            (t.pin, t.icon) = (id, p.icon);
        }
        self.select(t);
    }

    pub(super) fn pin_tab(&mut self, id: u32, parent: u32, before: u32) -> Result<(), String> {
        let Some(t) = self.tab(id) else { return Ok(()) };
        if t.private {
            return Err("приватную вкладку закрепить нельзя: её адрес остался бы на диске".into());
        }
        if self.pins.iter().any(|p| p.id == t.pin && t.pin > 0) {
            return Ok(());
        }
        let (title, u, icon) = (t.title.clone(), t.url.clone(), t.icon.clone());
        let n = pins::add(&mut self.pins, &title, &u, &icon, parent)?;
        if before > 0 {
            pins::shift(&mut self.pins, n, parent, before);
        }
        if let Some(t) = self.tab_mut(id) {
            t.pin = n;
        }
        self.dirty = true;
        self.save_pins();
        if !self.pins_shown() {
            let wide = self.settings.read().unwrap().theme.side_wide;
            self.set_side(true, wide);
        }
        self.push_state();
        Ok(())
    }

    fn unpin(&mut self, id: u32) {
        pins::remove(&mut self.pins, id);
        // Открытая страница остаётся обычной вкладкой.
        for t in self.tabs.iter_mut().filter(|t| t.pin == id) {
            t.pin = 0;
        }
    }

    pub(super) fn pin_command(&mut self, cmd: &str, a: &Value) -> Result<Value, String> {
        let n = |k: &str| a[k].as_u64().unwrap_or(0) as u32;
        let text = a["value"].as_str().unwrap_or_default();
        match cmd {
            "pin.open" => {
                self.open_pin(n("id"));
                return Ok(Value::Null);
            }
            "pin.shut" => {
                if let Some(t) = self.tabs.iter().find(|t| t.pin == n("id")).map(|t| t.id) {
                    self.close(t);
                }
                return Ok(Value::Null);
            }
            "pin.tab" => return self.pin_tab(n("tab"), n("parent"), n("before")).map(|_| Value::Null),
            "pin.folder" => {
                let f = pins::folder(&mut self.pins, text)?;
                for id in [n("a"), n("b")].into_iter().filter(|x| *x > 0) {
                    if n("a") == id {
                        // Папка встаёт на место закрепа, на который бросили другой.
                        pins::shift(&mut self.pins, f, 0, id);
                    }
                    pins::shift(&mut self.pins, id, f, 0);
                }
                self.save_pins();
                self.push_state();
                return Ok(json!(f));
            }
            "pin.name" => pins::rename(&mut self.pins, n("id"), text),
            "pin.move" => pins::shift(&mut self.pins, n("id"), n("parent"), n("before")),
            "pin.fold" => {
                if let Some(p) = self.pins.iter_mut().find(|p| p.id == n("id") && p.folder) {
                    p.open = a["on"] == true;
                }
            }
            "side" => {
                let (on, wide) = { let t = &self.settings.read().unwrap().theme; (t.side, t.side_wide) };
                match text {
                    "wide" => self.set_side(true, !wide),
                    _ => self.set_side(!on, wide),
                }
                return Ok(Value::Null);
            }
            _ => return Err("нет такой команды".into()),
        }
        self.save_pins();
        self.push_state();
        Ok(Value::Null)
    }

    pub(super) fn pin_menu(&self, id: u32) -> Option<Value> {
        let item = |id: &str, text: &str| json!({"id": id, "text": text, "key": "", "off": false});
        let sep = || json!({"sep": true});
        let Some(p) = self.pins.iter().find(|p| p.id == id) else {
            let wide = self.settings.read().unwrap().theme.side_wide;
            return Some(json!([item("pins.new", "Новая папка"), sep(), item("pins.wide", if wide { "Только значки" } else { "Показать названия" }), item("pins.hide", "Скрыть панель")]));
        };
        Some(if p.folder {
            json!([item("pins.all", "Открыть всё"), item("pins.name", "Переименовать"), sep(), item("pins.off", "Убрать папку, сайты оставить")])
        } else {
            let t = self.tabs.iter().find(|t| t.pin == id);
            let moved = t.is_some_and(|t| t.url != p.url);
            json!([
                item("pins.open", "Открыть"),
                if moved { item("pins.back", "Вернуться к закреплённой странице") } else { Value::Null },
                if moved { item("pins.here", "Закрепить текущую страницу вместо прежней") } else { Value::Null },
                if t.is_some() { item("pins.shut", "Закрыть страницу") } else { Value::Null },
                sep(),
                item("pins.name", "Переименовать"),
                item("pins.off", "Открепить"),
            ])
        })
    }

    pub(super) fn pin_pick(&mut self, what: &str, id: u32) {
        match what {
            "open" => return self.open_pin(id),
            "shut" => {
                let _ = self.pin_command("pin.shut", &json!({"id": id}));
                return;
            }
            "wide" | "hide" => {
                let _ = self.pin_command("side", &json!({"value": what}));
                return;
            }
            "new" => {
                let _ = pins::folder(&mut self.pins, crate::tongue::t("Новая папка"));
                let id = self.pins.last().map_or(0, |p| p.id);
                self.save_pins();
                self.push_state();
                return self.side_send("rename", &json!(id));
            }
            "name" => return self.side_send("rename", &json!(id)),
            "all" => {
                let inside: Vec<u32> = self.pins.iter().filter(|p| p.parent == id).map(|p| p.id).collect();
                for p in inside.into_iter().rev().take(20) {
                    self.open_pin(p);
                }
                return;
            }
            "back" | "here" => {
                let Some((t, now)) = self.tabs.iter().find(|t| t.pin == id).map(|t| (t.id, t.url.clone())) else { return };
                let Some(p) = self.pins.iter_mut().find(|p| p.id == id) else { return };
                if what == "here" && now.starts_with("http") {
                    p.url = now;
                } else {
                    let u = p.url.clone();
                    return self.travel(t, &u);
                }
            }
            "off" => self.unpin(id),
            _ => return,
        }
        self.dirty = true;
        self.save_pins();
        self.push_state();
    }

    fn side_send(&self, event: &str, data: &Value) {
        let v = if self.layout_kind() == "left" { &self.shell } else { &self.side };
        if let Some(v) = v {
            let _ = v.focus();
        }
        self.push(v, event, data);
    }
}
