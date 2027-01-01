//! То, что в macOS делается иначе: меню и клавиши с ⌘, слои страниц, диалоги, очистка данных, память вкладок.
mod desk;
mod ext;
mod rules;
mod sound;
pub mod words;

pub use desk::{control_download, load_ended, load_started, tray};
pub use ext::page as site_page;
pub use rules::prepare as prepare_rules;
pub use sound::{capture, hears, recognize};

use super::Proc;
use crate::profiles::Running;
use crate::app::{Key, UserEvent};
use crate::keys;
use crate::shield::Shield;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObjectProtocol};
use objc2::{msg_send, sel, MainThreadMarker};
use objc2_app_kit::{NSAlert, NSBitmapImageFileType, NSBitmapImageRep, NSColor, NSEvent, NSEventMask, NSEventModifierFlags, NSImage, NSImageCompressionFactor, NSOpenPanel, NSRunningApplication, NSShadow, NSWindow, NSWindowOrderingMode, NSWorkspace};
use objc2_foundation::{ns_string, NSBundle, NSDate, NSDictionary, NSError, NSFileManager, NSLocale, NSNumber, NSSet, NSSize, NSString, NSURL};
use objc2_web_kit::{WKSnapshotConfiguration, WKWebViewConfiguration};
use std::cell::RefCell;
use std::process::{Command, Stdio};
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Once};
use std::time::{Duration, Instant};
use tao::event_loop::EventLoopProxy;
use tao::platform::macos::{WindowBuilderExtMacOS, WindowExtMacOS};
use tao::dpi::LogicalPosition;
use tao::window::{Window, WindowBuilder};
use wry::{WebView, WebViewExtMacOS};

/// Рисует ли движок белый лист под страницей без своего фона.
pub fn paper(v: &WebView, on: bool) {
    let w = v.webview();
    // SAFETY: тем же ключом пользуется wry, объект живой.
    unsafe {
        let _: () = msg_send![&*w, setValue: &*NSNumber::new_bool(on), forKey: ns_string!("drawsBackground")];
    }
}

/// После сбоя macOS спрашивает, открыть ли окна заново, и до ответа браузер стоит. Вкладки Vigil возвращает сам.
pub fn quiet_restart() {
    use objc2::ClassType;
    let d: Retained<NSDictionary<NSString, NSNumber>> = NSDictionary::from_slices(&[ns_string!("ApplePersistenceIgnoreState")], &[&*NSNumber::new_bool(true)]);
    // SAFETY: обычный вызов до создания окон, словарь подходящего вида.
    unsafe {
        let u: Retained<AnyObject> = msg_send![objc2::class!(NSUserDefaults), standardUserDefaults];
        let _: () = msg_send![&u, registerDefaults: &*d];
    }
    let _ = NSString::class();
}

/// Рамку рисует сам Vigil, а тень, скруглённые углы и изменение размера остаются системными.
pub fn frame(b: WindowBuilder) -> WindowBuilder {
    b.with_decorations(true).with_titlebar_transparent(true).with_title_hidden(true).with_titlebar_buttons_hidden(true).with_fullsize_content_view(true)
}

/// Главное и отдельные окна: кнопки слева настоящие, системные, со всем, что умеет зелёная.
pub fn main_frame(b: WindowBuilder) -> WindowBuilder {
    frame(b).with_titlebar_buttons_hidden(false)
}

/// Ставит кнопки окна по середине полосы. `middle` — расстояние от верхнего края окна.
pub fn lights(w: &Window, middle: f64) {
    if w.fullscreen().is_none() {
        // 2: на столько кнопки выше середины своей полосы в самой системе.
        w.set_traffic_light_inset(LogicalPosition::new(13.0, middle + 2.0));
    }
}

/// Сколько места слева занимают кнопки. Во весь экран система их прячет.
pub fn lights_width(w: &Window) -> f64 {
    if w.fullscreen().is_some() { 0.0 } else { 72.0 }
}

