//! То же, что в `app/care.rs`, но на языке Windows и WebView2.
use crate::app::UserEvent;
use crate::config::{write_atomic, Wipe};
use serde_json::{json, Value};
use std::path::Path;
use tao::event_loop::EventLoopProxy;
use tao::window::Window;
use wry::WebView;

/// Разрешения, о которых спрашивает Vigil.
pub const KINDS: [&str; 11] = ["camera", "microphone", "location", "notifications", "clipboard", "sensors", "files", "downloads", "fonts", "midi", "screens"];

pub use imp::{answer, restart, secure, tray, watch, wipe};

fn debt(dir: &Path) -> std::path::PathBuf {
    dir.join("wipe.due")
}

/// Записывает, что нужно стереть, если Vigil закроется не сам. `None` — всё стёрто.
pub fn owe(dir: &Path, w: Option<&Wipe>) {
    match w {
        Some(w) => {
            let _ = write_atomic(&debt(dir), &serde_json::to_vec(w).unwrap_or_default());
        }
        None => {
            let _ = std::fs::remove_file(debt(dir));
        }
    }
}

/// Прошлый раз очистка не закончилась: стираем файлы до запуска движка, пока их никто не держит.
/// Возвращает true, если нужно забыть и историю.
pub fn repay(dir: &Path) -> bool {
    let Some(w) = std::fs::read(debt(dir)).ok().and_then(|b| serde_json::from_slice::<Wipe>(&b).ok()) else { return false };
    let root = dir.join("profile").join("EBWebView");
    // Каждый профиль движка лежит в своей папке: Default и по одной на имя.
    let homes: Vec<_> = std::fs::read_dir(&root).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join("Preferences").exists()).collect();
    let mut list: Vec<&str> = vec![];
    if w.cookies {
        list.extend(["Network/Cookies", "Network/Cookies-journal", "Cookies", "Cookies-journal", "Local Storage", "Session Storage", "IndexedDB", "Service Worker", "File System", "WebStorage"]);
    }
    if w.cache {
        list.extend(["Cache", "Code Cache", "GPUCache", "DawnGraphiteCache", "DawnWebGPUCache"]);
    }
    for h in &homes {
        for x in &list {
            let p = h.join(x);
            let _ = if p.is_dir() { std::fs::remove_dir_all(&p) } else { std::fs::remove_file(&p) };
        }
    }
    if w.history {
        for f in ["history.json", "backup/history.json", "downloads.json", "backup/downloads.json", "days.json", "backup/days.json", "played.json", "backup/played.json", "pages.db", "pages.db-journal"] {
            let _ = std::fs::remove_file(dir.join(f));
        }
    }
    let _ = std::fs::remove_file(debt(dir));
    w.history
}

/// Зашифрованный DNS хранится там же, где его хранит сам Chromium: в общих настройках движка, до его запуска.
pub fn set_dns(dir: &Path, mode: &str, server: &str) {
    let p = dir.join("profile").join("EBWebView").join("Local State");
    let was = std::fs::read(&p).ok();
    // Файл есть, но не читается: портить чужое не будем.
    let mut v: Value = match &was {
        Some(b) => match serde_json::from_slice(b) {
            Ok(v) => v,
            Err(_) => return,
        },
        None if mode == "off" => return,
        None => json!({}),
    };
    let want = if mode == "off" { json!({"mode": "off", "templates": ""}) } else { json!({"mode": mode, "templates": server}) };
    if mode == "off" && v["dns_over_https"].is_null() || v["dns_over_https"] == want {
        return;
    }
    v["dns_over_https"] = want;
    let _ = write_atomic(&p, &serde_json::to_vec(&v).unwrap_or_default());
}

/// Адрес сервера годится: только https и без пробелов, иначе движок молча остался бы без шифрования.
pub fn dns_ok(u: &str) -> bool {
    u.strip_prefix("https://").is_some_and(|r| r.split('/').next().is_some_and(|h| h.contains('.') && h.len() > 3)) && !u.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"')
}

