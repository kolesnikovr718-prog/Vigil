//! Оверлей поверх игры и окно второго монитора.
//!
//! Панель показывает ту же страницу, что была во вкладке: область WebView2 переезжает в другое окно целиком,
//! как у плавающего видео. Поэтому место в ролике, громкость и перевод не теряются, а второго экземпляра,
//! который играл бы и слушал параллельно, не бывает.
use super::*;
use crate::config::{Overlay, Source};
use crate::keys;
use crate::screens::{self, Area, Cell, Rest, Role, Screen, TITLE};
use tao::event::WindowEvent;
use tao::window::WindowId;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spot {
    Overlay,
    Stream,
    Chat,
    Guide,
}

/// Оверлей поверх игры выключен: с античитами он не проверен. Чтобы вернуть, нужны true здесь и в ui/common.js.
pub const OVERLAY: bool = false;

const DECK: [Spot; 3] = [Spot::Stream, Spot::Chat, Spot::Guide];

impl Spot {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "overlay" if OVERLAY => Spot::Overlay,
            "stream" => Spot::Stream,
            "chat" => Spot::Chat,
            "guide" => Spot::Guide,
            _ => return None,
        })
    }
    fn name(self) -> &'static str {
        match self {
            Spot::Overlay => "overlay",
            Spot::Stream => "stream",
            Spot::Chat => "chat",
            Spot::Guide => "guide",
        }
    }
    /// Номер панели во втором окне.
    fn index(self) -> Option<usize> {
        DECK.iter().position(|s| *s == self)
    }
}

struct Seat {
    spot: Spot,
    tab: u32,
    /// Вкладку открыла сама панель: вместе с ней она и закроется.
    made: bool,
    /// Оставить на странице только видео.
    only: bool,
}

/// Сколько Windows расставляет окна после смены мониторов.
const SETTLE: Duration = Duration::from_secs(4);
const SHOW: i32 = 1;
const TOUCH: i32 = 2;

pub struct Stage {
    /// None, пока оверлей выключен: такого окна в Windows просто нет.
    over: Option<Window>,
    second: Window,
    over_ui: Option<WebView>,
    deck: Option<WebView>,
    seats: Vec<Seat>,
    shown: bool,
    touch: bool,
    /// Вместо страницы видны источник и настройки панели.
    cover: bool,
    open: bool,
    /// Второе окно свёрнуто.
    small: bool,
    /// Какое окно было впереди до работы с панелью.
    back: isize,
    screens: Vec<Screen>,
    /// Когда мониторы менялись в последний раз.
    changed: Option<Instant>,
    /// Куда окна поставил сам Vigil: такие перемещения не считаются выбором человека.
    put: [Option<Area>; 2],
    /// Почему сочетания не заняты.
    bad: [String; 2],
    /// Профиль, вместе с игрой которого оверлей показался сам.
    started: Option<String>,
    media: HashMap<u32, Value>,
    /// Размеры поменялись, но ещё не записаны.
    dirty: Option<Instant>,
}

impl Stage {
    /// Без оверлея сюда никто не доходит, второе окно здесь только вместо паники.
    fn over(&self) -> &Window {
        self.over.as_ref().unwrap_or(&self.second)
    }
    pub fn new(over: Option<Window>, second: Window) -> Self {
        Self {
            over, second, over_ui: None, deck: None, seats: vec![], shown: false, touch: false, cover: false, open: false, small: false, back: 0, screens: vec![], changed: None,
            put: [None, None], bad: Default::default(), started: None, media: HashMap::new(), dirty: None,
        }
    }
}

#[derive(Clone, Copy)]
enum Turn {
    Show,
    Touch,
    /// Страницу из оверлея забрали.
    Emptied,
}

/// Состояние оверлея после события: виден ли он и работает ли в нём мышь.
fn next(turn: Turn, shown: bool, touch: bool, filled: bool) -> (bool, bool) {
    match turn {
        Turn::Show if shown => (false, false),
        // Без источника просматривать нечего: панель сразу открывается для выбора.
        Turn::Show => (true, !filled),
        Turn::Touch => (shown, shown && !touch),
        Turn::Emptied => (shown && touch, touch),
    }
}

/// Что завершить, когда страница уходит из панели: перевод звука, перевод чата, саму вкладку.
/// При возврате во вкладку всё продолжается там.
fn ends(stop: bool, made: bool, sound: bool, chat: bool) -> [bool; 3] {
    [stop && sound, stop && chat, stop && made]
}

/// Что это за страница, если судить по адресу.
fn kind(u: &str) -> &'static str {
    let popout = |u: &str| u.split('?').next().is_some_and(|p| p.trim_end_matches('/').ends_with("/chat"));
    if chat::channel(u).is_some() {
        return if popout(u) { "chat" } else { "video" };
    }
    let h = host(u);
    let bare = h.trim_start_matches("www.").trim_start_matches("m.");
    let path = u.split_once("://").and_then(|x| x.1.split_once('/')).map_or("", |x| x.1);
    let video = match bare {
        "youtube.com" => ["watch", "live/", "shorts/"].iter().any(|p| path.starts_with(p)),
        "youtu.be" => !path.is_empty(),
        "twitch.tv" => path.starts_with("videos/"),
        // Прямая ссылка на файл.
        _ => path.split(['?', '#']).next().and_then(|p| p.rsplit_once('.')).is_some_and(|(_, e)| matches!(e.to_ascii_lowercase().as_str(), "mp4" | "webm" | "mov" | "m4v" | "ogv" | "mkv")),
    };
    if video { "video" } else { "guide" }
}

fn chat_page(channel: &str) -> String {
    format!("https://www.twitch.tv/popout/{channel}/chat?popout=")
}

impl App {
    // ---------- кто где ----------