/// Код клавиши macOS в код Windows, на котором записаны сочетания. Он не зависит от раскладки: ⌘T работает и на русской.
fn vk(code: u16) -> Option<u32> {
    const LETTERS: [(u16, u8); 26] = [
        (0, b'A'), (11, b'B'), (8, b'C'), (2, b'D'), (14, b'E'), (3, b'F'), (5, b'G'), (4, b'H'), (34, b'I'), (38, b'J'), (40, b'K'), (37, b'L'), (46, b'M'),
        (45, b'N'), (31, b'O'), (35, b'P'), (12, b'Q'), (15, b'R'), (1, b'S'), (17, b'T'), (32, b'U'), (9, b'V'), (13, b'W'), (7, b'X'), (16, b'Y'), (6, b'Z'),
    ];
    const OTHER: [(u16, u32); 21] = [
        (29, 0x30), (18, 0x31), (19, 0x32), (20, 0x33), (21, 0x34), (23, 0x35), (22, 0x36), (26, 0x37), (28, 0x38), (25, 0x39),
        (24, 0xbb), (27, 0xbd), (69, 0x6b), (78, 0x6d), (82, 0x60), (48, 0x09), (53, 0x1b), (96, 0x74), (97, 0x75), (103, 0x7a), (111, 0x7b),
    ];
    LETTERS.iter().find(|x| x.0 == code).map(|x| x.1 as u32).or_else(|| OTHER.iter().find(|x| x.0 == code).map(|x| x.1))
}

/// Что значит нажатие в окне Vigil. ⌘ играет роль Ctrl, привычные для macOS сочетания добавлены отдельно.
pub fn pressed(code: u16, cmd: bool, ctrl: bool, shift: bool, alt: bool) -> Option<Key> {
    if cmd && !ctrl {
        match (code, shift, alt) {
            (43, false, false) => return Some(Key::Open("settings")),
            (33, false, false) => return Some(Key::Back),
            (30, false, false) => return Some(Key::Forward),
            (16, false, false) => return Some(Key::Open("history")),
            (34, false, true) => return Some(Key::DevTools),
            (4, false, false) => return None, // ⌘H прячет программу
            _ => {}
        }
        let k = vk(code)?;
        return keys::shortcut(k, true, shift, alt).or_else(|| keys::page_shortcut(k, true, shift, alt));
    }
    if cmd {
        return (code == 3 && !shift && !alt).then_some(Key::Fullscreen);
    }
    let k = vk(code)?;
    // Ctrl сам по себе нужен только для Ctrl+Tab: остальное в macOS правит текст.
    if ctrl && k != 0x09 {
        return None;
    }
    keys::shortcut(k, ctrl, shift, alt).or_else(|| (!ctrl).then(|| keys::page_shortcut(k, false, shift, alt)).flatten())
}

/// Первой всегда появляется верхняя панель главного окна: вместе с ней один раз ставятся меню и клавиши.
#[allow(clippy::too_many_arguments)]
pub fn attach(w: &WebView, tab: Option<u32>, _: Option<u32>, proxy: &EventLoopProxy<UserEvent>, _: &str, shield: &Arc<Shield>, _: &Arc<AtomicBool>) {
    static ONCE: Once = Once::new();
    if let Some(id) = tab {
        let v = w.webview();
        // SAFETY: вызов из потока окна. Окна без щелчка сайт больше не откроет, по щелчку всё работает.
        unsafe { v.configuration().preferences().setJavaScriptCanOpenWindowsAutomatically(false) };
        desk::catch_loads(&v);
        desk::follow(&v, id, proxy);
        rules::watch(&v, id, shield, proxy);
    }
    let main = w.ns_window();
    let proxy = proxy.clone();
    ONCE.call_once(move || {
        let Some(mtm) = MainThreadMarker::new() else { return };
        desk::menu(mtm, &proxy);
        let hear = RcBlock::new(move |e: NonNull<NSEvent>| -> *mut NSEvent {
            // SAFETY: система передаёт живое событие, вызов идёт в потоке окна.
            let ev = unsafe { e.as_ref() };
            let f = ev.modifierFlags();
            let has = |m| f.contains(m);
            let (cmd, ctrl) = (has(NSEventModifierFlags::Command), has(NSEventModifierFlags::Control));
            let (shift, alt) = (has(NSEventModifierFlags::Shift), has(NSEventModifierFlags::Option));
            let code = ev.keyCode();
            if (cmd, ctrl, shift, alt, code) == (true, false, false, false, 12) {
                let _ = proxy.send_event(UserEvent::Leave);
                return std::ptr::null_mut();
            }
            let Some(win) = ev.window(mtm) else { return e.as_ptr() };
            if (cmd, ctrl, shift, alt, code) == (true, false, false, false, 46) {
                win.miniaturize(None);
                return std::ptr::null_mut();
            }
            if win.windowNumber() != main.windowNumber() {
                // Отдельное окно закрывается само, а не вместе со вкладкой главного.
                if (cmd, ctrl, shift, alt, code) == (true, false, false, false, 13) {
                    win.performClose(None);
                    return std::ptr::null_mut();
                }
                return e.as_ptr();
            }
            match pressed(code, cmd, ctrl, shift, alt) {
                Some(k) => {
                    let _ = proxy.send_event(UserEvent::Key(k, None));
                    std::ptr::null_mut()
                }
                None => e.as_ptr(),
            }
        });
        // SAFETY: блок возвращает то же событие или пустоту, как и требуется. Слушатель живёт до выхода.
        if let Some(m) = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &hear) } {
            std::mem::forget(m);
        }
    });
}

