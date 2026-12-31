//! Строка меню, значок в верхней панели и слежение за страницей: адрес, загрузки.
use crate::app::{Key, UserEvent};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Imp, Sel};
use objc2::{define_class, ffi, msg_send, sel, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSImage, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem};
use objc2_foundation::{NSArray, NSDictionary, NSHTTPCookie, NSKeyValueObservingOptions, NSObject, NSObjectNSKeyValueObserverRegistration, NSProgress, NSProgressReporting, NSString};
use objc2_web_kit::{WKDownload, WKWebView};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tao::event_loop::EventLoopProxy;

fn event(tag: isize) -> UserEvent {
    let k = match tag {
        1 => return UserEvent::Tray("open"),
        2 => return UserEvent::Tray("private"),
        3 => return UserEvent::Leave,
        4 => Key::NewTab,
        5 => Key::Private,
        6 => Key::Reopen,
        7 => Key::Close,
        8 => Key::Open("settings"),
        9 => Key::Find,
        10 => Key::Print,
        11 => Key::Reload,
        12 => Key::Fullscreen,
        13 => Key::Zoom(1),
        14 => Key::Zoom(-1),
        15 => Key::Zoom(0),
        16 => Key::DevTools,
        17 => Key::Open("history"),
        18 => Key::Open("downloads"),
        19 => Key::Open("bookmarks"),
        20 => Key::Back,
        21 => Key::Forward,
        22 => Key::Address,
        _ => Key::Tasks,
    };
    UserEvent::Key(k, None)
}

define_class!(
    // SAFETY: у NSObject нет требований к наследникам.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = EventLoopProxy<UserEvent>]
    struct Desk;

    impl Desk {
        #[unsafe(method(pick:))]
        fn pick(&self, from: &NSMenuItem) {
            let _ = self.ivars().send_event(event(from.tag()));
        }
    }
);

impl Desk {
    fn new(mtm: MainThreadMarker, p: EventLoopProxy<UserEvent>) -> Retained<Self> {
        let me = Self::alloc(mtm).set_ivars(p);
        // SAFETY: обычное создание NSObject.
        unsafe { msg_send![super(me), init] }
    }
}

const SHIFT: NSEventModifierFlags = NSEventModifierFlags::Shift;

struct Maker(MainThreadMarker, Retained<Desk>);
impl Maker {
    fn own(&self, title: &str, tag: isize, key: &str, more: NSEventModifierFlags) -> Retained<NSMenuItem> {
        let i = self.system(title, Some(sel!(pick:)), key);
        // SAFETY: получатель живёт до выхода из программы.
        unsafe { i.setTarget(Some(&self.1)) };
        i.setTag(tag);
        i.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | more);
        i
    }
    fn system(&self, title: &str, action: Option<Sel>, key: &str) -> Retained<NSMenuItem> {
        // SAFETY: команда стандартная или своя, её вид совпадает.
        unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(self.0), &NSString::from_str(crate::tongue::t(title)), action, &NSString::from_str(key)) }
    }
    fn menu(&self, title: &str, items: Vec<Retained<NSMenuItem>>) -> Retained<NSMenu> {
        let m = NSMenu::initWithTitle(NSMenu::alloc(self.0), &NSString::from_str(crate::tongue::t(title)));
        items.iter().for_each(|i| m.addItem(i));
        m
    }
    fn head(&self, title: &str, items: Vec<Retained<NSMenuItem>>) -> Retained<NSMenuItem> {
        let h = self.system(title, None, "");
        h.setSubmenu(Some(&self.menu(title, items)));
        h
    }
}

thread_local! {
    static MAKER: RefCell<Option<Maker>> = const { RefCell::new(None) };
    static TRAY: RefCell<Option<Retained<NSStatusItem>>> = const { RefCell::new(None) };
}

fn maker<T>(mtm: MainThreadMarker, p: &EventLoopProxy<UserEvent>, f: impl FnOnce(&Maker) -> T) -> T {
    MAKER.with(|m| f(m.borrow_mut().get_or_insert_with(|| Maker(mtm, Desk::new(mtm, p.clone())))))
}