    fn seat_of(&self, id: u32) -> Option<&Seat> {
        self.stage.seats.iter().find(|s| s.tab == id)
    }
    fn at(&self, spot: Spot) -> Option<&Seat> {
        self.stage.seats.iter().find(|s| s.spot == spot)
    }

    /// Страница сейчас не в основном окне.
    pub(super) fn away(&self, id: u32) -> bool {
        self.pip == Some(id) || self.seat_of(id).is_some() || self.is_loose(id)
    }

    fn visible(&self, spot: Spot) -> bool {
        match spot.index() {
            None => self.stage.shown,
            Some(i) => self.stage.open && !self.stage.small && self.settings.read().unwrap().stage.second.show[i],
        }
    }

    fn keeps(&self, spot: Spot) -> bool {
        if spot == Spot::Overlay { self.over_cfg().keep_sound } else { self.settings.read().unwrap().stage.second.keep_sound }
    }

    fn rest_for(&self, s: &Seat) -> Rest {
        screens::rest(s.only, self.visible(s.spot), self.keeps(s.spot))
    }

    /// Страница занята показом или нужным звуком: усыплять её нельзя.
    pub(super) fn onstage(&self, id: u32) -> bool {
        self.seat_of(id).is_some_and(|s| self.rest_for(s) == Rest::Run)
    }

    /// Открыта ради панели: в сохранённые вкладки не попадает.
    pub(super) fn made(&self, id: u32) -> bool {
        self.seat_of(id).is_some_and(|s| s.made)
    }

    // ---------- настройки ----------

    /// Действуют настройки профиля, если у него есть свои.
    fn over_cfg(&self) -> Overlay {
        let s = self.settings.read().unwrap();
        self.profile.as_ref().and_then(|(p, _)| s.perf.profiles.iter().find(|x| x.id == p.id)).and_then(|p| p.overlay.clone()).unwrap_or_else(|| s.stage.overlay.clone())
    }

    fn set_over(&mut self, f: impl FnOnce(&mut Overlay)) {
        let mut o = self.over_cfg();
        let was = o.clone();
        f(&mut o);
        if o == was {
            return;
        }
        {
            let mut s = self.settings.write().unwrap();
            match &mut self.profile {
                Some((p, _)) => {
                    p.overlay = Some(o.clone());
                    if let Some(x) = s.perf.profiles.iter_mut().find(|x| x.id == p.id) {
                        x.overlay = Some(o);
                    }
                }
                None => s.stage.overlay = o,
            }
        }
        self.stage.dirty.get_or_insert(Instant::now());
    }

    fn list_screens(&self) -> Vec<Screen> {
        let main = self.window.primary_monitor().map(|m| m.position());
        let mut all: Vec<Screen> = self
            .window
            .available_monitors()
            .enumerate()
            .map(|(i, m)| {
                let (p, s) = (m.position(), m.size());
                Screen { name: m.name().unwrap_or_else(|| format!("{}", i + 1)), x: p.x, y: p.y, w: s.width as i32, h: s.height as i32, scale: m.scale_factor(), main: Some(p) == main }
            })
            .filter(|s| s.w > 0 && s.h > 0)
            .collect();
        all.sort_by_key(|s| (s.x, s.y));
        all
    }

    /// Ставит окно туда, где ему положено быть на нынешних мониторах.
    fn fit_window(&mut self, spot: Spot) {
        self.stage.screens = self.list_screens();
        let (n, role, place) = if spot == Spot::Overlay { (0, Role::Overlay, self.over_cfg().place) } else { (1, Role::Second, self.settings.read().unwrap().stage.second.place.clone()) };
        let Some(a) = screens::fit(&place, &self.stage.screens, role) else { return };
        let full = n == 1 && self.settings.read().unwrap().stage.second.full;
        let w = if n == 0 { self.stage.over() } else { &self.stage.second };
        if n == 1 && w.is_maximized() {
            w.set_maximized(false);
        }
        platform::put(w, a);
        if full {
            w.set_maximized(true);
        }
        self.stage.put[n] = Some(platform::area(w));
        // Второй монитор, на который окно встало само, тоже считается выбранным: после отключения оно вернётся на него.
        if n == 1 && place.screen.is_empty() {
            if let Some(s) = screens::home(&place, &self.stage.screens, role).filter(|s| !s.main) {
                self.settings.write().unwrap().stage.second.place.screen = s.name.clone();
                self.stage.dirty.get_or_insert(Instant::now());
            }
        }
    }

    /// Мониторы подключили, отключили, переставили или сменили масштаб.
    pub(super) fn screens_changed(&mut self) {
        let now = self.list_screens();
        if now == self.stage.screens || now.is_empty() {
            return;
        }
        self.stage.screens = now;
        self.stage.changed = Some(Instant::now());
        if self.stage.shown {
            self.fit_window(Spot::Overlay);
        }
        if self.stage.open && !self.stage.small {
            self.fit_window(Spot::Stream);
        }
        self.stage_layout();
    }

    /// Человек подвинул окно или изменил размер.
    fn window_moved(&mut self, over: bool) {
        let live = if over { self.stage.shown } else { self.stage.open && !self.stage.small };
        if !live {
            return;
        }
        // Когда монитор пропадает, окна двигает сама Windows. Это не выбор человека.
        if self.list_screens() != self.stage.screens {
            return self.screens_changed();
        }
        let n = !over as usize;
        let w = if over { self.stage.over() } else { &self.stage.second };
        let full = !over && w.is_maximized();
        let a = platform::area(w);
        let same = |b: Area| [(a.x, b.x), (a.y, b.y), (a.w, b.w), (a.h, b.h)].iter().all(|(a, b)| (a - b).abs() <= 2);
        if self.stage.put[n].is_some_and(same) {
            return;
        }
        self.stage.put[n] = Some(a);
        let was = if over { self.over_cfg().place } else { self.settings.read().unwrap().stage.second.place.clone() };
        let settled = self.stage.changed.is_none_or(|t| t.elapsed() > SETTLE);
        let Some(p) = screens::chosen(&was, a, &self.stage.screens, settled) else { return };
        if over {
            self.set_over(|o| o.place = p);
        } else {
            let mut s = self.settings.write().unwrap();
            let c = &mut s.stage.second;
            c.full = full;
            // Развёрнутое окно помнит свой монитор, но не теряет обычный размер.
            if full { c.place.screen = p.screen } else { c.place = p }
            drop(s);
            self.stage.dirty.get_or_insert(Instant::now());
        }
    }