/// Из ответа движка оставляем только то, что показываем.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn certificate(v: &Value) -> Value {
    let s = &v["visibleSecurityState"];
    let c = &s["certificateSecurityState"];
    json!({
        "state": s["securityState"], "issues": s["securityStateIssueIds"],
        "protocol": c["protocol"], "cipher": c["cipher"], "subject": c["subjectName"], "issuer": c["issuer"],
        "from": c["validFrom"], "to": c["validTo"], "error": c["certificateNetworkError"],
        "weak": c["certificateHasWeakSignature"] == true || c["certificateHasSha1Signature"] == true || c["obsoleteSslProtocol"] == true,
    })
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    use tao::platform::windows::WindowExtWindows;
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::*;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Shell::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows_core::{Interface, PWSTR};
    use wry::WebViewExtWindows;

    type Waiting = (ICoreWebView2PermissionRequestedEventArgs, ICoreWebView2Deferral);
    thread_local! {
        /// Просьбы сайтов, на которые человек ещё не ответил.
        static ASKED: RefCell<HashMap<u32, Waiting>> = RefCell::default();
        static NEXT: std::cell::Cell<u32> = const { std::cell::Cell::new(1) };
        /// Вкладки, чьи сведения о соединении мы уже слушаем.
        static HEARD: RefCell<std::collections::HashSet<u32>> = RefCell::default();
    }

    fn kind(k: COREWEBVIEW2_PERMISSION_KIND) -> Option<&'static str> {
        Some(match k {
            COREWEBVIEW2_PERMISSION_KIND_CAMERA => "camera",
            COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "microphone",
            COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "location",
            COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "notifications",
            COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "clipboard",
            COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS => "sensors",
            COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE => "files",
            COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => "downloads",
            COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS => "fonts",
            COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES => "midi",
            COREWEBVIEW2_PERMISSION_KIND_WINDOW_MANAGEMENT => "screens",
            // Автовоспроизведение и неизвестное остаются за движком.
            _ => return None,
        })
    }

    /// Слушает просьбы сайта и падения. `tab` пуст у своих областей окна.
    pub fn watch(w: &WebView, tab: Option<u32>, proxy: &EventLoopProxy<UserEvent>) {
        let mut token = 0i64;
        let core = w.webview();
        // SAFETY: вызовы идут из потока окна, обработчики удерживает движок.
        unsafe {
            let p = proxy.clone();
            let _ = core.add_ProcessFailed(
                &ProcessFailedEventHandler::create(Box::new(move |core, args| {
                    let Some(a) = args else { return Ok(()) };
                    let mut k = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
                    a.ProcessFailedKind(&mut k)?;
                    let (mut code, mut why) = (0, COREWEBVIEW2_PROCESS_FAILED_REASON::default());
                    if let Ok(a) = a.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
                        let _ = a.ExitCode(&mut code);
                        let _ = a.Reason(&mut why);
                    }
                    let what = match k {
                        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => "engine",
                        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => "gone",
                        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => "hung",
                        // Видеокарту, звук и вложенные рамки движок поднимает сам.
                        _ => "",
                    };
                    if what != "hung" {
                        crate::log::note("движок", &format!("сбой процесса, вид {}, причина {}, код {code:#x}", k.0, why.0));
                    }
                    if let (None, "gone", Some(c)) = (tab, what, core) {
                        // Упала своя панель: без неё окном не управлять, поэтому она поднимается сразу.
                        let _ = c.Reload();
                    }
                    if what == "engine" || !what.is_empty() && tab.is_some() {
                        let _ = p.send_event(UserEvent::Broken(tab.unwrap_or(0), what));
                    }
                    Ok(())
                })),
                &mut token,
            );
            let Some(id) = tab else { return };
            // У вкладки новая область: прежняя подписка на сведения о соединении исчезла вместе со старой.
            HEARD.with(|h| h.borrow_mut().remove(&id));
            let p = proxy.clone();
            let _ = core.add_NavigationCompleted(
                &NavigationCompletedEventHandler::create(Box::new(move |core, args| {
                    let (Some(c), Some(a)) = (core, args) else { return Ok(()) };
                    let mut ok = windows_core::BOOL(0);
                    a.IsSuccess(&mut ok)?;
                    let mut s = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                    a.WebErrorStatus(&mut s)?;
                    if ok.as_bool() {
                        return Ok(());
                    }
                    // О сертификатах движок рассказывает сам: там есть подробности и осознанный обход.
                    let why = match s {
                        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => "offline",
                        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => "dns",
                        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => "timeout",
                        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT | COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE => "refused",
                        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET => "lost",
                        COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE | COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED => "bad",
                        _ => return Ok(()),
                    };
                    let mut u = PWSTR::null();
                    c.Source(&mut u)?;
                    let _ = p.send_event(UserEvent::Failed(id, take_pwstr(u), why));
                    Ok(())
                })),
                &mut token,
            );
            let p = proxy.clone();
            let _ = core.add_PermissionRequested(
                &PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                    let Some(a) = args else { return Ok(()) };
                    let mut k = COREWEBVIEW2_PERMISSION_KIND::default();
                    a.PermissionKind(&mut k)?;
                    let Some(kind) = kind(k) else { return Ok(()) };
                    let mut u = PWSTR::null();
                    a.Uri(&mut u)?;
                    // Ответы храним сами: иначе отозвать их из Vigil было бы нельзя.
                    if let Ok(a) = a.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
                        let _ = a.SetSavesInProfile(false);
                    }
                    let n = NEXT.with(|n| n.replace(n.get() + 1));
                    let d = a.GetDeferral()?;
                    ASKED.with(|m| m.borrow_mut().insert(n, (a, d)));
                    let _ = p.send_event(UserEvent::Plea { id: n, tab: id, url: take_pwstr(u), kind });
                    Ok(())
                })),
                &mut token,
            );
        }
    }

    /// `None` — ответа не будет, страница уже ушла.
    pub fn answer(id: u32, yes: Option<bool>) {
        let Some((a, d)) = ASKED.with(|m| m.borrow_mut().remove(&id)) else { return };
        // SAFETY: просьба жива, пока мы держим её отсрочку.
        unsafe {
            let _ = a.SetState(if yes == Some(true) { COREWEBVIEW2_PERMISSION_STATE_ALLOW } else { COREWEBVIEW2_PERMISSION_STATE_DENY });
            let _ = d.Complete();
        }
    }

    /// Спрашивает движок о сертификате открытой страницы. Ответ придёт событием.
    pub fn secure(w: &WebView, tab: u32, proxy: &EventLoopProxy<UserEvent>) {
        let core = w.webview();
        let none = || CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
        // SAFETY: вызовы идут из потока окна.
        unsafe {
            if HEARD.with(|h| h.borrow_mut().insert(tab)) {
                let p = proxy.clone();
                if let Ok(r) = core.GetDevToolsProtocolEventReceiver(&HSTRING::from("Security.visibleSecurityStateChanged")) {
                    let mut token = 0;
                    let _ = r.add_DevToolsProtocolEventReceived(
                        &DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, a| {
                            if let Some(a) = a {
                                let mut j = PWSTR::null();
                                a.ParameterObjectAsJson(&mut j)?;
                                if let Ok(v) = serde_json::from_str::<Value>(&take_pwstr(j)) {
                                    let _ = p.send_event(UserEvent::Secured(tab, certificate(&v)));
                                }
                            }
                            Ok(())
                        })),
                        &mut token,
                    );
                }
            }
            // Повторное включение заставляет движок сообщить состояние ещё раз.
            let _ = core.CallDevToolsProtocolMethod(&HSTRING::from("Security.disable"), &HSTRING::from("{}"), &none());
            let _ = core.CallDevToolsProtocolMethod(&HSTRING::from("Security.enable"), &HSTRING::from("{}"), &none());
        }
    }

    /// Стирает данные профиля и сообщает, когда закончит.
    pub fn wipe(w: &WebView, cookies: bool, cache: bool, done: Box<dyn FnOnce()>) -> bool {
        let mut kinds = COREWEBVIEW2_BROWSING_DATA_KINDS(0);
        if cookies {
            kinds.0 |= COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE.0;
        }
        if cache {
            kinds.0 |= COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE.0;
        }
        // SAFETY: вызов из потока окна.
        unsafe {
            let p = w.webview().cast::<ICoreWebView2_13>().and_then(|c| c.Profile()).and_then(|p| p.cast::<ICoreWebView2Profile2>());
            p.is_ok_and(|p| {
                p.ClearBrowsingData(kinds, &ClearBrowsingDataCompletedHandler::create(Box::new(move |_| {
                    done();
                    Ok(())
                })))
                .is_ok()
            })
        }
    }

    /// Запускает новую копию: она дождётся, пока эта закроется.
    pub fn restart() {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg("--after").arg(std::process::id().to_string()).spawn();
        }
    }

    // ---------- трей ----------

    const TRAY: u32 = WM_APP + 78;
    static PICKS: OnceLock<Mutex<EventLoopProxy<UserEvent>>> = OnceLock::new();
    static AGAIN: OnceLock<u32> = OnceLock::new();

    fn data(h: HWND) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 2, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: TRAY, ..Default::default() };
        // SAFETY: значок лежит в ресурсах этой же программы.
        d.hIcon = unsafe { GetModuleHandleW(None).ok().and_then(|m| LoadIconW(Some(m.into()), windows_core::PCWSTR(1 as *const u16)).ok()).unwrap_or_default() };
        for (a, b) in d.szTip.iter_mut().zip("Vigil".encode_utf16()) {
            *a = b;
        }
        d
    }

    pub fn tray(w: &Window, on: bool, proxy: &EventLoopProxy<UserEvent>) {
        PICKS.get_or_init(|| Mutex::new(proxy.clone()));
        let h = HWND(w.hwnd() as *mut _);
        // SAFETY: окно живо; повторная подписка с тем же номером лишь обновляет данные.
        unsafe {
            AGAIN.get_or_init(|| RegisterWindowMessageW(windows_core::w!("TaskbarCreated")));
            let _ = SetWindowSubclass(h, Some(proc), 2, on as usize);
            let _ = if on { Shell_NotifyIconW(NIM_ADD, &data(h)) } else { Shell_NotifyIconW(NIM_DELETE, &data(h)) };
        }
    }

    fn tell(s: &'static str) {
        if let Some(p) = PICKS.get().and_then(|p| p.lock().ok()) {
            let _ = p.send_event(UserEvent::Tray(s));
        }
    }

    unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, on: usize) -> LRESULT {
        // SAFETY: вызывается Windows в потоке окна, меню живёт до конца функции.
        unsafe {
            // Проводник перезапустился: значки программ он забыл.
            if on == 1 && AGAIN.get().is_some_and(|m| *m != 0 && *m == msg) {
                let _ = Shell_NotifyIconW(NIM_ADD, &data(h));
            }
            if msg == WM_DESTROY && on == 1 {
                let _ = Shell_NotifyIconW(NIM_DELETE, &data(h));
            }
            if msg != TRAY {
                return DefSubclassProc(h, msg, w, l);
            }
            match (l.0 & 0xffff) as u32 {
                WM_LBUTTONUP => tell("open"),
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    let Ok(m) = CreatePopupMenu() else { return LRESULT(0) };
                    use crate::tongue::t;
                    for (i, s) in [t("Открыть Vigil"), t("Приватная вкладка"), t("Закрыть Vigil")].into_iter().enumerate() {
                        let _ = AppendMenuW(m, MF_STRING, i + 1, &HSTRING::from(s));
                    }
                    let mut p = POINT::default();
                    let _ = GetCursorPos(&mut p);
                    // Иначе меню не закроется щелчком мимо него.
                    let _ = SetForegroundWindow(h);
                    let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, None, h, None);
                    let _ = DestroyMenu(m);
                    match r.0 {
                        1 => tell("open"),
                        2 => tell("private"),
                        3 => tell("quit"),
                        _ => {}
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
    }
}

/// Для разработки: просьбы и падения приходят от WebKitGTK.
#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use gtk::prelude::*;
    use webkit2gtk::{GeolocationPermissionRequest as Geo, NotificationPermissionRequest as Note, PermissionRequest, PermissionRequestExt, UserMediaPermissionRequest as Media, WebViewExt};
    use wry::WebViewExtUnix;

    thread_local! {
        static ASKED: RefCell<HashMap<u32, PermissionRequest>> = RefCell::default();
        static NEXT: Cell<u32> = const { Cell::new(1) };
    }

    pub fn watch(w: &WebView, tab: Option<u32>, proxy: &EventLoopProxy<UserEvent>) {
        let Some(id) = tab else { return };
        let v = w.webview();
        let p = proxy.clone();
        v.connect_web_process_terminated(move |_, _| {
            let _ = p.send_event(UserEvent::Broken(id, "gone"));
        });
        let p = proxy.clone();
        v.connect_is_web_process_responsive_notify(move |v| {
            let _ = p.send_event(UserEvent::Broken(id, if v.is_web_process_responsive() { "alive" } else { "hung" }));
        });
        let p = proxy.clone();
        v.connect_permission_request(move |v, r| {
            let kind = if r.is::<Geo>() {
                "location"
            } else if r.is::<Note>() {
                "notifications"
            } else if r.is::<Media>() {
                "camera"
            } else {
                return false;
            };
            let n = NEXT.with(|n| n.replace(n.get() + 1));
            ASKED.with(|m| m.borrow_mut().insert(n, r.clone()));
            let _ = p.send_event(UserEvent::Plea { id: n, tab: id, url: v.uri().map(|u| u.to_string()).unwrap_or_default(), kind });
            true
        });
    }
    pub fn answer(id: u32, yes: Option<bool>) {
        if let Some(r) = ASKED.with(|m| m.borrow_mut().remove(&id)) {
            if yes == Some(true) { r.allow() } else { r.deny() }
        }
    }
    pub fn secure(_: &WebView, tab: u32, proxy: &EventLoopProxy<UserEvent>) {
        if let Some(v) = std::env::var("VIGIL_TEST_CERT").ok().and_then(|f| std::fs::read(f).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
            let _ = proxy.send_event(UserEvent::Secured(tab, certificate(&v)));
        }
    }
    pub fn wipe(_: &WebView, _: bool, _: bool, done: Box<dyn FnOnce()>) -> bool {
        done();
        true
    }
    pub fn restart() {}
    pub fn tray(_: &Window, on: bool, _: &EventLoopProxy<UserEvent>) {
        eprintln!("трей: {on}");
    }
}