pub fn adopt(w: &WebView, to: &Window) {
    let _ = w.reparent(to.ns_window() as *mut NSWindow);
}

pub fn raise(w: &WebView) {
    let v = w.webview();
    // SAFETY: вызов из потока окна. Повторное добавление переносит слой наверх, не пересоздавая страницу.
    unsafe {
        if let Some(p) = v.superview() {
            p.addSubview_positioned_relativeTo(&v, NSWindowOrderingMode::Above, None);
        }
    }
}

pub fn alert(text: &str, ask: bool) -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return false };
    let a = NSAlert::new(mtm);
    a.setMessageText(ns_string!("Vigil"));
    a.setInformativeText(&NSString::from_str(text));
    if ask {
        a.addButtonWithTitle(&NSString::from_str(crate::tongue::t("Да")));
        a.addButtonWithTitle(&NSString::from_str(crate::tongue::t("Нет")));
    }
    a.runModal() == 1000
}

pub fn confirm(_: &Window, text: &str) -> bool {
    alert(text, true)
}

fn quietly(c: &mut Command) {
    let _ = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|mut p| std::thread::spawn(move || p.wait()));
}

pub fn open_file(path: &str, folder: bool) {
    let mut c = Command::new("/usr/bin/open");
    if folder {
        c.arg("-R");
    }
    quietly(c.arg("--").arg(path));
}

pub fn toast(_: &Window, title: &str, text: &str, _: &EventLoopProxy<UserEvent>) {
    // Текст уходит отдельными значениями, а не внутри команды: новости и страницы не могут в неё ничего дописать.
    const SCRIPT: &str = "on run a\ndisplay notification (item 2 of a) with title (item 1 of a)\nend run";
    quietly(Command::new("/usr/bin/osascript").args(["-e", SCRIPT, "--", title, text]));
}

/// Стирает данные сайтов и сообщает, когда закончит.
pub fn erase(w: &WebView, cookies: bool, cache: bool, done: Box<dyn FnOnce()>) {
    let mut kinds = vec![];
    if cookies {
        kinds.extend(["Cookies", "SessionStorage", "LocalStorage", "IndexedDBDatabases", "WebSQLDatabases", "ServiceWorkerRegistrations", "FileSystem"]);
    }
    if cache {
        kinds.extend(["DiskCache", "MemoryCache", "OfflineWebApplicationCache", "FetchCache"]);
    }
    let kinds: Vec<_> = kinds.iter().map(|k| NSString::from_str(&format!("WKWebsiteDataType{k}"))).collect();
    let done = RefCell::new(Some(done));
    let end = RcBlock::new(move || {
        if let Some(f) = done.borrow_mut().take() {
            f();
        }
    });
    // SAFETY: вызов из потока окна, блок удерживает сам движок.
    unsafe {
        let store = w.webview().configuration().websiteDataStore();
        store.removeDataOfTypes_modifiedSince_completionHandler(&NSSet::from_retained_slice(&kinds), &NSDate::dateWithTimeIntervalSince1970(0.0), &end);
    }
}

pub fn clear_data(w: &WebView, cookies: bool, cache: bool, _: bool) {
    erase(w, cookies, cache, Box::new(|| ()));
}

