//! Вкладка в своём окне: её вытащили из полосы или открыли отдельно через меню.
//!
//! Страница переезжает целиком, как плавающее видео, поэтому ничего не перезагружается.
use super::*;
use crate::screens::Area;
use tao::event::WindowEvent;
use tao::event_loop::EventLoopWindowTarget;
use tao::window::{WindowBuilder, WindowId};

pub struct Loose {
    n: u32,
    tab: u32,
    /// Поле стоит раньше окна: область страницы должна исчезнуть первой.
    ui: Option<WebView>,
    window: Window,
    full: bool,
}

impl Loose {
    pub(super) fn n(&self) -> u32 {
        self.n
    }
    pub(super) fn tab(&self) -> u32 {
        self.tab
    }
    pub(super) fn hide(&self) {
        self.window.set_visible(false);
    }
}

/// Куда поставить новое окно.
pub enum Spot {
    /// Под курсором, который отпустил вкладку.
    At(i32, i32),
    /// Туда, где окно стояло прошлый раз.
    There(Area),
    /// Рядом с основным окном.
    Near,
}

/// Строка управления над страницей.
const HEAD: f64 = 44.0;

/// Куда поставить окно: под курсором, целиком на его мониторе. Мониторы и результат в физических пикселях.
pub(super) fn spot(at: (i32, i32), size: (i32, i32), screens: &[Area]) -> Area {
    let far = |s: &Area| {
        let d = |v: i32, a: i32, len: i32| (a - v).max(v - (a + len - 1)).max(0) as i64;
        d(at.0, s.x, s.w) + d(at.1, s.y, s.h)
    };
    let s = screens.iter().min_by_key(|s| far(s)).copied().unwrap_or(Area { x: 0, y: 0, w: 1280, h: 720 });
    let (w, h) = (size.0.min(s.w * 94 / 100), size.1.min(s.h * 90 / 100));
    within(Area { x: at.0 - w / 4, y: at.1 - 20, w, h }, s)
}

/// Сдвигает окно так, чтобы оно целиком было на экране.
fn within(a: Area, s: Area) -> Area {
    let (w, h) = (a.w.clamp(300, s.w.max(300)), a.h.clamp(200, s.h.max(200)));
    Area { x: a.x.clamp(s.x, (s.x + s.w - w).max(s.x)), y: a.y.clamp(s.y, (s.y + s.h - h).max(s.y)), w, h }
}

/// Прежнее место окна. Если того монитора больше нет, окно встаёт на ближайший.
fn again(a: Area, screens: &[Area]) -> Area {
    let mid = (a.x + a.w / 2, a.y + a.h / 2);
    match screens.iter().find(|s| mid.0 >= s.x && mid.0 < s.x + s.w && mid.1 >= s.y && mid.1 < s.y + s.h) {
        Some(_) => a,
        None => spot(mid, (a.w, a.h), screens),
    }
}

impl App {
    /// Страница сейчас не в основном окне.
    pub(super) fn away(&self, id: u32) -> bool {
        self.pip == Some(id) || self.is_loose(id)
    }

    /// Основное окно переходит на соседнюю вкладку.
    pub(super) fn step_aside(&mut self, id: u32) {
        let mine = self.mine();
        let i = mine.iter().position(|t| *t == id).unwrap_or(0);
        let next = mine[(i + 1).min(mine.len())..].iter().chain(mine[..i].iter().rev()).copied().find(|t| *t != id && !self.away(*t));
        match next {
            Some(t) => self.select(t),
            None => self.open(&url::page("home")),
        }
        self.settle();
    }

    fn loose_of(&self, id: u32) -> Option<&Loose> {
        self.loose.iter().find(|l| l.tab == id)
    }
    pub(super) fn is_loose(&self, id: u32) -> bool {
        self.loose_of(id).is_some()
    }
    pub(super) fn loose_place_of(&self, id: u32) -> Option<[i32; 4]> {
        let w = self.loose_window(id)?;
        // Свёрнутое окно стоит за краем экрана: такое место запоминать незачем.
        (!w.is_minimized()).then(|| platform::area(w)).map(|a| [a.x, a.y, a.w, a.h])
    }
    pub(super) fn loose_awake(&self, id: u32) -> bool {
        self.loose_of(id).is_some_and(|l| !l.window.is_minimized())
    }
    pub(super) fn loose_view(&self, n: u32) -> Option<&WebView> {
        self.loose.iter().find(|l| l.n == n).and_then(|l| l.ui.as_ref())
    }
    pub(super) fn loose_window(&self, id: u32) -> Option<&Window> {
        self.loose_of(id).map(|l| &l.window)
    }