/// Разрешения и сбои страниц в macOS показывает и обрабатывает сам WebKit.
#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    pub fn watch(_: &WebView, _: Option<u32>, _: &EventLoopProxy<UserEvent>) {}
    pub fn answer(_: u32, _: Option<bool>) {}
    pub fn secure(_: &WebView, _: u32, _: &EventLoopProxy<UserEvent>) {}
    pub fn wipe(w: &WebView, cookies: bool, cache: bool, done: Box<dyn FnOnce()>) -> bool {
        crate::platform::erase(w, cookies, cache, done);
        true
    }
    pub fn restart() {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).arg("--after").arg(std::process::id().to_string()).spawn();
        }
    }
    pub fn tray(_: &Window, on: bool, proxy: &EventLoopProxy<UserEvent>) {
        crate::platform::tray(on, proxy);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("vigil-care-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn unfinished_cleaning_is_done_on_next_start() {
        let d = dir();
        let p = d.join("profile/EBWebView");
        for h in ["Default", "vigil-ui"] {
            for f in ["Preferences", "Network/Cookies", "Local Storage/x", "Cache/y", "Login Data"] {
                let f = p.join(h).join(f);
                std::fs::create_dir_all(f.parent().unwrap()).unwrap();
                std::fs::write(f, "1").unwrap();
            }
        }
        std::fs::create_dir_all(p.join("SafetyTips")).unwrap();
        std::fs::write(d.join("history.json"), "[]").unwrap();
        assert!(!repay(&d), "долга нет — ничего не трогаем");
        assert!(p.join("Default/Network/Cookies").exists());
        owe(&d, Some(&Wipe { history: false, cookies: true, cache: false }));
        assert!(!repay(&d));
        for h in ["Default", "vigil-ui"] {
            assert!(!p.join(h).join("Network/Cookies").exists() && !p.join(h).join("Local Storage").exists());
            assert!(p.join(h).join("Cache").exists() && p.join(h).join("Login Data").exists(), "пароли и кеш не просили");
        }
        assert!(d.join("history.json").exists());
        owe(&d, Some(&Wipe { history: true, cookies: false, cache: true }));
        assert!(repay(&d) && !d.join("history.json").exists() && !p.join("Default/Cache").exists());
        assert!(!repay(&d), "долг оплачен");
    }

    #[test]
    fn dns_choice_keeps_other_engine_settings() {
        let d = dir();
        let f = d.join("profile/EBWebView/Local State");
        set_dns(&d, "off", "");
        assert!(!f.exists());
        set_dns(&d, "secure", "https://dns.example/dns-query");
        let read = || serde_json::from_slice::<Value>(&std::fs::read(&f).unwrap()).unwrap();
        assert_eq!(read()["dns_over_https"], json!({"mode": "secure", "templates": "https://dns.example/dns-query"}));
        std::fs::write(&f, r#"{"os_crypt":{"key":"K"},"dns_over_https":{"mode":"secure","templates":"x"}}"#).unwrap();
        set_dns(&d, "off", "");
        assert_eq!((read()["os_crypt"]["key"].as_str(), read()["dns_over_https"]["mode"].as_str()), (Some("K"), Some("off")));
        std::fs::write(&f, "{битый").unwrap();
        set_dns(&d, "secure", "https://a.b/");
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "{битый");
    }

    #[test]
    fn dns_server_address() {
        for (a, ok) in [("https://dns.google/dns-query", true), ("https://1.1.1.1/dns-query{?dns}", true), ("http://dns.google/", false), ("dns.google", false), ("https://", false), ("https://a b.c/", false)] {
            assert_eq!(dns_ok(a), ok, "{a}");
        }
    }
}