/// Настройки для ещё одной своей страницы в том же процессе, что и `w`: иначе WebKit заводит на каждую панель отдельный, по 35–50 МБ.
/// Страниц сайтов это не касается, они остаются каждая в своём. Нет такого вызова в системе — всё работает по-старому.
pub fn kin(w: &WebView) -> Option<Retained<WKWebViewConfiguration>> {
    let v = w.webview();
    let c = unsafe { WKWebViewConfiguration::new(MainThreadMarker::new()?) };
    // SAFETY: наличие метода проверено, он принимает живую страницу; хранилище у обеих общее.
    unsafe {
        if !c.respondsToSelector(sel!(_setRelatedWebView:)) {
            return None;
        }
        let (old, new) = (v.configuration(), &c);
        // Без общего пула WebKit бросает исключение.
        let pool: Retained<AnyObject> = msg_send![&*old, processPool];
        let _: () = msg_send![&**new, setProcessPool: &*pool];
        c.setWebsiteDataStore(&old.websiteDataStore());
        let _: () = msg_send![&*c, _setRelatedWebView: &*v];
    }
    Some(c)
}

/// Процесс страницы. Нужного вызова нет среди открытых, поэтому сначала проверяем, что он есть.
pub fn pid(w: &WebView) -> u32 {
    let v = w.webview();
    // SAFETY: наличие метода проверено, он возвращает pid_t.
    unsafe {
        if !v.respondsToSelector(sel!(_webProcessIdentifier)) {
            return 0;
        }
        let n: i32 = msg_send![&*v, _webProcessIdentifier];
        n.max(0) as u32
    }
}

/// Процесс, который играет звук страниц: у WebKit он общий для всех вкладок.
pub fn sound_pid(w: &WebView) -> u32 {
    let v = w.webview();
    // SAFETY: наличие метода проверено, он возвращает pid_t.
    unsafe {
        if v.respondsToSelector(sel!(_gpuProcessIdentifier)) {
            let n: i32 = msg_send![&*v, _gpuProcessIdentifier];
            if n > 0 {
                return n as u32;
            }
        }
    }
    pid(w)
}

/// Страница с этим сайтом: блокировать ли на ней рекламу.
pub fn guard(w: &WebView, on: bool) {
    rules::guard(&w.webview(), on);
}

/// Соединение с сайтом до перехода на него. Через VPN или издалека одно только соединение занимает до секунды.
pub fn preconnect(w: &WebView, to: &str) {
    let v = w.webview();
    // SAFETY: наличие метода проверено, адрес передаётся как NSURL.
    unsafe {
        if v.respondsToSelector(sel!(_preconnectToServer:)) {
            if let Some(u) = NSURL::URLWithString(&NSString::from_str(to)) {
                let _: () = msg_send![&*v, _preconnectToServer: &*u];
            }
        }
    }
}

/// Меню и карточки: углы скругляет сама страница, а тень вокруг неё рисует система.
pub fn shade(w: &WebView) {
    let v = w.webview();
    v.setWantsLayer(true);
    let s = NSShadow::new();
    s.setShadowBlurRadius(22.0);
    s.setShadowOffset(NSSize::new(0.0, -8.0));
    s.setShadowColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(0.0, 0.0, 0.0, 0.45)));
    v.setShadow(Some(&s));
}

/// Снимок видимой страницы для превью вкладки: небольшой JPEG.
pub fn shoot(w: &WebView, tab: u32, proxy: &EventLoopProxy<UserEvent>) {
    let p = proxy.clone();
    let done = RcBlock::new(move |image: *mut NSImage, _: *mut NSError| {
        // SAFETY: движок передаёт живую картинку или пустой указатель.
        let Some(image) = (unsafe { image.as_ref() }) else { return };
        let jpeg = image.TIFFRepresentation().and_then(|t| NSBitmapImageRep::imageRepWithData(&t)).and_then(|r| {
            let few = NSDictionary::from_slices(&[unsafe { NSImageCompressionFactor }], &[NSNumber::numberWithDouble(0.6).as_ref() as &AnyObject]);
            // SAFETY: у JPEG есть такое свойство, и его значение число.
            unsafe { r.representationUsingType_properties(NSBitmapImageFileType::JPEG, &few) }
        });
        if let Some(j) = jpeg {
            let _ = p.send_event(UserEvent::Shot(tab, j.to_vec()));
        }
    });
    // SAFETY: вызов из потока окна, блок удерживает сам движок.
    unsafe {
        let c = WKSnapshotConfiguration::new(MainThreadMarker::new_unchecked());
        c.setSnapshotWidth(Some(&NSNumber::numberWithDouble(300.0)));
        c.setAfterScreenUpdates(false);
        w.webview().takeSnapshotWithConfiguration_completionHandler(Some(&c), &done);
    }
}