    // ---------- размещение ----------

    pub(super) fn stage_bounds(&self, from: From) -> Option<Rect> {
        let rect = |x: f64, y: f64, w: f64, h: f64| Rect {
            position: tao::dpi::PhysicalPosition::new(x.round() as i32, y.round() as i32).into(),
            size: tao::dpi::PhysicalSize::new(w.round().max(1.0) as u32, h.round().max(1.0) as u32).into(),
        };
        let whole = |w: &Window| {
            let s = w.inner_size();
            rect(0.0, 0.0, s.width as f64, s.height as f64)
        };
        let spot = match from {
            From::Over => return Some(whole(self.stage.over())),
            From::Deck => return Some(whole(&self.stage.second)),
            From::Tab(id) => self.seat_of(id)?.spot,
            _ => return None,
        };
        match spot.index() {
            None => {
                if !self.stage.touch {
                    return Some(whole(self.stage.over()));
                }
                let (s, k) = (self.stage.over().inner_size(), self.stage.over().scale_factor());
                // Вокруг страницы видна рамка: панель сейчас принимает мышь.
                let (edge, head) = (4.0 * k, OVER_HEAD * k);
                Some(rect(edge, head, s.width as f64 - 2.0 * edge, s.height as f64 - head - edge))
            }
            Some(i) => {
                let k = self.stage.second.scale_factor();
                let c = self.deck_cells()[i].unwrap_or(Cell { x: 0.0, y: 0.0, w: 1.0, h: TITLE + 1.0 });
                Some(rect(c.x * k, (c.y + TITLE) * k, c.w * k, (c.h - TITLE) * k))
            }
        }
    }

    fn deck_cells(&self) -> [Option<Cell>; 3] {
        let (s, k) = (self.stage.second.inner_size(), self.stage.second.scale_factor());
        let set = self.settings.read().unwrap();
        let c = &set.stage.second;
        screens::cells(s.width as f64 / k, s.height as f64 / k, c.show, c.side, c.split)
    }

    pub(super) fn stage_view(&self, from: From) -> Option<&WebView> {
        if from == From::Over { self.stage.over_ui.as_ref() } else { self.stage.deck.as_ref() }
    }

    /// Расставляет страницы по местам и говорит панелям, где что.
    fn stage_layout(&mut self) {
        if self.stage.shown {
            self.place(From::Over);
        }
        if self.stage.open {
            self.place(From::Deck);
        }
        for s in &self.stage.seats {
            self.place(From::Tab(s.tab));
            if let Some(v) = self.view(From::Tab(s.tab)) {
                platform::raise(v);
                platform::moved(v);
            }
        }
        self.stage_push();
    }

