//! Боковая панель закрепов и полоса вкладок снизу.
use super::*;
use crate::pins;

/// Пределы ширины панели с названиями. Закреплённую можно сузить ещё сильнее, тогда останутся только значки.
const LEAST: f64 = 150.0;
const MOST: f64 = 480.0;
/// Ширина панели только со значками.
const SLIM: f64 = 58.0;
/// Полоска у левого края, за которой прячется панель.
const EDGE: f64 = 8.0;

/// Ведут ли вкладку к панели: зона шире самой панели, а чтобы панель не дёргалась, уйти надо чуть дальше, чем войти.
fn near(open: bool, (x, y): (f64, f64), window: f64, panel: f64, (top, low): (f64, f64)) -> bool {
    let zone = zone(window, panel) + if open { 60.0 } else { 0.0 };
    x > -40.0 && x < zone && y > top && y < low
}

fn breadth(size: u16) -> f64 {
    (size as f64).clamp(LEAST, MOST)
}

/// Ширина места, где вкладку можно отпустить, чтобы закрепить: около трети окна.
fn zone(window: f64, panel: f64) -> f64 {
    (window * 0.36).clamp(panel + 80.0, panel + 320.0).min(window * 0.8).round()
}

impl App {
    /// top | bottom | left
    pub(super) fn layout_kind(&self) -> &'static str {
        match self.settings.read().unwrap().theme.tabs.as_str() {
            "left" => "left",
            "bottom" => "bottom",
            _ => "top",
        }
    }

    /// Сколько места слева панель забирает у страницы. Отдельная панель нужна, только когда вкладки
    /// не сбоку: иначе закрепы стоят над ними.
    pub(super) fn side_width(&self) -> f64 {
        let t = &self.settings.read().unwrap().theme;
        if t.tabs == "left" || self.video_fullscreen || self.immersed() {
            return 0.0;
        }
        match (t.side, t.side_wide, t.side_peek) {
            (true, true, _) => breadth(t.side_size) * self.scale(),
            (true, false, _) => SLIM * self.scale(),
            (_, _, true) => (EDGE * self.scale()).round(),
            _ => 0.0,
        }
    }

    fn full_side(&self) -> f64 {
        breadth(self.settings.read().unwrap().theme.side_size) * self.scale()
    }

    /// Край панели тянут мышью: `w` — ширина, которую он сейчас показывает, без учёта масштаба панелей.
    pub(super) fn size_side(&mut self, w: f64, done: bool) {
        if self.side.is_none() {
            return;
        }
        self.roomy = false;
        self.slides.retain(|s| s.who != From::Side);
        let turned = {
            let t = &mut self.settings.write().unwrap().theme;
            let was = t.side_wide;
            // Незакреплённая панель всегда с названиями.
            t.side_wide = if t.side { w >= 110.0 } else { was };
            if w >= 110.0 || !t.side {
                t.side_size = breadth(w as u16) as u16;
            }
            was != t.side_wide
        };
        self.place(From::Side);
        if !self.floats() {
            self.place(From::Tab(self.active));
        }
        if self.card.is_some() {
            self.place(From::Card);
        }
        if done {
            self.persist();
        }
        if done || turned {
            self.push_state();
        }
        self.tuned();
    }

    /// Ручку панели переставили выше или ниже.
    pub(super) fn grip_side(&mut self, y: f64) {
        self.settings.write().unwrap().theme.side_grip = y.clamp(10.0, 90.0) as u8;
        self.persist();
        self.push_state();
        self.tuned();
    }

    /// Панель не закреплена и выезжает поверх страницы.
    pub(super) fn floats(&self) -> bool {
        if self.immersed() {
            // В полном экране и закреплённая панель выезжает поверх страницы.
            let t = &self.settings.read().unwrap().theme;
            return t.tabs != "left" && (t.side || t.side_peek);
        }
        !self.settings.read().unwrap().theme.side && self.side_width() > 0.0
    }

    /// Где стоит незакреплённая панель: сдвиг и ширина. Ширина всегда полная, поэтому её страница не перестраивается.
    pub(super) fn float_at(&self, window: f64) -> (f64, f64) {
        let panel = self.full_side().min(window * 0.6);
        let w = if self.roomy { zone(window, panel) } else { panel };
        (if self.peek { 0.0 } else { self.side_width() - w }, w)
    }

    /// Где курсор относительно окна.
    pub(super) fn cursor(&self) -> Option<(f64, f64)> {
        let at = self.window.cursor_position().ok()?;
        let (a, k) = (platform::area(&self.window), self.window.scale_factor());
        Some(((at.x - a.x as f64) / k, (at.y - a.y as f64) / k))
    }

    /// Пока вкладку ведут, панель выезжает ей навстречу, а если вкладку увели, прячется.
    pub(super) fn carry_side(&mut self) {
        // Конец перетаскивания мог потеряться вместе со страницей.
        if self.carried.is_some_and(|t| t.elapsed() > Duration::from_secs(60)) {
            self.carried = None;
        }
        if self.carried.is_some() && self.floats() {
            self.peek_side(self.over_side(self.peek));
        }
    }

    /// Курсор там, где отпущенная вкладка должна закрепиться.
    pub(super) fn over_side(&self, open: bool) -> bool {
        let taken = self.side_width();
        let Some(at) = self.cursor().filter(|_| taken > 0.0 || self.floats()) else { return false };
        let k = self.window.scale_factor();
        let size: LogicalSize<f64> = self.window.inner_size().to_logical(k);
        let r = self.bounds(From::Side);
        let (p, s): (LogicalPosition<f64>, LogicalSize<f64>) = (r.position.to_logical(k), r.size.to_logical(k));
        let panel = if self.floats() { self.full_side() } else { taken };
        near(open, at, size.width, panel, (p.y, p.y + s.height))
    }

    /// Страница панели могла не узнать, что курсор ушёл: раз в несколько секунд сверяемся с системой.
    pub(super) fn side_check(&self) {
        if !self.peek || self.carried.is_some() || self.menu_at.is_some() || self.tuning() {
            return;
        }
        let Some((x, y)) = self.cursor() else { return };
        let k = self.window.scale_factor();
        let r = self.bounds(From::Side);
        let (p, s): (LogicalPosition<f64>, LogicalSize<f64>) = (r.position.to_logical(k), r.size.to_logical(k));
        if x < 0.0 || x > s.width || y < p.y || y > p.y + s.height {
            self.push(&self.side, "check", &json!(true));
        }
    }

    /// Выдвигает незакреплённую панель или прячет её обратно за край.
    pub(super) fn peek_side(&mut self, on: bool) {
        // Во время игры панель сама не выезжает, а под открытым меню не прячется.
        if on == self.peek || !self.floats() || on && self.gaming || !on && (self.menu_at.is_some() || self.tuning()) {
            return;
        }
        let x = |a: &Self| {
            let p: LogicalPosition<f64> = a.bounds(From::Side).position.to_logical(a.window.scale_factor());
            p.x
        };
        let now = x(self) + self.slides.iter().find(|s| s.who == From::Side).map_or(0.0, |s| s.offset(Instant::now()));
        self.peek = on;
        let to = x(self);
        self.push(&self.side, "peek", &json!(on));
        self.lift();
        self.slide(From::Side, now - to, 0.0, 0, if on { 380.0 } else { 260.0 });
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
                    "id": p.id, "parent": p.parent, "folder": p.folder, "open": p.open, "tint": p.tint, "glyph": p.glyph, "title": p.title, "url": p.url,
                    "icon": t.map(|t| t.icon.as_str()).filter(|i| !i.is_empty()).unwrap_or(&p.icon),
                    "tab": t.map(|t| t.id), "awake": t.is_some_and(|t| t.view.is_some()), "loading": t.is_some_and(|t| t.loading),
                    "on": t.is_some_and(|t| t.id == self.active), "muted": t.is_some_and(|t| t.muted), "loud": t.is_some_and(|t| t.loud),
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
        let (kind, w) = (self.layout_kind(), if self.floats() { 1.0 } else { self.side_width() });
        if kind == "bottom" && self.strip.is_none() {
            self.strip = self.build(From::Strip, &url::page("strip")).ok();
        } else if kind != "bottom" {
            self.strip = None;
        }
        if w > 0.0 && self.side.is_none() {
            self.peek = false;
            self.side = self.build(From::Side, &url::page("side")).ok();
        } else if w == 0.0 && !self.video_fullscreen && !self.sliding(From::Tab(self.active)) {
            self.side = None;
        }
    }

    /// Меняет панель плавно: она стоит на месте, а страница съезжает с неё или наезжает обратно.
    /// Двигается одна область, и её размер за всё движение меняется один раз, поэтому рывков нет.
    pub(super) fn set_side(&mut self, on: bool, wide: bool) {
        let was = self.side_width();
        if !on {
            self.peek = false;
        }
        self.roomy = false;
        self.slides.retain(|s| s.who != From::Side);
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
            self.lift();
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

    /// Порядок слоёв: закреплённая панель под страницей, выезжающая над ней, полосы и переводчик выше всех.
    pub(super) fn lift(&self) {
        if let Some(v) = self.view(From::Tab(self.active)).filter(|_| !self.away(self.active)) {
            platform::raise(v);
        }
        // Закрепили выехавшую панель: до конца движения она остаётся сверху и не мигает.
        if let Some(v) = self.side.as_ref().filter(|_| self.floats() && !self.slides.iter().any(|s| s.stay) || self.peek) {
            platform::raise(v);
        }
        for v in [&self.panel, &self.shell, &self.strip, &self.card].into_iter().flatten() {
            platform::raise(v);
        }
    }

    /// Страница доехала.
    pub(super) fn side_settled(&mut self) {
        if self.side_width() == 0.0 && !self.floats() && !self.video_fullscreen {
            self.side = None;
        } else {
            self.peek &= self.floats();
            self.place(From::Side);
            self.lift();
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
        self.push_state();
        if self.floats() {
            // Панель ненадолго выезжает и показывает, куда попал сайт.
            self.peek_side(true);
            self.push(&self.side, "flash", &Value::Null);
        }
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
                    "peek" => self.peek_side(true),
                    "away" => self.peek_side(false),
                    "drag" => {
                        self.carried = Some(Instant::now());
                        self.roomy = self.floats();
                        self.place(From::Side);
                        self.push(&self.side, "carry", &json!(true));
                        self.frames.run(true);
                    }
                    "dropped" => {
                        self.carried = None;
                        self.push(&self.side, "carry", &json!(false));
                        self.roomy &= self.peek || self.sliding(From::Side);
                        self.place(From::Side);
                        self.side_check();
                    }
                    "wide" => self.set_side(true, !wide),
                    _ => {
                        self.set_side(!on, wide);
                        if self.tuning() {
                            self.peek_side(true);
                        }
                    }
                }
                self.tuned();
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
            let (on, wide) = { let t = &self.settings.read().unwrap().theme; (t.side, t.side_wide) };
            return Some(json!([
                item("pins.new", "Новая папка"),
                sep(),
                if on { item("pins.wide", if wide { "Только значки" } else { "Показать названия" }) } else { Value::Null },
                if self.layout_kind() == "left" { Value::Null } else { item("pins.hide", if on { "Открепить панель" } else { "Закрепить панель" }) },
            ]));
        };
        Some(if p.folder {
            json!([item("pins.all", "Открыть всё"), item("pins.name", "Переименовать"), item("pins.look", "Цвет и значок"), sep(), item("pins.off", "Убрать папку, сайты оставить")])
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

#[cfg(test)]
mod tests {
    use super::{breadth, near, zone};

    #[test]
    fn panel_meets_the_tab_before_the_edge() {
        let at = |open, x, y| near(open, (x, y), 1100.0, 224.0, (90.0, 765.0));
        assert!(at(false, 340.0, 300.0) && at(false, -10.0, 300.0));
        // Над полосой вкладок и в правой части окна панель не мешает.
        assert!(!at(false, 340.0, 40.0) && !at(false, 700.0, 300.0));
        // Дрожание руки на границе не открывает и не закрывает её по кругу.
        assert!(!at(false, 420.0, 300.0) && at(true, 420.0, 300.0) && !at(true, 470.0, 300.0));
        // Место для вкладки заметно шире самой панели и в маленьком, и в большом окне.
        assert!(zone(700.0, 224.0) >= 300.0 && zone(1100.0, 224.0) >= 390.0 && zone(2500.0, 224.0) == 544.0);
        // Панель пошире: и место для вкладки шире. Испорченная ширина в настройках ничего не ломает.
        assert!(zone(1400.0, 480.0) >= 560.0);
        assert_eq!((breadth(0), breadth(300), breadth(9000)), (150.0, 300.0, 480.0));
    }
}