pub fn find(w: &WebView) {
    let words = ["Найти на странице", "Не нашлось", "Предыдущее", "Следующее", "Закрыть"].map(crate::tongue::t);
    let _ = w.focus();
    let _ = w.evaluate_script(&format!("{}({})", include_str!("../../ui/inject_find.js").trim_end(), serde_json::json!(words)));
}

pub fn devtools(w: &WebView) {
    let v = w.webview();
    // SAFETY: закрытые методы вызываются, только если они есть.
    unsafe {
        if v.respondsToSelector(sel!(setInspectable:)) {
            v.setInspectable(true);
        }
        let p = v.configuration().preferences();
        if p.respondsToSelector(sel!(_setDeveloperExtrasEnabled:)) {
            let _: () = msg_send![&*p, _setDeveloperExtrasEnabled: true];
        }
        if v.respondsToSelector(sel!(_inspector)) {
            let i: Option<Retained<AnyObject>> = msg_send![&*v, _inspector];
            if let Some(i) = i {
                let _: () = msg_send![&*i, show];
            }
        }
    }
}

pub fn extension(_: &WebView, ask: super::ExtAsk, done: super::ExtDone) {
    ext::extension(ask, done);
}

/// Окно выбора живёт в главном потоке, а зовут его из рабочего: тот ждёт ответа человека.
fn choose(title: &str, folder: bool, at: &str) -> Option<std::path::PathBuf> {
    dispatch2::run_on_main(|main| {
        let p = NSOpenPanel::openPanel(main);
        p.setMessage(Some(&NSString::from_str(title)));
        p.setCanChooseDirectories(folder);
        p.setCanChooseFiles(!folder);
        p.setAllowsMultipleSelection(false);
        if !at.is_empty() {
            p.setDirectoryURL(Some(&NSURL::fileURLWithPath(&NSString::from_str(at))));
        }
        if p.runModal() != 1 {
            return None;
        }
        Some(p.URLs().firstObject()?.path()?.to_string().into())
    })
}

pub fn pick_folder(title: &str) -> Option<String> {
    choose(title, true, "").map(|p| p.to_string_lossy().into_owned())
}

/// Игра в macOS — папка .app, а запущенной программой считается файл внутри неё.
pub fn pick_exe() -> Option<String> {
    let p = choose(crate::tongue::t("Выберите игру"), false, "/Applications")?;
    let inner = NSBundle::bundleWithPath(&NSString::from_str(&p.to_string_lossy())).and_then(|b| b.executablePath()).map(|e| e.to_string());
    Some(inner.unwrap_or_else(|| p.to_string_lossy().into_owned()))
}

fn ask(program: &str, args: &[&str]) -> String {
    Command::new(program).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

/// Когда включили компьютер, в секундах от 1970 года: «{ sec = 1767225600, usec = 0 } …».
pub fn booted() -> Option<u64> {
    ask("/usr/sbin/sysctl", &["-n", "kern.boottime"]).split("sec = ").nth(1)?.split(',').next()?.trim().parse().ok()
}

/// Сведения о компьютере для отчёта о проблеме.
pub fn machine() -> Vec<(String, String)> {
    let gb = ask("/usr/sbin/sysctl", &["-n", "hw.memsize"]).parse::<f64>().unwrap_or(0.0) / 1e9;
    vec![
        ("Система".into(), format!("macOS {} ({})", ask("/usr/bin/sw_vers", &["-productVersion"]), ask("/usr/bin/sw_vers", &["-buildVersion"]))),
        ("Процессор".into(), ask("/usr/sbin/sysctl", &["-n", "machdep.cpu.brand_string"])),
        ("Память, ГБ".into(), format!("{gb:.1}")),
    ]
}

pub fn pick_csv() -> Option<String> {
    let at = usual_folders().first().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    choose(crate::tongue::t("Выберите файл с паролями"), false, &at).map(|p| p.to_string_lossy().into_owned())
}

/// Папки, куда обычно сохраняют файлы. «Загрузки» первые.
pub fn usual_folders() -> Vec<std::path::PathBuf> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from).unwrap_or_default();
    ["Downloads", "Documents", "Desktop"].iter().map(|d| home.join(d)).collect()
}