    fn home_of(&self, spot: Spot) -> &Window {
        if spot == Spot::Overlay { self.stage.over() } else { &self.stage.second }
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

    /// Сажает вкладку в панель. Что в ней было, возвращается на место.
    fn seat(&mut self, spot: Spot, id: u32, made: bool) {
        if self.index(id).is_none() || self.at(spot).is_some_and(|s| s.tab == id) {
            return;
        }
        if self.pip == Some(id) {
            self.leave_pip(false);
        }
        self.unloose(id);
        let mut made = made;
        if let Some(i) = self.stage.seats.iter().position(|s| s.tab == id) {
            // Из панели в панель: страница просто переезжает.
            made |= self.stage.seats.remove(i).made;
            self.eval(id, "window.__vgPip&&__vgPip.bare(false)");
        }
        if let Some(old) = self.at(spot).map(|s| s.tab) {
            self.unseat(old, true);
        }
        if self.active == id {
            if self.video_fullscreen {
                self.set_video_fullscreen(false);
            }
            self.step_aside(id);
        }
        self.wake(id);
        let (u, private) = self.tab(id).map(|t| (t.url.clone(), t.private)).unwrap_or_default();
        let what = if spot == Spot::Stream { "video" } else { kind(&u) };
        self.stage.seats.push(Seat { spot, tab: id, made, only: what == "video" && matches!(spot, Spot::Stream | Spot::Overlay) });
        if let Some(t) = self.tab_mut(id) {
            (t.seen, t.frozen, t.hidden) = (Instant::now(), false, None);
        }
        self.quality(id, false);
        if let Some(v) = self.view(From::Tab(id)) {
            platform::adopt(v, self.home_of(spot));
        }
        if spot == Spot::Overlay && !private {
            self.set_over(|o| o.source = Source { kind: what.into(), url: u });
        }
        self.stage_rest(id);
        self.strip(id);
        self.stage_layout();
        self.empty_over();
        self.push_state();
    }

    /// Оставляет на странице только видео или возвращает её целиком.
    fn strip(&self, id: u32) {
        let Some(s) = self.seat_of(id) else { return };
        self.eval(id, &format!("{}__vgPip.bare(true,{})", crate::tongue::script(assets::PIP_JS), s.only));
    }

    /// Возвращает страницу в основное окно. `stop` — панель закрыли: видео на паузу, перевод закончен.
    fn unseat(&mut self, id: u32, stop: bool) {
        let Some(i) = self.stage.seats.iter().position(|s| s.tab == id) else { return };
        let s = self.stage.seats.remove(i);
        self.stage.media.remove(&id);
        let [sound, chat, close] = ends(stop, s.made, self.sound.as_ref().is_some_and(|x| x.tab == id), self.tab(id).is_some_and(|t| t.chat.is_some()));
        if sound {
            self.stop_sound();
        }
        if chat {
            self.stop_chat(id);
        }
        if stop {
            self.eval(id, "window.__vgPip&&__vgPip.hold(true)");
        } else {
            self.eval(id, "window.__vgPip&&__vgPip.hold(false)");
        }
        self.eval(id, "window.__vgPip&&__vgPip.bare(false)");
        if let Some(v) = self.view(From::Tab(id)) {
            let _ = v.set_visible(false);
            platform::adopt(v, &self.window);
        }
        if let Some(t) = self.tab_mut(id) {
            t.seen = Instant::now();
        }
        if close {
            self.close(id);
        }
    }

    /// Вкладка, которую просят открыть в основном окне, уходит из панели вместе со всем, что в ней идёт.
    pub(super) fn call_back(&mut self, id: u32) {
        if self.seat_of(id).is_some() {
            self.unseat(id, false);
            self.empty_over();
            self.stage_layout();
        }
    }

    /// Пустой оверлей в режиме просмотра был бы просто тёмным пятном поверх игры.
    fn empty_over(&mut self) {
        if self.stage.shown && !next(Turn::Emptied, true, self.stage.touch, false).0 && self.at(Spot::Overlay).is_none() {
            self.hide_over();
        }
    }

    /// Вкладку закрывают. Чат, открытый для приватного стрима, уходит вместе с ним.
    pub(super) fn stage_closed(&mut self, id: u32, private: bool) {
        self.stage.media.remove(&id);
        let had = self.stage.seats.len();
        self.stage.seats.retain(|s| s.tab != id);
        if private {
            let kids: Vec<u32> = self.stage.seats.iter().filter(|s| s.made && self.tab(s.tab).is_some_and(|t| t.private && t.parent == id)).map(|s| s.tab).collect();
            for k in kids {
                self.close(k);
            }
        }
        if had != self.stage.seats.len() {
            self.empty_over();
            self.stage_push();
        }
    }

    /// Показывает, приостанавливает или замораживает страницу по одному правилу для всех панелей.
    fn stage_rest(&mut self, id: u32) {
        let Some((what, seen)) = self.seat_of(id).map(|s| (self.rest_for(s), self.visible(s.spot))) else { return };
        if seen {
            self.wake(id);
        }
        if let Some(v) = self.view(From::Tab(id)) {
            if seen {
                platform::thaw(v);
                platform::background(v, false);
            }
            let _ = v.set_visible(seen);
        }
        match what {
            Rest::Run => {
                self.eval(id, "window.__vgPip&&__vgPip.hold(false)");
                if let Some(t) = self.tab_mut(id) {
                    t.frozen = false;
                }
                self.follow_chat(id, false);
            }
            Rest::Pause => self.eval(id, &format!("{}__vgPip.hold(true)", crate::tongue::script(assets::PIP_JS))),
            Rest::Freeze => {
                // Чат, которого не видно, не переводим. Он продолжится, когда панель покажут.
                if let Some(c) = self.tab_mut(id).and_then(|t| t.chat.as_mut()) {
                    *c = None;
                    self.eval(id, "window.__vgChat&&__vgChat.stop()");
                }
            }
        }
        if what != Rest::Run {
            // Дальше действует общее правило для фоновых вкладок.
            if let Some(t) = self.tab_mut(id) {
                t.seen = Instant::now();
            }
        }
    }

    fn rest_all(&mut self, over: bool) {
        for id in self.stage.seats.iter().filter(|s| (s.spot == Spot::Overlay) == over).map(|s| s.tab).collect::<Vec<_>>() {
            self.stage_rest(id);
        }
    }

    /// Страница панели загрузилась заново.
    pub(super) fn stage_loaded(&mut self, id: u32, started: bool) {
        if self.seat_of(id).is_none() {
            return;
        }
        if started {
            self.stage.media.remove(&id);
        } else {
            self.strip(id);
            if self.seat_of(id).is_some_and(|s| self.rest_for(s) == Rest::Pause) {
                self.stage_rest(id);
            }
        }
    }

    pub(super) fn stage_media(&mut self, id: u32, m: &Value) {
        if self.seat_of(id).is_some() {
            self.stage.media.insert(id, json!({"paused": m["paused"] == true, "volume": m["volume"].as_f64().unwrap_or(1.0).clamp(0.0, 1.0), "muted": m["muted"] == true}));
            self.stage_push();
        }
    }

    // ---------- откуда берутся страницы ----------

    fn fresh_tab(&mut self, u: &str, private: bool, parent: u32) -> u32 {
        let id = self.add_tab(u.to_string(), String::new());
        if let Some(t) = self.tab_mut(id) {
            (t.private, t.parent) = (private, parent);
        }
        id
    }

    /// Прошлый источник: та же вкладка, если она ещё открыта, иначе новая.
    fn seat_url(&mut self, spot: Spot, u: &str) {
        if !(u.starts_with("https://") || u.starts_with("http://")) || url::is_internal(u) {
            return;
        }
        let have = self.tabs.iter().find(|t| !t.private && t.url == u && !self.away(t.id)).map(|t| t.id);
        let (id, made) = match have {
            Some(id) => (id, false),
            None => (self.fresh_tab(u, false, 0), true),
        };
        self.seat(spot, id, made);
    }

    fn seat_chat(&mut self) -> Result<(), String> {
        let stream = self.at(Spot::Stream).map(|s| s.tab).ok_or("сначала откройте стрим")?;
        let (u, private) = self.tab(stream).map(|t| (t.url.clone(), t.private)).unwrap_or_default();
        let c = chat::channel(&u).ok_or("чат подключается только к прямому эфиру Twitch")?;
        self.settings.write().unwrap().stage.second.show[1] = true;
        let id = self.fresh_tab(&chat_page(&c), private, stream);
        self.seat(Spot::Chat, id, true);
        Ok(())
    }

    // ---------- оверлей ----------

    /// Сочетания занимаются заново после каждой смены. Второе нужно, только пока панель на экране.
    pub(super) fn stage_keys(&mut self) {
        if !OVERLAY {
            return;
        }
        let (a, b) = {
            let s = &self.settings.read().unwrap().stage;
            (s.key_show.clone(), s.key_touch.clone())
        };
        let shown = self.stage.shown;
        for (i, (id, key, other, on)) in [(SHOW, &a, &b, true), (TOUCH, &b, &a, shown)].into_iter().enumerate() {
            let r = if key.is_empty() { Ok(None) } else { keys::check(key, other).map(Some) };
            let r = r.and_then(|c| platform::hotkey(&self.window, id, c.filter(|_| on)));
            self.stage.bad[i] = r.err().unwrap_or_default();
        }
    }

    pub(super) fn hotkey(&mut self, id: i32) {
        let turn = if id == SHOW { Turn::Show } else { Turn::Touch };
        let (was, touched) = (self.stage.shown, self.stage.touch);
        match next(turn, was, touched, self.at(Spot::Overlay).is_some()) {
            (false, _) => self.hide_over(),
            (true, touch) if !was => self.show_over(touch),
            (true, touch) => self.set_touch(touch),
        }
    }

    /// Показывает оверлей. Без источника показывать нечего, поэтому тогда он сразу открывается для выбора.
    fn show_over(&mut self, touch: bool) {
        if !OVERLAY {
            return;
        }
        if self.at(Spot::Overlay).is_none() {
            let s = self.over_cfg().source;
            self.seat_url(Spot::Overlay, &s.url);
        }
        let touch = touch || self.at(Spot::Overlay).is_none();
        self.stage.shown = true;
        self.fit_window(Spot::Overlay);
        self.stage_keys();
        self.set_touch(touch);
        self.rest_all(true);
        platform::show_quiet(self.stage.over(), true);
        self.stage_layout();
        self.push_state();
    }

    fn set_touch(&mut self, on: bool) {
        if !self.stage.shown {
            return;
        }
        let was = std::mem::replace(&mut self.stage.touch, on);
        if self.stage.cover && !on {
            self.set_cover(false);
        }
        if on && self.stage.over_ui.is_none() {
            self.stage.over_ui = self.build(From::Over, &url::page("overlay")).ok();
            if let Some(v) = &self.stage.over_ui {
                platform::adopt(v, self.stage.over());
            }
            // В GTK порядок слоёв задаёт порядок добавления.
            #[cfg(target_os = "linux")]
            if let Some(v) = self.at(Spot::Overlay).and_then(|s| self.view(From::Tab(s.tab))) {
                platform::adopt(v, self.stage.over());
            }
        }
        if let Some(v) = &self.stage.over_ui {
            platform::background(v, !on);
            let _ = v.set_visible(on);
        }
        platform::overlay(self.stage.over(), on, self.over_cfg().opacity);
        if on && !was {
            self.stage.back = platform::front();
            platform::show_quiet(self.stage.over(), true);
            platform::bring(platform::handle(self.stage.over()));
            if let Some(v) = &self.stage.over_ui {
                let _ = v.focus();
            }
        } else if was && !on {
            // Клавиатура возвращается туда, где была до панели.
            platform::bring(self.stage.back);
        }
        self.stage_layout();
    }

    /// Страница сайта лежит поверх нашей, поэтому на время настройки она прячется. Видео при этом играет дальше.
    fn set_cover(&mut self, on: bool) {
        self.stage.cover = on && self.stage.touch;
        if let Some(v) = self.at(Spot::Overlay).and_then(|s| self.view(From::Tab(s.tab))) {
            let _ = v.set_visible(!self.stage.cover && self.stage.shown);
        }
    }

    fn hide_over(&mut self) {
        if !self.stage.shown {
            return;
        }
        if self.stage.touch {
            self.set_touch(false);
        }
        self.stage.shown = false;
        platform::show_quiet(self.stage.over(), false);
        self.stage.over_ui = None;
        self.rest_all(true);
        self.stage_keys();
        self.push_state();
    }

    /// Закрывает совсем: страница возвращается во вкладку, видео и перевод останавливаются.
    fn close_over(&mut self) {
        self.hide_over();
        if let Some(id) = self.at(Spot::Overlay).map(|s| s.tab) {
            self.unseat(id, true);
        }
        self.stage.started = None;
        self.push_state();
    }

    /// Профиль включился, выключился или сменился. Сам оверлей появляется, только если об этом просили в профиле.
    pub(super) fn stage_profile(&mut self) {
        if !OVERLAY {
            return;
        }
        let want = self.profile.as_ref().filter(|(p, w)| *w == Why::Started && p.overlay.as_ref().is_some_and(|o| o.auto && !o.source.url.is_empty())).map(|(p, _)| p.id.clone());
        if self.stage.started.is_some() && self.stage.started != want {
            self.close_over();
        }
        if want.is_some() && self.stage.started.is_none() && !self.stage.shown && self.at(Spot::Overlay).is_none() {
            self.stage.started = want;
            self.show_over(false);
        } else if self.stage.shown {
            self.fit_window(Spot::Overlay);
            platform::overlay(self.stage.over(), self.stage.touch, self.over_cfg().opacity);
            self.stage_layout();
        }
    }

    // ---------- второй монитор ----------

    fn open_second(&mut self, tab: Option<u32>) {
        let fresh = !self.stage.open;
        self.stage.open = true;
        if self.stage.deck.is_none() {
            self.stage.deck = self.build(From::Deck, &url::page("second")).ok();
            if let Some(v) = &self.stage.deck {
                platform::adopt(v, &self.stage.second);
            }
        }
        if let Some(id) = tab {
            let spot = match self.tab(id).map_or("", |t| kind(&t.url)) {
                "video" => Spot::Stream,
                "chat" => Spot::Chat,
                _ => Spot::Guide,
            };
            self.settings.write().unwrap().stage.second.show[spot.index().unwrap()] = true;
            self.seat(spot, id, false);
        }
        if fresh {
            self.fit_window(Spot::Stream);
            let c = self.settings.read().unwrap().stage.second.clone();
            for spot in DECK {
                let i = spot.index().unwrap();
                // Чат прошлого канала рядом с новым стримом только запутал бы.
                if c.show[i] && self.at(spot).is_none() && (tab.is_none() || spot == Spot::Guide) {
                    self.seat_url(spot, &c.last[i]);
                }
            }
        }
        if let Some(v) = &self.stage.deck {
            let _ = v.set_visible(true);
        }
        self.stage.second.set_visible(true);
        self.stage.second.set_minimized(false);
        self.stage.small = false;
        self.rest_all(false);
        self.stage_layout();
        self.push_state();
    }

    fn close_second(&mut self) {
        if !self.stage.open {
            return;
        }
        self.keep_last();
        for spot in DECK {
            if let Some(id) = self.at(spot).map(|s| s.tab) {
                self.unseat(id, true);
            }
        }
        self.stage.open = false;
        self.stage.second.set_visible(false);
        self.stage.deck = None;
        self.stage_save();
        self.push_state();
    }

    /// Запоминает адреса панелей. Приватные не записываются никогда.
    fn keep_last(&mut self) {
        if !self.stage.open {
            return;
        }
        let now: Vec<(usize, String)> = self.stage.seats.iter().filter_map(|s| Some((s.spot.index()?, self.tab(s.tab).filter(|t| !t.private)?.url.clone()))).collect();
        let mut s = self.settings.write().unwrap();
        for (i, u) in now {
            if s.stage.second.last[i] != u {
                s.stage.second.last[i] = u;
                self.stage.dirty.get_or_insert(Instant::now());
            }
        }
    }

    fn stage_save(&mut self) {
        if self.stage.dirty.take().is_some() {
            self.persist();
        }
    }

    pub(super) fn stage_shutdown(&mut self) {
        self.keep_last();
        self.stage_save();
        self.stage.over_ui = None;
        self.stage.deck = None;
    }

    pub fn stage_event(&mut self, id: WindowId, e: &WindowEvent) -> bool {
        let over = self.stage.over.as_ref().is_some_and(|w| w.id() == id);
        if !over && id != self.stage.second.id() {
            return false;
        }
        match e {
            WindowEvent::CloseRequested if over => self.close_over(),
            WindowEvent::CloseRequested => self.close_second(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                if !over && self.stage.open {
                    let small = self.stage.second.is_minimized();
                    let was = std::mem::replace(&mut self.stage.small, small);
                    if small != was {
                        self.rest_all(false);
                    }
                    if small {
                        return true;
                    }
                    if small != was {
                        // Пока окно было свёрнуто, мониторы могли смениться.
                        self.fit_window(Spot::Stream);
                    }
                }
                self.window_moved(over);
                self.stage_layout();
            }
            WindowEvent::Moved(_) => {
                self.window_moved(over);
                for s in &self.stage.seats {
                    if let Some(v) = self.view(From::Tab(s.tab)) {
                        platform::moved(v);
                    }
                }
            }
            _ => {}
        }
        true
    }

    pub(super) fn stage_tick(&mut self) {
        self.screens_changed();
        if self.stage.shown {
            platform::on_top(self.stage.over());
        }
        self.keep_last();
        if self.stage.dirty.is_some_and(|t| t.elapsed() > Duration::from_secs(1)) {
            self.stage_save();
        }
    }

    // ---------- состояние для страниц ----------

    fn seat_json(&self, s: &Seat) -> Value {
        let Some(t) = self.tab(s.tab) else { return Value::Null };
        let v = &self.settings.read().unwrap().voice;
        json!({
            "tab": t.id, "title": t.title, "url": t.url, "private": t.private, "loading": t.loading, "only": s.only, "made": s.made,
            "media": self.stage.media.get(&t.id), "muted": t.muted || self.load().mute,
            "live": self.sound.as_ref().is_some_and(|x| x.tab == t.id),
            "channel": chat::channel(&t.url),
            "chat": (kind(&t.url) == "chat").then(|| json!({
                "on": t.chat.is_some(), "state": t.chat.as_ref().and_then(|c| c.as_ref()).map(|c| c.state.as_str()),
                "cloud": if leaves(v, "chat") { json!(cloud_host(v)) } else { Value::Null },
            })),
        })
    }

    pub(super) fn stage_state(&self) -> Value {
        let o = self.over_cfg();
        let (keys, c) = {
            let s = self.settings.read().unwrap();
            ([s.stage.key_show.clone(), s.stage.key_touch.clone()], s.stage.second.clone())
        };
        let cells = self.deck_cells();
        let now = screens::home(&c.place, &self.stage.screens, Role::Second);
        json!({
            "overlay": {
                "shown": self.stage.shown, "touch": self.stage.touch, "cover": self.stage.cover, "seat": self.at(Spot::Overlay).map(|s| self.seat_json(s)), "opacity": o.opacity,
                "keep": o.keep_sound, "auto": o.auto, "profile": self.profile.as_ref().map(|p| p.0.name.as_str()), "exclusive": platform::exclusive(),
            },
            "second": {
                "open": self.stage.open, "keep": c.keep_sound, "side": c.side, "split": c.split, "full": c.full,
                "panels": DECK.iter().enumerate().map(|(i, s)| json!({"spot": s.name(), "show": c.show[i], "box": cells[i], "seat": self.at(*s).map(|s| self.seat_json(s))})).collect::<Vec<_>>(),
                "screens": self.stage.screens.iter().enumerate().map(|(i, s)| json!({"name": s.name, "n": i + 1, "w": s.w, "h": s.h, "scale": (s.scale * 100.0).round(), "main": s.main})).collect::<Vec<_>>(),
                "screen": now.map(|s| s.name.as_str()),
                "lost": !c.place.screen.is_empty() && !self.stage.screens.is_empty() && now.is_some_and(|s| s.name != c.place.screen),
            },
            "keys": keys, "bad": self.stage.bad,
            "tabs": self.tabs.iter().filter(|t| t.url.starts_with("http")).map(|t| json!({
                "id": t.id, "title": if t.title.is_empty() { &t.url } else { &t.title }, "url": t.url, "asleep": t.view.is_none(), "private": t.private, "away": self.away(t.id),
            })).collect::<Vec<_>>(),
            "ask": self.ask.is_some(), "fault": self.fault,
        })
    }

    pub(super) fn stage_push(&self) {
        if self.stage.over_ui.is_none() && self.stage.deck.is_none() {
            return;
        }
        let s = self.stage_state();
        self.push(&self.stage.over_ui, "stage", &s);
        self.push(&self.stage.deck, "stage", &s);
    }

    pub(super) fn stage_send(&self, event: &str, data: &Value) {
        self.push(&self.stage.over_ui, event, data);
        self.push(&self.stage.deck, event, data);
    }

    // ---------- команды ----------

    pub(super) fn stage_menu(&mut self, what: &str, tab: u32) {
        match what {
            "over" if !OVERLAY => {}
            "over" if tab > 0 => {
                self.seat(Spot::Overlay, tab, false);
                self.show_over(true);
            }
            "over" if self.stage.shown => self.hide_over(),
            "over" => self.show_over(true),
            _ => self.open_second((tab > 0).then_some(tab)),
        }
    }

    pub(super) fn stage_command(&mut self, cmd: &str, a: &Value) -> Result<Value, String> {
        let text = a["value"].as_str().unwrap_or_default().to_string();
        let on = a["on"] == true;
        let spot = Spot::parse(a["spot"].as_str().unwrap_or_default());
        let need = || spot.ok_or("нет такой панели".to_string());
        let page = |me: &Self| need().and_then(|s| me.at(s).map(|s| s.tab).ok_or("панель пуста".into()));
        match cmd {
            "stage" => return Ok(self.stage_state()),
            "stage.open" => self.open_second(None),
            "stage.close" => self.close_second(),
            "stage.show" | "stage.keys" if !OVERLAY => return Err("оверлея в этой версии нет".into()),
            "stage.show" if on => self.show_over(true),
            "stage.show" => self.hide_over(),
            "stage.end" => self.close_over(),
            "stage.touch" => self.set_touch(on),
            "stage.cover" => self.set_cover(on),
            "stage.put" => {
                let spot = need()?;
                let (id, made) = match a["tab"].as_u64() {
                    Some(id) => (id as u32, false),
                    None => {
                        let engine = self.settings.read().unwrap().general.search.clone();
                        let u = url::resolve(&text, &engine);
                        if text.trim().is_empty() || !(u.starts_with("https://") || u.starts_with("http://")) || url::is_internal(&u) {
                            return Err("нужен адрес сайта".into());
                        }
                        // Рядом с приватным стримом и новая страница открывается приватно.
                        let private = self.stage.seats.iter().any(|s| (s.spot == Spot::Overlay) == (spot == Spot::Overlay) && self.tab(s.tab).is_some_and(|t| t.private));
                        (self.fresh_tab(&u, private, 0), true)
                    }
                };
                if !self.tab(id).is_some_and(|t| t.url.starts_with("http")) {
                    return Err("этой вкладки уже нет".into());
                }
                self.seat(spot, id, made);
                if spot == Spot::Overlay {
                    self.set_cover(false);
                }
                if spot != Spot::Overlay && !self.stage.open {
                    self.open_second(None);
                } else if spot == Spot::Overlay && !self.stage.shown {
                    self.show_over(true);
                }
            }
            "stage.chat" => self.seat_chat()?,
            "stage.take" => {
                let id = page(self)?;
                self.select(id);
                self.window.set_minimized(false);
                self.window.set_focus();
            }
            "stage.drop" => {
                let (spot, id) = (need()?, page(self)?);
                self.unseat(id, true);
                match spot.index() {
                    Some(i) => self.settings.write().unwrap().stage.second.last[i].clear(),
                    None => self.set_over(|o| o.source = Source::default()),
                }
                self.stage.dirty.get_or_insert(Instant::now());
            }
            "stage.do" => {
                let id = page(self)?;
                match text.as_str() {
                    "reload" => {
                        if let Some(v) = self.view(From::Tab(id)) {
                            let _ = v.reload();
                        }
                    }
                    "only" => {
                        if let Some(s) = self.stage.seats.iter_mut().find(|s| s.tab == id) {
                            s.only = !s.only;
                        }
                        self.strip(id);
                    }
                    "play" | "mute" | "volume" => self.eval(id, &format!("window.__vgPip&&__vgPip.act({},{})", json!(text), a["to"].as_f64().unwrap_or(0.0).clamp(0.0, 1.0))),
                    _ => return Err("неизвестное действие".into()),
                }
            }
            "stage.live" => {
                let id = page(self)?;
                self.live_on(id);
            }
            "stage.tr" => {
                let id = page(self)?;
                self.toggle_chat(id);
            }
            "stage.set" => self.stage_set(&text, &a["to"])?,
            "stage.keys" => {
                let (show, touch) = (a["show"].as_str().unwrap_or_default().trim(), a["touch"].as_str().unwrap_or_default().trim());
                let norm = |k: &str, other: &str| if k.is_empty() { Ok(String::new()) } else { keys::check(k, other).map(|c| c.to_string()) };
                let (show, touch) = (norm(show, touch)?, norm(touch, show)?);
                {
                    let mut s = self.settings.write().unwrap();
                    (s.stage.key_show, s.stage.key_touch) = (show, touch);
                }
                self.stage_keys();
                self.persist();
            }
            "stage.win" => match text.as_str() {
                "min" => self.stage.second.set_minimized(true),
                "max" => self.stage.second.set_maximized(!self.stage.second.is_maximized()),
                "drag" => {
                    let _ = self.stage.second.drag_window();
                }
                "drag.over" => {
                    let _ = self.stage.over().drag_window();
                }
                "main" => {
                    self.window.set_minimized(false);
                    self.window.set_focus();
                }
                _ => return Err("неизвестное действие".into()),
            },
            _ => return Err("неизвестная команда".into()),
        }
        self.push_state();
        Ok(Value::Null)
    }

    fn stage_set(&mut self, what: &str, to: &Value) -> Result<(), String> {
        let num = to.as_f64().filter(|v| v.is_finite());
        match (what, num, to.as_bool()) {
            ("opacity", Some(v), _) => {
                self.set_over(|o| o.opacity = v.clamp(20.0, 100.0) as u8);
                // Пока панель настраивают, человек видит настоящую прозрачность.
                platform::overlay(self.stage.over(), self.stage.touch, self.over_cfg().opacity);
            }
            ("over.keep", _, Some(v)) => self.set_over(|o| o.keep_sound = v),
            ("keep", _, Some(v)) => self.settings.write().unwrap().stage.second.keep_sound = v,
            ("side", Some(v), _) => self.settings.write().unwrap().stage.second.side = v.clamp(0.15, 0.85),
            ("split", Some(v), _) => self.settings.write().unwrap().stage.second.split = v.clamp(0.15, 0.85),
            ("stream" | "chat" | "guide", _, Some(v)) => {
                let i = Spot::parse(what).and_then(Spot::index).unwrap();
                self.settings.write().unwrap().stage.second.show[i] = v;
                self.rest_all(false);
            }
            ("screen", ..) => {
                let name = to.as_str().filter(|n| self.stage.screens.iter().any(|s| s.name == *n)).ok_or("этот монитор отключён")?.to_string();
                self.settings.write().unwrap().stage.second.place.screen = name;
                self.fit_window(Spot::Stream);
            }
            _ => return Err("нет такой настройки".into()),
        }
        self.stage.dirty.get_or_insert(Instant::now());
        self.stage_layout();
        Ok(())
    }

    /// Перевод звука именно этой вкладки. Одновременно переводится только одна.
    fn live_on(&mut self, id: u32) {
        let same = self.sound.as_ref().is_some_and(|s| s.tab == id);
        if self.sound.is_some() {
            self.stop_sound();
        }
        if !same {
            self.start_sound(id, false);
        }
    }
}

pub const OVER_HEAD: f64 = 44.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_is_off_in_the_interface_and_in_commands() {
        assert_eq!(Spot::parse("overlay").is_some(), OVERLAY);
        assert!(include_str!("../../ui/common.js").contains(&format!("const OVERLAY = {OVERLAY};")));
    }