pub fn menu(mtm: MainThreadMarker, proxy: &EventLoopProxy<UserEvent>) {
    let none = NSEventModifierFlags::empty();
    let line = || NSMenuItem::separatorItem(mtm);
    let bar = maker(mtm, proxy, |m| {
        let bar = NSMenu::new(mtm);
        for h in [
            m.head("Vigil", vec![
                m.own("Настройки", 8, ",", none), line(),
                m.system("Скрыть Vigil", Some(sel!(hide:)), "h"), m.system("Скрыть остальные", Some(sel!(hideOtherApplications:)), ""), line(),
                m.own("Закрыть Vigil", 3, "q", none),
            ]),
            m.head("Файл", vec![
                m.own("Новая вкладка", 4, "t", none), m.own("Приватная вкладка", 5, "n", SHIFT), m.own("Вернуть закрытую вкладку", 6, "t", SHIFT),
                m.own("Адресная строка", 22, "l", none), line(), m.own("Печать", 10, "p", none), m.own("Закрыть вкладку", 7, "w", none),
            ]),
            // Без этого меню ⌘C и ⌘V не доходят до страниц.
            m.head("Правка", vec![
                m.system("Отменить", Some(sel!(undo:)), "z"), m.system("Повторить", Some(sel!(redo:)), "Z"), line(),
                m.system("Вырезать", Some(sel!(cut:)), "x"), m.system("Скопировать", Some(sel!(copy:)), "c"), m.system("Вставить", Some(sel!(paste:)), "v"),
                m.system("Выделить всё", Some(sel!(selectAll:)), "a"), line(), m.own("Найти на странице", 9, "f", none),
            ]),
            m.head("Вид", vec![
                m.own("Назад", 20, "[", none), m.own("Вперёд", 21, "]", none), m.own("Обновить", 11, "r", none), line(),
                m.own("Крупнее", 13, "+", none), m.own("Мельче", 14, "-", none), m.own("Обычный размер", 15, "0", none), line(),
                m.own("Полный экран", 12, "f", NSEventModifierFlags::Control), m.own("Инструменты разработчика", 16, "i", NSEventModifierFlags::Option),
            ]),
            m.head("Окно", vec![
                m.system("Свернуть", Some(sel!(performMiniaturize:)), "m"), m.own("История", 17, "y", none), m.own("Загрузки", 18, "j", none),
                m.own("Закладки", 19, "o", SHIFT), m.own("Вкладки и память", 23, "", none),
            ]),
        ] {
            bar.addItem(&h);
        }
        bar
    });
    NSApplication::sharedApplication(mtm).setMainMenu(Some(&bar));
}

/// Значок в верхней панели: пока он есть, окно можно спрятать, а не закрывать программу.
pub fn tray(on: bool, proxy: &EventLoopProxy<UserEvent>) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let bar = NSStatusBar::systemStatusBar();
    if let Some(old) = TRAY.with(|t| t.borrow_mut().take()) {
        bar.removeStatusItem(&old);
    }
    if !on {
        return;
    }
    let i = bar.statusItemWithLength(-1.0);
    if let Some(b) = i.button(mtm) {
        let pic = NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str("flame.fill"), Some(&NSString::from_str("Vigil")));
        match &pic {
            Some(p) => b.setImage(Some(p)),
            None => b.setTitle(&NSString::from_str("V")),
        }
    }
    let none = NSEventModifierFlags::empty();
    let m = maker(mtm, proxy, |m| m.menu("Vigil", vec![m.own("Открыть Vigil", 1, "", none), m.own("Приватная вкладка", 2, "", none), m.own("Закрыть Vigil", 3, "", none)]));
    i.setMenu(Some(&m));
    TRAY.with(|t| *t.borrow_mut() = Some(i));
}

// ---------- адрес страницы ----------

struct Seen {
    tab: u32,
    proxy: EventLoopProxy<UserEvent>,
}

define_class!(
    // SAFETY: у NSObject нет требований к наследникам.
    #[unsafe(super(NSObject))]
    #[ivars = Seen]
    struct Eye;

    impl Eye {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn changed(&self, path: Option<&NSString>, of: Option<&AnyObject>, _: Option<&NSDictionary>, _: *mut std::ffi::c_void) {
            let (Some(path), Some(v)) = (path, of.and_then(|o| o.downcast_ref::<WKWebView>())) else { return };
            let me = self.ivars();
            // SAFETY: движок сообщает об изменениях в потоке окна.
            unsafe {
                // Во время загрузки адрес сообщит сама загрузка: он ещё может не открыться.
                if path.to_string() == "URL" && !v.isLoading() {
                    if let Some(u) = v.URL().and_then(|u| u.absoluteString()) {
                        let _ = me.proxy.send_event(UserEvent::Url(me.tab, u.to_string()));
                    }
                }
            }
            let _ = me.proxy.send_event(UserEvent::Refresh);
        }
    }
);

