//! Окно, вкладки и команды интерфейса.
use crate::config::{secret, write_atomic, Consent, Link, Settings, Visit, Where};
use crate::gate::{self, Pass, Place};
use crate::import;
use crate::voice::ai::{cloud_host, leaves, shared, unapproved, Ai};
use crate::voice::bench;
use crate::voice::chat::{self, Chat};
use crate::voice::dub::{self, Dub};
use crate::voice::engines::{cores, Engines, Kind};
use crate::voice::live::{Live, LEAST};
use crate::voice::speech::{self, Clip, Speaker};
use crate::voice::lang;
use crate::config::Profile;
use crate::profiles::{self, Choice, Running, Why};
use crate::rest::{self, Trail};
use crate::voice::lanes::{Job, Rank};
use crate::voice::plan::Plan;
use crate::shield::{host, Shield};
use crate::vault::Vault;
use crate::watch::{self, Notice};
use crate::store::{self, Saver};
use crate::{digest, ext, hub, interest, marks, steam, sync};
use crate::{assets, chime, games, log, news, pins, platform, tongue, url};
use std::collections::HashMap;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event_loop::EventLoopProxy;
use tao::window::{Fullscreen, ResizeDirection, Window};
use wry::{NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder};

mod care;
mod deck;
mod edge;
mod memory;
mod upkeep;
mod extensions;
mod logins;
mod loose;
mod side;
mod syncing;

#[derive(Clone, Copy, Debug)]
pub enum Key {
    NewTab,
    Reopen,
    Close,
    Address,
    Bookmark,
    Next,
    Prev,
    Nth(usize),
    Fullscreen,
    Live,
    Page,
    Selection,
    Private,
    Pip,
    Tasks,
    Open(&'static str),
    Back,
    Forward,
    Reload,
    Find,
    Print,
    DevTools,
    /// Крупнее, мельче, обычный.
    Zoom(i8),
}

/// Кто прислал команду.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    Shell,
    Panel,
    Menu,
    /// Вкладки внизу окна, закрепы сбоку, карточка с вопросом.
    Strip,
    Side,
    Card,
    /// Строка управления отдельного окна.
    Loose(u32),
    Tab(u32),
}