/// Установленные браузеры: номер, как в переносе данных, и папка программы.
pub fn browsers() -> Vec<(String, String)> {
    const ALL: [(&str, &str); 10] = [
        ("chrome", "com.google.Chrome"), ("edge", "com.microsoft.edgemac"), ("яндекс-браузер", "ru.yandex.desktop.yandex-browser"), ("brave", "com.brave.Browser"), ("vivaldi", "com.vivaldi.Vivaldi"),
        ("opera", "com.operasoftware.Opera"), ("opera-gx", "com.operasoftware.OperaGX"), ("firefox", "org.mozilla.firefox"), ("chromium", "org.chromium.Chromium"), ("safari", "com.apple.Safari"),
    ];
    ALL.iter().filter_map(|(id, app)| Some((id.to_string(), NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(&NSString::from_str(app))?.path()?.to_string()))).collect()
}

pub fn run_browser(app: &str) -> Result<(), String> {
    quietly(Command::new("/usr/bin/open").arg("-a").arg(app));
    Ok(())
}

#[link(name = "LocalAuthentication", kind = "framework")]
extern "C" {}

/// Touch ID или пароль от Mac: убеждаемся, что пароль просит хозяин компьютера. Ok(false) — проверять нечем.
pub fn prove(_: &Window, why: &str, done: impl FnOnce(Result<bool, String>) + Send + 'static) {
    const OWNER: isize = 2; // LAPolicyDeviceOwnerAuthentication
    // SAFETY: имена и типы взяты из описания LAContext; ответ приходит один раз.
    unsafe {
        let c: Retained<AnyObject> = msg_send![objc2::class!(LAContext), new];
        let can: bool = msg_send![&*c, canEvaluatePolicy: OWNER, error: std::ptr::null_mut::<*mut NSError>()];
        if !can {
            return done(Ok(false));
        }
        // Пока окно с вопросом открыто, контекст должен жить.
        let (hold, done) = (c.clone(), std::cell::Cell::new(Some(done)));
        let reply = RcBlock::new(move |ok: objc2::runtime::Bool, _: *mut NSError| {
            let _ = &hold;
            if let Some(f) = done.take() {
                f(if ok.as_bool() { Ok(true) } else { Err("система не подтвердила, что это вы".into()) });
            }
        });
        let _: () = msg_send![&*c, evaluatePolicy: OWNER, localizedReason: &*NSString::from_str(why), reply: &*reply];
    }
}

fn running(a: &NSRunningApplication) -> Option<Running> {
    let path = a.executableURL()?.path()?.to_string();
    Some(Running { name: crate::profiles::file_name(&path).to_string(), path: Some(path) })
}

/// Игра — программа из раздела «Игры» или из библиотеки Steam, которая сейчас впереди.
pub fn game_running() -> Option<Running> {
    let a = NSWorkspace::sharedWorkspace().frontmostApplication()?;
    let r = running(&a)?;
    let steam = r.path.as_deref().is_some_and(|p| p.contains("/steamapps/common/"));
    let kind = || Some(NSBundle::bundleWithURL(&*a.bundleURL()?)?.objectForInfoDictionaryKey(ns_string!("LSApplicationCategoryType"))?.downcast_ref::<NSString>()?.to_string());
    (steam || kind().is_some_and(|k| k.contains("games"))).then_some(r)
}

pub fn processes(names: &[String]) -> Vec<Running> {
    NSWorkspace::sharedWorkspace().runningApplications().iter().filter_map(|a| running(&a)).filter(|r| names.contains(&r.name.to_lowercase())).collect()
}

pub fn steam_installed() -> bool {
    NSWorkspace::sharedWorkspace().URLForApplicationWithBundleIdentifier(ns_string!("com.valvesoftware.steam")).is_some()
}

pub fn open_steam(link: &str) -> Result<(), String> {
    if !steam_installed() {
        return Err("Клиент Steam не найден".into());
    }
    if !link.starts_with("steam://") {
        return Err("это не ссылка Steam".into());
    }
    quietly(Command::new("/usr/bin/open").arg(link));
    Ok(())
}