/// YouTube и Twitch меняют адрес без загрузки: узнаём об этом от движка.
pub fn follow(v: &WKWebView, tab: u32, proxy: &EventLoopProxy<UserEvent>) {
    let me = Eye::alloc().set_ivars(Seen { tab, proxy: proxy.clone() });
    // SAFETY: наблюдатель привязан к самой странице и живёт столько же.
    unsafe {
        let me: Retained<Eye> = msg_send![super(me), init];
        for k in ["URL", "canGoBack", "canGoForward"] {
            v.addObserver_forKeyPath_options_context(&me, &NSString::from_str(k), NSKeyValueObservingOptions::New, std::ptr::null_mut());
        }
        static KEY: u8 = 0;
        ffi::objc_setAssociatedObject(v as *const WKWebView as *mut AnyObject, &KEY as *const u8 as *const _, Retained::as_ptr(&me) as *mut AnyObject, ffi::OBJC_ASSOCIATION_RETAIN_NONATOMIC);
    }
}

// ---------- загрузки ----------

struct Load {
    id: u32,
    tab: u32,
    url: String,
    path: String,
    over: Arc<AtomicBool>,
    it: Option<Retained<WKDownload>>,
}

type Became = extern "C-unwind" fn(*mut AnyObject, Sel, *mut AnyObject, *mut AnyObject, *mut WKDownload);

thread_local! {
    static NEXT: Cell<u32> = const { Cell::new(1) };
    static FRESH: RefCell<Vec<Retained<WKDownload>>> = const { RefCell::new(vec![]) };
    static LOADS: RefCell<Vec<Load>> = const { RefCell::new(vec![]) };
    static OLD: Cell<[Option<Became>; 2]> = const { Cell::new([None; 2]) };
}

fn became(n: usize, a: *mut AnyObject, s: Sel, b: *mut AnyObject, c: *mut AnyObject, d: *mut WKDownload) {
    // SAFETY: WebKit передаёт живую загрузку.
    if let Some(d) = unsafe { Retained::retain(d) } {
        FRESH.with(|f| {
            let mut f = f.borrow_mut();
            f.push(d);
            let extra = f.len().saturating_sub(8);
            f.drain(..extra);
        });
    }
    if let Some(f) = OLD.get()[n] {
        f(a, s, b, c, d);
    }
}
extern "C-unwind" fn from_action(a: *mut AnyObject, s: Sel, b: *mut AnyObject, c: *mut AnyObject, d: *mut WKDownload) {
    became(0, a, s, b, c, d)
}
extern "C-unwind" fn from_response(a: *mut AnyObject, s: Sel, b: *mut AnyObject, c: *mut AnyObject, d: *mut WKDownload) {
    became(1, a, s, b, c, d)
}

/// wry не отдаёт саму загрузку, а без неё нет ни хода, ни отмены. Запоминаем её по пути к нему.
pub fn catch_loads(v: &WKWebView) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // SAFETY: вид обоих методов задан протоколом WKNavigationDelegate, прежние вызываются всегда.
        unsafe {
            let Some(d) = v.navigationDelegate() else { return };
            let o: &AnyObject = (*d).as_ref();
            let mut old = [None; 2];
            for (n, (s, f)) in [(sel!(webView:navigationAction:didBecomeDownload:), from_action as Became), (sel!(webView:navigationResponse:didBecomeDownload:), from_response as Became)].into_iter().enumerate() {
                if let Some(m) = o.class().instance_method(s) {
                    old[n] = Some(std::mem::transmute::<Imp, Became>(m.implementation()));
                    OLD.set(old);
                    m.set_implementation(std::mem::transmute::<Became, Imp>(f));
                }
            }
        }
    });
}

struct Shared(Retained<NSProgress>);
// SAFETY: NSProgress разрешено читать из любого потока.
unsafe impl Send for Shared {}