    /// Вкладку бросили за пределами полосы. `at` — где курсор.
    pub(super) fn dropped_tab(&mut self, id: u32) {
        let Ok(at) = self.window.cursor_position() else { return };
        // Escape отменяет перетаскивание, но страница об этом не узнаёт.
        if platform::escape_down() {
            return;
        }
        // Отпустили рядом с панелью закрепов, но мимо списка: это тоже «закрепить», а не «в своё окно».
        if self.over_side(true) {
            let _ = self.pin_tab(id, 0, 0);
            return;
        }
        let a = platform::area(&self.window);
        let (x, y) = (at.x as i32, at.y as i32);
        let inside = x >= a.x && x < a.x + a.w && y >= a.y && y < a.y + a.h;
        if inside && !self.window.is_minimized() {
            let k = self.window.scale_factor();
            let strip: Rect = self.bounds(if self.layout_kind() == "bottom" { From::Strip } else { From::Shell });
            let (p, s): (LogicalPosition<f64>, LogicalSize<f64>) = (strip.position.to_logical(k), strip.size.to_logical(k));
            let (lx, ly) = ((x - a.x) as f64 / k, (y - a.y) as f64 / k);
            // Рядом с полосой это промах, а не желание открыть окно.
            let gap = 48.0;
            if lx > p.x - gap && lx < p.x + s.width + gap && ly > p.y - gap && ly < p.y + s.height + gap {
                return;
            }
        }
        self.tear(id, Spot::At(x, y));
    }

    /// Окно создаётся чуть позже: это умеет только главный цикл.
    pub(super) fn tear(&mut self, id: u32, at: Spot) {
        if self.index(id).is_some() && !self.is_loose(id) && !self.want.iter().any(|w| w.0 == id) {
            self.want.push((id, at));
        }
    }

    pub fn open_windows(&mut self, target: &EventLoopWindowTarget<UserEvent>) {
        // Прошлые окна открываются вслед за основным, а не раньше него.
        if self.want.is_empty() || !self.shown {
            return;
        }
        for (id, at) in std::mem::take(&mut self.want) {
            if self.index(id).is_none() {
                continue;
            }
            if self.pip == Some(id) {
                self.leave_pip(false);
            }
            let back = App::backdrop(&self.settings.read().unwrap());
            let window = platform::main_frame(WindowBuilder::new())
                .with_title("Vigil")
                .with_visible(false)
                .with_theme(Some(tao::window::Theme::Dark))
                .with_background_color(back)
                .with_min_inner_size(LogicalSize::new(420.0, 300.0))
                .build(target);
            let Ok(window) = window else {
                crate::log::note("окно", "не создалось отдельное окно вкладки");
                continue;
            };
            platform::own_frame(&window);
            platform::lights(&window, 23.0 * self.scale());
            let main = platform::area(&self.window);
            let screens: Vec<Area> = self.window.available_monitors().map(|m| Area { x: m.position().x, y: m.position().y, w: m.size().width as i32, h: m.size().height as i32 }).collect();
            let size = if self.window.is_maximized() || main.w < 300 { (1200, 800) } else { (main.w * 9 / 10, main.h * 9 / 10) };
            platform::put(&window, match at {
                Spot::At(x, y) => spot((x, y), size, &screens),
                Spot::There(a) => again(a, &screens),
                Spot::Near => spot((main.x + main.w / 4 + 40, main.y + 60), size, &screens),
            });
            if self.active == id {
                self.step_aside(id);
            }
            let n = self.next_id;
            self.next_id += 1;
            self.loose.push(Loose { n, tab: id, ui: None, window, full: false });
            let ui = self.build(From::Loose(n), &url::page("loose")).ok();
            self.wake(id);
            let Some(l) = self.loose.iter_mut().find(|l| l.n == n) else { continue };
            if let Some(v) = &ui {
                platform::adopt(v, &l.window);
                let _ = v.set_visible(true);
            }
            l.ui = ui;
            if let (Some(v), Some(w)) = (self.view(From::Tab(id)), self.loose_window(id)) {
                platform::thaw(v);
                platform::background(v, false);
                platform::adopt(v, w);
                let _ = v.set_visible(true);
            }
            if let Some(t) = self.tab_mut(id) {
                (t.frozen, t.hidden, t.seen) = (false, None, Instant::now());
            }
            if let Some(w) = self.loose_window(id) {
                w.set_visible(true);
                w.set_focus();
            }
            self.loose_place(n);
            if let Some(v) = self.view(From::Tab(id)) {
                let _ = v.focus();
            }
            self.dirty = true;
            self.push_state();
        }
    }