pub fn free_space(p: &std::path::Path) -> Option<u64> {
    // Папки моделей может ещё не быть: спрашиваем про ближайшую существующую.
    let p = p.ancestors().find(|p| p.exists())?;
    let a = NSFileManager::defaultManager().attributesOfFileSystemForPath_error(&NSString::from_str(&p.to_string_lossy())).ok()?;
    let n = a.objectForKey(ns_string!("NSFileSystemFreeSize"))?;
    Some(n.downcast_ref::<NSNumber>()?.as_u64())
}

pub fn speaks_russian() -> bool {
    let l = NSLocale::preferredLanguages().firstObject().map(|l| l.to_string()).unwrap_or_default();
    ["ru", "uk", "be", "kk"].iter().any(|x| l.starts_with(x))
}

/// macOS сама переспросит человека в своём окне.
pub fn register_browser() -> Result<(), String> {
    let app = NSBundle::mainBundle().bundleURL();
    if !app.path().is_some_and(|p| p.to_string().ends_with(".app")) {
        return Err("Vigil запущен не как программа .app".into());
    }
    let done = RcBlock::new(|_: *mut NSError| {});
    for s in ["http", "https"] {
        NSWorkspace::sharedWorkspace().setDefaultApplicationAtURL_toOpenURLsWithScheme_completionHandler(&app, &NSString::from_str(s), Some(&done));
    }
    Ok(())
}

pub fn audible(w: &WebView) -> bool {
    let v = w.webview();
    // SAFETY: наличие метода проверено, он возвращает BOOL.
    unsafe { v.respondsToSelector(sel!(_isPlayingAudio)) && msg_send![&*v, _isPlayingAudio] }
}

pub fn set_muted(w: &WebView, m: bool) {
    let v = w.webview();
    // SAFETY: наличие метода проверено, он принимает битовую маску: 1 — звук.
    unsafe {
        if v.respondsToSelector(sel!(_setPageMuted:)) {
            let _: () = msg_send![&*v, _setPageMuted: m as usize];
        }
    }
}

extern "C" {
    fn proc_pid_rusage(pid: i32, kind: i32, out: *mut u64) -> i32;
    fn mach_timebase_info(out: *mut [u32; 2]) -> i32;
    fn sysctlbyname(name: *const std::ffi::c_char, out: *mut i32, size: *mut usize, new: *const std::ffi::c_void, len: usize) -> i32;
    fn setpriority(which: i32, who: u32, nice: i32) -> i32;
}

/// Память и процессорное время по номерам процессов. Память считается как в «Мониторинге системы»:
/// общие библиотеки движка не прибавляются к каждой вкладке.
fn usage(pids: &[u32]) -> Vec<(u32, u64, u64)> {
    pids.iter().filter_map(|&p| spent(p).map(|(m, _, t)| (p, m, t))).collect()
}

/// Память сейчас, наибольшая за жизнь процесса и время в миллисекундах.
fn spent(pid: u32) -> Option<(u64, u64, u64)> {
    let (mut b, mut k) = ([0u64; 80], [1u32; 2]);
    // SAFETY: четвёртый вид сведений занимает меньше половины буфера.
    unsafe {
        if pid == 0 || proc_pid_rusage(pid as i32, 4, b.as_mut_ptr()) != 0 {
            return None;
        }
        mach_timebase_info(&mut k);
    }
    // Первые два слова — номер сборки, дальше по порядку: время, прерывания, память.
    let ms = (b[2] + b[3]) as u128 * k[0] as u128 / k[1].max(1) as u128 / 1_000_000;
    Some((b[9], b[30], ms as u64))
}

/// macOS сама говорит, когда памяти не хватает всем программам.
pub fn tight() -> bool {
    let (mut v, mut n) = (0i32, 4usize);
    // SAFETY: размер буфера передан верно.
    let r = unsafe { sysctlbyname(c"kern.memorystatus_vm_pressure_level".as_ptr(), &mut v, &mut n, std::ptr::null(), 0) };
    r == 0 && v >= 2
}

/// Модель уступает процессор игре и страницам.
pub fn yield_cpu(pid: u32) {
    // SAFETY: меняется только свой дочерний процесс.
    unsafe { setpriority(0, pid, 5) };
}