pub fn load_started(tab: u32, url: String, path: &mut PathBuf, proxy: &EventLoopProxy<UserEvent>) -> bool {
    let id = NEXT.replace(NEXT.get() + 1);
    let same = |d: &WKDownload| unsafe { d.originalRequest() }.and_then(|r| r.URL()).and_then(|u| u.absoluteString()).is_some_and(|u| u.to_string() == url);
    let it = FRESH.with(|f| {
        let mut f = f.borrow_mut();
        f.iter().rposition(|d| same(d)).map(|i| f.remove(i))
    });
    let over = Arc::new(AtomicBool::new(false));
    let path = path.to_string_lossy().into_owned();
    let told = move |url: &str, path: &str, got: u64, total: u64| UserEvent::Download { id, tab, url: url.into(), path: path.into(), got, total, state: "going" };
    let _ = proxy.send_event(told(&url, &path, 0, 0));
    if let Some(d) = &it {
        if take_over(id, tab, d, &url, &path, proxy) {
            return false;
        }
    }
    if let Some(d) = &it {
        let (p, stop, proxy, url, path) = (Shared(d.progress()), over.clone(), proxy.clone(), url.clone(), path.clone());
        std::thread::spawn(move || {
            let p = p;
            while !stop.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(400));
                let (got, total) = (p.0.completedUnitCount().max(0) as u64, p.0.totalUnitCount().max(0) as u64);
                if stop.load(Ordering::Relaxed) || proxy.send_event(told(&url, &path, got, total)).is_err() {
                    return;
                }
            }
        });
    }
    LOADS.with(|l| l.borrow_mut().push(Load { id, tab, url, path, over, it }));
    true
}

/// Действует лимит скорости: WebKit его не умеет, поэтому загрузку продолжает сам Vigil с теми же cookie.
fn take_over(id: u32, tab: u32, d: &WKDownload, url: &str, path: &str, proxy: &EventLoopProxy<UserEvent>) -> bool {
    // SAFETY: вызов из потока окна, загрузка жива.
    unsafe {
        let Some(r) = d.originalRequest() else { return false };
        let method = r.HTTPMethod().map_or(String::new(), |m| m.to_string());
        let (true, Some(view)) = (crate::fetch::wanted(url, &method), d.webView()) else { return false };
        let head = |n: &str| r.valueForHTTPHeaderField(&NSString::from_str(n)).map_or(String::new(), |v| v.to_string());
        let (agent, referer) = (head("User-Agent"), head("Referer"));
        let (url, path, proxy) = (url.to_string(), path.to_string(), proxy.clone());
        let size = d.progress().totalUnitCount().max(0) as u64;
        let got = RcBlock::new(move |list: std::ptr::NonNull<NSArray<NSHTTPCookie>>| {
            let cookies = list.as_ref().iter().map(|c| crate::fetch::Cookie { name: c.name().to_string(), value: c.value().to_string(), domain: c.domain().to_string(), path: c.path().to_string(), secure: c.isSecure() }).collect();
            let (u, p, proxy) = (url.clone(), path.clone(), proxy.clone());
            let order = crate::fetch::Order { url: url.clone(), path: PathBuf::from(&path), cookies, agent: agent.clone(), referer: referer.clone(), size };
            crate::fetch::start(id, order, move |got, total, state| {
                let _ = proxy.send_event(UserEvent::Download { id, tab, url: u.clone(), path: p.clone(), got, total, state });
            });
        });
        view.configuration().websiteDataStore().httpCookieStore().getAllCookies(&got);
        true
    }
}

fn end(l: Load, ok: bool, proxy: &EventLoopProxy<UserEvent>) {
    l.over.store(true, Ordering::Relaxed);
    let size = std::fs::metadata(&l.path).map_or(0, |m| m.len());
    let _ = proxy.send_event(UserEvent::Download { id: l.id, tab: l.tab, url: l.url, path: l.path, got: size, total: size, state: if ok { "done" } else { "canceled" } });
}

pub fn load_ended(url: &str, ok: bool, proxy: &EventLoopProxy<UserEvent>) {
    let l = LOADS.with(|l| {
        let mut l = l.borrow_mut();
        l.iter().position(|x| x.url == url).map(|i| l.remove(i))
    });
    if let Some(l) = l {
        end(l, ok, proxy);
    }
}

/// Паузы у загрузок WebKit нет, отмена есть.
pub fn control_download(id: u32, what: &str) {
    if crate::fetch::control(id, what) {
        return;
    }
    if what != "cancel" {
        return;
    }
    let d = LOADS.with(|l| l.borrow().iter().find(|x| x.id == id).and_then(|x| x.it.clone()));
    if let Some(d) = d {
        // SAFETY: вызов из потока окна. Об отмене движок сообщит как о неудаче.
        unsafe { d.cancel(None) };
    }
}