    #[test]
    fn overlay_switches_between_hidden_view_and_touch() {
        let on = |t, at: (bool, bool), filled| next(t, at.0, at.1, filled);
        let view = on(Turn::Show, (false, false), true);
        assert_eq!(view, (true, false), "со страницей открывается для просмотра");
        let touch = on(Turn::Touch, view, true);
        assert_eq!(touch, (true, true));
        assert_eq!(on(Turn::Touch, touch, true), view);
        assert_eq!(on(Turn::Show, touch, true), (false, false), "скрытие заканчивает и управление");
        assert_eq!(on(Turn::Touch, (false, false), true), (false, false), "скрытую панель второе сочетание не показывает");
        assert_eq!(on(Turn::Show, (false, false), false), (true, true), "пустая открывается для выбора");
        assert_eq!(on(Turn::Emptied, view, false).0, false, "пустая не остаётся пятном поверх игры");
        assert_eq!(on(Turn::Emptied, touch, false), touch);
    }

    #[test]
    fn closing_a_panel_ends_its_translation() {
        assert_eq!(ends(true, true, true, true), [true; 3]);
        assert_eq!(ends(true, false, true, false), [true, false, false], "вкладка человека остаётся");
        assert_eq!(ends(false, true, true, true), [false; 3], "возврат во вкладку ничего не обрывает");
    }

    #[test]
    fn pages_are_recognized_by_address() {
        for (u, want) in [
            ("https://www.twitch.tv/shroud", "video"), ("https://www.twitch.tv/popout/shroud/chat?popout=", "chat"), ("https://www.twitch.tv/videos/123", "video"),
            ("https://www.twitch.tv/directory", "guide"), ("https://www.youtube.com/watch?v=x", "video"), ("https://m.youtube.com/live/x", "video"), ("https://youtu.be/x", "video"),
            ("https://www.youtube.com/", "guide"), ("https://steamcommunity.com/sharedfiles/filedetails/?id=1", "guide"), ("https://youtube.com.evil.example/watch?v=1", "guide"),
            ("https://example.com/a/clip.MP4?t=1", "video"), ("https://example.com/how-to-open-mp4", "guide"), ("https://example.com/?f=a.mp4", "guide"),
        ] {
            assert_eq!(kind(u), want, "{u}");
        }
        assert_eq!(chat::channel(&chat_page("shroud")).as_deref(), Some("shroud"));
        assert_eq!(kind(&chat_page("shroud")), "chat");
    }
}