pub enum UserEvent {
    Ipc { from: From, url: String, body: String },
    Reply { from: From, id: u64, result: Result<Value, String> },
    /// Событие для панели переводчика.
    Voice(Value),
    /// Перевод чата: вкладка, номер запуска, что получилось.
    Chat(u32, u64, Value),
    /// Нашёлся ли на странице плеер, громкостью которого можно управлять.
    Reach(bool),
    /// Перенос из другого браузера закончен: кому ответить и что нашлось.
    Imported(From, u64, Result<import::Found, String>),
    /// Система проверила, кто за компьютером: кому ответить, зачем спрашивали и что вышло.
    /// Ok(false) — проверять нечем: в системе не настроен ни PIN-код, ни пароль.
    Proven(From, u64, logins::Proof, Result<bool, String>),
    Progress(Value),
    /// Данные не записались на диск или снова записываются.
    SaveTrouble(Option<String>),
    /// Steam вернул браузер после входа: вкладка и ответ.
    SteamBack(u32, String),
    /// Чем закончилась работа со Steam: вход или чтение библиотеки.
    Steam(Result<(), String>),
    Talk(bool),
    /// Снимок вкладки для превью: JPEG.
    Shot(u32, Vec<u8>),
    Title(u32, String),
    Load(u32, bool, String),
    /// Адрес сменился без загрузки страницы (так переходит YouTube).
    Url(u32, String),
    /// Готовая фраза дубляжа для вкладки.
    Clip { tab: u32, gen: u64, clip: Value },
    /// Адрес, приватно ли, из какой вкладки.
    Open(String, bool, u32),
    /// Сайт хотел открыть окно без щелчка.
    PopupBlocked(u32, String),
    Icon(u32, String),
    /// Страница не открылась: вкладка, адрес и причина.
    Failed(u32, String, &'static str),
    /// Пора посмотреть, у края ли курсор.
    Edge,
    /// Страница дорисовалась: вкладка и адрес.
    Settled(u32, String),
    /// Обновление: состояние, версия, пояснение, доля скачанного.
    Update(&'static str, String, String, f64),
    /// Проверка своих страниц: язык, широкое ли окно, страница, смотреть или только открыть.
    Probe(&'static str, bool, &'static str, bool),
    /// Рекламные вставки ролика.
    Cuts(u32, String, Vec<[f64; 2]>),
    Zoom(u32, f64),
    /// Изменились кнопки «назад» и «вперёд».
    Refresh,
    Download { id: u32, tab: u32, url: String, path: String, got: u64, total: u64, state: &'static str },
    /// Адрес от второй запущенной копии.
    External(String),
    /// На странице отменены рекламные запросы.
    Blocked(u32),
    Measured(Vec<platform::Proc>),
    Notices(Vec<Notice>),
    ToastClicked,
    /// Видео готово к выносу в плавающее окно; число — отношение сторон, 0 — видео нет.
    Pip(u32, f64),
    /// О чём страница: для выбора словаря игры.
    Topic(String),
    /// Сочетание и вкладка отдельного окна, если нажали там.
    Key(Key, Option<u32>),
    /// Крестик окна.
    Quit,
    /// Закрыть браузер совсем.
    Leave,
    /// Окно перестали тащить.
    MoveEnded(isize),
    /// Со страницей беда: gone, hung, alive, а с движком engine.
    Broken(u32, &'static str),
    /// Процесс с панелями Vigil упал.
    Revive(From),
    /// Сайт просит разрешение.
    Plea { id: u32, tab: u32, url: String, kind: &'static str },
    /// Сведения о соединении страницы.
    Secured(u32, Value),
    Tray(&'static str),
    /// Следующий кадр монитора.
    Frame,
    /// Лента обновилась в фоне.
    Fresh(&'static str, Value),
    VideoFullscreen(u32, bool),
    Translated { tab: u32, epoch: u64, batch: u64, result: Result<Vec<String>, String> },
    Selected(String),
    Popup(u32, Result<String, String>),
    Article { tab: u32, json: String },
    Reading { tab: u32, index: Option<usize> },
    /// Страница ответила, можно ли ей заснуть. `deep` — выгрузить, иначе только заморозить.
    Rest { tab: u32, deep: bool, info: String },
    /// Своя страница хочет открыть сайт: он откроется в другом профиле.
    Cross(u32, String),
    /// Движок ответил про расширение.
    Extension(Result<Vec<(String, String, bool)>, String>),
    /// Копия расширения готова и ждёт согласия: кому ответить и что прочитано.
    Staged(From, u64, Result<Option<ext::Staged>, String>),
    /// Обмен закончился: что изменилось на экране и получилось ли.
    Synced(sync::Changed, bool),
    /// Вошли в сервис синхронизации: адрес сервиса, токен, аккаунт, логин.
    SyncLogin(From, u64, Result<(String, String, String, String), String>),
    SyncService(From, u64, Result<String, String>),
}

/// О чём браузер хочет сказать сам: прошлый раз закончился сбоем, или человек решил сообщить о проблеме.
#[derive(Default)]
struct Trouble {
    /// crash | ask
    kind: &'static str,
    /// Вкладки прошлого раза, которые сами не открылись.
    left: Vec<SavedTab>,
}

struct Tab {
    id: u32,
    url: String,
    title: String,
    /// None — вкладка выгружена из памяти и загрузится при открытии.
    view: Option<WebView>,
    loading: bool,
    muted: bool,
    frozen: bool,
    seen: Instant,
    /// Перевод страницы включён; действует и на следующие страницы этой вкладки.
    translate: bool,
    /// Меняется при переходах: ответы для прошлой страницы отбрасываются.
    epoch: u64,
    busy: bool,
    space: u32,
    private: bool,
    /// Уже просили выгрузиться на время игры.
    asked: bool,
    /// Закреп, которому принадлежит вкладка; 0 — обычная.
    pin: u32,
    icon: String,
    /// "" | hung | gone | fail
    broken: &'static str,
    /// Страница не открылась: куда шли и почему.
    fail: Option<care::Fail>,
    falls: u32,
    /// Когда человек решил подождать зависшую страницу.
    patience: Option<Instant>,
    security: Value,
    zoom: f64,
    started: Instant,
    /// Загрузилась ли хоть одна страница.
    touched: bool,
    popup: Option<String>,
    /// Из какой вкладки открыта.
    parent: u32,
    /// Когда вкладка с видео скрылась; None, если качество уже решено.
    hidden: Option<Instant>,
    /// Чат переводится; None внутри — включён, но сейчас открыт не прямой эфир.
    chat: Option<Option<Chat>>,
    trail: Trail,
    /// Место на странице перед выгрузкой.
    place: Option<(String, i64, i64)>,
    /// Когда вкладку последний раз разбудили.
    woken: Option<Instant>,
    /// Что не даёт ей заснуть: capture, video, form.
    hold: String,
    /// Что на ней звучит.
    media: Option<deck::Media>,
    loud: bool,
    /// Порция перевода страницы в пути. Исчезает вместе с вкладкой или переходом, и работа отменяется.
    flight: Option<Flight>,
}

struct Flight(Arc<AtomicBool>);

impl Drop for Flight {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

impl Tab {
    fn go(&mut self, u: String) {
        self.trail.moved(&self.url, &u);
        self.url = u;
    }

    /// Ответы для прошлой страницы больше не нужны.
    fn turn(&mut self) {
        self.epoch += 1;
        self.busy = false;
        self.flight = None;
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Loaded {
    #[serde(skip)]
    id: u32,
    #[serde(skip)]
    tab: u32,
    name: String,
    path: String,
    url: String,
    got: u64,
    total: u64,
    /// going | paused | done | canceled | failed
    state: String,
    time: i64,
    #[serde(skip)]
    private: bool,
}

struct Space {
    id: u32,
    name: String,
    /// Номер цвета, от 1.
    tint: u8,
    /// Последняя открытая вкладка.
    last: u32,
}

impl Tab {
    fn new(id: u32, url: String, title: String) -> Self {
        Self {
            id, url, title, view: None, loading: false, muted: false, frozen: false, seen: Instant::now(),
            translate: false, epoch: 0, busy: false, space: 0, private: false, asked: false,
            pin: 0, icon: String::new(), broken: "", fail: None, falls: 0, patience: None, security: Value::Null, zoom: 1.0, started: Instant::now(), touched: false, popup: None, parent: 0, hidden: None, chat: None, trail: Trail::default(), place: None, woken: None, hold: String::new(), media: None, loud: false, flight: None,
        }
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct SavedTab {
    title: String,
    url: String,
    space: usize,
    /// До 1.3.0 закреплённые вкладки стояли в самой полосе.
    #[serde(skip_serializing)]
    pinned: bool,
    pin: u32,
    icon: String,
    /// Отдельное окно: место и размер.
    #[serde(skip_serializing_if = "Option::is_none")]
    window: Option<[i32; 4]>,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Session {
    tabs: Vec<SavedTab>,
    active: usize,
    spaces: Vec<String>,
    tints: Vec<u8>,
    space: usize,
    pip_width: f64,
    maximized: bool,
    /// Внешний размер в физических пикселях.
    outer: Option<(i32, i32)>,
}

/// Перевод звука вкладки.
struct Sound {
    tab: u32,
    /// Растёт при каждом новом видео: ответы для прошлого отбрасываются.
    gen: u64,
    mode: Mode,
}

enum Mode {
    /// Страница ищет субтитры; если не ответит к сроку, переводим на слух.
    Probe(Instant),
    Dub(Dub),
    Live(Live),
    /// Вкладка переходит на другую страницу.
    Idle,
}

/// Вопрос человеку перед тем, как начать.
#[derive(Clone, Copy, PartialEq)]
enum Ask {
    /// Отправлять ли данные в облако. Вид данных и то, что делать после согласия.
    Cloud(&'static [&'static str], After),
    /// Перевод на слух слышит все вкладки.
    Shared,
}

#[derive(Clone, Copy, PartialEq)]
enum After {
    Sound(u32),
    Listen,
    Page(u32),
    Chat(u32),
    Selection,
    Read,
    Nothing,
}

const TEXT: &[&str] = &["text"];
/// Разбор патча умеет только облачная модель, что бы ни было выбрано для перевода.
const PATCH: &[&str] = &["patch"];
const CHAT: &[&str] = &["chat"];
const ALL_TEXT: &[&str] = &["text", "speech"];
const SOUND: &[&str] = &["audio", "text", "speech"];

/// Горизонтальный сдвиг области окна.
struct Slide {
    who: From,
    from: f64,
    to: f64,
    /// Начало движения; до него область готовится за краем окна.
    at: Instant,
    ms: f64,
    moving: bool,
    /// Страница съезжает с боковой панели: рисовать её за краем окна не нужно.
    stay: bool,
}

impl Slide {
    fn offset(&self, now: Instant) -> f64 {
        if !self.moving {
            return if matches!(self.who, From::Tab(_)) && !self.stay { -OFFSTAGE } else { self.from };
        }
        let k = (now.saturating_duration_since(self.at).as_secs_f64() * 1000.0 / self.ms).min(1.0);
        // Быстрое начало и долгое мягкое торможение.
        self.to + (self.from - self.to) * (1.0 - k).powi(4)
    }
    fn ended(&self, now: Instant) -> bool {
        self.moving && now.saturating_duration_since(self.at).as_secs_f64() * 1000.0 >= self.ms
    }
}

/// Смена вкладки: старая остаётся на экране, пока новая не нарисуется.
struct Switch {
    old: Option<u32>,
    new: u32,
}

pub struct App {
    window: Window,
    #[cfg(target_os = "linux")]
    fixed: gtk::Fixed,
    ctx: WebContext,
    proxy: EventLoopProxy<UserEvent>,
    settings: Arc<RwLock<Settings>>,
    ai: Arc<Ai>,
    speaker: Speaker,
    dir: PathBuf,
    shell: Option<WebView>,
    panel: Option<WebView>,
    tabs: Vec<Tab>,
    active: u32,
    next_id: u32,
    closed: Vec<Link>,
    history: Vec<Visit>,
    history_dirty: bool,
    saver: Arc<Saver>,
    /// Первый запуск на этом компьютере: предлагаем перенос из другого браузера.
    fresh: bool,
    /// Что случилось с данными при запуске: показывается, когда откроется окно.
    notes: Vec<String>,
    downloads: Vec<Loaded>,
    menu: Option<WebView>,
    /// Закрытые вкладки, из которых ещё качаются файлы: движок держит загрузку, пока жива страница.
    holding: Vec<(u32, WebView)>,
    /// Место меню в окне, пока оно открыто.
    menu_at: Option<(f64, f64)>,
    menu_size: (f64, f64),
    menu_tab: u32,
    menu_kind: String,
    menu_closed: Instant,
    /// Щелчок колесом или с Ctrl: следующее окно этой вкладки откроется в фоне.
    quiet: Option<(u32, Instant)>,
    sound: Option<Sound>,
    ask: Option<Ask>,
    /// Почему остановился перевод. Панель могла ещё не открыться, поэтому ошибка ждёт её здесь.
    fault: String,
    /// Громкости, выбранные в приватной вкладке: оригинал и озвучка. На диск не попадают.
    private_levels: Option<(f32, f32)>,
    /// Есть ли у вкладки с переводом свой плеер. Плеер во встроенной рамке другого сайта недоступен.
    reach: bool,
    /// Одновременно переводится чат только одной вкладки.
    lane: Arc<Mutex<()>>,
    /// Сайты, где реклама разрешена только в приватных вкладках. На диск не попадают.
    private_off: Vec<String>,
    gen: u64,
    panel_open: bool,
    panel_closed_at: Instant,
    slides: Vec<Slide>,
    frames: platform::Frames,
    waiting: Arc<AtomicBool>,
    /// Готовая домашняя страница для следующей новой вкладки.
    spare: Option<(u32, WebView)>,
    spare_after: Instant,
    /// Последний размер неразвёрнутого окна.
    size: Option<(i32, i32)>,
    /// Окно занимало весь экран, когда панели рисовались в прошлый раз.
    whole: bool,
    /// С какими сайтами соединение уже подготовлено.
    warmed: HashMap<String, Instant>,
    switch: Option<Switch>,
    /// Закрытая вкладка видна, пока на её место не встанет соседняя.
    dying: Option<WebView>,
    maximized: bool,
    shown: bool,
    /// Значение на момент запуска: у всех страниц параметры движка должны совпадать.
    #[cfg_attr(not(windows), allow(dead_code))]
    smooth: bool,
    /// Счётчик чтения вслух: новое чтение или остановка отменяют прежнее.
    reading: Arc<AtomicU64>,
    reading_tab: Option<u32>,
    video_fullscreen: bool,
    gaming: bool,
    /// Вкладка, которой управляет мини-плеер.
    player: u32,
    /// Во что играют любимые стримеры, когда их последний раз смотрели.
    channels: std::collections::BTreeMap<String, String>,
    /// Снимки страниц для превью вкладок: только в памяти.
    shots: Vec<(u32, String)>,
    /// Те же снимки по адресам: для блока «Продолжить» на главной. Приватных страниц здесь нет.
    looks: Vec<(String, String)>,
    /// Озвучка перевода сейчас говорит.
    talking: bool,
    /// Цвета панелей от открытой игры.
    tint: Value,
    /// Витраж при запуске ещё на экране, и с какого времени.
    splash: Option<Instant>,
    edge: edge::Edge,
    /// Строки подсказок адреса, которые сейчас на экране, и то, что показывает их страница.
    omni: Vec<crate::omni::Row>,
    omni_look: Value,
    /// Значки сайтов, которые открывали: для подсказок. Приватных здесь нет.
    icons: HashMap<String, String>,
    /// Незакреплённая панель закрепов сейчас выехала.
    peek: bool,
    /// Вкладку перетаскивают, и с какого времени: панель выезжает ей навстречу.
    carried: Option<Instant>,
    /// Панель широкая, чтобы в неё было легко попасть вкладкой. Прежней она становится, уже спрятавшись.
    roomy: bool,
    dirty: bool,
    theme_rev: u32,
    shield: Arc<Shield>,
    spaces: Vec<Space>,
    space: u32,
    /// Плавающее окно с видео и вкладка, которая сейчас в нём.
    pip_window: Window,
    pip: Option<u32>,
    pip_width: f64,
    /// Действующий профиль и почему он включён.
    profile: Option<(Profile, Why)>,
    choice: Choice,
    /// Игра на весь экран, у которой нет своего профиля.
    full: Option<String>,
    /// Последняя замеченная игра: из неё можно сделать профиль.
    last_game: Option<Running>,
    played: crate::played::Played,
    past: Vec<memory::Past>,
    launched: i64,
    finder: crate::finder::Finder,
    /// Вставки в недавних роликах.
    cuts: Vec<(String, Vec<[f64; 2]>)>,
    upkeep: upkeep::Upkeep,
    /// Что нашла проверка своих страниц.
    faults: Arc<std::sync::Mutex<Vec<Value>>>,
    /// Когда время в игре отметили в прошлый раз и когда записали на диск.
    played_at: (Instant, Instant),
    /// Начатый вход в Steam: вкладка и одноразовая метка.
    steam_login: Option<(u32, String)>,
    steam_busy: bool,
    steam_note: String,
    /// Профили, чьи игры запущены, но путь к ним Windows скрывает.
    hidden_games: Vec<String>,
    /// Новые параметры ИИ ждут конца перевода.
    pending: bool,
    /// Профиль просил выгрузить модели, но сначала закончится перевод.
    drop_ai: bool,
    /// Последнее усыпление из-за памяти.
    relief: Option<Instant>,
    /// Процессы движка с памятью и вкладками, которые они обслуживают.
    procs: Vec<Value>,
    over: bool,
    minimized: bool,
    usage: HashMap<u32, (u64, f64)>,
    /// Память не вкладок: сам браузер, видеокарта, модели.
    shared: HashMap<&'static str, u64>,
    cpu: HashMap<u32, (u64, Instant)>,
    measured: Instant,
    notices: Vec<Notice>,
    unread: usize,
    /// Пришли во время игры, покажем после.
    held: Vec<Notice>,
    toast_url: String,
    watch_at: Instant,
    /// Какие вкладки сейчас в профиле своих страниц. Расширения есть только в профиле сайтов.
    own: HashMap<u32, bool>,
    /// Невидимая страница профиля сайтов: через неё идёт работа с профилем, когда ни один сайт не открыт.
    helper: Option<(u32, WebView, Instant)>,
    ext: extensions::Bench,
    sync: syncing::Sync,
    strip: Option<WebView>,
    side: Option<WebView>,
    pins: Vec<pins::Pin>,
    loose: Vec<loose::Loose>,
    /// Вкладки, которым главный цикл сейчас откроет свои окна.
    want: Vec<(u32, loose::Spot)>,
    card: Option<WebView>,
    card_now: Option<care::Card>,
    trouble: Option<Trouble>,
    steady: bool,
    vault: Vault,
    offers: Vec<logins::Offer>,
    offer_n: u32,
    /// Кому показана подсказка «Войти как»: вкладка, её сайт и записи.
    login_for: Option<(u32, String, Vec<String>)>,
    proven: Option<Instant>,
    /// Файл с паролями, который только что прочитан: его предложим удалить.
    csv: Option<std::path::PathBuf>,
    /// Куда лёг последний отчёт о проблеме.
    reported: Option<std::path::PathBuf>,
    /// Вкладка отдельного окна, в котором карточка; None — основное.
    card_for: Option<u32>,
    /// О какой вкладке карточка.
    card_was: u32,
    card_size: (f64, f64),
    /// Куда человек поставил окошко настройки панели.
    card_at: (f64, f64),
    /// За какую точку окошко держат мышью.
    card_grab: (f64, f64),
    pleas: Vec<care::Plea>,
    /// Ответы в приватных вкладках. На диск не попадают.
    private_rules: std::collections::BTreeMap<String, std::collections::BTreeMap<String, bool>>,
    /// Идёт очистка перед закрытием: сколько закончено, сколько начато и когда.
    wiping: Option<(Arc<AtomicU64>, u64, Instant)>,
    restarting: bool,
    born: Instant,
    /// Основное окно спрятано в трей.
    tucked: bool,
    air_at: Instant,
    /// Параметры движка: одинаковы для всех страниц до перезапуска.
    #[cfg_attr(not(windows), allow(dead_code))]
    doh: crate::config::Doh,
}

const PANEL_W: f64 = 372.0;
const SIDE_W: f64 = 252.0;
/// Панель не должна отнимать у страницы больше половины узкого окна.
fn panel_width(window: f64, k: f64) -> f64 {
    (PANEL_W * k).min(window * 0.5)
}

fn auto_scale(height: f64) -> f64 {
    match height {
        h if h < 800.0 => 0.92,
        h if h < 1300.0 => 1.0,
        h if h < 1700.0 => 1.15,
        h if h < 2000.0 => 1.3,
        _ => 1.5,
    }
}

/// На какой сайт человек, скорее всего, собрался: уже набранный адрес, сайт из истории или поиск.
fn guess<'a>(typed: &str, mut past: impl Iterator<Item = &'a str>, engine: &str) -> Option<String> {
    let t = typed.trim().to_lowercase();
    if t.chars().count() < 2 {
        return None;
    }
    let root = |u: &str| {
        let (scheme, rest) = u.split_once("://").filter(|(s, _)| matches!(*s, "http" | "https"))?;
        let host = rest.split(['/', '?', '#']).next().filter(|h| !h.is_empty() && !h.contains('@'))?;
        Some(format!("{scheme}://{host}/"))
    };
    if !t.contains("://") && !t.contains(char::is_whitespace) {
        let known = past.find(|u| u.split_once("://").is_some_and(|(_, r)| r.starts_with(&t) || r.strip_prefix("www.").is_some_and(|r| r.starts_with(&t))));
        if let Some(u) = known.and_then(root) {
            return Some(u);
        }
    }
    root(&url::resolve(&t, engine))
}

/// Делит окно между его областями: x, y, ширина, высота. `side` — ширина закрепов, `panel` — переводчика.
#[allow(clippy::too_many_arguments)]
fn split(kind: &str, compact: bool, k: f64, (w, h): (f64, f64), side: f64, panel: f64, full: bool, from: From) -> (f64, f64, f64, f64) {
    if full && matches!(from, From::Tab(_)) {
        return (0.0, 0.0, w, h);
    }
    let bar = 46.0 * k;
    let row = if compact { 32.0 } else { 44.0 } * k;
    let column = (SIDE_W * k).min(w * 0.4);
    // Сколько занято сверху, снизу и слева от страницы.
    let (top, low, left) = match kind {
        "left" => (0.0, 0.0, column),
        "bottom" => (bar, row, side),
        _ => (bar + row, 0.0, side),
    };
    let mid = h - top - low;
    match from {
        From::Shell if kind == "left" => (0.0, 0.0, column, h),
        From::Shell => (0.0, 0.0, w, top),
        From::Strip => (0.0, h - low, w, low),
        From::Side => (0.0, top, left, mid),
        From::Panel => (w - panel, top, panel, mid),
        From::Tab(_) => (left, top, w - left - panel, mid),
        _ => (0.0, 0.0, 1.0, 1.0),
    }
}

/// Сдвиг за левый край, на котором область успевает нарисоваться до показа.
const OFFSTAGE: f64 = 9000.0;

impl App {
    /// `fresh` — первый запуск на этом компьютере, `note` — что случилось с настройками при чтении.
    pub fn new(
        window: Window, pip_window: Window, proxy: EventLoopProxy<UserEvent>, dir: PathBuf, first: Option<String>,
        loaded: Settings, note: Option<String>, fresh: bool, past: crate::report::Past,
    ) -> Self {
        // Остаток прерванного переноса: копии чужих данных не должны лежать на диске.
        let _ = std::fs::remove_dir_all(dir.join("import-tmp"));
        let mut notes: Vec<String> = note.into_iter().collect();
        let settings = Arc::new(RwLock::new(loaded));
        let (smooth, doh) = {
            let s = settings.read().unwrap();
            (s.theme.motion, s.general.doh.clone())
        };
        let engines = Engines::new(&dir);
        let ai = Arc::new(Ai::new(settings.clone(), engines, dir.clone()));
        let p = proxy.clone();
        let speaker = Speaker::new(move |on| {
            let _ = p.send_event(UserEvent::Talk(on));
        });
        let (history, note) = store::load(&dir, "history.json", "История", |v| v);
        notes.extend(note);
        let (downloads, note) = store::load(&dir, "downloads.json", "Список загрузок", |v| v);
        notes.extend(note);
        let (session, note) = store::load::<Session>(&dir, "session.json", "Открытые вкладки", |v| v);
        notes.extend(note);
        let p = proxy.clone();
        let saver = Arc::new(Saver::new(dir.clone(), move |e| {
            let _ = p.send_event(UserEvent::SaveTrouble(e));
        }));
        let channels = std::fs::read(dir.join("channels.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let (bench, note) = extensions::Bench::open(&dir);
        notes.extend(note);
        let (syncer, note) = syncing::Sync::open(&dir, settings.clone(), saver.clone());
        notes.extend(note);
        let (history, downloads) = (history.unwrap_or_default(), downloads.unwrap_or_default());
        #[cfg(target_os = "linux")]
        let fixed = {
            use gtk::prelude::*;
            use tao::platform::unix::WindowExtUnix;
            let f = gtk::Fixed::new();
            // Прокручиваемая обёртка нужна, чтобы выезжающие области не растягивали окно.
            let clip = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
            clip.set_policy(gtk::PolicyType::External, gtk::PolicyType::External);
            clip.add(&f);
            window.default_vbox().unwrap().pack_start(&clip, true, true, 0);
            window.default_vbox().unwrap().show_all();
            f
        };
        let shield = Shield::new(&dir);
        {
            let p = &settings.read().unwrap().perf;
            shield.configure(p.adblock, &p.adblock_off);
            shield.load(p.filters.clone());
        }
        let (notices, unread) = watch::stored(&dir);
        let waiting = Arc::new(AtomicBool::new(false));
        let frames = platform::Frames::new(proxy.clone(), waiting.clone());
        let finder = crate::finder::Finder::new(&dir);
        let mut app = Self {
            window,
            #[cfg(target_os = "linux")]
            fixed,
            ctx: WebContext::new(Some(dir.join("profile"))),
            proxy,
            settings,
            ai,
            speaker,
            vault: Vault::open(&dir),
            dir,
            shell: None,
            panel: None,
            tabs: vec![],
            active: 0,
            next_id: 1,
            closed: vec![],
            history,
            history_dirty: false,
            saver,
            fresh,
            notes,
            downloads,
            menu: None,
            holding: vec![],
            menu_at: None,
            menu_size: (0.0, 0.0),
            menu_tab: 0,
            menu_kind: String::new(),
            menu_closed: Instant::now(),
            quiet: None,
            sound: None,
            ask: None,
            fault: String::new(),
            private_levels: None,
            reach: true,
            lane: Arc::default(),
            private_off: vec![],
            gen: 0,
            player: 0,
            channels,
            shots: vec![],
            looks: vec![],
            talking: false,
            panel_open: false,
            panel_closed_at: Instant::now(),
            slides: vec![],
            frames,
            waiting,
            spare: None,
            spare_after: Instant::now() + Duration::from_secs(3),
            size: None,
            whole: false,
            warmed: HashMap::new(),
            switch: None,
            dying: None,
            maximized: false,
            shown: false,
            smooth,
            reading: Arc::default(),
            reading_tab: None,
            video_fullscreen: false,
            tint: Value::Null,
            splash: None,
            edge: edge::Edge::default(),
            omni: vec![],
            omni_look: Value::Null,
            icons: HashMap::new(),
            gaming: false,
            peek: false,
            carried: None,
            roomy: false,
            dirty: false,
            theme_rev: 0,
            shield,
            spaces: vec![],
            space: 1,
            pip_window,
            pip: None,
            pip_width: 0.0,
            profile: None,
            choice: Choice::Auto,
            full: None,
            last_game: None,
            played: Default::default(),
            past: vec![],
            launched: 0,
            finder,
            cuts: vec![],
            upkeep: Default::default(),
            faults: Default::default(),
            played_at: (Instant::now(), Instant::now()),
            steam_login: None,
            steam_busy: false,
            steam_note: String::new(),
            hidden_games: vec![],
            pending: false,
            drop_ai: false,
            relief: None,
            procs: vec![],
            over: false,
            minimized: false,
            usage: HashMap::new(),
            shared: HashMap::new(),
            cpu: HashMap::new(),
            measured: Instant::now(),
            notices,
            unread,
            held: vec![],
            toast_url: String::new(),
            watch_at: Instant::now() + Duration::from_secs(25),
            own: HashMap::new(),
            helper: None,
            ext: bench,
            sync: syncer,
            strip: None,
            side: None,
            pins: vec![],
            loose: vec![],
            want: vec![],
            card: None,
            card_now: None,
            trouble: None,
            steady: false,
            offers: vec![],
            offer_n: 0,
            login_for: None,
            proven: None,
            csv: None,
            reported: None,
            card_for: None,
            card_was: 0,
            card_size: (1.0, 1.0),
            card_at: (0.0, 0.0),
            card_grab: (0.0, 0.0),
            pleas: vec![],
            private_rules: Default::default(),
            wiping: None,
            restarting: false,
            born: Instant::now(),
            tucked: false,
            air_at: Instant::now() + Duration::from_secs(12),
            doh,
        };
        platform::hear(&app.proxy);
        app.splash = Some(&app.settings.read().unwrap().theme).filter(|t| t.motion && t.splash).map(|_| Instant::now());
        app.shell = app.build(From::Shell, &url::page("shell")).ok();
        let (saved, note) = store::load::<Vec<pins::Pin>>(&app.dir, "pins.json", "Закрепы", |v| v);
        app.notes.extend(note);
        app.pins = saved.unwrap_or_default();
        app.load_past();
        app.played = store::load(&app.dir, "played.json", "Время в играх", |v| v).0.unwrap_or_default();
        pins::tidy(&mut app.pins);
        app.sides();
        app.set_tray();
        app.owe_wipe();
        app.restore(first, session, past);
        app.selftest_start();
        app
    }

    /// Цвет окна до появления страниц.
    pub fn backdrop(s: &Settings) -> wry::RGBA {
        backdrop("vigil://", assets::palette(&s.theme).1)
    }

    /// Без WebView2 показывать нечего.
    pub fn ok(&self) -> bool {
        self.shell.is_some()
    }

    fn restore(&mut self, first: Option<String>, saved: Option<Session>, past: crate::report::Past) {
        let mut saved = saved;
        if past.crashed {
            let on = self.settings.read().unwrap().general.restore;
            // Вкладки после сбоя предлагаем вернуть, даже если обычно они не открываются.
            self.trouble = Some(Trouble { kind: "crash", left: if on { vec![] } else { saved.as_mut().map(|s| std::mem::take(&mut s.tabs)).unwrap_or_default() }, ..Trouble::default() });
        }
        let s = saved.filter(|_| self.settings.read().unwrap().general.restore).unwrap_or_default();
        let names = if s.spaces.is_empty() { ["Основное", "Игры", "Учёба", "Работа"].map(|n| tongue::t(n).to_string()).to_vec() } else { s.spaces };
        self.spaces = names.into_iter().zip(1..).map(|(name, id)| Space { id, name, tint: deck::tint_of(s.tints.get(id as usize - 1), id as usize - 1), last: 0 }).collect();
        self.next_id = self.spaces.len() as u32 + 1;
        let pick = |i: usize| i.min(self.spaces.len() - 1) as u32 + 1;
        let (space, homes): (u32, Vec<u32>) = (pick(s.space), s.tabs.iter().map(|t| pick(t.space)).collect());
        self.space = space;
        self.pip_width = s.pip_width;
        for (l, home) in s.tabs.into_iter().zip(homes) {
            let mut pin = l.pin;
            if l.pinned {
                // Закреплённые вкладки прежних версий становятся закрепами боковой панели.
                let same = self.pins.iter().find(|p| p.url == l.url).map(|p| p.id);
                pin = same.or_else(|| pins::add(&mut self.pins, &l.title, &l.url, &l.icon, 0).ok()).unwrap_or(0);
                self.save_pins();
            }
            if !l.icon.is_empty() {
                self.icons.insert(host(&l.url), l.icon.clone());
            }
            let id = self.add_tab(l.url, l.title);
            let free = self.pins.iter().any(|p| p.id == pin) && !self.tabs.iter().any(|t| t.pin == pin);
            let t = self.tab_mut(id).unwrap();
            (t.space, t.pin, t.icon) = (home, if free { pin } else { 0 }, l.icon);
            if let Some([x, y, w, h]) = l.window {
                self.want.push((id, loose::Spot::There(crate::screens::Area { x, y, w, h })));
            }
        }
        self.sort_pinned();
        self.fit(s.outer);
        self.maximized = s.maximized;
        if past.again {
            // Сбой повторился сразу после запуска: вкладки на месте, но спят, пока их не выберут.
            self.want.clear();
        }
        match first {
            Some(u) => self.open(&u),
            None if past.again => self.open(&url::page("home")),
            None => match self.tabs.get(s.active).filter(|t| t.space == self.space && !self.want.iter().any(|w| w.0 == t.id)).map(|t| t.id).or(self.mine().first().copied()) {
                Some(id) => self.select(id),
                None if self.fresh => self.open(&url::page("start")),
                None => self.open(&url::page("home")),
            },
        }
        // Иначе мастер переноса предлагался бы, пока человек не поменяет какую-нибудь настройку.
        if self.fresh || !self.notes.is_empty() {
            self.persist();
            (self.dirty, self.history_dirty) = (true, true);
        }
    }

    /// Подбирает размер окна под монитор: и для ноутбука 1366x768, и для 4K, и после смены экрана.
    fn fit(&mut self, saved: Option<(i32, i32)>) {
        let Some(m) = self.window.current_monitor().or_else(|| self.window.primary_monitor()) else { return };
        let (mw, mh) = (m.size().width as f64, m.size().height as f64);
        let k = self.window.scale_factor();
        let (w, h) = match saved {
            Some((w, h)) => (w as f64, h as f64),
            None => ((mw * 0.72).clamp(1100.0 * k, 2200.0 * k), (mh * 0.8).clamp(700.0 * k, 1500.0 * k)),
        };
        let (w, h) = (w.min(mw * 0.96), h.min(mh * 0.92));
        platform::resize(&self.window, w as i32, h as i32);
        let p = m.position();
        self.window.set_outer_position(tao::dpi::PhysicalPosition::new(
            p.x + ((mw - w) / 2.0) as i32,
            p.y + ((mh * 0.96 - h) / 2.0).max(0.0) as i32,
        ));
        self.size = Some((w as i32, h as i32));
    }

    /// Масштаб панелей: на больших экранах без масштабирования Windows они крупнее, на маленьких компактнее.
    fn scale(&self) -> f64 {
        let set = self.settings.read().unwrap().theme.scale;
        if set > 0 {
            return set.clamp(70, 200) as f64 / 100.0;
        }
        let h = self.window.current_monitor().map_or(1080.0, |m| m.size().height as f64 / self.window.scale_factor());
        auto_scale(h)
    }

    fn rescale(&self) {
        let k = self.scale();
        let heads = self.loose.iter().map(|l| self.loose_view(l.n()));
        for v in [&self.shell, &self.panel, &self.menu, &self.strip, &self.side, &self.card].into_iter().map(Option::as_ref).chain(heads).flatten() {
            let _ = v.zoom(k);
        }
    }

    /// Окно появляется уже нарисованным, без белой вспышки.
    fn reveal(&mut self) {
        if !std::mem::replace(&mut self.shown, true) {
            self.window.set_maximized(self.maximized);
            if self.splash.is_some() {
                self.splash = Some(Instant::now());
            }
            self.window.set_visible(true);
            self.window.set_focus();
            self.layout();
            let notes = std::mem::take(&mut self.notes);
            if !notes.is_empty() {
                self.toast("Vigil восстановил данные", &notes.iter().map(|n| tongue::say(n)).collect::<Vec<_>>().join(". "));
            }
        }
    }

    pub fn save(&mut self) {
        let max = self.window.is_maximized();
        // Приватные вкладки не оставляют следов на диске.
        let keep: Vec<&Tab> = self.tabs.iter().filter(|t| !t.private).collect();
        let s = Session {
            maximized: max,
            outer: self.size,
            tabs: keep
                .iter()
                .map(|t| SavedTab { title: t.title.clone(), url: t.url.clone(), pinned: false, pin: t.pin, window: self.loose_place_of(t.id), icon: t.icon.clone(), space: self.spaces.iter().position(|s| s.id == t.space).unwrap_or(0) })
                .collect(),
            active: keep.iter().position(|t| t.id == self.active).unwrap_or(0),
            spaces: self.spaces.iter().map(|s| s.name.clone()).collect(),
            tints: self.spaces.iter().map(|s| s.tint).collect(),
            space: self.spaces.iter().position(|s| s.id == self.space).unwrap_or(0),
            pip_width: self.pip_width,
        };
        self.saver.put("session.json", serde_json::to_vec(&s).unwrap_or_default());
        if std::mem::take(&mut self.history_dirty) {
            self.saver.put("history.json", serde_json::to_vec(&self.history).unwrap_or_default());
        }
        self.follow_past();
        self.dirty = false;
    }

    pub fn shutdown(&mut self) {
        self.save();
        self.card = None;
        self.side = None;
        self.strip = None;
        self.sound = None;
        self.spare = None;
        self.menu = None;
        self.helper = None;
        self.holding.clear();
        self.speaker.stop();
        for t in &mut self.tabs {
            t.chat = None;
        }
        self.ai.engines.close();
        self.saver.flush(Duration::from_secs(8));
        crate::report::disarm();
        self.update_finish();
    }

    // ---------- окно ----------

    fn build(&mut self, from: From, target: &str) -> Result<WebView, wry::Error> {
        let mut bounds = self.bounds(from);
        if !matches!(from, From::Shell | From::Side | From::Strip) {
            // Рождается за краем окна и выезжает, когда нарисуется.
            let p: LogicalPosition<f64> = bounds.position.to_logical(self.window.scale_factor());
            bounds.position = LogicalPosition::new(p.x - OFFSTAGE, p.y).into();
        }
        let (settings, dir) = (self.settings.clone(), self.dir.clone());
        let send = |p: &EventLoopProxy<UserEvent>, e| {
            let _ = p.send_event(e);
        };
        let p = self.proxy.clone();
        let light = assets::palette(&self.settings.read().unwrap().theme).1;
        let (tracking, preload) = {
            let p = &self.settings.read().unwrap().perf;
            (p.tracking.clone(), p.preload)
        };
        let private = matches!(from, From::Tab(id) if self.tab(id).is_some_and(|t| t.private));
        // Свои страницы живут в отдельном профиле: расширения сайтов до них не дотягиваются.
        let own = url::is_internal(&url::native(target));
        if let From::Tab(id) = from {
            self.own.insert(id, own);
        }
        // В Windows временный профиль живёт внутри общего движка, WebKitGTK нужен отдельный.
        let b = if private && !cfg!(windows) { WebViewBuilder::new() } else { WebViewBuilder::new_with_web_context(&mut self.ctx) };
        let by_user = Arc::new(AtomicBool::new(true));
        let mut b = b
            .with_bounds(bounds)
            .with_url(url::native(target))
            .with_hotkeys_zoom(matches!(from, From::Tab(_)))
            .with_autoplay(true)
            // Сайтам буфер обмена открывает только вопрос движка, своим панелям он нужен для «Вставить».
            .with_clipboard(!matches!(from, From::Tab(_)))
            .with_devtools(matches!(from, From::Tab(_)))
            // Фокус даёт только select(): иначе страница, готовящаяся в фоне, перехватила бы набор текста.
            .with_focused(false)
            .with_incognito(private)
            .with_background_color(backdrop(&url::page("home"), light))
            .with_ipc_handler(move |r| {
                send(&p, UserEvent::Ipc { from, url: r.uri().to_string(), body: r.into_body() });
            });
        // WebKitGTK регистрирует протокол один раз на весь профиль, WebView2 — для каждой страницы.
        if !cfg!(target_os = "linux") || private || self.shell.is_none() && from == From::Shell {
            b = b.with_custom_protocol("vigil".into(), move |_, r| {
                // Странице сайта свои страницы не отдаём, кто бы их ни просил.
                if !own || assets::foreign(r.headers()) {
                    return assets::refuse();
                }
                assets::serve(r.uri().path(), &settings.read().unwrap().theme, &dir)
            });
        }
        if let From::Tab(id) = from {
            let (p1, p2, p3, p4) = (self.proxy.clone(), self.proxy.clone(), self.proxy.clone(), self.proxy.clone());
            let (user, shield) = (by_user.clone(), self.shield.clone());
            let tools = format!("{}{}", assets::TAB_JS, if preload { "__vgTab.warm();" } else { "" });
            b = b
                .with_initialization_script_for_main_only(tools, true)
                .with_visible(true)
                .with_document_title_changed_handler(move |t| send(&p1, UserEvent::Title(id, t)))
                .with_navigation_handler(move |u| match steam::returned(&u) {
                    Some(q) => {
                        send(&p4, UserEvent::SteamBack(id, q.to_string()));
                        false
                    }
                    None if own && !url::is_internal(&u) && (u.starts_with("http://") || u.starts_with("https://")) => {
                        send(&p4, UserEvent::Cross(id, u));
                        false
                    }
                    None => own || !url::is_internal(&u),
                })
                .with_on_page_load_handler(move |e, u| {
                    send(&p2, UserEvent::Load(id, matches!(e, PageLoadEvent::Started), u))
                })
                .with_new_window_req_handler(move |u, f| {
                    let web = u.starts_with("http://") || u.starts_with("https://");
                    if web && shield.blocks(id, &u, &f_page(&f), "popup") {
                        return NewWindowResponse::Deny;
                    }
                    if !user.load(Ordering::Acquire) {
                        if web {
                            send(&p3, UserEvent::PopupBlocked(id, u));
                        }
                        return NewWindowResponse::Deny;
                    }
                    // Окна входа (Steam, Google) открываются с размером и должны видеть родителя.
                    if f.size.is_some() && u.starts_with("https://") {
                        return NewWindowResponse::Allow;
                    }
                    if web {
                        send(&p3, UserEvent::Open(u, private, id));
                    }
                    NewWindowResponse::Deny
                });
        } else {
            // Интерфейс не должен уходить на чужие страницы.
            b = b.with_navigation_handler(|u| url::is_internal(&u));
        }
        // Свои панели и страницы делят один процесс. Если он упадёт, панели загрузятся заново.
        #[cfg(target_os = "macos")]
        if own && !private {
            use wry::{WebViewBuilderExtDarwin, WebViewBuilderExtMacos};
            if let Some(c) = self.shell.as_ref().and_then(platform::kin) {
                b = b.with_webview_configuration(c);
            }
            if !matches!(from, From::Tab(_)) {
                let p = self.proxy.clone();
                b = b.with_on_web_content_process_terminate_handler(move || send(&p, UserEvent::Revive(from)));
            }
        }
        // Без имени Safari в подписи сайты принимают WebKit за неизвестный браузер и не пускают войти.
        #[cfg(target_os = "macos")]
        if let From::Tab(id) = from {
            use wry::{WebViewBuilderExtDarwin, WebViewBuilderExtMacos};
            let (p1, p2, p3) = (self.proxy.clone(), self.proxy.clone(), self.proxy.clone());
            b = b
                // Без этого wry сам разрешал бы любому сайту камеру и микрофон. Так спрашивает WebKit.
                .with_permission_handler(|_| wry::PermissionResponse::Default)
                .with_on_web_content_process_terminate_handler(move || send(&p1, UserEvent::Broken(id, "gone")))
                .with_download_started_handler(move |u, path| platform::load_started(id, u, path, &p2))
                .with_download_completed_handler(move |u, _, ok| platform::load_ended(&u, ok, &p3));
            if let Some(c) = (!own && !private).then(platform::site_page).flatten() {
                b = b.with_webview_configuration(c);
            }
            b = b.with_user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15");
        }
        #[cfg(windows)]
        {
            use wry::WebViewBuilderExtWindows;
            let mut args = String::from("--disable-features=msWebOOUI,msPdfOOUI --autoplay-policy=no-user-gesture-required");
            if self.doh.mode != "off" && crate::care::dns_ok(&self.doh.url) {
                // То же, что записано в настройках движка: какой из двух способов он возьмёт, зависит от его версии.
                let code: String = self.doh.url.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
                args.push_str(&format!(" --enable-features=DnsOverHttps:Fallback/{}/Templates/{code}", self.doh.mode != "secure"));
            }
            if self.smooth {
                // Плавная прокрутка и анимации сайтов, даже если эффекты выключены в самой Windows.
                args.push_str(" --enable-smooth-scrolling --force-prefers-no-reduced-motion");
            }
            // Аргументы одинаковы для всех окон, иначе WebView2 потребует отдельный профиль.
            // SmartScreen, в отличие от настроек wry по умолчанию, оставлен включённым.
            b = b
                .with_additional_browser_args(&args)
                .with_theme(if light { wry::Theme::Light } else { wry::Theme::Dark })
                .with_browser_extensions_enabled(true)
                // В панелях меню движка нужно только полям ввода, лишнее отсекает сама страница.
                .with_default_context_menus(from != From::Menu)
                // Иначе F5 или Ctrl+P из адресной строки сработали бы на самой панели.
                .with_browser_accelerator_keys(matches!(from, From::Tab(_)));
            // Без имени — прежний профиль, где лежат cookies и входы человека. Расширения ставятся только в него.
            if own {
                b = b.with_profile_name("vigil-ui");
            } else if private {
                b = b.with_profile_name("vigil-private");
            }
        }
        #[cfg(not(target_os = "linux"))]
        let view = b.build_as_child(&self.window)?;
        #[cfg(target_os = "linux")]
        let view = {
            use wry::WebViewBuilderExtUnix;
            b.build_gtk(&self.fixed)?
        };
        let tab = if let From::Tab(id) = from { Some(id) } else { None };
        let keys = match from {
            From::Tab(id) => Some(id),
            From::Loose(n) => self.loose.iter().find(|l| l.n() == n).map(|l| l.tab()),
            _ => None,
        };
        platform::attach(&view, tab, keys, &self.proxy, &tracking, &self.shield, &by_user);
        crate::care::watch(&view, tab, &self.proxy);
        if tab.is_none() {
            let _ = view.zoom(self.scale());
        }
        if matches!(from, From::Menu | From::Card) {
            platform::shade(&view);
        }
        Ok(view)
    }

    fn bounds(&self, from: From) -> Rect {
        if self.pip.is_some_and(|p| from == From::Tab(p)) {
            let s = self.pip_window.inner_size();
            return Rect { position: LogicalPosition::new(0.0, 0.0).into(), size: tao::dpi::PhysicalSize::new(s.width.max(1), s.height.max(1)).into() };
        }
        if from == From::Card {
            return self.card_bounds();
        }
        if let Some(r) = self.loose_bounds(from) {
            return r;
        }
        let size: LogicalSize<f64> = self.window.inner_size().to_logical(self.window.scale_factor());
        let k = self.scale();
        let kind = self.layout_kind();
        let compact = self.settings.read().unwrap().theme.compact;
        let (w, h) = (size.width, size.height);
        let panel = if self.panel_open || from == From::Panel { panel_width(w, k) } else { 0.0 };
        if self.splash.is_some() && from == From::Shell {
            return Rect { position: LogicalPosition::new(0.0, 0.0).into(), size: LogicalSize::new(w.max(1.0), h.max(1.0)).into() };
        }
        let (x, y, bw, bh) = if from == From::Menu {
            let (mw, mh) = self.menu_size;
            let (x, y) = self.menu_at.unwrap_or((0.0, 0.0));
            // Снизу места нет: меню раскрывается вверх, как у Windows.
            let y = if y + mh > h && y > h / 2.0 { y - mh } else { y };
            (x.min(w - mw - 8.0).max(0.0), y.min(h - mh - 8.0).max(0.0), mw.min(w), mh.min(h))
        } else {
            let wide = self.immersed();
            match from {
                // Страница занимает весь экран, а панели выезжают поверх неё.
                From::Tab(_) if wide => (0.0, 0.0, w - panel, h),
                From::Panel if wide => (w - panel, 0.0, panel, h),
                From::Side if wide => (0.0, 0.0, 1.0, h),
                _ => {
                    let (x, y, bw, bh) = split(kind, compact, k, (w, h), self.side_width().min(w * 0.4), panel, self.video_fullscreen, from);
                    match from {
                        From::Shell if wide && !self.edge.out && kind == "left" => (x - bw, y, bw, bh),
                        From::Shell if wide && !self.edge.out => (x, y - bh, bw, bh),
                        From::Strip if wide && !self.edge.out => (x, y + bh, bw, bh),
                        _ => (x, y, bw, bh),
                    }
                }
            }
        };
        let (x, bw) = if from == From::Side && self.floats() { self.float_at(w) } else { (x, bw) };
        Rect { position: LogicalPosition::new(x, y).into(), size: LogicalSize::new(bw.max(1.0), bh.max(1.0)).into() }
    }

    pub fn layout(&mut self) {
        let px = self.window.inner_size();
        // Свёрнутое окно сообщает нулевой размер. Если передать его страницам, они перестроятся дважды.
        let hidden = px.width < 50 || px.height < 50 || self.window.is_minimized();
        if hidden != self.minimized {
            // Качество видео здесь не трогаем: плеер перезагрузил бы поток, и видео дёрнулось бы.
            self.minimized = hidden;
        }
        self.hide_menu(false);
        if hidden {
            return;
        }
        if self.shown && !self.window.is_maximized() && self.window.fullscreen().is_none() {
            let o = self.window.outer_size();
            let now = (o.width as i32, o.height as i32);
            if self.size != Some(now) {
                self.size = Some(now);
                self.dirty = true;
            }
        }
        let max = self.window.is_maximized();
        let full = self.video_fullscreen;
        self.edge_watch();
        let bare = self.bare();
        self.sides();
        for who in [From::Shell, From::Strip, From::Side, From::Panel] {
            let show = !full && (who != From::Panel || self.panel_open || self.sliding(who)) && (!bare || !matches!(who, From::Shell | From::Strip) || self.sliding(who));
            if let Some(v) = self.view(who) {
                let _ = v.set_visible(show);
                if show || who == From::Panel {
                    self.place(who);
                }
            }
        }
        self.place(From::Tab(self.active));
        if self.card_now.is_some() {
            self.place(From::Card);
        }
        let k = self.scale();
        platform::lights(&self.window, match self.layout_kind() {
            "left" => 17.0 * k,
            "bottom" => 23.0 * k,
            _ => if self.settings.read().unwrap().theme.compact { 16.0 * k } else { 22.0 * k },
        });
        let whole = self.window.fullscreen().is_some();
        if (max != self.maximized || whole != self.whole) && self.shown {
            (self.maximized, self.whole) = (max, whole);
            self.push_state();
        }
    }

    /// Окно переехало, возможно на монитор с другим разрешением.
    pub fn moved(&self) {
        if self.minimized || self.window.is_minimized() {
            return; // свёрнутое окно «переезжает» за край экрана, страницам об этом знать незачем
        }
        for v in [&self.shell, &self.panel, &self.strip, &self.side, &self.card].into_iter().flatten() {
            platform::moved(v);
        }
        if let Some(v) = self.view(From::Tab(self.active)) {
            platform::moved(v);
        }
    }

    // ---------- движение ----------

    fn view(&self, who: From) -> Option<&WebView> {
        match who {
            From::Shell => self.shell.as_ref(),
            From::Panel => self.panel.as_ref(),
            From::Menu => self.menu.as_ref(),
            From::Strip => self.strip.as_ref(),
            From::Side => self.side.as_ref(),
            From::Card => self.card.as_ref(),
            From::Loose(n) => self.loose_view(n),
            From::Tab(id) => self.tab(id).and_then(|t| t.view.as_ref()),
        }
    }

    fn sliding(&self, who: From) -> bool {
        self.slides.iter().any(|s| s.who == who)
    }

    fn motion(&self) -> bool {
        self.settings.read().unwrap().theme.motion && !self.gaming && !self.video_fullscreen
    }

    /// Ставит область на место с учётом текущего сдвига.
    fn place(&self, who: From) {
        let Some(v) = self.view(who) else { return };
        let mut r = self.bounds(who);
        if let Some(s) = self.slides.iter().find(|s| s.who == who) {
            let p: LogicalPosition<f64> = r.position.to_logical(self.window.scale_factor());
            let d = s.offset(Instant::now());
            let (dx, dy) = if self.upright(who) { (0.0, d) } else { (d, 0.0) };
            r.position = LogicalPosition::new((p.x + dx).round(), (p.y + dy).round()).into();
        }
        let _ = v.set_bounds(r);
    }

    /// Двигает область без изменения размера.
    fn shift(&self, s: &Slide, now: Instant) {
        #[cfg(windows)]
        if let Some(v) = self.view(s.who) {
            let k = self.window.scale_factor();
            let p: LogicalPosition<f64> = self.bounds(s.who).position.to_logical(k);
            let d = s.offset(now);
            let (dx, dy) = if self.upright(s.who) { (0.0, d) } else { (d, 0.0) };
            platform::shift(v, ((p.x + dx) * k).round() as i32, ((p.y + dy) * k).round() as i32);
        }
        #[cfg(not(windows))]
        {
            let _ = now;
            self.place(s.who);
        }
    }

    fn slide(&mut self, who: From, from: f64, to: f64, wait: u64, ms: f64) {
        self.slides.retain(|s| s.who != who);
        let ms = if self.motion() { ms } else { 1.0 };
        self.slides.push(Slide { who, from, to, at: Instant::now() + Duration::from_millis(wait), ms, moving: false, stay: false });
        self.frames.run(true);
    }

    /// Один кадр движения.
    fn animate(&mut self) {
        self.carry_side();
        if self.slides.is_empty() {
            self.frames.run(self.carried.is_some());
            return;
        }
        let now = Instant::now();
        for s in &mut self.slides {
            if now >= s.at && !s.moving {
                s.moving = true;
                s.at = now; // от первого кадра, чтобы начало движения не пропало
            }
        }
        for s in self.slides.iter().filter(|s| s.moving) {
            self.shift(s, now);
        }
        let done: Vec<From> = self.slides.iter().filter(|s| s.ended(now)).map(|s| s.who).collect();
        let side = self.slides.iter().any(|s| s.stay && s.ended(now));
        self.slides.retain(|s| !s.ended(now));
        for who in done {
            self.place(who);
            if let Some(v) = self.view(who) {
                platform::moved(v);
            }
            match who {
                From::Tab(_) => self.settle(),
                From::Side if self.roomy && !self.peek && self.carried.is_none() => {
                    self.roomy = false;
                    self.place(who);
                }
                // Панель едет поверх страницы, и та меняет ширину один раз, в самом конце.
                From::Panel if self.panel_open => self.place(From::Tab(self.active)),
                From::Panel => {
                    if let Some(p) = &self.panel {
                        let _ = p.set_visible(false);
                    }
                }
                From::Shell | From::Strip if self.bare() => {
                    if let Some(v) = self.view(who) {
                        let _ = v.set_visible(false);
                    }
                }
                _ => {}
            }
        }
        if side {
            self.side_settled();
        }
    }

    /// Завершает смену вкладки: прежняя уходит с экрана.
    fn settle(&mut self) {
        self.dying = None;
        self.slides.retain(|s| !matches!(s.who, From::Tab(_)));
        if let Some(sw) = self.switch.take() {
            self.place(From::Tab(sw.new));
            if let Some(id) = sw.old.filter(|o| *o != self.active && !self.away(*o)) {
                if let Some(t) = self.tab_mut(id) {
                    t.hidden = Some(Instant::now());
                }
                if let Some(v) = self.view(From::Tab(id)) {
                    let _ = v.set_visible(false);
                }
            }
        }
    }

    // ---------- вкладки ----------

    fn index(&self, id: u32) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }
    fn tab(&self, id: u32) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }
    fn tab_mut(&mut self, id: u32) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }
    fn eval(&self, tab: u32, js: &str) {
        if let Some(v) = self.tab(tab).and_then(|t| t.view.as_ref()) {
            let _ = v.evaluate_script(js);
        }
    }

    /// Вкладки текущего пространства по порядку. Те, что в своих окнах, сюда не входят.
    fn mine(&self) -> Vec<u32> {
        self.tabs.iter().filter(|t| t.space == self.space && !self.is_loose(t.id)).map(|t| t.id).collect()
    }

    /// Вкладки, которые видны в полосе: без закрепов боковой панели.
    fn row(&self) -> Vec<u32> {
        self.tabs.iter().filter(|t| t.space == self.space && !self.is_loose(t.id) && !self.in_side(t)).map(|t| t.id).collect()
    }

    /// Качество видео: в скрытой вкладке ниже, при возврате прежнее.
    fn quality(&self, id: u32, low: bool) {
        if !low || self.settings.read().unwrap().perf.low_quality {
            self.eval(id, if low { "window.__vgTab&&__vgTab.low()" } else { "window.__vgTab&&__vgTab.back()" });
        }
    }

    fn add_tab(&mut self, u: String, title: String) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        let at = self.index(self.active).map_or(self.tabs.len(), |i| i + 1).min(self.tabs.len());
        let at = if self.active == 0 { self.tabs.len() } else { at };
        self.tabs.insert(
            at,
            Tab { space: self.space, ..Tab::new(id, u, title) },
        );
        self.sort_pinned();
        self.dirty = true;
        id
    }

    /// Готовит домашнюю страницу заранее, когда браузер ничем не занят.
    fn prepare_spare(&mut self) {
        let want = self.settings.read().unwrap().perf.instant_tab;
        if !want {
            self.spare = None;
        } else if self.spare.is_none() && self.shown && self.slides.is_empty() && self.spare_after < Instant::now() {
            let id = self.next_id;
            self.next_id += 1;
            if let Ok(v) = self.build(From::Tab(id), &url::page("home")) {
                self.spare = Some((id, v));
            }
        }
    }

    fn open(&mut self, u: &str) {
        if u == url::page("home") && !self.tabs.is_empty() {
            if let Some((id, v)) = self.spare.take() {
                let at = self.index(self.active).map_or(self.tabs.len(), |i| i + 1);
                let mut t = Tab { space: self.space, ..Tab::new(id, u.to_string(), tongue::t("Новая вкладка").into()) };
                t.view = Some(v);
                self.tabs.insert(at, t);
                self.spare_after = Instant::now() + Duration::from_secs(2);
                self.select(id);
                let s = json!(*self.settings.read().unwrap());
                self.push(&self.tab(id).and_then(|t| t.view.as_ref()), "shown", &s);
                return;
            }
        }
        let id = self.add_tab(u.to_string(), String::new());
        self.select(id);
    }

    /// Вкладка в фоне: текущая страница остаётся на экране, а новая спокойно загружается.
    fn open_quietly(&mut self, u: &str, private: bool, parent: u32) {
        let id = self.add_tab(u.to_string(), String::new());
        // Несколько ссылок подряд встают друг за другом, а не в обратном порядке.
        let i = self.index(id).unwrap();
        let mut t = self.tabs.remove(i);
        (t.private, t.parent) = (private, parent);
        let after = self.index(parent).map_or(self.tabs.len(), |p| {
            p + 1 + self.tabs[p + 1..].iter().take_while(|t| t.parent == parent).count()
        });
        self.tabs.insert(after, t);
        self.sort_pinned();
        self.push_state();
        match self.build(From::Tab(id), u) {
            Ok(v) => {
                let _ = v.set_visible(false);
                if let Some(t) = self.tab_mut(id) {
                    t.view = Some(v);
                }
            }
            Err(e) => {
                if let Some(t) = self.tab_mut(id) {
                    t.title = format!("Не удалось открыть: {e}");
                }
            }
        }
        self.push_state();
    }

    /// Закреплённые вкладки всегда стоят первыми.
    fn sort_pinned(&mut self) {
        self.tabs.sort_by_key(|t| t.pin == 0);
    }

    fn duplicate(&mut self, id: u32) {
        let Some((u, title, private)) = self.tab(id).map(|t| (t.url.clone(), t.title.clone(), t.private)) else { return };
        let new = self.add_tab(u, title);
        let i = self.index(new).unwrap();
        let mut t = self.tabs.remove(i);
        t.private = private;
        let at = self.index(id).map_or(self.tabs.len(), |i| i + 1);
        self.tabs.insert(at, t);
        self.sort_pinned();
        self.select(new);
    }

    // ---------- меню ----------

    /// Показывает меню у точки в координатах полосы вкладок.
    fn open_menu(&mut self, from: From, kind: &str, tab: u32, x: f64, y: f64) {
        // Щелчок по кнопке открытого меню его закрывает, а не открывает заново.
        let open = if self.menu_kind.starts_with("main") { "main" } else { self.menu_kind.as_str() };
        if matches!(kind, "main" | "loads" | "voice" | "spaces") && open == kind && (self.menu_at.is_some() || self.menu_closed.elapsed() < Duration::from_millis(250)) {
            self.menu_kind.clear();
            return self.hide_menu(true);
        }
        if self.menu.is_none() {
            self.menu = self.build(From::Menu, &url::page("menu")).ok();
        }
        let k = self.scale();
        self.menu_tab = tab;
        self.menu_kind = kind.to_string();
        // Точка пришла в координатах своей области, а меню живёт в координатах окна.
        let o: LogicalPosition<f64> = self.bounds(from).position.to_logical(self.window.scale_factor());
        self.menu_at = Some((o.x + x * k, o.y + y * k));
        let items = self.menu_items(kind, tab);
        self.push(&self.menu, "menu", &items);
    }

    /// `back`: вернуть клавиатуру странице. Если меню закрыл щелчок мимо, она уже там, куда щёлкнули.
    fn hide_menu(&mut self, back: bool) {
        if self.menu_at.take().is_some() {
            self.menu_closed = Instant::now();
            // Меню закрепов закрылось: панель решает, стоит ли над ней ещё курсор.
            self.push(&self.side, "check", &Value::Null);
            if let Some(m) = &self.menu {
                let _ = m.set_visible(false);
            }
            if let Some(v) = self.view(From::Tab(self.active)).filter(|_| back) {
                let _ = v.focus();
            }
        }
    }

    fn menu_items(&self, kind: &str, tab: u32) -> Value {
        let sep = || json!({"sep": true});
        let item = |id: &str, text: &str, key: &str, on: bool| json!({"id": id, "text": text, "key": crate::keys::label(key), "off": !on});
        if kind == "pin" {
            return self.pin_menu(tab).unwrap_or_default();
        }
        if kind == "omni" {
            return self.omni_look.clone();
        }
        if kind == "login" {
            return self.login_menu();
        }
        if let Some(v) = self.popup_items(kind, tab) {
            return v;
        }
        if kind.starts_with("main") {
            let a = self.tab(self.active);
            let web = a.is_some_and(|t| t.view.is_some());
            let sub = |id: &str, icon: &str, text: &str| json!({"id": id, "icon": icon, "text": text, "more": true});
            let pic = |id: &str, icon: &str, text: &str, key: &str| json!({"id": id, "icon": icon, "text": text, "key": crate::keys::label(key)});
            if kind == "main.page" {
                return json!([
                    json!({"id": "main.back", "icon": "back", "text": "Эта страница"}),
                    sep(),
                    item("tool.page", if a.is_some_and(|t| t.translate) { "Показать оригинал страницы" } else { "Перевести страницу" }, "Alt+T", web),
                    item("tool.read", "Прочитать вслух с переводом", "", web),
                    item("tool.pip", "Видео в отдельном окне", "Alt+P", web),
                    sep(),
                    item("find", "Найти на странице", "Ctrl+F", web),
                    item("print", "Печать", "Ctrl+P", web),
                    item("devtools", "Инструменты разработчика", "F12", web),
                ]);
            }
            if kind == "main.more" {
                return json!([
                    json!({"id": "main.back", "icon": "back", "text": "Ещё"}),
                    sep(),
                    item("page.tasks", "Вкладки и память", "Shift+Esc", true),
                    item("page.profiles", "Игровые профили", "", true),
                    item("page.extensions", "Расширения", "", true),
                    item("page.import", "Перенести из другого браузера", "", true),
                    sep(),
                    item("full", "Полный экран", "F11", true),
                    item("tool.panel", if self.panel_open { "Закрыть панель переводчика" } else { "Панель переводчика" }, "", true),
                    if self.layout_kind() == "left" { Value::Null } else { item("pins.toggle", if self.pins_shown() { "Открепить левую панель" } else { "Закрепить левую панель" }, "", true) },
                    sep(),
                    item("trouble", "Сообщить о проблеме", "", true),
                ]);
            }
            return json!([
                pic("new", "plus", "Новая вкладка", "Ctrl+T"),
                pic("private", "mask", "Приватная вкладка", "Ctrl+Shift+N"),
                sep(),
                pic("page.history", "clock", "История", "Ctrl+H"),
                pic("loads", "down", "Загрузки", "Ctrl+J"),
                pic("page.bookmarks", "star", "Закладки", "Ctrl+Shift+O"),
                pic("page.passwords", "lock", "Пароли", ""),
                pic("page.games", "game", "Игры", ""),
                sep(),
                {"zoom": (a.map_or(1.0, |t| t.zoom) * 100.0).round()},
                sub("main.page", "file", "Эта страница"),
                sub("main.more", "dock", "Ещё"),
                sep(),
                pic("page.settings", "gear", "Настройки", ""),
                pic("quit", "close", "Закрыть Vigil", ""),
            ]);
        }
        let reopen = item("reopen", "Вернуть закрытую вкладку", "Ctrl+Shift+T", !self.closed.is_empty());
        let Some(t) = self.tab(tab).filter(|_| kind == "tab") else {
            return json!([item("new", "Новая вкладка", "Ctrl+T", true), reopen]);
        };
        let mine = self.row();
        let after = mine.iter().position(|x| *x == tab).map_or(&[][..], |i| &mine[i + 1..]);
        let site = t.url.starts_with("http");
        let loose = |ids: &[u32]| ids.iter().any(|i| *i != tab && self.tab(*i).is_some_and(|t| t.pin == 0));
        let air = chat::channel(&t.url).filter(|_| !t.private).and_then(|c| crate::onair::login(&c));
        let follow = air.as_ref().is_some_and(|c| self.settings.read().unwrap().news.streamers.contains(c));
        json!([
            item("right", "Новая вкладка справа", "", true),
            sep(),
            item("reload", "Обновить", "Ctrl+R", t.view.is_some()),
            item("copy", "Дублировать", "", true),
            item("pin", if t.pin > 0 { "Открепить" } else { "Закрепить" }, "", t.pin > 0 || site && !t.private),
            if site && !t.private { item("home", if self.settings.read().unwrap().general.tiles().iter().any(|x| x.url == t.url) { "Убрать с главной" } else { "Закрепить на главной" }, "", true) } else { Value::Null },
            item("mute", if t.muted { "Включить звук" } else { "Выключить звук" }, "", true),
            if air.is_some() { item("air", if follow { "Не сообщать об эфирах" } else { "Сообщать об эфирах" }, "", true) } else { Value::Null },
            sep(),
            item("tear", "В отдельное окно", "", mine.len() > 1 || t.pin > 0),
            sep(),
            item("close", "Закрыть", "Ctrl+W", true),
            item("others", "Закрыть другие вкладки", "", loose(&mine)),
            item("after", "Закрыть вкладки справа", "", loose(after)),
            sep(),
            reopen,
        ])
    }

    fn menu_pick(&mut self, what: &str) {
        let id = self.menu_tab;
        if let Some(k) = match what {
            "main.back" => Some("main"),
            "main.page" | "main.more" => Some(what),
            _ => None,
        } {
            // Раздел открывается на месте меню, второе окошко рядом не нужно.
            self.menu_kind = k.into();
            let items = self.menu_items(k, id);
            return self.push(&self.menu, "menu", &items);
        }
        if what == "pins.look" {
            // Окошко выбора открывается на месте меню.
            self.menu_kind = "look".into();
            let items = self.menu_items("look", id);
            return self.push(&self.menu, "menu", &items);
        }
        if let Some(s) = what.strip_prefix("look.") {
            // Цвет и значок выбирают вместе, поэтому окошко остаётся открытым.
            self.look_pick(s, id);
            let items = self.menu_items("look", id);
            return self.push(&self.menu, "menu", &items);
        }
        self.hide_menu(true);
        match what {
            "new" => self.key(Key::NewTab),
            "private" => self.key(Key::Private),
            "find" => self.key(Key::Find),
            "print" => self.key(Key::Print),
            "full" => self.key(Key::Fullscreen),
            "devtools" => self.key(Key::DevTools),
            "reopen" => self.key(Key::Reopen),
            "quit" => {
                let _ = self.proxy.send_event(UserEvent::Leave);
            }
            "trouble" => self.ask_trouble(),
            "tear" => self.tear(id, loose::Spot::Near),
            "air" => {
                if let Some(c) = self.tab(id).and_then(|t| chat::channel(&t.url)).and_then(|c| crate::onair::login(&c)) {
                    let has = self.settings.read().unwrap().news.streamers.contains(&c);
                    let _ = self.air_command(if has { "air.off" } else { "air.add" }, &json!({"value": c}));
                }
            }
            "right" => {
                self.open(&url::page("home"));
                let new = self.active;
                let Some(i) = self.index(new) else { return };
                let t = self.tabs.remove(i);
                let at = self.index(id).map_or(self.tabs.len(), |i| i + 1);
                self.tabs.insert(at, t);
                self.sort_pinned();
                self.push_state();
                self.focus_address();
            }
            "tool.page" => self.toggle_page(),
            "tool.read" => self.toggle_reading(),
            "tool.pip" => self.toggle_pip(),
            "tool.panel" => self.toggle_panel(None),
            "reload" => self.reload(id),
            "copy" => self.duplicate(id),
            "pin" => {
                let pin = self.tab(id).map_or(0, |t| t.pin);
                if pin > 0 {
                    self.pin_pick("off", pin);
                } else {
                    let _ = self.pin_tab(id, 0, 0);
                }
            }
            "home" => self.tile_toggle(id),
            "mute" => self.toggle_mute(id),
            "close" => self.close(id),
            "others" | "after" => {
                let mine = self.row();
                let from = if what == "after" { mine.iter().position(|t| *t == id).map_or(mine.len(), |i| i + 1) } else { 0 };
                let gone: Vec<u32> =
                    mine[from..].iter().copied().filter(|t| *t != id && self.tab(*t).is_some_and(|t| t.pin == 0)).collect();
                if gone.contains(&self.active) {
                    self.select(id);
                }
                for t in gone {
                    self.close(t);
                }
            }
            _ => {
                if what == "pins.toggle" {
                    let _ = self.pin_command("side", &json!({"value": "toggle"}));
                    return;
                }
                if let Some(s) = what.strip_prefix("login.") {
                    return self.login_pick(s);
                }
                if let Some(s) = what.strip_prefix("space.") {
                    return self.space_pick(s);
                }
                if what == "loads" {
                    return self.key(Key::Open("downloads"));
                }
                if let Some(s) = what.strip_prefix("pins.") {
                    return self.pin_pick(s, id);
                }
                if let Some(p) = what.strip_prefix("page.").filter(|p| matches!(*p, "history" | "downloads" | "bookmarks" | "settings" | "extensions" | "import" | "passwords" | "games" | "profiles" | "tasks")) {
                    self.open_page(p);
                }
            }
        }
    }

    /// Сайт открытой вкладки встаёт на домашнюю страницу или уходит с неё.
    fn tile_toggle(&mut self, id: u32) {
        let Some((title, u)) = self.tab(id).filter(|t| t.url.starts_with("http") && !t.private).map(|t| (t.title.clone(), t.url.clone())) else { return };
        let mut all = self.settings.read().unwrap().general.tiles();
        let n = all.len();
        all.retain(|t| t.url != u);
        let gone = all.len() < n;
        if !gone {
            all.push(crate::config::Tile { title, url: u });
        }
        let r = self.settings.write().unwrap().set("general.tiles", json!(all));
        match r {
            Ok(()) => self.changed("general.tiles"),
            Err(e) => self.toast("Не получилось закрепить", &e),
        }
    }

    fn toggle_mute(&mut self, id: u32) {
        if let Some(t) = self.tab_mut(id) {
            t.muted = !t.muted;
            if let Some(v) = &t.view {
                platform::set_muted(v, t.muted);
            }
            self.push_state();
        }
    }

    // ---------- масштаб ----------

    fn zoom_step(&mut self, id: u32, d: i8) {
        const STEPS: [f64; 13] = [0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];
        let Some(now) = self.tab(id).map(|t| t.zoom) else { return };
        let z = match d {
            0 => 1.0,
            1.. => STEPS.iter().copied().find(|s| *s > now + 0.01).unwrap_or(3.0),
            _ => STEPS.iter().rev().copied().find(|s| *s < now - 0.01).unwrap_or(0.5),
        };
        if let Some(v) = self.view(From::Tab(id)) {
            let _ = v.zoom(z);
        }
        self.zoomed(id, z);
    }

    /// Масштаб изменился: запоминаем его для этого сайта.
    fn zoomed(&mut self, id: u32, z: f64) {
        let Some(t) = self.tab_mut(id) else { return };
        // Сразу после перехода движок сам сбрасывает масштаб, это не выбор человека.
        let own = t.started.elapsed() > Duration::from_millis(700);
        if (t.zoom - z).abs() < 0.005 || !own {
            return;
        }
        t.zoom = z;
        let (h, private) = (host(&t.url), t.private);
        if !h.is_empty() && !private {
            {
                let m = &mut self.settings.write().unwrap().general.zoom;
                if (z - 1.0).abs() < 0.005 {
                    m.remove(&h);
                } else {
                    m.insert(h, z);
                }
            }
            self.persist();
        }
        self.push_state();
        self.push(&self.menu, "zoom", &json!((z * 100.0).round()));
    }

    fn site_zoom(&mut self, id: u32) {
        let Some(h) = self.tab(id).map(|t| host(&t.url)) else { return };
        let z = self.settings.read().unwrap().general.zoom.get(&h).copied().unwrap_or(1.0);
        if let Some(t) = self.tab_mut(id) {
            t.zoom = z;
            if let Some(v) = &t.view {
                let _ = v.zoom(z);
            }
        }
    }

    // ---------- загрузки ----------

    #[allow(clippy::too_many_arguments)]
    fn downloading(&mut self, id: u32, tab: u32, url: String, path: String, got: u64, total: u64, state: &'static str) {
        if state == "refused" {
            // Без движка сайт файл не отдал: загрузку повторяет он сам, теперь без ограничения.
            self.downloads.retain(|d| d.id != id);
            match self.tab(tab).and_then(|t| t.view.as_ref()) {
                Some(v) => {
                    let _ = v.load_url(&url);
                }
                None => self.open(&url),
            }
            return self.push_downloads();
        }
        let fresh = !self.downloads.iter().any(|d| d.id == id);
        if fresh {
            let private = self.tab(tab).is_some_and(|t| t.private);
            self.downloads.insert(0, Loaded {
                id, tab, url, private, got: 0, total: 0, name: String::new(), path: String::new(), state: "going".into(), time: news::now(),
            });
            self.downloads.truncate(500);
            // Ссылка на файл в новой вкладке оставила бы пустую страницу.
            if self.tab(tab).is_some_and(|t| !t.touched) {
                self.close(tab);
            }
        }
        if let Some(d) = self.downloads.iter_mut().find(|d| d.id == id) {
            if !path.is_empty() {
                d.name = path.rsplit(['\\', '/']).next().unwrap_or(&path).to_string();
                d.path = path;
            }
            (d.got, d.total) = (got, total);
            d.state = state.into();
        }
        if state == "done" {
            self.chime(chime::Sound::Done);
        }
        if state != "going" || fresh {
            self.save_downloads();
        }
        if self.holding.iter().any(|(t, _)| !self.fetching(*t)) {
            let done: Vec<u32> = self.holding.iter().map(|h| h.0).filter(|t| !self.fetching(*t)).collect();
            self.holding.retain(|h| !done.contains(&h.0));
        }
        self.push_downloads();
    }

    /// Из этой вкладки ещё качается файл.
    fn fetching(&self, tab: u32) -> bool {
        self.downloads.iter().any(|d| d.id > 0 && d.tab == tab && matches!(d.state.as_str(), "going" | "paused"))
    }

    fn save_downloads(&self) {
        let keep: Vec<&Loaded> = self.downloads.iter().filter(|d| !d.private && d.state != "going" && d.state != "paused").collect();
        self.saver.put("downloads.json", serde_json::to_vec(&keep).unwrap_or_default());
    }

    fn downloads_json(&self) -> Value {
        self.downloads
            .iter()
            .enumerate()
            .map(|(i, d)| json!({"n": i, "name": d.name, "url": d.url, "path": d.path, "got": d.got, "total": d.total, "state": d.state, "time": d.time, "live": d.id > 0, "pause": cfg!(not(target_os = "macos")) || crate::fetch::has(d.id)}))
            .collect()
    }

    fn push_downloads(&mut self) {
        self.broadcast("downloads", &self.downloads_json());
        self.push_state();
    }

    /// Спрашивает перед закрытием, если ещё что-то скачивается.
    pub fn may_quit(&self) -> bool {
        let n = self.downloads.iter().filter(|d| d.id > 0 && d.state == "going").count();
        n == 0 || platform::confirm(&self.window, &tongue::f("Скачиваются файлы: {}. Закрыть браузер и прервать загрузку?", &[&n.to_string()]))
    }

    /// WebKit не сообщает о значках, поэтому берём ссылку со страницы.
    fn dev_icon(&self, id: u32) {
        let private = self.tab(id).is_none_or(|t| t.private);
        if let Some(v) = self.view(From::Tab(id)) {
            let p = self.proxy.clone();
            let _ = v.evaluate_script_with_callback("document.querySelector('link[rel~=icon]')?.href||''", move |r| {
                let u: String = serde_json::from_str(&r).unwrap_or_default();
                let _ = p.send_event(UserEvent::Icon(id, u.clone()));
                // Цвет значка можно прочитать, только когда сам рисунок у нас: по ссылке движок этого не даёт.
                if u.starts_with("http") && !private {
                    let p = p.clone();
                    std::thread::spawn(move || {
                        if let Some(pic) = crate::http::get(&u, None, 15).ok().filter(|b| b.len() < 300_000).and_then(|b| assets::icon_data(&b)) {
                            let _ = p.send_event(UserEvent::Icon(id, pic));
                        }
                    });
                }
            });
        }
    }

    /// Приватные вкладки живут в отдельном временном профиле: ни истории, ни входов, ни следов после закрытия.
    fn open_private(&mut self, u: &str) {
        let id = self.add_tab(u.to_string(), String::new());
        self.tab_mut(id).unwrap().private = true;
        self.select(id);
    }

    // ---------- пространства ----------

    fn switch_space(&mut self, id: u32) {
        if id == self.space || !self.spaces.iter().any(|s| s.id == id) {
            return;
        }
        let (old, active) = (self.space, self.active);
        if let Some(s) = self.spaces.iter_mut().find(|s| s.id == old) {
            s.last = active;
        }
        self.space = id;
        let last = self.spaces.iter().find(|s| s.id == id).map_or(0, |s| s.last);
        let mine = self.mine();
        match mine.iter().find(|t| **t == last).or(mine.first()) {
            Some(t) => self.select(*t),
            None => self.open(&url::page("home")),
        }
        // Вкладки прежнего пространства засыпают быстрее обычного.
        let past = Instant::now().checked_sub(Duration::from_secs(57));
        for t in self.tabs.iter_mut().filter(|t| t.space == old) {
            t.seen = past.unwrap_or(t.seen);
        }
    }

    fn delete_space(&mut self, id: u32) {
        if self.spaces.len() < 2 {
            return;
        }
        let Some(i) = self.spaces.iter().position(|s| s.id == id) else { return };
        self.spaces.remove(i);
        let to = self.spaces[i.saturating_sub(1)].id;
        for t in self.tabs.iter_mut().filter(|t| t.space == id) {
            t.space = to;
        }
        if self.space == id {
            self.space = to;
        }
        self.dirty = true;
        self.push_state();
    }

    // ---------- плавающее окно ----------

    fn toggle_pip(&mut self) {
        if self.pip.is_some() {
            return self.leave_pip(true);
        }
        let id = self.active;
        if let Some(v) = self.view(From::Tab(id)) {
            let p = self.proxy.clone();
            let _ = v.evaluate_script_with_callback(&format!("{}__vgPip.enter()", tongue::script(assets::PIP_JS)), move |r| {
                let _ = p.send_event(UserEvent::Pip(id, r.trim().parse().unwrap_or(0.0)));
            });
        }
    }

    fn enter_pip(&mut self, id: u32, ratio: f64) {
        if ratio <= 0.0 {
            let _ = self.proxy.send_event(UserEvent::Popup(id, Err("На странице нет видео, которое можно вынести".into())));
            return;
        }
        if self.video_fullscreen {
            self.set_video_fullscreen(false);
        }
        self.pip = Some(id);
        if let Some(m) = self.window.current_monitor() {
            let k = m.scale_factor();
            let (mw, mh) = (m.size().width as f64, m.size().height as f64);
            let w = if self.pip_width > 0.0 { self.pip_width } else { mw * 0.25 }.clamp(260.0 * k, mw * 0.8);
            let h = (w / ratio.clamp(0.4, 3.0)).min(mh * 0.8);
            platform::resize(&self.pip_window, w as i32, h as i32);
            let gap = 24.0 * k;
            self.pip_window.set_outer_position(tao::dpi::PhysicalPosition::new(
                (m.position().x as f64 + mw - w - gap) as i32,
                (m.position().y as f64 + mh * 0.95 - h - gap) as i32,
            ));
        }
        self.step_aside(id);
        if let Some(v) = self.view(From::Tab(id)) {
            platform::adopt(v, &self.pip_window);
            let _ = v.set_visible(true);
            platform::moved(v);
        }
        self.pip_window.set_visible(true);
        self.place(From::Tab(id));
        self.push_state();
    }

    /// `back` — вернуться к вкладке, иначе просто закрыть окно.
    pub fn leave_pip(&mut self, back: bool) {
        let Some(id) = self.pip.take() else { return };
        self.pip_window.set_visible(false);
        self.eval(id, "window.__vgPip&&__vgPip.leave()");
        if let Some(v) = self.view(From::Tab(id)) {
            platform::adopt(v, &self.window);
            if !back {
                let _ = v.set_visible(false);
            }
        }
        if back {
            if let Some(s) = self.tab(id).map(|t| t.space) {
                self.space = s;
            }
            self.select(id);
        }
        self.push_state();
    }

    pub fn pip_id(&self) -> tao::window::WindowId {
        self.pip_window.id()
    }

    pub fn pip_layout(&mut self) {
        if let Some(id) = self.pip {
            self.pip_width = self.pip_window.outer_size().width as f64;
            self.place(From::Tab(id));
        }
    }

    /// Создаёт страницу вкладки, если её сейчас нет в памяти.
    fn wake(&mut self, id: u32) {
        let Some(u) = self.tab(id).filter(|t| t.view.is_none()).map(|t| t.url.clone()) else { return };
        let v = self.build(From::Tab(id), &u);
        let quiet = self.load().mute;
        let t = self.tab_mut(id).unwrap();
        match v {
            Ok(v) => {
                if t.muted || quiet {
                    platform::set_muted(&v, true);
                }
                t.woken = Some(Instant::now());
                t.hold.clear();
                t.view = Some(v);
            }
            Err(e) => t.title = format!("Не удалось открыть: {e}"),
        }
    }

    fn select(&mut self, id: u32) {
        if self.index(id).is_none() {
            return;
        }
        if self.pip == Some(id) {
            return self.leave_pip(true);
        }
        if let Some(w) = self.loose_window(id) {
            w.set_minimized(false);
            w.set_focus();
            return;
        }
        if let Some(t) = self.tab_mut(id).filter(|t| t.broken == "gone") {
            t.broken = "";
        }
        self.space = self.tab(id).unwrap().space;
        let prev = self.active;
        if prev != id {
            self.shoot(prev);
        }
        let fresh = self.tab(id).is_some_and(|t| t.view.is_none());
        self.active = id;
        if fresh {
            // Вкладка появляется в полосе сразу, не дожидаясь создания страницы.
            self.push_state();
            self.wake(id);
        }
        self.settle();
        let created = fresh;
        if let Some(t) = self.tab_mut(prev) {
            t.seen = Instant::now();
        }
        let forward = self.index(id) >= self.index(prev);
        let t = self.tab_mut(id).unwrap();
        t.seen = Instant::now();
        t.frozen = false;
        if prev != id {
            self.switch = Some(Switch { old: self.index(prev).map(|_| prev), new: id });
            // Новая вкладка сначала рисуется за краем окна, поэтому пустого экрана не видно.
            let wait = if !created {
                30
            } else if self.tab(id).is_some_and(|t| t.url.starts_with("vigil:")) {
                600
            } else {
                260
            };
            let w: LogicalSize<f64> = self.window.inner_size().to_logical(self.window.scale_factor());
            let path = (w.width * 0.11).clamp(90.0, 260.0);
            self.slide(From::Tab(id), if forward { path } else { -path }, 0.0, wait, 260.0);
        }
        self.quality(id, false);
        if let Some(t) = self.tab_mut(id) {
            t.hidden = None;
        }
        if let Some(v) = self.view(From::Tab(id)) {
            platform::background(v, false);
            let _ = v.set_visible(true);
        }
        self.lift();
        self.place(From::Tab(id));
        if let Some(v) = self.view(From::Tab(id)) {
            let _ = v.focus();
        }
        self.card_check();
        self.dirty = true;
        self.push_state();
    }

    /// Новая вкладка готова к показу.
    fn painted(&mut self, who: From) {
        let soon = Instant::now() + Duration::from_millis(25);
        if let Some(s) = self.slides.iter_mut().find(|s| s.who == who && s.at > soon) {
            s.at = soon;
        }
    }

    fn close(&mut self, id: u32) {
        let Some(i) = self.index(id) else { return };
        self.drop_pleas(id);
        self.offers.retain(|o| o.tab != id);
        self.card_leaves(id);
        // Окно вкладки должно пережить её страницу, поэтому объявлено раньше неё.
        let home = self.loose.iter().position(|l| l.tab() == id).map(|i| self.loose.remove(i));
        self.want.retain(|w| w.0 != id);
        if self.sound.as_ref().is_some_and(|l| l.tab == id) {
            self.stop_sound();
        }
        if self.reading_tab == Some(id) {
            self.stop_reading();
        }
        if self.active == id && self.video_fullscreen {
            self.set_video_fullscreen(false);
        }
        if self.pip == Some(id) {
            self.pip = None;
            self.pip_window.set_visible(false);
        }
        let near = self.mine().iter().position(|t| *t == id).unwrap_or(0);
        let from_tab = self.tab(id).map_or(0, |t| t.parent);
        let mut t = self.tabs.remove(i);
        let mut view = t.view.take();
        // Пустую вкладку, которая открылась только ради файла, возвращать незачем.
        let keep = !t.private && (t.touched || view.is_none());
        if self.fetching(id) {
            if let Some(v) = view.take() {
                platform::set_muted(&v, true);
                let _ = v.set_visible(false);
                if home.is_some() {
                    platform::adopt(&v, &self.window);
                }
                let _ = v.load_url("about:blank");
                self.holding.push((id, v));
            }
        }
        self.shield.reset(id);
        self.own.remove(&id);
        self.shots.retain(|s| s.0 != id);
        self.usage.remove(&id);
        if t.private && !self.tabs.iter().any(|t| t.private) {
            // Последняя приватная вкладка уносит с собой и то, что запомнил переводчик.
            self.ai.clear_cache();
            self.ai.set_game(None);
            self.private_levels = None;
            self.private_rules.clear();
            self.push(&self.panel, "forget", &Value::Null);
            if !self.private_off.is_empty() {
                self.private_off.clear();
                self.guard_ads();
            }
        }
        if keep {
            self.closed.push(Link { title: t.title, url: t.url, folder: vec![] });
        }
        if self.closed.len() > 30 {
            self.closed.remove(0);
        }
        self.dirty = true;
        if self.active != id {
            return self.push_state();
        }
        let mine = self.mine();
        // Вкладка из плавающего окна не годится в соседи: её место там.
        let left: Vec<u32> = mine.iter().copied().filter(|t| !self.away(*t)).collect();
        let parent = left.iter().find(|t| **t == from_tab);
        match parent.or(left.get(near.min(left.len().saturating_sub(1)))) {
            Some(t) => self.select(*t),
            None => self.open(&url::page("home")),
        }
        self.dying = view;
    }

    fn navigate(&mut self, input: &str) {
        let engine = self.settings.read().unwrap().general.search.clone();
        let u = url::resolve(input, &engine);
        self.travel(self.active, &u);
        if let Some(v) = self.view(From::Tab(self.active)) {
            let _ = v.focus();
        }
    }

    /// Человек набирает адрес или навёл курсор на закладку: пока он решает, соединение успеет открыться.
    fn warm(&mut self, typed: &str) {
        let (on, engine) = {
            let s = self.settings.read().unwrap();
            (s.perf.preload, s.general.search.clone())
        };
        // Приватная вкладка до перехода никуда не обращается.
        if !on || self.tab(self.active).is_none_or(|t| t.private) {
            return;
        }
        let Some(to) = guess(typed, self.history.iter().map(|v| v.url.as_str()), &engine) else { return };
        if self.warmed.get(&to).is_some_and(|t| t.elapsed() < Duration::from_secs(20)) {
            return;
        }
        if let Some(v) = &self.shell {
            platform::preconnect(v, &to);
        }
        self.warmed.retain(|_, t| t.elapsed() < Duration::from_secs(20));
        self.warmed.insert(to, Instant::now());
    }

    /// Открывает адрес в этой же вкладке.
    fn travel(&mut self, id: u32, u: &str) {
        let same = self.own.get(&id) == Some(&url::is_internal(&url::native(u)));
        match self.view(From::Tab(id)) {
            Some(v) if same => {
                let _ = v.load_url(&url::native(u));
            }
            Some(_) => self.cross(id, u),
            None => {
                if let Some(t) = self.tab_mut(id) {
                    t.go(url::display(u));
                    t.fail = None;
                    self.revive(id);
                }
            }
        }
    }

    /// Переход между своей страницей и сайтом: у них разные профили, поэтому область страницы создаётся заново.
    /// Прежняя остаётся на экране, пока новая не нарисуется.
    fn cross(&mut self, id: u32, u: &str) {
        if self.index(id).is_none() {
            return;
        }
        let v = match self.build(From::Tab(id), u) {
            Ok(v) => v,
            Err(e) => {
                if let Some(t) = self.tab_mut(id) {
                    t.title = format!("Не удалось открыть: {e}");
                }
                return self.push_state();
            }
        };
        let quiet = self.load().mute;
        let t = self.tab_mut(id).unwrap();
        if t.muted || quiet {
            platform::set_muted(&v, true);
        }
        t.go(url::display(u));
        t.trail.slept();
        t.turn();
        (t.loading, t.frozen, t.popup) = (true, false, None);
        t.icon.clear();
        let old = t.view.replace(v);
        self.dirty = true;
        if id != self.active {
            if let Some(v) = self.view(From::Tab(id)) {
                match self.loose_window(id) {
                    Some(w) => {
                        platform::adopt(v, w);
                        let _ = v.set_visible(true);
                    }
                    None => {
                        let _ = v.set_visible(false);
                    }
                }
            }
            if self.is_loose(id) {
                self.place(From::Tab(id));
            }
            return self.push_state();
        }
        self.settle();
        self.dying = old;
        self.slide(From::Tab(id), 0.0, 0.0, if url::is_internal(&url::native(u)) { 600 } else { 260 }, 1.0);
        if let Some(v) = self.view(From::Tab(id)) {
            let _ = v.set_visible(true);
        }
        self.lift();
        self.place(From::Tab(id));
        if let Some(v) = self.view(From::Tab(id)) {
            let _ = v.focus();
        }
        self.push_state();
    }

    /// Страница профиля сайтов. Если ни один сайт не открыт, создаётся невидимая.
    fn web(&mut self) -> Option<&WebView> {
        let open = self.tabs.iter().find(|t| !t.private && t.view.is_some() && self.own.get(&t.id) == Some(&false)).map(|t| t.id);
        if let Some(id) = open {
            return self.view(From::Tab(id));
        }
        if self.helper.is_none() {
            let id = self.next_id;
            self.next_id += 1;
            let v = self.build(From::Tab(id), "about:blank").ok()?;
            let _ = v.set_visible(false);
            self.helper = Some((id, v, Instant::now()));
        }
        self.helper.as_mut().map(|h| {
            h.2 = Instant::now();
            &h.1
        })
    }

    fn step(&mut self, d: isize) {
        let row: Vec<u32> = self.row().into_iter().filter(|t| !self.away(*t)).collect();
        let to = match row.iter().position(|t| *t == self.active) {
            Some(i) => row.get((i as isize + d).rem_euclid(row.len() as isize) as usize),
            // Открыт закреп: из него шаг в начало или в конец полосы.
            None if d > 0 => row.first(),
            None => row.last(),
        };
        if let Some(t) = to.copied() {
            self.select(t);
        }
    }

    // ---------- экономия ресурсов ----------

    pub fn tick(&mut self) {
        self.watch_games();
        self.replan();
        self.update_tick();
        self.offers_tick();
        if !self.steady && self.born.elapsed() > Duration::from_secs(60) {
            self.steady = true;
            crate::report::steady();
        }
        let limit = self.settings.read().unwrap().perf.memory_limit;
        let load = self.load();
        self.ext_tick();
        self.listen_tabs();
        if !load.pause {
            self.sync_tick();
            self.air_tick();
        }
        self.card_check();
        let mut leave = vec![];
        let mut calm = vec![];
        for i in 0..self.tabs.len() {
            let id = self.tabs[i].id;
            let keep = self.busy(id) || self.exempt(id);
            let t = &mut self.tabs[i];
            let Some(v) = &t.view else { continue };
            if keep || platform::audible(v) {
                t.seen = Instant::now();
                continue;
            }
            let idle = t.seen.elapsed();
            // Раньше минуты память не трогаем, иначе возврат на вкладку начинается с подгрузки с диска.
            if !t.frozen && (load.tabs != "keep" || idle > Duration::from_secs(60)) {
                calm.push(id);
            }
            let for_game = load.tabs == "unload" && !t.asked;
            if for_game || load.sleep > 0 && idle > Duration::from_secs(load.sleep as u64 * 60) {
                t.asked |= for_game;
                leave.push(id);
            }
        }
        for id in calm {
            if !leave.contains(&id) {
                self.ask_rest(id, false);
            }
        }
        for id in leave {
            self.put_to_sleep(id);
        }
        // Качество снижаем не сразу: беглый взгляд на соседнюю вкладку не должен перезагружать видео.
        let far: Vec<u32> = self.tabs.iter().filter(|t| t.hidden.is_some_and(|h| h.elapsed() > Duration::from_secs(20))).map(|t| t.id).collect();
        for id in far {
            self.quality(id, true);
            if let Some(t) = self.tab_mut(id) {
                t.hidden = None;
            }
        }
        // Когда памяти не хватает всему компьютеру, вкладки отдыхают и без заданного лимита.
        if self.measured.elapsed() > Duration::from_secs(8) && (limit > 0 || platform::tight()) {
            self.measure();
        }
        if !load.pause && self.watch_at < Instant::now() {
            self.watch_at = Instant::now() + Duration::from_secs(20 * 60);
            let (cfg, dir, p) = (self.settings.read().unwrap().news.clone(), self.dir.clone(), self.proxy.clone());
            std::thread::spawn(move || {
                let n = watch::check(&cfg, &dir);
                if !n.is_empty() {
                    let _ = p.send_event(UserEvent::Notices(n));
                }
            });
        }
        match &self.sound {
            Some(Sound { mode: Mode::Live(l), .. }) if !l.running() => self.stop_sound(),
            Some(Sound { mode: Mode::Probe(until), .. }) if *until < Instant::now() => self.listen(),
            _ => {}
        }
        if !self.panel_open && self.panel.is_some() && (self.gaming || self.panel_closed_at.elapsed() > Duration::from_secs(900)) {
            self.panel = None; // закрытую панель держим готовой, во время игры отдаём её память
        }
        self.reveal();
        if self.splash.is_some_and(|t| t.elapsed() > Duration::from_millis(1500)) {
            self.end_splash();
        }
        self.side_check();
        if load.pause {
            self.spare = None;
        } else {
            self.prepare_spare();
        }
        if self.menu.is_none() && self.shown {
            self.menu = self.build(From::Menu, &url::page("menu")).ok();
            if let Some(m) = &self.menu {
                let _ = m.set_visible(false);
            }
        }
        if self.dirty {
            self.save();
        }
    }

    /// Вкладка занята делом: её нельзя ни замораживать, ни выгружать.
    fn busy(&self, id: u32) -> bool {
        self.fetching(id)
            || id == self.active && !self.tucked
            || self.loose_awake(id)
            || Some(id) == self.pip
            || Some(id) == self.reading_tab
            || self.sound.as_ref().is_some_and(|s| s.tab == id)
            || self.tab(id).is_some_and(|t| t.busy || matches!(t.chat, Some(Some(_))))
    }

    /// Сайт, которому человек запретил засыпать.
    fn exempt(&self, id: u32) -> bool {
        self.tab(id).is_some_and(|t| rest::exempt(&host(&t.url), &self.settings.read().unwrap().perf.never_sleep))
    }

    /// Выгружает вкладку из памяти, если её ничто не держит.
    fn put_to_sleep(&mut self, id: u32) {
        if !self.busy(id) {
            self.ask_rest(id, true);
        }
    }

    /// Спрашивает страницу, можно ли ей заснуть.
    fn ask_rest(&mut self, id: u32, deep: bool) {
        let p = self.proxy.clone();
        let Some(t) = self.tab_mut(id) else { return };
        let Some(v) = &t.view else { return };
        // На своих страницах всё сохраняется сразу, терять там нечего.
        if t.url.starts_with("vigil:") {
            let _ = p.send_event(UserEvent::Rest { tab: id, deep, info: r#"{"hold":""}"#.into() });
            return;
        }
        if deep {
            platform::thaw(v); // замороженная страница не ответит на вопрос
            t.frozen = false;
            t.seen = Instant::now();
        }
        let _ = v.evaluate_script_with_callback("window.__vgTab?__vgTab.rest():{hold:'unknown'}", move |r| {
            let _ = p.send_event(UserEvent::Rest { tab: id, deep, info: r });
        });
    }

    fn rested(&mut self, id: u32, deep: bool, info: &str) {
        // Пока страница отвечала, её могли открыть или занять делом.
        if self.busy(id) {
            return;
        }
        let v: Value = serde_json::from_str(info).unwrap_or_default();
        // Молчание не согласие: вдруг в странице недописанный текст.
        let hold = v["hold"].as_str().unwrap_or("unknown").to_string();
        let Some(t) = self.tab_mut(id) else { return };
        let audible = t.view.as_ref().is_some_and(platform::audible);
        t.hold = if audible { "video".into() } else { hold };
        if deep && t.hold.is_empty() {
            t.place = Some((t.url.clone(), v["x"].as_i64().unwrap_or(0), v["y"].as_i64().unwrap_or(0))).filter(|p| p.1 > 0 || p.2 > 0);
            t.trail.slept();
            t.view = None;
            t.turn();
            t.loading = false;
            t.frozen = false;
            self.push_state();
        } else if matches!(t.hold.as_str(), "capture" | "video") {
            t.seen = Instant::now();
        } else if !deep && !t.frozen {
            if let Some(v) = &t.view {
                platform::background(v, true);
                platform::freeze(v);
            }
            t.frozen = true;
        }
    }

    // ---------- игровые профили ----------

    fn watch_games(&mut self) {
        let (auto, game_mode, list) = {
            let p = &self.settings.read().unwrap().perf;
            (p.auto_profiles, p.game_mode, p.profiles.clone())
        };
        // Ручной выбор важнее всего, что запущено.
        let by_hand = self.choice != Choice::Auto;
        let full = if !by_hand && (game_mode || auto && list.iter().any(|p| p.path.is_empty() && !p.exe.is_empty())) {
            platform::game_running()
        } else {
            None
        };
        let names: Vec<String> = list.iter().filter(|p| !p.path.is_empty()).map(|p| profiles::file_name(&p.path).to_lowercase()).collect();
        let running = if auto && !by_hand && !names.is_empty() { platform::processes(&names) } else { vec![] };
        if let Some(f) = &full {
            self.last_game = Some(f.clone());
        }
        let name = full.as_ref().map(|f| f.name.clone());
        let now = profiles::resolve(&list, auto, &self.choice, &running, name.as_deref()).map(|(p, w)| (p.clone(), w));
        let hidden: Vec<String> = list.iter().filter(|p| profiles::hidden_path(p, &running)).map(|p| p.id.clone()).collect();
        self.count_play(now.as_ref().filter(|n| n.1 != Why::Manual).map(|n| n.0.name.clone()).or_else(|| name.as_deref().map(crate::played::Played::title)));
        // Игра без своего профиля: действует обычный игровой режим.
        let full = name.filter(|_| game_mode && now.is_none());
        if now != self.profile || full != self.full || hidden != self.hidden_games {
            let was = self.load();
            self.profile = now;
            self.full = full;
            self.hidden_games = hidden;
            self.mode_changed(was);
        }
    }

    /// Время в игре для сводки дня. Считаем только между двумя соседними проверками: сон компьютера игрой не был.
    fn count_play(&mut self, game: Option<String>) {
        let passed = self.played_at.0.elapsed();
        self.played_at.0 = Instant::now();
        let Some(g) = game else { return };
        if (1..=60).contains(&passed.as_secs()) {
            self.played.add(&g, passed.as_secs_f32().round() as u32, news::now());
            if self.played_at.1.elapsed() > Duration::from_secs(120) {
                self.save_played();
            }
        }
    }

    fn save_played(&mut self) {
        self.played_at.1 = Instant::now();
        self.saver.put("played.json", serde_json::to_vec(&self.played).unwrap_or_default());
    }

    /// Действующие правила: обычные настройки, поверх которых лежат отличия профиля. Сами настройки не меняются.
    fn load(&self) -> Load {
        let s = self.settings.read().unwrap();
        let usual = s.perf.sleep_minutes;
        match (&self.profile, &self.full) {
            (Some((p, _)), _) => Load {
                tabs: match p.tabs.as_str() {
                    "unload" => "unload",
                    "keep" => "keep",
                    _ => "freeze",
                },
                sleep: p.sleep_minutes.unwrap_or(usual),
                pause: p.pause,
                mute: p.mute,
                stop_ai: p.stop_ai,
                preset: if p.preset.is_empty() { s.voice.preset.clone() } else { p.preset.clone() },
            },
            (None, Some(_)) => Load { tabs: "freeze", sleep: usual, pause: true, mute: false, stop_ai: true, preset: s.voice.preset.clone() },
            _ => Load { tabs: "keep", sleep: usual, pause: false, mute: false, stop_ai: false, preset: s.voice.preset.clone() },
        }
    }

    fn mode_changed(&mut self, was: Load) {
        let now = self.load();
        self.gaming = self.profile.is_some() || self.full.is_some();
        // Идущий перевод не обрываем: модели выгрузятся, когда он закончится.
        self.drop_ai = now.stop_ai && (self.drop_ai || !was.stop_ai);
        if now.mute || was.mute {
            for t in &self.tabs {
                if let Some(v) = &t.view {
                    platform::set_muted(v, now.mute || t.muted);
                }
            }
        }
        for t in &mut self.tabs {
            t.asked = false;
        }
        if !now.pause && !self.held.is_empty() {
            let n = std::mem::take(&mut self.held);
            self.announce(&n);
        }
        self.replan();
        self.push_state();
        let v = self.profile_state();
        self.broadcast("profiles", &v);
    }

    fn choose(&mut self, c: Choice) {
        self.choice = c;
        self.watch_games();
        let v = self.profile_state();
        self.broadcast("profiles", &v);
        self.push_state();
    }

    fn profile_state(&self) -> Value {
        let p = &self.settings.read().unwrap().perf;
        json!({
            "list": p.profiles, "auto": p.auto_profiles, "game_mode": p.game_mode,
            "active": self.profile.as_ref().map(|(p, w)| json!({"id": p.id, "name": p.name, "why": why(*w), "exe": if p.path.is_empty() { p.exe.as_str() } else { profiles::file_name(&p.path) }})),
            "full": self.full, "choice": match &self.choice { Choice::Auto => "auto", Choice::Usual => "usual", Choice::Use(_) => "use" },
            "hidden": self.hidden_games, "pending": self.pending,
            "last": self.last_game.as_ref().map(|g| json!({"name": g.name, "path": g.path})),
        })
    }

    // ---------- локальный ИИ ----------

    /// Передаёт движкам нужные параметры. Посреди перевода не перезапускает их: новое подождёт до его конца.
    fn replan(&mut self) {
        let e = &self.ai.engines;
        e.set_idle(self.settings.read().unwrap().voice.idle_minutes);
        self.limit_loads();
        let load = self.load();
        let plan = Plan::new(&self.settings.read().unwrap().voice, &load.preset, cores(), e.has_speech("fast"));
        if self.drop_ai && self.sound.is_none() && self.reading_tab.is_none() && self.tabs.iter().all(|t| t.chat.is_none()) {
            self.drop_ai = false;
            let e = self.ai.engines.clone();
            std::thread::spawn(move || e.stop_all());
        }
        let was = self.pending;
        self.pending = false;
        if plan != e.plan() {
            let translating = self.sound.is_some() || self.reading_tab.is_some();
            if translating && !e.pids().is_empty() {
                self.pending = true;
            } else {
                e.set_plan(plan);
            }
        }
        if was != self.pending {
            self.push_state();
            let v = self.profile_state();
            self.broadcast("profiles", &v);
        }
    }

    // ---------- диспетчер ----------

    fn measure(&mut self) {
        self.measured = Instant::now();
        let Some(any) = &self.shell else { return };
        let views: Vec<(u32, &WebView)> = self.tabs.iter().filter_map(|t| Some((t.id, t.view.as_ref()?))).collect();
        platform::measure(&views, any, self.ai.engines.pids(), &self.proxy);
    }

    fn got_usage(&mut self, procs: Vec<platform::Proc>) {
        self.usage.clear();
        self.shared.clear();
        self.procs.clear();
        let mut total = 0;
        let now = Instant::now();
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
        let mut cpu = HashMap::new();
        for p in procs {
            let load = self.cpu.get(&p.pid).map_or(0.0, |(ms, at)| {
                p.cpu.saturating_sub(*ms) as f64 / (now - *at).as_millis().max(1) as f64 * 100.0 / cores
            });
            cpu.insert(p.pid, (p.cpu, now));
            total += p.mem;
            match p.tabs.as_slice() {
                [] => *self.shared.entry(p.kind).or_default() += p.mem,
                [one] => {
                    let e = self.usage.entry(*one).or_default();
                    e.0 += p.mem;
                    e.1 += load;
                }
                // Один процесс на несколько вкладок: чья в нём память, движок не говорит. Показываем её общей.
                many => self.procs.push(json!({"mem": p.mem, "cpu": load, "tabs": many})),
            }
        }
        self.cpu = cpu;
        let limit = self.settings.read().unwrap().perf.memory_limit as u64 * 1_048_576;
        total -= self.shared.get("ai").copied().unwrap_or(0);
        self.over = limit > 0 && total > limit;
        let tight = platform::tight();
        if tight {
            self.ai.engines.trim(Duration::from_secs(60));
        }
        let list: Vec<rest::Candidate> = self
            .tabs
            .iter()
            .filter(|t| t.view.as_ref().is_some_and(|v| !platform::audible(v)) && !self.busy(t.id) && !self.exempt(t.id) && t.hold.is_empty())
            .map(|t| rest::Candidate { id: t.id, idle: t.seen.elapsed(), awake: t.woken.map_or(rest::SPARE, |w| w.elapsed()) })
            // Лимит человек задал сам, а здесь решает Vigil: недавние вкладки не трогаем.
            .filter(|c| self.over || c.idle >= rest::SPARE)
            .collect();
        let (total, limit) = if tight && !self.over { (2, 1) } else { (total, limit) };
        if let Some(id) = rest::relieve(total, limit, self.relief.map_or(rest::PAUSE, |r| r.elapsed()), &list) {
            self.relief = Some(Instant::now());
            self.put_to_sleep(id);
        }
        let v = self.tasks();
        self.broadcast("tasks", &v);
    }

    fn tasks(&self) -> Value {
        json!({
            "tabs": self.tabs.iter().map(|t| json!({
                "id": t.id, "title": t.title, "url": url::display(&t.url), "space": t.space, "private": t.private,
                "state": if t.view.is_none() { "asleep" } else if t.frozen { "frozen" } else { "awake" },
                "active": t.id == self.active, "busy": self.busy(t.id), "muted": t.muted, "blocked": self.shield.count(t.id),
                "hold": t.hold, "kept": self.exempt(t.id), "host": host(&t.url),
                "mem": self.usage.get(&t.id).map(|u| u.0), "cpu": self.usage.get(&t.id).map(|u| u.1),
            })).collect::<Vec<_>>(),
            "spaces": self.spaces_state(),
            "shared": self.shared, "groups": self.procs, "over": self.over, "limit": self.settings.read().unwrap().perf.memory_limit,
        })
    }

    // ---------- уведомления ----------

    fn announce(&mut self, n: &[Notice]) {
        let Some(first) = n.first() else { return };
        self.chime(chime::Sound::Bell);
        let (title, text) = if n.len() == 1 {
            self.toast_url = first.url.clone();
            (first.title.clone(), first.text.clone())
        } else {
            self.toast_url = url::page("alerts");
            let names: Vec<String> = n.iter().map(|n| tongue::say(&n.title)).collect();
            (tongue::f("Уведомлений: {}", &[&n.len().to_string()]), names.join("\n"))
        };
        self.toast(&title, &text);
    }

    /// Уведомление Windows на языке интерфейса.
    fn toast(&self, title: &str, text: &str) {
        platform::toast(&self.window, &tongue::say(title), &tongue::say(text), &self.proxy);
    }

    /// Открывает служебную страницу или переходит на уже открытую.
    fn open_page(&mut self, name: &str) {
        let u = url::page(name);
        match self.tabs.iter().find(|t| t.url.starts_with(&u)).map(|t| t.id) {
            Some(id) => self.select(id),
            None => self.open(&u),
        }
    }

    // ---------- словарь игры ----------

    /// Спрашивает у страницы, о чём она, чтобы подобрать словарь.
    fn ask_topic(&self, id: u32) {
        let choice = self.settings.read().unwrap().voice.game.clone();
        if choice != "auto" {
            let _ = self.proxy.send_event(UserEvent::Topic(String::new()));
        } else if let Some(v) = self.view(From::Tab(id)) {
            let p = self.proxy.clone();
            let _ = v.evaluate_script_with_callback("window.__vgTab?__vgTab.topic():document.title", move |r| {
                let _ = p.send_event(UserEvent::Topic(serde_json::from_str(&r).unwrap_or_default()));
            });
        }
    }

    fn got_topic(&mut self, topic: &str) {
        let choice = self.settings.read().unwrap().voice.game.clone();
        let g = match choice.as_str() {
            "auto" => games::detect(topic),
            other => games::get(other),
        };
        if self.ai.set_game(g) {
            if let Some(Sound { tab, mode: Mode::Dub(d), .. }) = &self.sound {
                self.eval(*tab, "window.__vgDub&&__vgDub.flush()");
                d.redo();
            }
            self.push_state();
        }
    }

    // ---------- состояние интерфейса ----------

    fn state(&self) -> Value {
        let s = self.settings.read().unwrap();
        let a = self.tab(self.active);
        let view = a.and_then(|t| t.view.as_ref());
        let shown = a.map(|t| url::display(&t.url)).unwrap_or_default();
        let mut v = json!({
            "tabs": self.tabs.iter().filter(|t| t.space == self.space && !self.is_loose(t.id) && !self.in_side(t)).map(|t| json!({
                "private": t.private, "pip": self.away(t.id), "pinned": t.pin > 0, "icon": t.icon,
                "id": t.id, "title": t.title, "url": url::display(&t.url), "loading": t.loading, "asleep": t.view.is_none(),
                "muted": t.muted, "loud": t.loud, "live": self.sound.as_ref().is_some_and(|l| l.tab == t.id),
            })).collect::<Vec<_>>(),
            "active": self.active,
            "url": shown,
            "internal": shown.starts_with("vigil://"),
            "marked": s.general.bookmarks.iter().any(|b| Some(&b.url) == a.map(|t| &t.url)),
            "panel": self.panel_open,
            "maximized": self.window.is_maximized(),
            "lights": platform::lights_width(&self.window) / self.scale(),
            "layout": self.layout_kind(), "pins": self.pins_state(), "wide": s.theme.side_wide || self.immersed(), "grip": s.theme.side_grip.clamp(10, 90), "side": s.theme.side && !self.immersed(), "peek": self.peek,
            "translate": a.is_some_and(|t| t.translate),
            "live": self.sound.is_some(),
            "session": self.session(&s.voice),
            "ask": self.question(&s.voice),
            "fault": self.fault,
            "chat": self.chat_state(&s.voice),
            "levels": self.level_state(),
            "reading": self.reading_tab.is_some(),
            "gaming": self.gaming, "profile": self.profile_state(),
            "space": self.space,
            "spaces": self.spaces_state(),
            "player": self.now_playing(),
            "private": a.is_some_and(|t| t.private),
            "pip": self.pip.is_some(),
            "unread": self.unread,
            "back": view.is_some_and(|v| v.can_go_back().unwrap_or(false)) || a.is_some_and(|t| t.trail.back().is_some()),
            "forward": view.is_some_and(|v| v.can_go_forward().unwrap_or(false)) || a.is_some_and(|t| t.trail.ahead().is_some()),
            "loading": a.is_some_and(|t| t.loading),
            "zoom": (a.map_or(1.0, |t| t.zoom) * 100.0).round(),
            "popup": a.is_some_and(|t| t.popup.is_some()),
            "downloads": self.downloads.iter().filter(|d| d.id > 0).count(),
            "downloading": self.progress(),
            "blocked": self.shield.count(self.active),
            "shield": s.perf.adblock && self.shield.ready() && !s.perf.adblock_off.contains(&host(&shown)) && !(a.is_some_and(|t| t.private) && self.private_off.contains(&host(&shown))),
            "game": self.ai.game().map(|g| g.name),
        });
        (v["splash"], v["chimes"]) = (json!(self.splash.is_some()), json!(s.theme.sounds));
        v
    }

    fn push<V: AsView + ?Sized>(&self, v: &V, event: &str, data: &Value) {
        if let Some(v) = v.view() {
            let _ = v.evaluate_script(&url::only_own(&format!("window.vigil&&vigil.on({},{data})", json!(event))));
        }
    }

    /// None, если вкладка не Twitch.
    fn chat_state(&self, v: &crate::config::Voice) -> Value {
        let Some(t) = self.tab(self.active).filter(|t| chat::is_twitch(&t.url)) else { return Value::Null };
        json!({
            "on": t.chat.is_some(),
            "live": chat::channel(&t.url).is_some(),
            "state": t.chat.as_ref().and_then(|c| c.as_ref()).map(|c| c.state.as_str()),
            "cloud": if leaves(v, "chat") { json!(cloud_host(v)) } else { Value::Null },
        })
    }

    /// Вкладка, к которой сейчас относится громкость: та, где идёт перевод, иначе открытая.
    fn voiced(&self) -> u32 {
        self.sound.as_ref().map(|s| s.tab).or(self.reading_tab).unwrap_or(self.active)
    }

    /// Громкость оригинала и озвучки для вкладки.
    fn levels(&self, tab: u32) -> (f32, f32) {
        let v = &self.settings.read().unwrap().voice;
        let own = self.private_levels.filter(|_| self.tab(tab).is_some_and(|t| t.private));
        own.unwrap_or((v.original, v.volume))
    }

    fn level_state(&self) -> Value {
        let tab = self.voiced();
        let (original, voice) = self.levels(tab);
        let live = matches!(self.sound, Some(Sound { mode: Mode::Live(_), .. }));
        json!({
            "original": original, "voice": voice, "private": self.tab(tab).is_some_and(|t| t.private),
            "limited": live && original < LEAST, "least": LEAST, "reach": self.reach || self.sound.is_none(),
        })
    }

    /// Применяет громкости и вид субтитров к идущему переводу, не прерывая его.
    fn tune(&mut self) {
        let tab = self.voiced();
        let (original, voice) = self.levels(tab);
        self.speaker.set_volume(voice);
        let v = self.settings.read().unwrap().voice.clone();
        let Some(s) = &self.sound else { return };
        let least = match &s.mode {
            Mode::Live(l) => {
                l.hears_at(original);
                LEAST
            }
            Mode::Dub(_) => 0.0,
            _ => return,
        };
        if matches!(s.mode, Mode::Dub(_)) {
            self.eval(tab, &format!("window.__vgDub&&__vgDub.opt({})", json!({"speak": v.speak, "volume": voice})));
        }
        if let Some(w) = self.view(From::Tab(tab)) {
            let p = self.proxy.clone();
            let js = format!("{};__vgSubs.look({});__vgSubs.mode({});__vgSubs.level({original},{},{least})", assets::SUBS_JS, self.dress(), json!(v.captions), v.duck);
            let _ = w.evaluate_script_with_callback(&js, move |r| {
                let _ = p.send_event(UserEvent::Reach(r.trim() != "false"));
            });
        }
    }

    fn set_level(&mut self, which: &str, value: f32, done: bool) {
        let tab = self.voiced();
        let (mut original, mut voice) = self.levels(tab);
        let value = value.clamp(0.0, 1.0);
        match which {
            "original" => original = value,
            "voice" => voice = value,
            _ => return,
        }
        if self.tab(tab).is_some_and(|t| t.private) {
            self.private_levels = Some((original, voice));
        } else {
            let mut s = self.settings.write().unwrap();
            (s.voice.original, s.voice.volume) = (original, voice);
        }
        self.tune();
        // Пока регулятор тянут, на диск ничего не пишем.
        if done {
            if !self.tab(tab).is_some_and(|t| t.private) {
                self.persist();
            }
            self.push_state();
        }
    }

    // ---------- чат Twitch ----------

    fn toggle_chat(&mut self, id: u32) {
        let Some(t) = self.tab(id) else { return };
        if t.chat.is_some() {
            return self.stop_chat(id);
        }
        if chat::channel(&t.url).is_none() || !self.allowed(CHAT, After::Chat(id)) {
            return;
        }
        if let Some(t) = self.tab_mut(id) {
            bench::interrupt();
            t.chat = Some(None);
        }
        self.ask_topic(id);
        self.follow_chat(id, false);
        self.push_state();
    }

    fn stop_chat(&mut self, id: u32) {
        if let Some(t) = self.tab_mut(id) {
            t.chat = None;
        }
        self.eval(id, "window.__vgChat&&__vgChat.stop()");
        self.push_state();
    }

    /// Держит перевод чата при том канале, который открыт. `reload` — страница загрузилась заново.
    fn follow_chat(&mut self, id: u32, reload: bool) {
        let Some(t) = self.tab(id) else { return };
        let Some(now) = &t.chat else { return };
        let want = chat::channel(&t.url);
        if !reload && now.as_ref().map(|c| &c.channel) == want.as_ref() {
            return;
        }
        self.gen += 1;
        let gen = self.gen;
        // Прежний перевод останавливается здесь же: его результаты уже не совпадут по номеру.
        let new = want.map(|c| {
            let p = self.proxy.clone();
            Chat::start(self.ai.clone(), c, gen, self.lane.clone(), move |v| {
                let _ = p.send_event(UserEvent::Chat(id, gen, v));
            })
        });
        let js = if new.is_some() { format!("{};__vgChat.look({});__vgChat.start({gen})", tongue::script(assets::CHAT_JS), self.dress()) } else { "window.__vgChat&&__vgChat.stop()".into() };
        if let Some(t) = self.tab_mut(id) {
            t.chat = Some(new);
        }
        self.eval(id, &js);
    }

    fn chat_mut(&mut self, id: u32, gen: Option<u64>) -> Option<&mut Chat> {
        self.tab_mut(id)?.chat.as_mut()?.as_mut().filter(|c| Some(c.gen) == gen)
    }

    /// Что сейчас слушает переводчик и где это обрабатывается.
    fn session(&self, v: &crate::config::Voice) -> Value {
        let Some(s) = &self.sound else { return Value::Null };
        let live = matches!(s.mode, Mode::Live(_));
        let v = if live { shared(v.clone()) } else { v.clone() };
        let kinds: &[&str] = if live { SOUND } else { ALL_TEXT };
        let cloud = kinds.iter().any(|k| (*k != "speech" || v.speak) && leaves(&v, k));
        json!({
            "source": match s.mode {
                Mode::Live(_) => "all",
                Mode::Dub(_) => "subs",
                _ if self.ask.is_some() => "ask",
                _ => "search",
            },
            "from": v.source, "to": v.target, "tab": s.tab,
            "cloud": if cloud { json!(cloud_host(&v)) } else { Value::Null },
        })
    }

    fn question(&self, v: &crate::config::Voice) -> Value {
        match self.ask {
            Some(Ask::Shared) => json!({"kind": "shared"}),
            Some(Ask::Cloud(kinds, after)) => {
                let v = Self::voice_for(v, after);
                json!({"kind": "cloud", "host": cloud_host(&v), "data": Self::wanted(&v, kinds), "all": after == After::Listen})
            }
            None => Value::Null,
        }
    }

    /// Какие из этих данных действительно уйдут с компьютера.
    fn wanted(v: &crate::config::Voice, kinds: &[&'static str]) -> Vec<&'static str> {
        kinds.iter().copied().filter(|k| (*k != "speech" || v.speak) && leaves(v, k)).collect()
    }

    /// Перевод на слух работает по своим, более строгим настройкам.
    fn voice_for(v: &crate::config::Voice, after: After) -> crate::config::Voice {
        if after == After::Listen { shared(v.clone()) } else { v.clone() }
    }

    /// Согласие уже есть или не нужно. Иначе открывает вопрос в панели, а дело продолжится после ответа.
    fn allowed(&mut self, kinds: &'static [&'static str], after: After) -> bool {
        let v = Self::voice_for(&self.settings.read().unwrap().voice, after);
        if unapproved(&v, &Self::wanted(&v, kinds)).is_empty() {
            return true;
        }
        self.ask = Some(Ask::Cloud(kinds, after));
        self.toggle_panel(Some(true));
        self.push_state();
        false
    }

    fn answer(&mut self, yes: bool, seen: &str) {
        let Some(ask) = self.ask.take() else { return };
        if yes {
            let mut w = self.settings.write().unwrap();
            let v = &mut w.voice;
            match ask {
                Ask::Shared => v.shared_known = true,
                Ask::Cloud(kinds, after) => {
                    let host = cloud_host(v);
                    let kinds = Self::wanted(&Self::voice_for(v, after), kinds);
                    // Пока человек читал вопрос, адрес могли сменить: согласие относится к тому, что он видел.
                    if host != seen {
                        drop(w);
                        self.ask = Some(ask);
                        return self.push_state();
                    }
                    if v.cloud_consent.host != host {
                        v.cloud_consent = Consent { host, kinds: vec![] };
                    }
                    for k in kinds {
                        if !v.cloud_consent.kinds.iter().any(|x| x == k) {
                            v.cloud_consent.kinds.push(k.to_string());
                        }
                    }
                }
            }
        }
        self.persist();
        self.push_state();
        match (ask, yes) {
            (Ask::Shared, true) | (Ask::Cloud(_, After::Listen), true) => self.listen(),
            (Ask::Shared, false) | (Ask::Cloud(_, After::Listen), false) => self.stop_sound(),
            (Ask::Cloud(_, After::Sound(id)), true) if self.index(id).is_some() => self.start_sound(id),
            (Ask::Cloud(_, After::Chat(id)), true) => self.toggle_chat(id),
            (Ask::Cloud(_, After::Page(id)), true) if id == self.active => self.toggle_page(),
            (Ask::Cloud(_, After::Selection), true) => self.grab_selection(),
            (Ask::Cloud(_, After::Read), true) => self.toggle_reading(),
            _ => {}
        }
    }

    /// Общая доля скачанного или null, если ничего не идёт.
    fn progress(&self) -> Option<f64> {
        let going: Vec<&Loaded> = self.downloads.iter().filter(|d| d.id > 0 && d.state == "going").collect();
        let total: u64 = going.iter().map(|d| d.total).sum();
        (!going.is_empty()).then(|| going.iter().map(|d| d.got).sum::<u64>() as f64 / total.max(1) as f64)
    }

    pub fn push_state(&mut self) {
        self.retint();
        let title = self.tab(self.active).map_or("", |t| t.title.as_str());
        self.window.set_title(&if title.is_empty() { "Vigil".to_string() } else { format!("{title} - Vigil") });
        let s = self.state();
        self.push(&self.shell, "state", &s);
        self.push(&self.panel, "state", &s);
        self.push(&self.strip, "state", &s);
        self.push(&self.side, "state", &s);
        self.loose_push();
        self.refresh_popup();
    }

    /// Рассылка по всем открытым внутренним страницам.
    fn broadcast(&self, event: &str, data: &Value) {
        self.push(&self.shell, event, data);
        self.push(&self.panel, event, data);
        self.push(&self.menu, event, data);
        for v in [&self.strip, &self.side, &self.card] {
            self.push(v, event, data);
        }
        for l in &self.loose {
            self.push(&self.loose_view(l.n()), event, data);
        }
        if let Some((_, v)) = &self.spare {
            self.push(&Some(v), event, data);
        }
        for t in &self.tabs {
            if self.own.get(&t.id) == Some(&true) && t.view.as_ref().and_then(|v| v.url().ok()).is_some_and(|u| url::is_internal(&u)) {
                self.push(&t.view, event, data);
            }
        }
    }

    fn reply(&self, from: From, id: u64, r: Result<Value, String>) {
        let v = match from {
            From::Shell => self.shell.as_ref(),
            From::Panel => self.panel.as_ref(),
            From::Menu => self.menu.as_ref(),
            From::Strip | From::Side | From::Card | From::Loose(_) => self.view(from),
            // Пока ответ готовился, вкладка могла уйти на чужой сайт: ему ответ не отдаём.
            From::Tab(t) => self
                .tab(t)
                .and_then(|t| t.view.as_ref())
                .or_else(|| self.spare.as_ref().filter(|s| s.0 == t).map(|s| &s.1))
                .filter(|v| self.own.get(&t) == Some(&true) && v.url().is_ok_and(|u| url::is_internal(&u))),
        };
        if let Some(v) = v {
            let (ok, val) = match r {
                Ok(v) => (true, v),
                Err(e) => (false, json!(e)),
            };
            let _ = v.evaluate_script(&url::only_own(&format!("window.vigil&&vigil.reply({id},{ok},{val})")));
        }
    }

    /// Сохранённое показываем сразу, а свежее подгружаем в фоне: страница не пустует и не прыгает.
    fn stale(
        &self, from: From, id: u64, old: Option<Value>, fresh: bool, kind: &'static str,
        load: impl FnOnce() -> Value + Send + 'static,
    ) -> Option<Result<Value, String>> {
        let Some(old) = old else {
            self.task(from, id, move || Ok(load()));
            return None;
        };
        // Во время игры показываем сохранённое, а сеть не трогаем. Кнопка «Обновить» работает и тогда.
        if !fresh && !self.load().pause {
            let p = self.proxy.clone();
            std::thread::spawn(move || {
                let _ = p.send_event(UserEvent::Fresh(kind, load()));
            });
        }
        Some(Ok(old))
    }

    /// Долгая работа в отдельном потоке: интерфейс не ждёт сеть и модели.
    fn task(&self, from: From, id: u64, f: impl FnOnce() -> Result<Value, String> + Send + 'static) {
        let p = self.proxy.clone();
        std::thread::spawn(move || {
            let _ = p.send_event(UserEvent::Reply { from, id, result: f() });
        });
    }

    // ---------- события ----------

    pub fn handle(&mut self, e: UserEvent) {
        match e {
            UserEvent::Ipc { from, url: u, body } => self.ipc(from, &u, &body),
            UserEvent::Reply { from, id, result } => self.reply(from, id, result),
            UserEvent::Voice(v) => self.voice_event(v),
            UserEvent::Chat(tab, gen, v) => {
                let Some(c) = self.chat_mut(tab, Some(gen)) else { return };
                if let Some(s) = v["state"].as_str() {
                    c.state = s.into();
                    self.push_state();
                } else {
                    self.eval(tab, &format!("window.__vgChat&&__vgChat.put({gen},{})", v["list"]));
                }
            }
            UserEvent::Proven(from, id, what, r) => self.proven(from, id, what, r),
            UserEvent::Reach(yes) => {
                if self.reach != yes {
                    self.reach = yes;
                    self.push_state();
                }
            }
            UserEvent::Imported(from, id, r) => {
                let r = r.map(|f| {
                    let mut w = self.settings.write().unwrap();
                    let g = &mut w.general;
                    import::merge(f, news::now(), &mut g.bookmarks, &mut self.history, &mut g.search)
                });
                if r.is_ok() {
                    self.history_dirty = true;
                    self.dirty = true;
                    self.persist();
                    self.push_state();
                }
                self.reply(from, id, r);
            }
            UserEvent::SaveTrouble(e) => {
                let (title, text) = match e {
                    Some(e) => ("Vigil не может сохранить данные", format!("{e}. Освободите место на диске. Vigil повторяет попытки, не закрывайте его")),
                    None => ("Данные снова сохраняются", "Всё, что ждало записи, сохранено".to_string()),
                };
                self.toast(title, &text);
            }
            UserEvent::Progress(v) => self.broadcast("progress", &v),
            UserEvent::Shot(id, jpeg) => self.shot(id, &jpeg),
            UserEvent::Talk(on) => {
                self.talk(on);
                if let Some(Sound { tab, mode: Mode::Live(_), .. }) = &self.sound {
                    self.eval(*tab, &format!("window.__vgSubs&&__vgSubs.duck({on})"));
                }
            }
            UserEvent::Clip { tab, gen, clip } => {
                // Прошлое видео, прошлый язык или прошлый голос: такой результат уже не нужен.
                let Some(Sound { mode: Mode::Dub(d), .. }) = self.sound.as_ref().filter(|s| s.tab == tab && s.gen == gen) else { return };
                if !d.current(&clip) {
                    return;
                }
                if clip["kind"] == "clip" {
                    self.eval(tab, &format!("window.__vgDub&&__vgDub.put({clip})"));
                    let line = json!({"kind": "clip", "i": clip["i"], "text": clip["text"], "source": clip["source"]});
                    self.push(&self.panel, "voice", &line);
                } else {
                    if clip["fatal"] == true {
                        self.fault = clip["text"].as_str().unwrap_or_default().into();
                        self.stop_sound();
                    }
                    self.push(&self.panel, "voice", &clip);
                }
            }
            // Прежняя область вкладки ещё договаривает, когда вкладка уже перешла в другой профиль.
            UserEvent::Url(id, u) | UserEvent::Load(id, _, u) if !fits(self.own.get(&id), &u) => {}
            UserEvent::Update(s, v, t, n) => self.updated(s, v, t, n),
            UserEvent::Probe(l, w, p, look) => self.selftest_step(l, w, p, look),
            UserEvent::Settled(id, u) => self.settled(id, u),
            UserEvent::Cuts(id, v, list) => self.cuts_found(id, v, list),
            UserEvent::Url(id, u) => {
                // Переход не удался, и движок вернул прежний адрес: человеку нужен тот, куда он шёл.
                if self.tab(id).is_some_and(|t| t.broken == "fail") {
                    return;
                }
                if let Some(t) = self.tab_mut(id).filter(|_| u.starts_with("http") || url::is_internal(&u)) {
                    let new = t.url != url::display(&u) && !t.loading;
                    t.go(url::display(&u));
                    self.dirty = true;
                    if new {
                        self.arrived(id, false);
                    }
                    self.follow_chat(id, false);
                    self.push_state();
                }
            }
            UserEvent::Title(id, title) => {
                if let Some(t) = self.tab_mut(id) {
                    if let Some(u) = t.view.as_ref().and_then(|v| v.url().ok()).filter(|u| u.starts_with("http")) {
                        t.go(url::display(&u));
                    }
                    // Уходя со страницы, движок на миг сообщает пустой заголовок: он не должен стирать настоящий.
                    if title.trim().is_empty() && !t.title.is_empty() {
                        return;
                    }
                    t.title = title.chars().take(200).collect();
                    let l = Visit { title: t.title.clone(), url: t.url.clone(), time: news::now() };
                    if !t.private && l.url.starts_with("http") && !url::is_internal(&l.url) {
                        self.history.retain(|h| h.url != l.url);
                        self.history.insert(0, l);
                        self.history.truncate(5000);
                        self.history_dirty = true;
                    }
                    self.dirty = true;
                    self.push_state();
                }
            }
            UserEvent::Load(id, started, u) => {
                if id == self.active && (u.starts_with("http") || !started) {
                    crate::http::give_way(started);
                }
                if started && self.login_for.as_ref().is_some_and(|l| l.0 == id) {
                    self.login_off();
                }
                if self.reading_tab == Some(id) && started {
                    self.stop_reading();
                }
                let light = assets::palette(&self.settings.read().unwrap().theme).1;
                if let Some(t) = self.tab_mut(id) {
                    t.loading = started;
                    if !u.is_empty() && u != "about:blank" {
                        t.go(url::display(&u));
                    }
                    if started {
                        t.turn();
                        (t.media, t.loud) = (None, false);
                        t.touched = true;
                        t.security = Value::Null;
                        t.popup = None;
                        t.started = Instant::now();
                        if let Some(v) = &t.view {
                            let _ = v.set_background_color(backdrop(&u, light));
                            // Сайт без своего фона рассчитывает на белый: иначе его чёрный текст ложится на тёмное окно.
                            #[cfg(target_os = "macos")]
                            platform::paper(v, !(url::is_internal(&u) || u.starts_with("vigil:")));
                        }
                    }
                    // Свои страницы сообщают о готовности сами, когда загружены шрифты и данные.
                    if !(url::is_internal(&u) || u.starts_with("vigil:")) {
                        self.painted(From::Tab(id));
                    }
                    if let Some(s) = self.sound.as_mut().filter(|s| s.tab == id) {
                        if started {
                            self.ask = None;
                            s.mode = Mode::Idle;
                        } else if matches!(s.mode, Mode::Idle) {
                            self.probe();
                        }
                    }
                    let place = self.tab_mut(id).filter(|_| !started).and_then(|t| t.place.take().filter(|p| p.0 == t.url));
                    if let Some((_, x, y)) = place {
                        self.eval(id, &format!("window.__vgTab&&__vgTab.at({x},{y})"));
                    }
                    let again = !started && self.tab(id).is_some_and(|t| t.translate);
                    self.dirty = true;
                    self.push_state();
                    if again {
                        self.start_page(id);
                    }
                    if started {
                        // Страница уходит вместе со своим чатом: незаконченное отменяем сразу.
                        if let Some(c) = self.tab_mut(id).and_then(|t| t.chat.as_mut()) {
                            *c = None;
                        }
                    } else {
                        self.arrived(id, true);
                        self.follow_chat(id, true);
                    }
                    if started {
                        self.site_zoom(id);
                    } else if cfg!(not(windows)) {
                        self.dev_icon(id);
                    }
                    if started {
                        self.drop_pleas(id);
                        self.left_page(id);
                        self.shield.reset(id);
                        if self.pip == Some(id) {
                            self.leave_pip(true); // видео осталось на прошлой странице
                        }
                        #[cfg(target_os = "macos")]
                        if let Some(v) = self.view(From::Tab(id)) {
                            platform::guard(v, self.shield.active_on(&u));
                        }
                        if u.starts_with("http") && !url::is_internal(&u) && self.shield.ready() {
                            let css = self.shield.css(&u);
                            self.eval(id, &format!("window.__vgTab&&__vgTab.shield({})", json!(css)));
                        }
                    }
                }
            }
            UserEvent::Open(u, private, from) => {
                let quiet = self.quiet.take().is_some_and(|(t, at)| t == from && at.elapsed() < Duration::from_secs(2));
                if quiet {
                    self.open_quietly(&u, private, from);
                } else {
                    // Новая вкладка открывается в основном окне, даже если ссылку нажали в отдельном.
                    if self.is_loose(from) {
                        self.show_main();
                    }
                    if private {
                        self.open_private(&u);
                    } else {
                        self.open(&u);
                    }
                }
            }
            UserEvent::PopupBlocked(id, u) => {
                if let Some(t) = self.tab_mut(id) {
                    t.popup = Some(u);
                    self.push_state();
                }
            }
            UserEvent::Icon(id, icon) => {
                if let Some(t) = self.tab_mut(id) {
                    if !t.private && !icon.is_empty() && t.url.starts_with("http") {
                        let (at, i) = (host(&t.url), icon.clone());
                        self.icons.insert(at, i);
                    }
                }
                if let Some(t) = self.tab_mut(id) {
                    t.icon = icon;
                    self.dirty = true;
                    self.push_state();
                }
            }
            UserEvent::Zoom(id, z) => self.zoomed(id, z),
            UserEvent::Refresh => self.push_state(),
            UserEvent::Download { id, tab, url, path, got, total, state } => self.downloading(id, tab, url, path, got, total, state),
            UserEvent::External(u) => {
                self.show_main();
                if u.starts_with("http://") || u.starts_with("https://") {
                    self.open(&u);
                }
            }
            UserEvent::Blocked(id) => {
                self.shield.pending.store(false, Ordering::Release);
                if id == self.active {
                    self.push(&self.shell, "blocked", &json!(self.shield.count(id)));
                }
            }
            UserEvent::Measured(p) => self.got_usage(p),
            UserEvent::Notices(n) => {
                self.unread += n.len();
                for x in n.iter().rev() {
                    self.notices.insert(0, x.clone());
                }
                self.notices.truncate(60);
                watch::store(&self.dir, &self.notices, self.unread);
                if self.load().pause {
                    self.held.extend(n);
                } else {
                    self.announce(&n);
                }
                self.broadcast("notices", &json!(self.notices));
                self.push_state();
            }
            UserEvent::ToastClicked => {
                self.show_main();
                let u = std::mem::take(&mut self.toast_url);
                if !u.is_empty() {
                    self.open(&u);
                }
            }
            UserEvent::Pip(id, ratio) => self.enter_pip(id, ratio),
            UserEvent::Topic(t) => self.got_topic(&t),
            UserEvent::Key(k, tab) => {
                if !tab.is_some_and(|t| self.loose_key(t, k)) {
                    self.key(k);
                }
            }
            UserEvent::Quit | UserEvent::Leave => {}
            UserEvent::MoveEnded(h) => self.move_ended(h),
            UserEvent::Broken(id, what) => self.broken(id, what),
            UserEvent::Failed(id, u, why) => self.failed(id, &u, why),
            UserEvent::Edge => self.edge_check(),
            UserEvent::Revive(from) => {
                if let Some(v) = self.view(from) {
                    log::note("панель", "процесс завершился, загружаю заново");
                    let _ = v.reload();
                }
            }
            UserEvent::Plea { id, tab, url, kind } => self.plea(id, tab, &url, kind),
            UserEvent::Secured(id, v) => self.secured(id, v),
            UserEvent::Tray(what) => self.tray_pick(what),
            UserEvent::Frame => {
                self.waiting.store(false, Ordering::Release);
                self.animate();
            }
            UserEvent::SteamBack(tab, q) => {
                let Some((_, state)) = self.steam_login.take_if(|l| l.0 == tab) else { return };
                self.open_page("games");
                self.close(tab);
                self.steam_work(move |dir| steam::finish_login(dir, &q, &state));
            }
            UserEvent::Steam(r) => {
                self.steam_busy = false;
                self.steam_note = r.err().unwrap_or_default();
                let v = self.hub();
                self.broadcast("hub", &v);
            }
            UserEvent::Fresh(kind, v) => self.broadcast(kind, &v),
            UserEvent::VideoFullscreen(id, on) => {
                if !self.loose_full(id, on) && id == self.active {
                    self.set_video_fullscreen(on);
                }
            }
            UserEvent::Translated { tab, epoch, batch, result } => {
                let Some(t) = self.tab_mut(tab).filter(|t| t.epoch == epoch) else { return };
                t.busy = false;
                match result {
                    Ok(r) => self.eval(tab, &format!("window.__vgTr&&__vgTr.apply({batch},{})", json!(r))),
                    Err(e) => {
                        t.translate = false;
                        self.eval(tab, "window.__vgTr&&__vgTr.pause()");
                        self.push(&self.panel, "voice", &json!({"kind": "error", "text": e}));
                        self.push_state();
                    }
                }
            }
            UserEvent::Selected(raw) => {
                let text: String = serde_json::from_str::<String>(&raw).unwrap_or_default().chars().take(4000).collect();
                self.translate_selection(text.trim().to_string());
            }
            UserEvent::Popup(tab, r) => {
                let t = r.unwrap_or_else(|e| e);
                self.eval(tab, &format!("{}__vgTr.pop({})", assets::PAGE_JS, json!(t)));
            }
            UserEvent::Article { tab, json } => self.read_article(tab, &json),
            UserEvent::Reading { tab, index } => {
                if self.reading_tab != Some(tab) {
                    return;
                }
                self.eval(tab, &format!("window.__vgTr&&__vgTr.mark({})", json!(index)));
                if index.is_none() {
                    self.reading_tab = None;
                    self.push_state();
                }
            }
            UserEvent::Rest { tab, deep, info } => self.rested(tab, deep, &info),
            UserEvent::Cross(id, u) => self.cross(id, &u),
            UserEvent::Extension(r) => self.ext_answer(r),
            UserEvent::Staged(from, id, r) => self.ext_staged(from, id, r),
            UserEvent::Synced(c, ok) => self.synced(c, ok),
            UserEvent::SyncLogin(from, id, r) => self.sync_entered(from, id, r),
            UserEvent::SyncService(from, id, r) => self.sync_service(from, id, r),
        }
    }

    fn key(&mut self, k: Key) {
        match k {
            Key::NewTab => {
                self.chime(chime::Sound::Open);
                self.open(&url::page("home"));
                self.focus_address();
            }
            Key::Reopen => {
                if let Some(l) = self.closed.pop() {
                    self.open(&l.url);
                }
            }
            Key::Close => {
                self.chime(chime::Sound::Close);
                self.close(self.active)
            }
            Key::Address => self.focus_address(),
            Key::Bookmark => self.toggle_bookmark(),
            Key::Next => self.step(1),
            Key::Prev => self.step(-1),
            Key::Nth(8) => {
                if let Some(t) = self.row().last() {
                    self.select(*t);
                }
            }
            Key::Nth(n) => {
                if let Some(t) = self.row().get(n) {
                    self.select(*t);
                }
            }
            Key::Fullscreen => {
                let on = self.window.fullscreen().is_none();
                self.window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
            }
            Key::Live => self.toggle_sound(),
            Key::Page => self.toggle_page(),
            Key::Selection => self.grab_selection(),
            Key::Private => {
                self.open_private(&url::page("home"));
                self.focus_address();
            }
            Key::Pip => self.toggle_pip(),
            Key::Tasks => self.open_page("tasks"),
            // Загрузки открываются окошком: где оно встанет, знает адресная строка.
            Key::Open("downloads") => {
                self.call_bars();
                self.push(&self.shell, "loads", &Value::Null)
            }
            Key::Open(p) => self.open_page(p),
            Key::Back | Key::Forward | Key::Reload | Key::Find | Key::Print | Key::DevTools => {
                match k {
                    Key::Back => return self.go_back(self.active),
                    Key::Forward => return self.go_forward(self.active),
                    Key::Reload => return self.reload(self.active),
                    _ => {}
                }
                let Some(v) = self.view(From::Tab(self.active)) else { return };
                let _ = match k {
                    Key::Print => v.print(),
                    Key::Find => {
                        let _ = v.focus();
                        platform::find(v);
                        Ok(())
                    }
                    _ => {
                        platform::devtools(v);
                        Ok(())
                    }
                };
            }
            Key::Zoom(d) => self.zoom_step(self.active, d),
        }
    }

    /// После пробуждения и после перехода с сайта на свою страницу движок не помнит прежних страниц,
    /// и возвращаемся по своим записям.
    fn go_back(&mut self, id: u32) {
        if self.leave_failed(id) {
            return;
        }
        let Some(t) = self.tab(id) else { return };
        let Some(v) = &t.view else { return };
        let Some(u) = t.trail.back().filter(|_| !v.can_go_back().unwrap_or(false)).map(String::from) else {
            let _ = v.go_back();
            return;
        };
        let same = self.own.get(&id) == Some(&url::is_internal(&url::native(&u)));
        if same {
            let _ = v.evaluate_script(&format!("location.replace({})", json!(url::native(&u))));
        }
        if let Some(t) = self.tab_mut(id) {
            let now = t.url.clone();
            t.trail.returning(&now);
        }
        if !same {
            self.cross(id, &u);
        }
    }

    fn go_forward(&mut self, id: u32) {
        let Some(t) = self.tab(id) else { return };
        let Some(v) = &t.view else { return };
        match t.trail.ahead().filter(|_| !v.can_go_forward().unwrap_or(false)).map(String::from) {
            Some(u) => self.travel(id, &u),
            None => {
                let _ = v.go_forward();
            }
        }
    }

    fn focus_address(&mut self) {
        self.call_bars();
        if let Some(s) = &self.shell {
            let _ = s.focus();
            self.push(&self.shell, "focus", &Value::Null);
        }
    }

    fn set_video_fullscreen(&mut self, on: bool) {
        self.video_fullscreen = on;
        self.peek = false;
        self.window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
        self.layout();
    }

    fn toggle_bookmark(&mut self) {
        let Some(t) = self.tab(self.active) else { return };
        let (u, title) = (t.url.clone(), t.title.clone());
        if !u.starts_with("http") {
            return;
        }
        self.sync.edit(|all| {
            let same: Vec<String> = all.iter().filter(|m| m.url == u).map(|m| m.id.clone()).collect();
            if same.is_empty() {
                let _ = marks::add(all, "", &title, &u);
            }
            same.iter().flat_map(|id| marks::remove(all, id)).collect()
        });
        self.persist();
        self.push_state();
    }

    fn mark(&mut self, cmd: &str, a: &Value) -> Result<Value, String> {
        let s = |k: &str| a[k].as_str().unwrap_or_default().to_string();
        let (id, parent) = (s("id"), s("parent"));
        let mut out = Ok(Value::Null);
        self.sync.edit(|all| {
            let r = match cmd {
                "mark.add" => marks::add(all, &parent, &s("title"), &s("url")).map(|id| json!(id)),
                "mark.edit" => marks::edit(all, &id, &s("title"), &s("url")).map(|()| Value::Null),
                "mark.move" => marks::shift(all, &id, &parent, &s("before")).map(|()| Value::Null),
                _ => {
                    let gone = marks::remove(all, &id);
                    out = Ok(json!(gone.len()));
                    return gone;
                }
            };
            out = r;
            vec![]
        });
        if out.is_ok() {
            self.persist();
            self.push_state();
        }
        out
    }

    /// Удалённое из истории не должно оставаться в запасных копиях.
    fn forget_copies(&self) {
        for f in ["backup/history.json", "backup/session.json", "backup/downloads.json", "history.broken.json", "session.broken.json", "downloads.broken.json"] {
            let _ = std::fs::remove_file(self.dir.join(f));
        }
    }

    fn persist(&mut self) {
        let s = {
            // Под замком: иначе обмен успел бы записать новое, а мы следом старое.
            let s = self.settings.read().unwrap();
            self.saver.put("settings.json", serde_json::to_vec_pretty(&*s).unwrap_or_default());
            json!(*s)
        };
        self.sync.soon();
        self.broadcast("settings", &s);
    }

    fn toggle_panel(&mut self, want: Option<bool>) {
        let open = want.unwrap_or(!self.panel_open);
        if open == self.panel_open {
            return;
        }
        let fresh = self.panel.is_none();
        if open && fresh {
            self.panel = self.build(From::Panel, &url::page("panel")).ok();
        }
        let size: LogicalSize<f64> = self.window.inner_size().to_logical(self.window.scale_factor());
        let width = panel_width(size.width, self.scale());
        self.panel_open = open;
        self.panel_closed_at = Instant::now();
        let (from, to) = if open { (width, 0.0) } else { (0.0, width) };
        self.slide(From::Panel, from, to, if open && fresh { 700 } else { 0 }, 280.0);
        if let Some(p) = &self.panel {
            platform::raise(p);
            let _ = p.set_visible(true);
        }
        self.place(From::Panel);
        if !open {
            self.place(From::Tab(self.active)); // страница сразу занимает место под уезжающей панелью
        }
        self.push_state();
    }

    // ---------- переводчик ----------

    fn voice_event(&mut self, v: Value) {
        // Остановленный перевод ещё досылает последнее: новому он не указ.
        if let Some(gen) = v["gen"].as_u64() {
            if !self.sound.as_ref().is_some_and(|s| s.gen == gen && matches!(s.mode, Mode::Live(_))) {
                return;
            }
        }
        match v["kind"].as_str() {
            // Оригинал приходит сразу после распознавания, перевод позже к той же фразе.
            Some(kind @ ("heard" | "line")) => {
                if let Some(Sound { tab, mode: Mode::Live(_), .. }) = &self.sound {
                    let p = json!({"id": v["id"], "source": v["source"], "same": v["same"], "text": if kind == "line" { v["text"].clone() } else { json!("") }});
                    self.eval(*tab, &format!("window.__vgSubs&&__vgSubs.phrase({p})"));
                }
                if kind == "heard" {
                    return;
                }
            }
            Some("stopped") => {
                self.fault = v["error"].as_str().unwrap_or_default().into();
                self.stop_sound();
            }
            _ => {}
        }
        self.push(&self.panel, "voice", &v);
    }

    fn toggle_sound(&mut self) {
        if self.sound.is_some() {
            return self.stop_sound();
        }
        self.start_sound(self.active);
    }

    /// Панель переводчика сама не открывается: ход перевода виден в адресной строке. Она нужна только вопросу.
    fn start_sound(&mut self, tab: u32) {
        if !self.allowed(ALL_TEXT, After::Sound(tab)) {
            return;
        }
        self.fault.clear();
        self.stop_reading();
        self.ai.warm_up(false);
        bench::interrupt();
        self.sound = Some(Sound { tab, gen: 0, mode: Mode::Idle });
        self.probe();
        self.push_state();
    }

    fn status(&self, text: &str) {
        self.push(&self.panel, "voice", &json!({"kind": "status", "text": text}));
    }

    /// Просит страницу найти субтитры текущего видео.
    fn probe(&mut self) {
        self.gen += 1;
        let gen = self.gen;
        let target = self.settings.read().unwrap().voice.target.clone();
        let Some(s) = &mut self.sound else { return };
        s.gen = gen;
        s.mode = Mode::Probe(Instant::now() + Duration::from_secs(25));
        let tab = s.tab;
        self.ask_topic(tab);
        self.status("Ищу субтитры видео…");
        self.eval(tab, &format!("{}{}__vgDub.probe({gen},{})", assets::SUBS_JS, assets::DUB_JS, json!(target)));
    }

    /// Перевод на слух: для стримов и видео без субтитров.
    fn listen(&mut self) {
        let Some((tab, gen)) = self.sound.as_ref().map(|s| (s.tab, s.gen)) else { return };
        let voice = shared(self.settings.read().unwrap().voice.clone());
        // Дальше перевод слышит уже не одно видео, а все вкладки: сначала об этом говорим.
        if let Some(s) = &mut self.sound {
            s.mode = Mode::Idle;
        }
        if !voice.shared_known {
            self.ask = Some(Ask::Shared);
            self.toggle_panel(Some(true));
            return self.push_state();
        }
        if !self.allowed(SOUND, After::Listen) {
            return;
        }
        for (place, kind) in [(voice.stt, Kind::Whisper), (voice.mt, Kind::Llama)] {
            if place == Where::Local && !self.ai.engines.can(kind, &self.ai.engines.plan().quality) {
                let cloud = self.settings.read().unwrap().voice.stt == Where::Cloud;
                let e = if cloud {
                    "Перевод на слух слышит все вкладки, поэтому в облако он по умолчанию не отправляется. Скачайте модели или разрешите отправку в «Настройки → Переводчик»"
                } else {
                    "Для перевода на слух нужны модели: скачайте их в «Настройки → Переводчик»"
                };
                self.fault = e.into();
                return self.stop_sound();
            }
        }
        let Some(v) = self.view(From::Tab(tab)) else { return self.stop_sound() };
        #[cfg(target_os = "macos")]
        let pid = platform::sound_pid(v);
        #[cfg(not(target_os = "macos"))]
        let pid = platform::pid(v);
        let p = self.proxy.clone();
        let emit = Arc::new(move |mut v: Value| {
            v["gen"] = json!(gen);
            let _ = p.send_event(UserEvent::Voice(v));
        });
        let live = Live::start(self.ai.clone(), self.speaker.clone(), pid, emit);
        if let Some(s) = &mut self.sound {
            s.mode = Mode::Live(live);
        }
        self.tune();
        self.push_state();
        self.status("Субтитров нет, перевожу на слух: будет отставание в несколько секунд.");
    }

    /// Сообщения от скрипта дубляжа. Их шлёт сайт, поэтому принимаем только от вкладки с переводом.
    fn dub_message(&mut self, id: u32, cmd: &str, m: &Value) {
        let Some(s) = self.sound.as_mut().filter(|s| s.tab == id && m["gen"].as_u64() == Some(s.gen)) else { return };
        let gen = s.gen;
        match (cmd, &s.mode) {
            ("dub.wait", Mode::Probe(_)) => {
                s.mode = Mode::Probe(Instant::now() + Duration::from_secs(150));
                self.status("Жду, когда закончится реклама.");
            }
            ("dub.none", Mode::Probe(_)) => self.listen(),
            ("dub.changed", _) => {
                self.speaker.stop();
                self.probe();
            }
            ("dub.cues", Mode::Probe(_)) => {
                let voice = self.settings.read().unwrap().voice.clone();
                let source = m["lang"].as_str().and_then(lang::normalize);
                let cues = dub::sentences(&dub::parse(&m["pieces"]), source.unwrap_or("en"));
                if cues.is_empty() {
                    return self.listen();
                }
                let list: Vec<Value> = cues.iter().map(|c| json!([c.start, c.end, c.text])).collect();
                let p = self.proxy.clone();
                let at = m["t"].as_f64().unwrap_or(0.0);
                let d = Dub::start(self.ai.clone(), cues, at, move |clip| {
                    let _ = p.send_event(UserEvent::Clip { tab: id, gen, clip });
                });
                if let Some(s) = &mut self.sound {
                    s.mode = Mode::Dub(d);
                }
                self.eval(id, &format!("window.__vgDub&&__vgDub.start({},{})", json!({"speak": voice.speak}), json!(list)));
                self.tune();
                self.push_state();
                self.status(if dub::same_language(source, &voice.target) {
                    "Есть готовые субтитры на вашем языке, озвучиваю их."
                } else {
                    "Готовлю первые фразы…"
                });
            }
            ("dub.tick", Mode::Dub(d)) => {
                let dropped: Vec<usize> =
                    m["drop"].as_array().into_iter().flatten().filter_map(|x| x.as_u64().map(|x| x as usize)).collect();
                d.tick(m["t"].as_f64().filter(|t| t.is_finite()).unwrap_or(0.0), &dropped);
                let now = json!({"kind": "sync", "ready": m["ready"] == true, "i": m["now"].as_i64().unwrap_or(-1)});
                self.push(&self.panel, "voice", &now);
            }
            _ => {}
        }
    }

    fn stop_sound(&mut self) {
        if matches!(self.ask, Some(Ask::Shared | Ask::Cloud(_, After::Listen))) {
            self.ask = None;
        }
        if let Some(s) = self.sound.take() {
            self.speaker.stop();
            self.eval(s.tab, "window.__vgDub&&__vgDub.stop();window.__vgSubs&&__vgSubs.end()");
            self.replan();
        }
        self.push_state();
    }

    fn toggle_page(&mut self) {
        let id = self.active;
        if !self.tab(id).is_some_and(|t| t.translate) && !self.allowed(TEXT, After::Page(id)) {
            return;
        }
        let Some(t) = self.tab_mut(id) else { return };
        t.translate = !t.translate;
        if t.translate {
            self.ask_topic(id);
            self.start_page(id);
        } else {
            t.turn();
            self.eval(id, "window.__vgTr&&__vgTr.restore()");
        }
        self.push_state();
    }

    fn start_page(&self, id: u32) {
        self.eval(id, &format!("{}__vgTr.start()", assets::PAGE_JS));
    }

    fn grab_selection(&mut self) {
        if !self.allowed(ALL_TEXT, After::Selection) {
            return;
        }
        if let Some(v) = self.tab(self.active).and_then(|t| t.view.as_ref()) {
            let p = self.proxy.clone();
            let _ = v.evaluate_script_with_callback("String(getSelection())", move |r| {
                let _ = p.send_event(UserEvent::Selected(r));
            });
        }
    }

    fn translate_selection(&mut self, text: String) {
        self.speaker.set_volume(self.levels(self.active).1);
        let (tab, p, ai, sp) = (self.active, self.proxy.clone(), self.ai.clone(), self.speaker.clone());
        if text.is_empty() {
            let _ = p.send_event(UserEvent::Popup(tab, Err("Сначала выделите текст на странице".into())));
            return;
        }
        std::thread::spawn(move || {
            let r = ai.translate(&[text], &[]).map(|mut v| v.remove(0));
            let _ = p.send_event(UserEvent::Popup(tab, r.clone()));
            let v = ai.voice();
            if let (Ok(t), true) = (r, v.speak) {
                if let Ok(audio) = speech::synth(&ai, &t, &v.target, v.rate, &v) {
                    sp.stop();
                    sp.say(Clip { audio, on_start: Box::new(|| ()) });
                }
            }
        });
    }

    fn toggle_reading(&mut self) {
        if self.reading_tab.is_some() {
            return self.stop_reading();
        }
        if !self.allowed(ALL_TEXT, After::Read) {
            return;
        }
        let id = self.active;
        if let Some(v) = self.tab(id).and_then(|t| t.view.as_ref()) {
            let p = self.proxy.clone();
            let _ = v.evaluate_script_with_callback(&format!("{}__vgTr.article()", assets::PAGE_JS), move |json| {
                let _ = p.send_event(UserEvent::Article { tab: id, json });
            });
        }
    }

    fn stop_reading(&mut self) {
        self.reading.fetch_add(1, Ordering::SeqCst);
        if let Some(t) = self.reading_tab.take() {
            self.speaker.stop();
            self.eval(t, "window.__vgTr&&__vgTr.mark(null)");
            self.push_state();
        }
    }

    fn read_article(&mut self, tab: u32, raw: &str) {
        let parts: Vec<String> = serde_json::from_str(raw).unwrap_or_default();
        if parts.is_empty() {
            self.push(&self.panel, "voice", &json!({"kind": "error", "text": "На странице не нашлось текста статьи"}));
            return;
        }
        if self.sound.is_some() {
            self.stop_sound();
        }
        bench::interrupt();
        self.reading_tab = Some(tab);
        self.tune();
        self.push_state();
        let my = self.reading.fetch_add(1, Ordering::SeqCst) + 1;
        let (flag, p, ai, sp) = (self.reading.clone(), self.proxy.clone(), self.ai.clone(), self.speaker.clone());
        std::thread::spawn(move || {
            let alive = || flag.load(Ordering::SeqCst) == my;
            for (i, text) in parts.iter().take(400).enumerate() {
                // Держим в запасе два абзаца: пауз нет, но и лишнее не переводится.
                while alive() && sp.backlog() >= 2 {
                    std::thread::sleep(Duration::from_millis(60));
                }
                if !alive() {
                    return;
                }
                let v = ai.voice();
                let r = ai
                    .translate_job(std::slice::from_ref(text), &[], &v, &Job { rank: Rank::Page, gone: &|| !alive() })
                    .and_then(|t| speech::synth(&ai, &t[0], &v.target, v.rate, &v));
                if !alive() {
                    return;
                }
                match r {
                    Ok(audio) => {
                        let p = p.clone();
                        let on_start = Box::new(move || {
                            let _ = p.send_event(UserEvent::Reading { tab, index: Some(i) });
                        });
                        sp.say(Clip { audio, on_start });
                    }
                    Err(e) => {
                        let _ = p.send_event(UserEvent::Voice(json!({"kind": "error", "text": e})));
                        break;
                    }
                }
            }
            while alive() && sp.backlog() > 0 {
                std::thread::sleep(Duration::from_millis(100));
            }
            if alive() {
                let _ = p.send_event(UserEvent::Reading { tab, index: None });
            }
        });
    }

    // ---------- команды ----------

    fn ipc(&mut self, from: From, u: &str, body: &str) {
        let place = match from {
            From::Shell => Place::Shell,
            From::Panel => Place::Panel,
            From::Menu => Place::Menu,
            From::Strip | From::Side => Place::Shell,
            From::Card => Place::Card,
            From::Loose(_) => Place::Loose,
            From::Tab(_) => Place::Tab,
        };
        match gate::check(place, u, body) {
            // Команды браузера принимаются только из профиля своих страниц, какой бы адрес ни назвал отправитель.
            Ok(Pass::Own(..)) if matches!(from, From::Tab(id) if self.own.get(&id) != Some(&true)) => {}
            Ok(Pass::Own(id, cmd, args)) => {
                if let Some(r) = self.command(from, id, &cmd, &args) {
                    self.reply(from, id, r);
                }
            }
            Ok(Pass::Site(cmd, m)) => {
                if let From::Tab(id) = from {
                    self.site_message(id, u, &cmd, &m);
                }
            }
            // Своей странице отвечаем, чтобы ошибка в интерфейсе была видна. Сайт ответа не получает.
            Err(e) if url::is_internal(u) => {
                let id = serde_json::from_str::<Value>(body).ok().and_then(|m| m["id"].as_u64());
                if let Some(id) = id {
                    self.reply(from, id, Err(e.into()));
                }
            }
            Err(_) => {}
        }
    }

    /// Просьбы помощников на страницах. Каждая действует, только если для этой вкладки она сейчас уместна.
    fn site_message(&mut self, id: u32, page: &str, cmd: &str, m: &Value) {
        match cmd {
            "tr.batch" => self.page_batch(id, m),
            "ad.ids" => self.hide_ads(id, page, m),
            "chat.lines" => {
                if let Some(c) = self.chat_mut(id, m["gen"].as_u64()) {
                    c.push(&m["items"]);
                }
            }
            "chat.state" => {
                if let Some(c) = self.chat_mut(id, m["gen"].as_u64()) {
                    c.state = if m["state"] == "ok" { "ok" } else { "closed" }.into();
                    self.push_state();
                }
            }
            "media" => self.heard(id, m),
            c if c.starts_with("login.") => self.login_message(id, page, c, m),
            "link.bg" => self.quiet = Some((id, Instant::now())),
            "pip.drag" if self.pip == Some(id) => {
                let _ = self.pip_window.drag_window();
            }
            "pip.back" if self.pip == Some(id) => self.leave_pip(true),
            "pip.close" if self.pip == Some(id) => self.leave_pip(false),
            c if c.starts_with("dub.") => self.dub_message(id, c, m),
            _ => {}
        }
    }

    fn hide_ads(&self, id: u32, page: &str, m: &Value) {
        let list = |k: &str, n: usize| -> Vec<String> {
            m[k].as_array().into_iter().flatten().take(n).filter_map(|x| x.as_str()).filter(|x| x.len() < 200).map(String::from).collect()
        };
        let css = self.shield.css_for(page, &list("c", 1500), &list("i", 500));
        if !css.is_empty() {
            self.eval(id, &format!("window.__vgTab&&__vgTab.add({})", json!(css)));
        }
    }

    fn page_batch(&mut self, id: u32, m: &Value) {
        let (p, ai) = (self.proxy.clone(), self.ai.clone());
        let Some(t) = self.tab_mut(id).filter(|t| t.translate && !t.busy) else { return };
        let batch = m["batch"].as_u64().unwrap_or(0);
        let texts: Vec<String> = m["texts"]
            .as_array()
            .into_iter()
            .flatten()
            .take(40)
            .map(|x| x.as_str().unwrap_or_default().chars().take(3000).collect())
            .collect();
        if texts.is_empty() {
            return;
        }
        t.busy = true;
        let gone = Arc::new(AtomicBool::new(false));
        t.flight = Some(Flight(gone.clone()));
        let epoch = t.epoch;
        std::thread::spawn(move || {
            let job = Job { rank: Rank::Page, gone: &|| gone.load(Ordering::SeqCst) };
            let result = ai.translate_job(&texts, &[], &ai.voice(), &job);
            if (job.gone)() {
                return;
            }
            let _ = p.send_event(UserEvent::Translated { tab: id, epoch, batch, result });
        });
    }

    /// None — ответ придёт позже из `task`.
    fn command(&mut self, from: From, id: u64, cmd: &str, a: &Value) -> Option<Result<Value, String>> {
        let ok = Some(Ok(Value::Null));
        let tab = a["tab"].as_u64().unwrap_or(self.active as u64) as u32;
        let text = a["value"].as_str().unwrap_or_default().to_string();
        match cmd {
            "state" => return Some(Ok(self.state())),
            "click" => self.chime(chime::Sound::Click),
            "tint" => return Some(Ok(self.tint.clone())),
            "splash.done" => self.end_splash(),
            "suggest" => return Some(Ok(self.suggest(a))),
            "suggest.off" => self.suggest_off(),
            "suggest.pick" => self.suggest_pick(a["n"].as_u64().unwrap_or(0) as usize),
            "suggest.at" => self.push(&self.menu, "omniat", &a["n"]),
            "bars" => self.hold_bars(a["on"] == true),
            "nav" => self.navigate(&text),
            "warm" => self.warm(&text),
            "ready" => self.reveal(),
            "painted" => self.painted(from),
            "win.min" => self.window.set_minimized(true),
            "win.max" => self.window.set_maximized(!self.window.is_maximized()),
            "win.close" => {
                let _ = self.proxy.send_event(UserEvent::Quit);
            }
            "win.drag" => {
                let _ = self.window.drag_window();
            }
            "win.top" => {
                let _ = self.window.drag_resize_window(ResizeDirection::North);
            }
            "tab.new" => self.key(Key::NewTab),
            "tab.close" => {
                self.chime(chime::Sound::Close);
                self.close(tab)
            }
            "tab.select" => self.select(tab),
            "tab.move" => {
                if let (Some(i), Some(to)) = (self.index(tab), a["to"].as_u64()) {
                    let t = self.tabs.remove(i);
                    // В полосе видны вкладки только одного пространства, а список общий.
                    let at = self.row().get(to as usize).and_then(|t| self.index(*t)).unwrap_or(self.tabs.len());
                    self.tabs.insert(at, t);
                    self.sort_pinned();
                    self.dirty = true;
                    self.push_state();
                }
            }
            "tab.mute" => self.toggle_mute(tab),
            "menu" => self.open_menu(from, a["kind"].as_str().unwrap_or(""), tab, a["x"].as_f64().unwrap_or(0.0), a["y"].as_f64().unwrap_or(0.0)),
            "tab.peek" => self.peep(from, a),
            "media" => return Some(self.steer(tab, a)),
            "menu.size" if from == From::Menu && self.menu_at.is_some() => {
                let k = self.scale();
                self.menu_size = (a["w"].as_f64().unwrap_or(1.0) * k, a["h"].as_f64().unwrap_or(1.0) * k);
                self.place(From::Menu);
                if let Some(m) = &self.menu {
                    platform::raise(m);
                    let _ = m.set_visible(true);
                    platform::raise(m);
                    if !matches!(self.menu_kind.as_str(), "peek" | "omni" | "login") {
                        let _ = m.focus();
                    }
                }
            }
            "menu.hide" => self.hide_menu(a["back"] == true),
            "menu.items" => {
                return Some(Ok(if self.menu_at.is_some() { self.menu_items(&self.menu_kind, self.menu_tab) } else { Value::Null }))
            }
            "menu.pick" => self.menu_pick(&text),
            "zoom" => self.zoom_step(self.active, a["to"].as_i64().unwrap_or(0).signum() as i8),
            "stop" => {
                if let Some(v) = self.view(From::Tab(self.active)) {
                    platform::stop(v);
                }
            }
            "popup" => {
                let id = self.active;
                if let Some((u, private)) = self.tab_mut(id).and_then(|t| Some((t.popup.take()?, t.private))) {
                    if private {
                        self.open_private(&u);
                    } else {
                        self.open(&u);
                    }
                }
            }
            "downloads" => return Some(Ok(self.downloads_json())),
            "download" => {
                let n = a["n"].as_u64().unwrap_or(u64::MAX) as usize;
                let same = |d: &&Loaded| Some(d.time) == a["time"].as_i64() && Some(d.url.as_str()) == a["url"].as_str();
                let Some(d) = self.downloads.get(n).filter(same) else { return Some(Err("этой загрузки уже нет в списке".into())) };
                match text.as_str() {
                    "open" | "folder" => {
                        if !std::path::Path::new(&d.path).exists() {
                            return Some(Err("файл удалён или перемещён".into()));
                        }
                        platform::open_file(&d.path, text == "folder");
                    }
                    "retry" => {
                        let u = d.url.clone();
                        self.downloads.remove(n);
                        self.save_downloads();
                        if !(u.starts_with("https://") || u.starts_with("http://")) {
                            return Some(Err("эту загрузку можно повторить только на сайте".into()));
                        }
                        self.open(&u);
                    }
                    "forget" => {
                        if d.id > 0 && matches!(d.state.as_str(), "going" | "paused") {
                            platform::control_download(d.id, "cancel");
                        }
                        self.downloads.remove(n);
                        self.save_downloads();
                        self.push_downloads();
                    }
                    w => platform::control_download(d.id, w),
                }
            }
            "downloads.clear" => {
                self.downloads.retain(|d| d.id > 0 && matches!(d.state.as_str(), "going" | "paused"));
                self.save_downloads();
                self.push_downloads();
            }
            "recent" => return Some(Ok(self.recent())),
            "history.words" => {
                let f = self.finder.clone();
                self.task(from, id, move || Ok(json!(f.find(&text))));
                return None;
            }
            "past" => return Some(Ok(self.past_list())),
            "past.open" => return Some(self.past_open(a["time"].as_i64().unwrap_or(0), a["all"] == true)),
            "past.forget" => {
                self.past.retain(|p| Some(p.from) != a["time"].as_i64());
                self.follow_past();
                let _ = std::fs::remove_file(self.dir.join("backup/days.json"));
            }
            "history.list" => {
                let q = text.to_lowercase();
                let skip = a["skip"].as_u64().unwrap_or(0) as usize;
                let hits: Vec<&Visit> = self
                    .history
                    .iter()
                    .filter(|h| q.is_empty() || h.title.to_lowercase().contains(&q) || h.url.to_lowercase().contains(&q))
                    .skip(skip)
                    .take(200)
                    .collect();
                return Some(Ok(json!(hits)));
            }
            "history.forget" => {
                self.history.retain(|h| h.url != text);
                self.looks.retain(|l| l.0 != text);
                self.forget_copies();
                self.finder.forget(&text);
                self.forget_page(&text);
                self.history_dirty = true;
                self.dirty = true;
            }
            "data.clear" => {
                if a["history"] == true {
                    self.history.clear();
                    self.looks.clear();
                    self.forget_copies();
                    self.closed.clear();
                    self.forget_past();
                    self.history_dirty = true;
                    self.dirty = true;
                    self.downloads.retain(|d| d.id > 0 && matches!(d.state.as_str(), "going" | "paused"));
                    self.save_downloads();
                    self.push_downloads();
                }
                let (cookies, cache, passwords) = (a["cookies"] == true, a["cache"] == true, a["passwords"] == true);
                if passwords {
                    if let Err(e) = self.vault.clear() {
                        return Some(Err(e));
                    }
                }
                // У сайтов и у своих страниц разные профили, чистим оба.
                if let Some(v) = &self.shell {
                    platform::clear_data(v, cookies, cache, passwords);
                }
                if let Some(v) = self.web() {
                    platform::clear_data(v, cookies, cache, passwords);
                }
            }
            "default.browser" => return Some(platform::register_browser().map(|_| Value::Null)),
            "private" => self.key(Key::Private),
            "pip" => self.toggle_pip(),
            "page.open" => self.open_page(&text.chars().filter(char::is_ascii_lowercase).collect::<String>()),
            "tab.sleep" => self.put_to_sleep(tab),
            "tab.space" => {
                let to = a["space"].as_u64().unwrap_or(0) as u32;
                if self.spaces.iter().any(|s| s.id == to) {
                    if let Some(t) = self.tab_mut(tab) {
                        t.space = to;
                    }
                    if tab == self.active {
                        self.space = to;
                    }
                    self.dirty = true;
                    self.push_state();
                }
            }
            "space.select" => self.switch_space(a["space"].as_u64().unwrap_or(0) as u32),
            "space.new" => {
                let name: String = text.trim().chars().take(24).collect();
                if name.is_empty() || self.spaces.len() >= 20 {
                    return Some(Err("нужно название до 24 символов".into()));
                }
                let id = self.next_id;
                self.next_id += 1;
                let tint = deck::free_tint(&self.spaces.iter().map(|s| s.tint).collect::<Vec<_>>());
                self.spaces.push(Space { id, name, tint, last: 0 });
                self.switch_space(id);
            }
            "space.rename" => {
                let name: String = text.trim().chars().take(24).collect();
                if let Some(s) = self.spaces.iter_mut().find(|s| Some(s.id as u64) == a["space"].as_u64()).filter(|_| !name.is_empty()) {
                    s.name = name;
                    self.dirty = true;
                    self.push_state();
                }
            }
            "space.delete" => self.delete_space(a["space"].as_u64().unwrap_or(0) as u32),
            "tasks" => {
                self.measure();
                return Some(Ok(self.tasks()));
            }
            "shield" => {
                let h = host(&self.tab(self.active)?.url.clone());
                if h.is_empty() || !self.tab(self.active)?.url.starts_with("http") {
                    return ok;
                }
                let private = self.tab(self.active)?.private;
                {
                    let mut s = self.settings.write().unwrap();
                    // Выбор из приватной вкладки забывается вместе с ней.
                    let off = if private { &mut self.private_off } else { &mut s.perf.adblock_off };
                    let n = off.len();
                    off.retain(|x| *x != h);
                    if off.len() == n {
                        off.push(h);
                    }
                }
                if private {
                    self.guard_ads();
                    self.push_state();
                } else {
                    self.changed("perf.adblock_off");
                }
                if let Some(v) = self.view(From::Tab(self.active)) {
                    let _ = v.reload();
                }
            }
            "notices" => {
                if a["read"] == true && self.unread > 0 {
                    self.unread = 0;
                    watch::store(&self.dir, &self.notices, 0);
                    self.push_state();
                }
                return Some(Ok(json!(self.notices)));
            }
            "prices" => {
                let n = self.settings.read().unwrap().news.clone();
                self.task(from, id, move || watch::prices(&n.wishes, &n.country).map(|p| json!(p)));
                return None;
            }
            "back" => self.go_back(self.active),
            "forward" => self.go_forward(self.active),
            "reload" => self.reload(self.active),
            "tab.tear" => self.dropped_tab(tab),
            "side.size" => self.size_side(a["w"].as_f64().unwrap_or(0.0).clamp(0.0, 2000.0), a["done"] == true),
            "side.grip" => self.grip_side(a["y"].as_f64().unwrap_or(50.0)),
            "side.tune" => self.tune_side(),
            "side" => return Some(self.pin_command(cmd, a)),
            c if c.starts_with("pin.") => return Some(self.pin_command(c, a)),
            c if c.starts_with("logins") || c == "browser.open" => return self.logins_command(from, id, c, a),
            c if c.starts_with("card") => return Some(self.card_command(c, a)),
            c if c.starts_with("site.") => return Some(self.site_command(from, c, a)),
            c if c.starts_with("air") => return Some(self.air_command(c, a)),
            c if c.starts_with("loose") => {
                let From::Loose(n) = from else { return ok };
                return Some(self.loose_command(n, c, a));
            }
            "report" => return Some(self.save_report()),
            "report.show" => {
                if let Some(p) = &self.reported {
                    platform::open_file(&p.display().to_string(), true);
                }
            }
            "log.open" => {
                let p = log::path(&self.dir);
                if !p.exists() {
                    return Some(Err("журнал пока пуст".into()));
                }
                platform::open_file(&p.display().to_string(), true);
            }
            "bookmark" => self.toggle_bookmark(),
            "panel" => self.toggle_panel(None),
            "live" => self.toggle_sound(),
            "page" => self.toggle_page(),
            "read" => self.toggle_reading(),
            "selection" => self.grab_selection(),
            "chat" => self.toggle_chat(self.active),
            "level" => self.set_level(&a["which"].as_str().unwrap_or_default().to_string(), a["value"].as_f64().unwrap_or(1.0) as f32, a["done"] == true),
            "profiles" => return Some(Ok(self.profile_state())),
            "profile.use" => self.choose(Choice::Use(text)),
            "profile.usual" => self.choose(Choice::Usual),
            "profile.auto" => self.choose(Choice::Auto),
            "profile.browse" => {
                self.task(from, id, || Ok(json!(platform::pick_exe())));
                return None;
            }
            "ask.yes" => self.answer(true, a["host"].as_str().unwrap_or_default()),
            "ask.no" => self.answer(false, ""),
            "cloud.forget" => {
                self.settings.write().unwrap().voice.cloud_consent = Consent::default();
                self.persist();
            }
            "mark.add" | "mark.edit" | "mark.move" | "mark.remove" => return Some(self.mark(cmd, a)),
            c if c.starts_with("ext.") => return self.ext_command(from, id, c, a),
            c if c.starts_with("sync") => return self.sync_command(from, id, c, a),
            "theme.pick" => {
                if !assets::PRESETS.iter().any(|p| p.0 == text) {
                    return Some(Err("такой темы нет".into()));
                }
                {
                    let t = &mut self.settings.write().unwrap().theme;
                    t.colors.clear();
                    t.preset = text;
                }
                self.changed("theme.preset");
            }
            "import.list" => {
                self.task(from, id, || Ok(import::list(&import::sources(), &platform::browsers())));
                return None;
            }
            "import.run" => {
                let (p, tmp) = (self.proxy.clone(), self.dir.join("import-tmp").join(format!("{:x}", crate::random_u64())));
                let (profile, what) = (a["profile"].as_str().unwrap_or("").to_string(), a["what"].clone());
                std::thread::spawn(move || {
                    let want: Vec<&str> = what.as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                    let all = import::sources();
                    let r = all
                        .iter()
                        .find(|s| s.id == text)
                        .and_then(|s| Some((s, s.profiles.iter().find(|p| p.id == profile)?)))
                        .map(|(s, p)| import::read(s, p, &want, &tmp))
                        .ok_or("этот браузер или профиль больше не найден".to_string());
                    let _ = p.send_event(UserEvent::Imported(from, id, r));
                });
                return None;
            }
            "import.html" => {
                let p = self.proxy.clone();
                std::thread::spawn(move || {
                    let f = import::Found { bookmarks: Some(import::html(&text)), ..Default::default() };
                    let _ = p.send_event(UserEvent::Imported(from, id, Ok(f)));
                });
                return None;
            }
            "settings" => {
                let s = self.settings.read().unwrap().clone();
                return Some(Ok(json!({
                    "settings": s,
                    "has_key": matches!(secret::load(&self.dir), Ok(Some(_))),
                    "key_error": secret::load(&self.dir).err(),
                    "cloud_host": cloud_host(&self.settings.read().unwrap().voice),
                    "engine": wry::webview_version().unwrap_or_default(),
                    "loader": platform::loader_version(),
                    "langs": lang::LANGS.iter().map(|l| json!([l.code, l.native])).collect::<Vec<_>>(),
                    "presets": assets::PRESETS.iter().map(|p| json!({"id": p.0, "name": p.1, "colors": p.2})).collect::<Vec<_>>(),
                    "games": games::GAMES.iter().map(|g| json!([g.id, g.name])).collect::<Vec<_>>(),
                    "version": env!("CARGO_PKG_VERSION"),
                    "folder": self.dir.display().to_string(),
                })));
            }
            "set" => {
                let path = a["path"].as_str().unwrap_or_default().to_string();
                let r = self.settings.write().unwrap().set(&path, a["to"].clone());
                if let Err(e) = r {
                    return Some(Err(e));
                }
                self.changed(&path);
            }
            "theme.reset" => {
                self.settings.write().unwrap().theme = Default::default();
                self.changed("theme.tabs");
            }
            "background" => {
                let path = self.dir.join("background");
                let r = match a["data"].as_str() {
                    Some(d) => decode64(d)
                        .filter(|b| b.len() <= 12 << 20 && assets::image_type(b).is_some())
                        .ok_or("нужна картинка PNG, JPEG, WebP или GIF до 12 МБ".to_string())
                        .and_then(|b| write_atomic(&path, &b).map_err(|e| e.to_string())),
                    None => {
                        let _ = std::fs::remove_file(&path);
                        Ok(())
                    }
                };
                if let Err(e) = r {
                    return Some(Err(e));
                }
                self.changed("theme.background");
            }
            "key.set" => {
                if let Err(e) = secret::save(&self.dir, text.trim()) {
                    return Some(Err(format!("ключ не сохранился: {e}")));
                }
            }
            "models" => {
                let ai = self.ai.clone();
                self.task(from, id, move || ai.models().map(|m| json!(m)));
                return None;
            }
            "voices" => {
                self.task(from, id, || Ok(speech::voices()));
                return None;
            }
            "voice.test" => {
                if !self.allowed(ALL_TEXT, After::Nothing) {
                    return Some(Err("сначала ответьте на вопрос в панели справа и повторите".into()));
                }
                self.tune();
                let (ai, sp) = (self.ai.clone(), self.speaker.clone());
                self.task(from, id, move || {
                    let v = ai.voice();
                    let t = ai.translate(&["The enemy team is pushing mid, drop back and hold the site.".to_string()], &[]);
                    let (said, note) = match t {
                        Ok(mut t) => (t.remove(0), Value::Null),
                        // Голос можно проверить и без моделей перевода.
                        Err(e) => ("Vigil".to_string(), json!(e)),
                    };
                    let audio = speech::synth(&ai, &said, &v.target, v.rate, &v)?;
                    sp.stop();
                    sp.say(Clip { audio, on_start: Box::new(|| ()) });
                    Ok(json!({"text": said, "note": note}))
                });
                return None;
            }
            "ai.status" => {
                return Some(Ok(self.ai_state()));
            }
            "ai.install" => {
                let v = self.settings.read().unwrap().voice.clone();
                let eco = v.preset == "eco" || self.settings.read().unwrap().perf.profiles.iter().any(|p| p.preset == "eco");
                let (e, p) = (self.ai.engines.clone(), self.proxy.clone());
                self.task(from, id, move || {
                    // Экономному режиму нужна маленькая модель речи, она докачивается вместе с выбранной.
                    let mut want = vec![v.stt_quality.as_str()];
                    if eco && v.stt_quality != "fast" {
                        want.push("fast");
                    }
                    e.install(&want, &v.mt_quality, v.use_gpu, |label, done, total| {
                        let _ = p.send_event(UserEvent::Progress(json!({"label": label, "done": done, "total": total})));
                    })?;
                    Ok(e.status(&v.stt_quality, &v.mt_quality))
                });
                return None;
            }
            "update" => return Some(Ok(self.update_state())),
            "update.look" => self.update_look(),
            "update.now" => {
                self.upkeep.again = true;
                let _ = self.proxy.send_event(UserEvent::Leave);
            }
            // Есть ли в macOS нужный язык перевода.
            #[cfg(target_os = "macos")]
            "mac.words" => {
                let v = self.settings.read().unwrap().voice.clone();
                self.task(from, id, move || Ok(json!(platform::words::state(&v.source, &v.target))));
                return None;
            }
            #[cfg(target_os = "macos")]
            "mac.languages" => platform::open_file("x-apple.systempreferences:com.apple.Localization-Settings.extension", false),
            "ai.spare" => {
                let mt = self.settings.read().unwrap().voice.mt_quality.clone();
                return Some(self.ai.engines.drop_spare(&mt).map(|_| self.ai_state()));
            }
            "ai.bench" => {
                if self.sound.is_some() || self.reading_tab.is_some() || self.tabs.iter().any(|t| t.chat.is_some()) {
                    return Some(Err("сначала остановите перевод: он мешал бы замеру".into()));
                }
                let (ai, dir, p) = (self.ai.clone(), self.dir.clone(), self.proxy.clone());
                self.task(from, id, move || {
                    bench::run(&ai, &dir, |t| {
                        let _ = p.send_event(UserEvent::Progress(json!({"bench": t})));
                    })
                });
                return None;
            }
            "ai.cancel" => self.ai.engines.cancel_install(),
            "news" => {
                let (cfg, dir) = (self.settings.read().unwrap().news.clone(), self.dir.clone());
                let old = news::cached(&dir, "news");
                let has = old["items"].as_array().is_some_and(|i| !i.is_empty());
                let age = news::now() - old["at"].as_i64().unwrap_or(0);
                return self.stale(from, id, (has && a["force"] != true).then_some(old), age < 600, "news", move || {
                    news::refresh(&cfg, &dir)
                });
            }
            "patches" => {
                let (list, dir) = (self.settings.read().unwrap().news.games.clone(), self.dir.clone());
                let old = (!news::missing(&list, &dir)).then(|| news::patches(&list, &dir));
                let fresh = news::due(&list, &dir, false).is_empty();
                return self.stale(from, id, old, fresh, "patches", move || {
                    news::refresh_sources(&list, &dir, false);
                    news::patches(&list, &dir)
                });
            }
            "today" => return Some(Ok(json!({"played": self.played.hours}))),
            "patch.names" => {
                let list = self.settings.read().unwrap().news.games.clone();
                let Some(g) = list.iter().find(|g| a["game"] == g.id) else { return Some(Ok(json!([]))) };
                let all = news::patches(std::slice::from_ref(g), &self.dir);
                let (Some(p), Some(d)) = (all["items"].as_array().and_then(|l| l.iter().find(|p| p["gid"] == text.as_str())), games::detect(&g.name)) else {
                    return Some(Ok(json!([])));
                };
                let named = |(i, n): (usize, usize)| {
                    let (kind, name, also) = d.names[n];
                    json!({"i": i, "kind": kind, "name": name, "ru": also.first(), "pic": games::picture(d.id, kind, name)})
                };
                return Some(Ok(interest::about(&news::lines(p), d).into_iter().map(named).collect()));
            }
            "patch.digest" => {
                let list = self.settings.read().unwrap().news.games.clone();
                let Some(g) = list.iter().find(|g| a["game"] == g.id) else { return Some(Err("этой игры уже нет в списке".into())) };
                let all = news::patches(std::slice::from_ref(g), &self.dir);
                let Some(p) = all["items"].as_array().and_then(|l| l.iter().find(|p| p["gid"] == text.as_str())) else {
                    return Some(Err("этого патча уже нет".into()));
                };
                let picked: Vec<usize> = p["mine"].as_array().into_iter().flatten().filter_map(|m| m["i"].as_u64()).map(|i| i as usize).take(digest::MOST).collect();
                let parts = digest::fragments(&news::lines(p), &picked);
                let v = self.settings.read().unwrap().voice.clone();
                let key = digest::key(&text, &parts, &g.interests, &v);
                if let Some(d) = digest::stored(&self.dir, &key) {
                    return Some(Ok(d));
                }
                if a["make"] != true || parts.is_empty() {
                    return Some(Ok(Value::Null));
                }
                if v.mt == Where::Cloud && !self.allowed(PATCH, After::Nothing) {
                    return Some(Err("сначала ответьте на вопрос в панели справа и повторите".into()));
                }
                let (ai, dir, dict) = (self.ai.clone(), self.dir.clone(), games::detect(&g.name));
                self.task(from, id, move || {
                    let out = ai.retell(&parts, dict, &v)?;
                    let list: Vec<Value> = picked.iter().zip(out).map(|(i, t)| json!({"i": i, "text": t})).collect();
                    let d = json!({"at": news::now(), "lines": list, "by": if v.mt == Where::Cloud { "cloud" } else { "local" }});
                    digest::store(&dir, &key, &d);
                    Ok(d)
                });
                return None;
            }
            "hub" => {
                let force = a["force"] == true;
                let list = self.settings.read().unwrap().news.games.clone();
                // Во время игры сеть не трогаем, если только человек сам не попросил.
                if !news::due(&list, &self.dir, force).is_empty() && (force || !self.load().pause || news::missing(&list, &self.dir)) {
                    let (dir, p) = (self.dir.clone(), self.proxy.clone());
                    std::thread::spawn(move || {
                        news::refresh_sources(&list, &dir, force);
                        let _ = p.send_event(UserEvent::Fresh("patches", news::patches(&list, &dir)));
                    });
                }
                return Some(Ok(self.hub()));
            }
            "game.hints" => {
                return Some(Ok(json!({"game": games::detect(&text).map(|g| g.id), "list": interest::hints(&text)})));
            }
            "game.add" => {
                let app = a["app"].as_u64().and_then(|n| u32::try_from(n).ok());
                let r = hub::add(&mut self.settings.write().unwrap().news.games, &text, app, a["source"].as_str().unwrap_or(""), a["sure"] == true);
                let (kind, game) = match r {
                    Ok(hub::Added::New(i)) => ("new", i),
                    Ok(hub::Added::Same(i)) => ("same", i),
                    Ok(hub::Added::Alike(i)) => ("alike", i),
                    Err(e) => return Some(Err(e)),
                };
                self.games_changed();
                return Some(Ok(json!({"is": kind, "id": game})));
            }
            "game.update" => {
                let r = hub::update(&mut self.settings.write().unwrap().news.games, &text, &a["to"]);
                if let Err(e) = r {
                    return Some(Err(e));
                }
                self.games_changed();
                return Some(Ok(self.hub()));
            }
            "game.remove" => {
                self.settings.write().unwrap().news.games.retain(|g| g.id != text);
                self.games_changed();
                return Some(Ok(self.hub()));
            }
            "steam.open" => {
                let app = a["app"].as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| *n > 0);
                let Some(app) = app else { return Some(Err("неверный AppID".into())) };
                return Some(platform::open_steam(&steam::client_link(app)).map(|()| Value::Null));
            }
            "steam.login" => {
                let state = format!("{:016x}{:016x}", crate::random_u64(), crate::random_u64());
                self.open(&steam::login_url(&state));
                self.steam_note.clear();
                self.steam_login = Some((self.active, state));
            }
            "steam.key" => {
                if let Err(e) = steam::set_key(&self.dir, &text) {
                    return Some(Err(e));
                }
                self.steam_note.clear();
                return Some(Ok(self.hub()));
            }
            "steam.sync" => {
                let mine: Vec<u32> = self.settings.read().unwrap().news.games.iter().filter_map(|g| g.steam).collect();
                self.steam_work(move |dir| steam::sync(dir, &mine));
                return Some(Ok(self.hub()));
            }
            "steam.library" => {
                let list = &self.settings.read().unwrap().news.games;
                let lib = steam::account(&self.dir).unwrap_or_default().games;
                let rows = lib.iter().map(|g| {
                    let mut v = hub::compare(list, g.app, &g.name);
                    v["app"] = json!(g.app);
                    v["title"] = json!(g.name);
                    v
                });
                return Some(Ok(rows.collect()));
            }
            "steam.import" => {
                // Названия берутся из прочитанной библиотеки, страница присылает только номера и решения.
                let lib = steam::account(&self.dir).unwrap_or_default().games;
                let (mut added, mut errors) = (0, vec![]);
                {
                    let list = &mut self.settings.write().unwrap().news.games;
                    for x in a["items"].as_array().into_iter().flatten() {
                        let Some(g) = lib.iter().find(|g| x["app"] == g.app) else { continue };
                        let r = match x["to"].as_str() {
                            Some(id) if !id.is_empty() && id != "new" => hub::link(list, id, Some(g.app)),
                            to => match hub::add(list, &g.name, Some(g.app), "", to == Some("new")) {
                                Ok(hub::Added::Alike(_)) => Err("выберите, та же это игра или другая".into()),
                                r => r.map(|_| ()),
                            },
                        };
                        match r {
                            Ok(()) => added += 1,
                            Err(e) => errors.push(format!("{}: {e}", g.name)),
                        }
                    }
                }
                self.games_changed();
                return Some(Ok(json!({"added": added, "errors": errors})));
            }
            "steam.off" => {
                self.steam_login = None;
                self.steam_busy = false;
                self.steam_note.clear();
                if let Err(e) = steam::disconnect(&self.dir) {
                    return Some(Err(e));
                }
                return Some(Ok(self.hub()));
            }
            "patch.explain" => {
                if !self.allowed(PATCH, After::Nothing) {
                    return Some(Err("сначала ответьте на вопрос в панели справа и повторите".into()));
                }
                let (ai, game, body) = (self.ai.clone(), a["game"].as_str().unwrap_or("").to_string(), a["text"].as_str().unwrap_or("").to_string());
                self.task(from, id, move || ai.explain_patch(&game, &body));
                return None;
            }
            "games.find" => {
                self.task(from, id, move || news::find_games(&text));
                return None;
            }
            _ => return Some(Err(format!("неизвестная команда {cmd}"))),
        }
        ok
    }

    // ---------- игры ----------

    fn games_changed(&mut self) {
        self.changed("news.games");
        let s = json!(*self.settings.read().unwrap());
        self.broadcast("settings", &s);
        let v = self.hub();
        self.broadcast("hub", &v);
    }

    /// Всё для раздела «Игры». Сеть здесь не нужна: показывается то, что сохранено.
    fn hub(&self) -> Value {
        let (cfg, all) = {
            let s = self.settings.read().unwrap();
            (s.news.clone(), s.perf.profiles.clone())
        };
        let (have, feeds) = (news::load_sources(&self.dir), news::cached(&self.dir, "news"));
        let acc = steam::account(&self.dir);
        let key = steam::key(&self.dir);
        json!({
            "games": cfg.games.iter().map(|g| {
                let mut v = json!(g);
                v["status"] = news::status(g, &have, &feeds);
                v["stats"] = match (&acc, g.steam) {
                    (Some(a), Some(app)) => steam::about(a, app),
                    _ => Value::Null,
                };
                v
            }).collect::<Vec<_>>(),
            "profiles": all.iter().map(|p| json!([p.id, p.name])).collect::<Vec<_>>(),
            "active": self.profile.as_ref().map(|p| p.0.id.clone()),
            "notify": cfg.notify_patches, "paused": self.load().pause,
            "steam": {
                "signed": acc.is_some(), "id": acc.as_ref().map(|a| a.id.clone()), "access": acc.as_ref().map(|a| json!(a.access)),
                "at": acc.as_ref().map(|a| a.at), "count": acc.as_ref().map(|a| a.games.len()),
                "key": matches!(key, Ok(Some(_))), "key_error": key.err(), "busy": self.steam_busy, "note": self.steam_note,
                "client": platform::steam_installed(),
            },
        })
    }

    fn steam_work(&mut self, f: impl FnOnce(&std::path::Path) -> Result<(), String> + Send + 'static) {
        if self.steam_busy {
            return;
        }
        self.steam_busy = true;
        self.steam_note.clear();
        let (dir, p) = (self.dir.clone(), self.proxy.clone());
        std::thread::spawn(move || {
            let _ = p.send_event(UserEvent::Steam(f(&dir)));
        });
        let v = self.hub();
        self.broadcast("hub", &v);
    }

    fn ai_state(&self) -> Value {
        let (e, v) = (&self.ai.engines, self.settings.read().unwrap().voice.clone());
        let plan = e.plan();
        let mut s = e.status(&plan.quality, &v.mt_quality);
        s["plan"] = plan.json();
        s["running"] = e.running();
        s["pending"] = json!(self.pending);
        s["wanted"] = json!(self.load().preset);
        s["profile"] = json!(self.profile.as_ref().filter(|p| !p.0.preset.is_empty()).map(|p| p.0.name.clone()));
        s["idle"] = json!(v.idle_minutes);
        s["bench"] = bench::stored(&self.dir);
        s
    }

    fn guard_ads(&self) {
        let p = &self.settings.read().unwrap().perf;
        let off: Vec<String> = p.adblock_off.iter().chain(&self.private_off).cloned().collect();
        self.shield.configure(p.adblock, &off);
    }

    fn changed(&mut self, path: &str) {
        self.persist();
        if path.starts_with("theme") {
            self.theme_rev += 1;
            self.broadcast("theme", &json!(self.theme_rev));
            self.redress();
            if matches!(path, "theme" | "theme.immerse" | "theme.tabs" | "theme.compact" | "theme.scale" | "theme.side" | "theme.side_peek" | "theme.side_wide" | "theme.side_size") {
                self.peek = false;
                self.rescale();
                self.layout();
                self.lift();
            }
            self.push_state();
        }
        if path.starts_with("perf.") {
            if path == "perf.profiles" {
                // Имя нужно каждому профилю: по нему его включают.
                for p in &mut self.settings.write().unwrap().perf.profiles {
                    if p.id.is_empty() {
                        p.id = format!("{:x}", crate::random_u64());
                    }
                }
                self.persist();
            }
            self.watch_games();
            let (v, tasks) = (self.profile_state(), self.tasks());
            self.broadcast("profiles", &v);
            self.broadcast("tasks", &tasks);
            let p = self.settings.read().unwrap().perf.clone();
            self.guard_ads();
            if path == "perf.filters" {
                self.shield.load(p.filters);
            }
            self.push_state();
        }
        if path == "news.wishes" || path == "news.games" {
            self.watch_at = Instant::now() + Duration::from_secs(20);
        }
        match path {
            "general.tray" => self.set_tray(),
            p if p.starts_with("general.wipe") => self.owe_wipe(),
            "general.page_text" if !self.settings.read().unwrap().general.page_text => self.finder.clear(),
            "perf.load_when" | "perf.load_limit" => self.limit_loads(),
            "perf.sponsor_more" => self.cuts.clear(),
            "general.lang" => {
                tongue::set(&self.settings.read().unwrap().general.lang.clone());
                self.set_tray();
                self.broadcast("lang", &Value::Null);
            }
            _ => {}
        }
        if path == "general.passwords" && !self.settings.read().unwrap().general.passwords {
            self.offers.clear();
            self.card_check();
        }
        if path == "voice.game" {
            self.ask_topic(self.sound.as_ref().map_or(self.active, |s| s.tab));
        }
        if matches!(path, "voice.target" | "voice.mt" | "voice.mt_quality" | "voice.glossary" | "voice.cloud_mt_model") {
            self.ai.clear_cache();
        }
        if path.starts_with("voice") {
            self.replan();
            self.tune();
            if let Some(Sound { tab, mode: Mode::Dub(d), .. }) = &self.sound {
                // Готовые фразы озвучены прежним голосом или на прежнем языке.
                if matches!(path, "voice.target" | "voice.rate" | "voice.voices" | "voice.speak" | "voice.tts" | "voice.mt" | "voice.mt_quality" | "voice.glossary") {
                    self.eval(*tab, "window.__vgDub&&__vgDub.flush()");
                    d.redo();
                }
            }
        }
    }
}

/// Относится ли адрес к тому профилю, в котором сейчас вкладка. `own` — профиль своих страниц.
fn fits(own: Option<&bool>, u: &str) -> bool {
    let native = url::native(u);
    let known = native.starts_with("http") || native.starts_with("vigil:");
    !known || own.is_none_or(|own| *own == url::is_internal(&native))
}

/// Адрес страницы, которая открывает окно, движок здесь не сообщает: правила для окон на него не опираются.
fn f_page(_: &wry::NewWindowFeatures) -> String {
    "https://page.invalid/".into()
}

fn why(w: Why) -> &'static str {
    match w {
        Why::Manual => "manual",
        Why::Started => "started",
        Why::Fullscreen => "fullscreen",
    }
}

/// Правила, по которым браузер живёт сейчас.
struct Load {
    /// keep | freeze | unload
    tabs: &'static str,
    sleep: u32,
    pause: bool,
    mute: bool,
    stop_ai: bool,
    preset: String,
}

/// Сайты без своего фона рассчитаны на белый; тёмный нужен только нашим страницам.
fn backdrop(u: &str, light: bool) -> wry::RGBA {
    match (url::is_internal(u) || u.starts_with("vigil://"), light) {
        (false, _) => (255, 255, 255, 255),
        (true, true) => (205, 208, 211, 255),
        (true, false) => (20, 19, 28, 255),
    }
}

/// Чтобы посылать события и в `Option<WebView>`, и в найденную вкладку.
trait AsView {
    fn view(&self) -> Option<&WebView>;
}
impl AsView for Option<WebView> {
    fn view(&self) -> Option<&WebView> {
        self.as_ref()
    }
}
impl AsView for Option<&WebView> {
    fn view(&self) -> Option<&WebView> {
        *self
    }
}

fn decode64(s: &str) -> Option<Vec<u8>> {
    let s = s.split_once(',').map_or(s, |x| x.1);
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes().filter(|c| *c != b'=') {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn late_events_of_the_previous_profile_do_not_break_the_way_back() {
        let home = url::page("home");
        // Так WebView2 провожает переход со своей страницы на сайт: начало, отмена, затем снова прежний адрес.
        let mut t = Tab::new(1, home.clone(), String::new());
        t.go("https://a/".into());
        t.trail.slept();
        for (own, u) in [(false, home.as_str()), (false, "https://a/")] {
            if fits(Some(&own), u) {
                t.go(url::display(u));
            }
        }
        assert_eq!((t.url.as_str(), t.trail.back()), ("https://a/", Some(home.as_str())));
        assert!(!fits(Some(&true), "https://a/") && fits(Some(&true), &home) && fits(None, "https://a/") && fits(Some(&false), "about:blank"));
    }

    #[test]
    fn slide_starts_offstage_and_lands_exactly() {
        let t = Instant::now();
        let mut s = Slide { who: From::Tab(1), from: 200.0, to: 0.0, at: t, ms: 260.0, moving: false, stay: false };
        assert_eq!(s.offset(t), -OFFSTAGE);
        s.moving = true;
        assert_eq!(s.offset(t), 200.0);
        let half = s.offset(t + Duration::from_millis(130));
        assert!(half > 0.0 && half < 30.0, "{half}");
        assert_eq!(s.offset(t + Duration::from_millis(300)), 0.0);
        assert!(s.ended(t + Duration::from_millis(260)) && !s.ended(t + Duration::from_millis(200)));
    }

    #[test]
    fn interface_scale_grows_with_screen() {
        let k: Vec<f64> = [768.0, 1080.0, 1440.0, 1800.0, 2160.0].map(auto_scale).to_vec();
        assert!(k.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(panel_width(700.0, 1.0), 350.0);
    }

    #[test]
    fn guesses_where_the_typed_address_leads() {
        let past = ["https://www.twitch.tv/directory", "https://youtube.com/watch?v=1", "vigil://localhost/home.html"];
        let g = |t: &str| guess(t, past.iter().copied(), "duckduckgo");
        assert_eq!(g("twi").as_deref(), Some("https://www.twitch.tv/"));
        assert_eq!(g("YOUT").as_deref(), Some("https://youtube.com/"));
        assert_eq!(g("steamdb.info/app/730").as_deref(), Some("https://steamdb.info/"));
        assert_eq!(g("https://a.example/secret?q=1").as_deref(), Some("https://a.example/"), "путь и запрос никуда не уходят");
        assert_eq!(g("как пройти босса").as_deref(), Some("https://duckduckgo.com/"));
        assert_eq!((g("t"), g(""), g("vigil://localhost/home.html")), (None, None, None));
    }

    #[test]
    fn old_sessions_still_open() {
        let s: Session = serde_json::from_str(r#"{"tabs":[{"title":"a","url":"https://a.b"}],"active":0,"maximized":true,"outer":[1,2]}"#).unwrap();
        assert_eq!((s.tabs[0].space, s.spaces.len(), s.maximized), (0, 0, true));
    }

    #[test]
    fn desktop_programs_are_not_games() {
        assert!(!platform::is_game("Chrome.exe") && !platform::is_game("explorer.exe"));
        assert!(platform::is_game("cs2.exe") && platform::is_game("Brawlhalla.exe"));
    }

    #[test]
    fn base64() {
        assert_eq!(decode64("data:image/png;base64,0LTQsCE=").unwrap(), "да!".as_bytes());
        assert!(decode64("???").is_none());
    }
}