    pub(super) fn loose_bounds(&self, from: From) -> Option<Rect> {
        let l = match from {
            From::Loose(n) => self.loose.iter().find(|l| l.n == n)?,
            From::Tab(id) => self.loose_of(id)?,
            _ => return None,
        };
        let (s, k) = (l.window.inner_size(), l.window.scale_factor());
        let head = if l.full { 0 } else { (HEAD * self.scale() * k).round() as u32 };
        let (y, h) = if matches!(from, From::Tab(_)) { (head, s.height.saturating_sub(head)) } else { (0, head) };
        Some(Rect { position: tao::dpi::PhysicalPosition::new(0, y as i32).into(), size: tao::dpi::PhysicalSize::new(s.width.max(1), h.max(1)).into() })
    }

    fn loose_place(&self, n: u32) {
        let Some(l) = self.loose.iter().find(|l| l.n == n) else { return };
        if l.window.is_minimized() {
            return;
        }
        if let Some(v) = &l.ui {
            let _ = v.set_visible(!l.full);
        }
        self.place(From::Loose(n));
        self.place(From::Tab(l.tab));
    }

    /// Убирает окно, а страницу оставляет в основном, пока невидимой.
    pub(super) fn unloose(&mut self, id: u32) {
        let Some(i) = self.loose.iter().position(|l| l.tab == id) else { return };
        if let Some(v) = self.view(From::Tab(id)) {
            let _ = v.set_visible(false);
            platform::adopt(v, &self.window);
        }
        if let Some(t) = self.tab_mut(id) {
            t.seen = Instant::now();
        }
        self.card_leaves(id);
        self.loose.remove(i);
    }

    /// Возвращает вкладку в полосу.
    fn dock(&mut self, id: u32) {
        self.unloose(id);
        let space = self.space;
        if let Some(t) = self.tab_mut(id) {
            t.space = space;
        }
        self.show_main();
        self.select(id);
    }