pub fn measure(views: &[(u32, &WebView)], _: &WebView, ai: Vec<u32>, proxy: &EventLoopProxy<UserEvent>) {
    let mut list: Vec<Proc> = vec![Proc { pid: std::process::id(), kind: "browser", ..Default::default() }];
    list.extend(ai.into_iter().map(|pid| Proc { pid, kind: "ai", ..Default::default() }));
    for (id, v) in views {
        let p = pid(v);
        match list.iter_mut().find(|x| x.pid == p) {
            _ if p == 0 => {}
            Some(x) => x.tabs.push(*id),
            None => list.push(Proc { pid: p, kind: "page", tabs: vec![*id], ..Default::default() }),
        }
    }
    let proxy = proxy.clone();
    std::thread::spawn(move || {
        let got = usage(&list.iter().map(|p| p.pid).collect::<Vec<_>>());
        list.retain_mut(|p| got.iter().find(|g| g.0 == p.pid).map(|g| (p.mem, p.cpu) = (g.1, g.2)).is_some());
        let _ = proxy.send_event(UserEvent::Measured(list));
    });
}

pub fn peak(pid: u32) -> u64 {
    spent(pid).map_or(0, |u| u.1.max(u.0))
}

/// Кадры для выезжающих панелей. Когда ничего не движется, поток спит и батарею не тратит.
pub struct Frames(Arc<AtomicBool>, std::thread::Thread);
impl Frames {
    pub fn new(proxy: EventLoopProxy<UserEvent>, waiting: Arc<AtomicBool>) -> Self {
        let on = Arc::new(AtomicBool::new(false));
        let go = on.clone();
        let t = std::thread::spawn(move || loop {
            if !go.load(Ordering::Acquire) {
                std::thread::park();
                continue;
            }
            std::thread::sleep(Duration::from_millis(8));
            if !waiting.swap(true, Ordering::AcqRel) && proxy.send_event(UserEvent::Frame).is_err() {
                return;
            }
        });
        Self(on, t.thread().clone())
    }
    pub fn run(&self, on: bool) {
        self.0.store(on, Ordering::Release);
        self.1.unpark();
    }
}

/// Вторую копию macOS не запускает сама, ждать нужно только прежнюю при перезапуске.
pub fn close_others(wait: Duration) -> bool {
    let Some(old) = std::env::args().nth(2).and_then(|p| p.parse::<u32>().ok()) else { return true };
    let end = Instant::now() + wait;
    while !usage(&[old]).is_empty() {
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_key_does_what_ctrl_does_in_windows() {
        let cmd = |c| pressed(c, true, false, false, false);
        assert!(matches!(cmd(17), Some(Key::NewTab)) && matches!(cmd(13), Some(Key::Close)) && matches!(cmd(37), Some(Key::Address)));
        assert!(matches!(cmd(15), Some(Key::Reload)) && matches!(cmd(18), Some(Key::Nth(0))) && matches!(cmd(24), Some(Key::Zoom(1))));
        assert!(matches!(pressed(17, true, false, true, false), Some(Key::Reopen)));
        assert!(matches!(pressed(48, false, true, false, false), Some(Key::Next)));
        assert!(matches!(pressed(17, false, false, false, true), Some(Key::Page)));
        // Копирование, вставка и простой набор остаются странице.
        for c in [8, 9, 7, 0, 6, 4] {
            assert!(cmd(c).is_none(), "{c}");
        }
        assert!(pressed(17, false, false, false, false).is_none() && pressed(0, false, true, false, false).is_none());
        assert!(pressed(123, false, false, false, true).is_none(), "⌥← двигает курсор по словам");
    }

    #[test]
    fn reads_memory_and_processor_time() {
        let me = std::process::id();
        let before = spent(me).unwrap();
        let (mut big, at) = (vec![1u8; 64 << 20], Instant::now());
        while at.elapsed() < Duration::from_millis(120) {
            big.iter_mut().step_by(4096).for_each(|x| *x = x.wrapping_mul(3));
        }
        let after = spent(me).unwrap();
        assert!(after.0 > before.0 + (48 << 20) && after.1 >= after.0 - (1 << 20), "{before:?} {after:?}");
        assert!((50..5000).contains(&(after.2 - before.2)), "{before:?} {after:?}");
        assert_eq!(usage(&[0, me]).len(), 1);
        std::hint::black_box(big);
    }
}