    pub fn loose_event(&mut self, w: WindowId, e: &WindowEvent) -> bool {
        let Some((n, id)) = self.loose.iter().find(|l| l.window.id() == w).map(|l| (l.n, l.tab)) else { return false };
        match e {
            WindowEvent::CloseRequested => self.close(id),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.loose_place(n);
                self.loose_push();
                self.dirty = true;
            }
            WindowEvent::Moved(_) => {
                for v in [self.view(From::Tab(id)), self.loose_view(n)].into_iter().flatten() {
                    platform::moved(v);
                }
            }
            _ => {}
        }
        true
    }

    /// Окно отпустили после перетаскивания. Над полосой вкладок оно снова становится вкладкой.
    pub(super) fn move_ended(&mut self, hwnd: isize) {
        let Some(id) = self.loose.iter().find(|l| platform::handle(&l.window) == hwnd).map(|l| l.tab) else { return };
        if self.tucked || self.window.is_minimized() {
            return;
        }
        let Ok(at) = self.window.cursor_position() else { return };
        let (a, k) = (platform::area(&self.window), self.window.scale_factor());
        let r = self.bounds(if self.layout_kind() == "bottom" { From::Strip } else { From::Shell });
        let (p, s): (LogicalPosition<f64>, LogicalSize<f64>) = (r.position.to_logical(k), r.size.to_logical(k));
        let (x, y) = ((at.x - a.x as f64) / k - p.x, (at.y - a.y as f64) / k - p.y);
        if x >= 0.0 && x < s.width && y >= 0.0 && y < s.height {
            self.dock(id);
        }
    }

    pub(super) fn loose_full(&mut self, id: u32, on: bool) -> bool {
        let Some(l) = self.loose.iter_mut().find(|l| l.tab == id) else { return false };
        l.full = on;
        l.window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
        let n = l.n;
        self.loose_place(n);
        true
    }

    fn loose_state(&self, l: &Loose) -> Value {
        let Some(t) = self.tab(l.tab) else { return Value::Null };
        let u = url::display(&t.url);
        json!({
            "tab": t.id, "title": t.title, "url": u, "icon": t.icon, "loading": t.loading, "private": t.private, "muted": t.muted,
            "back": t.view.as_ref().is_some_and(|v| v.can_go_back().unwrap_or(false)) || t.trail.back().is_some(),
            "forward": t.view.as_ref().is_some_and(|v| v.can_go_forward().unwrap_or(false)) || t.trail.ahead().is_some(),
            "maximized": l.window.is_maximized(), "lights": platform::lights_width(&l.window) / self.scale(), "broken": t.broken,
        })
    }

    pub(super) fn loose_push(&self) {
        for l in &self.loose {
            let t = self.tab(l.tab).map_or("", |t| t.title.as_str());
            l.window.set_title(&if t.is_empty() { "Vigil".to_string() } else { format!("{t} - Vigil") });
            self.push(&l.ui, "loose", &self.loose_state(l));
        }
    }

    pub(super) fn loose_command(&mut self, n: u32, cmd: &str, a: &Value) -> Result<Value, String> {
        let Some(i) = self.loose.iter().position(|l| l.n == n) else { return Ok(Value::Null) };
        let id = self.loose[i].tab;
        let w = &self.loose[i].window;
        if cmd == "loose" {
            return Ok(self.loose_state(&self.loose[i]));
        }
        if cmd == "loose.nav" {
            let engine = self.settings.read().unwrap().general.search.clone();
            let u = url::resolve(a["value"].as_str().unwrap_or_default(), &engine);
            self.travel(id, &u);
            if let Some(v) = self.view(From::Tab(id)) {
                let _ = v.focus();
            }
            return Ok(Value::Null);
        }
        match a["value"].as_str().unwrap_or_default() {
            "min" => w.set_minimized(true),
            "max" => w.set_maximized(!w.is_maximized()),
            "drag" => {
                let _ = w.drag_window();
            }
            "top" => {
                let _ = w.drag_resize_window(ResizeDirection::North);
            }
            "close" => self.close(id),
            "home" => self.dock(id),
            "mute" => self.toggle_mute(id),
            "back" => self.go_back(id),
            "forward" => self.go_forward(id),
            "reload" => self.reload(id),
            "stop" => {
                if let Some(v) = self.view(From::Tab(id)) {
                    platform::stop(v);
                }
            }
            _ => return Err("нет такой команды".into()),
        }
        Ok(Value::Null)
    }

    /// Сочетание нажали в отдельном окне. Возвращает false, если оно относится к основному.
    pub(super) fn loose_key(&mut self, id: u32, k: Key) -> bool {
        let Some(n) = self.loose_of(id).map(|l| l.n) else { return false };
        match k {
            Key::Close => self.close(id),
            Key::Back => self.go_back(id),
            Key::Forward => self.go_forward(id),
            Key::Reload => self.reload(id),
            Key::Address => {
                if let Some(v) = self.loose_view(n) {
                    let _ = v.focus();
                    self.push(&Some(v), "focus", &Value::Null);
                }
            }
            Key::Fullscreen => {
                let on = self.loose_of(id).is_some_and(|l| l.window.fullscreen().is_none());
                self.loose_full(id, on);
            }
            Key::Find | Key::Print | Key::DevTools => {
                if let Some(v) = self.view(From::Tab(id)) {
                    let _ = v.focus();
                    match k {
                        Key::Find => platform::find(v),
                        Key::Print => {
                            let _ = v.print();
                        }
                        _ => platform::devtools(v),
                    }
                }
            }
            Key::Zoom(d) => self.zoom_step(id, d),
            // Переводчик, закладки и список вкладок живут в основном окне.
            Key::Next | Key::Prev | Key::Nth(_) | Key::Pip => {}
            _ => {
                self.show_main();
                return false;
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_opens_under_the_cursor_on_its_own_monitor() {
        let two = [Area { x: 0, y: 0, w: 1920, h: 1080 }, Area { x: 1920, y: 0, w: 2560, h: 1440 }];
        let a = spot((3000, 400), (1200, 800), &two);
        assert_eq!((a.x, a.y, a.w, a.h), (2700, 380, 1200, 800));
        // У края экрана окно не уходит на соседний монитор и не вылезает за нижний край.
        let a = spot((1930, 1430), (1200, 800), &two);
        assert!(a.x >= 1920 && a.y + a.h <= 1440);
        let a = spot((1900, 500), (1200, 800), &two);
        assert!(a.x + a.w <= 1920);
        // Монитор слева от основного и окно больше экрана.
        let left = [Area { x: -1280, y: 200, w: 1280, h: 720 }, two[0]];
        let a = spot((-600, 400), (3000, 2000), &left);
        assert!(a.x >= -1280 && a.x + a.w <= 0 && a.y >= 200 && a.y + a.h <= 920);
        // Окно с прошлого раза: на своём месте, а без своего монитора на оставшемся.
        let was = Area { x: 2000, y: 100, w: 1000, h: 700 };
        assert_eq!(again(was, &two), was);
        let a = again(was, &two[..1]);
        assert!(a.x + a.w <= 1920 && a.w == 1000);
        // Курсор мимо всех мониторов.
        assert_eq!(spot((9000, 9000), (800, 600), &two[..1]).x, 1120);
    }
}
