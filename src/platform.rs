//! То, что умеет только WebView2 и Windows: горячие клавиши внутри страниц, заморозка вкладок, игровой режим.
#[cfg(target_os = "macos")]
mod mac;
use crate::app::UserEvent;
use crate::shield::Shield;
use std::sync::atomic::AtomicBool;
use crate::profiles::Running;
use std::sync::Arc;

/// Процесс движка: сколько занимает и каким вкладкам принадлежит.
#[derive(Clone, Debug, Default)]
pub struct Proc {
    pub pid: u32,
    /// browser | page | gpu | other
    pub kind: &'static str,
    pub tabs: Vec<u32>,
    pub mem: u64,
    /// Процессорное время с запуска, мс.
    pub cpu: u64,
}
use tao::event_loop::EventLoopProxy;
use tao::window::Window;
use wry::WebView;

/// Полноэкранный браузер, плеер или рабочий стол — не игра.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn is_game(exe: &str) -> bool {
    const NOT: [&str; 26] = [
        "explorer", "searchhost", "startmenuexperiencehost", "shellexperiencehost", "lockapp", "applicationframehost", "dwm",
        "chrome", "firefox", "msedge", "opera", "brave", "browser", "vivaldi", "vlc", "mpc-hc64", "mpv", "potplayermini64",
        "powerpnt", "obs64", "discord", "telegram", "spotify", "vigil", "msedgewebview2", "wallpaper64",
    ];
    let name = exe.to_lowercase();
    !NOT.contains(&name.trim_end_matches(".exe"))
}

/// Расширения профиля: номер, название, включено ли. Ответ приходит в поток окна.
pub type ExtDone = Box<dyn FnOnce(Result<Vec<(String, String, bool)>, String>)>;

pub enum ExtAsk {
    List,
    Add(std::path::PathBuf),
    Set(String, bool),
    Remove(String),
}

#[cfg(windows)]
mod imp {
    use super::*;
    use webview2_com::Microsoft::Web::WebView2::Win32::*;
    use webview2_com::*;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyState;
    use windows::Win32::UI::Shell::*;
    use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::*;
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::UI::Controls::Dialogs::*;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::sync::atomic::Ordering;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, WAIT_OBJECT_0};
    use windows::Win32::System::Registry::{RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW, HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, RRF_RT_REG_SZ};
    use std::sync::{Condvar, Mutex, OnceLock};
    use std::time::{Duration, Instant};
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Graphics::Dwm::DwmFlush;
    use windows_core::{Interface, BOOL};
    use wry::{MemoryUsageLevel, WebViewExtWindows};

    /// Один раз на поток: звук и голоса Windows работают через COM.
    pub fn init_com() {
        thread_local!(static INIT: () = {
            // SAFETY: парный CoUninitialize не нужен, поток держит COM до своего завершения.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
        });
        INIT.with(|_| ());
    }

    use crate::keys::{page_shortcut, shortcut};

    /// `keys` — вкладка отдельного окна или страницы, к которой относятся сочетания.
    pub fn attach(w: &WebView, tab: Option<u32>, keys: Option<u32>, proxy: &EventLoopProxy<UserEvent>, tracking: &str, shield: &Arc<Shield>, by_user: &Arc<AtomicBool>) {
        let mut token = 0i64;
        // SAFETY: вызовы идут из потока окна; WebView2 удерживает обработчики сам.
        unsafe {
            let p = proxy.clone();
            let _ = w.controller().add_AcceleratorKeyPressed(
                &AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                    let Some(args) = args else { return Ok(()) };
                    let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                    let mut vk = 0u32;
                    args.KeyEventKind(&mut kind)?;
                    args.VirtualKey(&mut vk)?;
                    if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
                        return Ok(());
                    }
                    let down = |k: i32| GetKeyState(k) < 0;
                    let (c, s, a) = (down(0x11), down(0x10), down(0x12));
                    let k = shortcut(vk, c, s, a).or_else(|| if tab.is_none() { page_shortcut(vk, c, s, a) } else { None });
                    if let Some(k) = k {
                        args.SetHandled(true)?;
                        let _ = p.send_event(UserEvent::Key(k, keys));
                    }
                    Ok(())
                })),
                &mut token,
            );
            let core = w.webview();
            if let Some(id) = tab {
                let p = proxy.clone();
                let _ = core.add_ContainsFullScreenElementChanged(
                    &ContainsFullScreenElementChangedEventHandler::create(Box::new(move |c, _| {
                        let mut on = BOOL(0);
                        if let Some(c) = c {
                            c.ContainsFullScreenElement(&mut on)?;
                        }
                        let _ = p.send_event(UserEvent::VideoFullscreen(id, on.as_bool()));
                        Ok(())
                    })),
                    &mut token,
                );
            }
            if let Some(id) = tab {
                let p = proxy.clone();
                let _ = core.add_SourceChanged(
                    &SourceChangedEventHandler::create(Box::new(move |c, _| {
                        if let Some(c) = c {
                            let mut u = windows_core::PWSTR::null();
                            c.Source(&mut u)?;
                            let _ = p.send_event(UserEvent::Url(id, take_pwstr(u)));
                        }
                        Ok(())
                    })),
                    &mut token,
                );
            }
            if let Ok(s) = core.Settings() {
                // Объектов программы мы страницам не даём, и пусть это останется невозможным.
                let _ = s.SetAreHostObjectsAllowed(false);
            }
            own_passwords(w);
            if let Some(id) = tab {
                basics(w, id, proxy, by_user, &mut token);
                guard(w, id, proxy.clone(), shield.clone(), &mut token);
            }
            let level = match tracking {
                "off" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
                "strict" => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
                _ => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
            };
            if let Ok(profile) = core.cast::<ICoreWebView2_13>().and_then(|c| c.Profile()) {
                if let Ok(p3) = profile.cast::<ICoreWebView2Profile3>() {
                    let _ = p3.SetPreferredTrackingPreventionLevel(level);
                }
            }
        }
    }

    /// Просыпается на каждый кадр монитора: 60, 144 или 240 раз в секунду.
    pub struct Frames(Arc<(Mutex<bool>, Condvar)>);

    impl Frames {
        pub fn new(proxy: EventLoopProxy<UserEvent>, waiting: Arc<AtomicBool>) -> Self {
            let s = Arc::new((Mutex::new(false), Condvar::new()));
            let me = s.clone();
            std::thread::spawn(move || loop {
                let mut on = me.0.lock().unwrap();
                while !*on {
                    on = me.1.wait(on).unwrap();
                }
                drop(on);
                let t = Instant::now();
                // SAFETY: функция без параметров ждёт следующий кадр DWM.
                let ok = unsafe { DwmFlush().is_ok() };
                if !ok || t.elapsed() < Duration::from_micros(500) {
                    std::thread::sleep(Duration::from_millis(4));
                }
                // Пока прошлый кадр не нарисован, новый не заказываем: очередь не копится.
                if !waiting.swap(true, Ordering::AcqRel) && proxy.send_event(UserEvent::Frame).is_err() {
                    return;
                }
            });
            Self(s)
        }
        pub fn run(&self, on: bool) {
            *self.0 .0.lock().unwrap() = on;
            self.0 .1.notify_one();
        }
    }

    /// Сдвигает область целиком, не трогая размер: страница при этом ничего не пересчитывает.
    pub fn shift(w: &WebView, x: i32, y: i32) {
        // SAFETY: hwnd принадлежит живому WebView.
        unsafe {
            let _ = SetWindowPos(w.hwnd(), None, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOCOPYBITS);
        }
    }

    /// После перемещения окна выпадающие списки должны знать новое место.
    pub fn moved(w: &WebView) {
        // SAFETY: контроллер живёт вместе с WebView.
        unsafe {
            let _ = w.controller().NotifyParentWindowPositionChanged();
        }
    }

    /// Внешний размер окна, без поправок на заголовок, которого у нас нет.
    pub fn resize(w: &Window, width: i32, height: i32) {
        // SAFETY: окно живо.
        unsafe {
            let _ = SetWindowPos(HWND(w.hwnd() as *mut _), None, 0, 0, width, height, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    /// Поднимает область над соседними.
    pub fn raise(w: &WebView) {
        // SAFETY: hwnd принадлежит живому WebView.
        unsafe {
            let _ = SetWindowPos(w.hwnd(), Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    /// Убирает системный заголовок, но оставляет настоящее окно Windows: тень, прилипание к краям,
    /// изменение размера и плавные разворачивание и сворачивание работают как у всех.
    pub fn own_frame(w: &Window) {
        frame(HWND(w.hwnd() as *mut _));
    }

    fn frame(h: HWND) {
        // SAFETY: вызывается из потока окна; обработчик не хранит состояния.
        unsafe {
            let _ = SetWindowSubclass(h, Some(frame_proc), 1, 0);
            let _ = SetWindowPos(h, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
    }

    unsafe extern "system" fn frame_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
        // SAFETY: для WM_NCCALCSIZE с w != 0 Windows передаёт NCCALCSIZE_PARAMS.
        unsafe {
            if msg == WM_HOTKEY {
                tell(UserEvent::Hotkey(w.0 as i32));
                return LRESULT(0);
            }
            if msg == LEAVE {
                tell(UserEvent::Leave);
                return LRESULT(0);
            }
            if msg == WM_EXITSIZEMOVE {
                tell(UserEvent::MoveEnded(h.0 as isize));
            }
            if msg == WM_DISPLAYCHANGE || msg == WM_DPICHANGED {
                tell(UserEvent::Screens);
            }
            if msg == TOAST {
                let e = (l.0 & 0xffff) as u32;
                // Щелчок, закрытие или истечение времени.
                if matches!(e, 0x0403..=0x0405) {
                    let _ = Shell_NotifyIconW(NIM_DELETE, &tray(h));
                }
                if e == 0x0405 {
                    if let Some(p) = CLICKS.get().and_then(|p| p.lock().ok()) {
                        let _ = p.send_event(UserEvent::ToastClicked);
                    }
                }
                return LRESULT(0);
            }
            let style = WINDOW_STYLE(GetWindowLongPtrW(h, GWL_STYLE) as u32);
            // В полноэкранном режиме заголовка нет и так.
            if msg != WM_NCCALCSIZE || w.0 == 0 || !style.contains(WS_CAPTION) {
                return DefSubclassProc(h, msg, w, l);
            }
            let p = l.0 as *mut NCCALCSIZE_PARAMS;
            let top = (*p).rgrc[0].top;
            let r = DefSubclassProc(h, msg, w, l);
            // Развёрнутое окно Windows выводит за край экрана на толщину рамки.
            let over = if IsZoomed(h).as_bool() {
                let dpi = GetDpiForWindow(h);
                GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
            } else {
                0
            };
            (*p).rgrc[0].top = top + over;
            r
        }
    }

    /// Пароли хранит сам Vigil, поэтому движок своих вопросов не задаёт. Что он запомнил раньше, он по-прежнему подставляет.
    fn own_passwords(w: &WebView) {
        // SAFETY: вызов из потока окна.
        unsafe {
            if let Ok(s) = w.webview().Settings().and_then(|s| s.cast::<ICoreWebView2Settings4>()) {
                let _ = s.SetIsPasswordAutosaveEnabled(false);
            }
        }
    }

    /// Windows Hello или PIN-код: убеждаемся, что пароль просит хозяин компьютера. Ok(false) — проверять нечем.
    pub fn prove(w: &Window, why: &str, done: impl FnOnce(std::result::Result<bool, String>) + Send + 'static) {
        use windows::Security::Credentials::UI::{UserConsentVerificationResult as R, UserConsentVerifier};
        use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
        let ask = || -> windows_core::Result<windows_future::IAsyncOperation<R>> {
            let f = windows_core::factory::<UserConsentVerifier, IUserConsentVerifierInterop>()?;
            // SAFETY: окно живо, вызов из его потока.
            unsafe { f.RequestVerificationForWindowAsync(HWND(w.hwnd() as *mut _), &HSTRING::from(why)) }
        };
        let op = ask();
        std::thread::spawn(move || {
            init_com();
            done(match op.and_then(|o| o.join()) {
                Ok(R::Verified) => Ok(true),
                Ok(R::DeviceNotPresent | R::NotConfiguredForUser | R::DisabledByPolicy) | Err(_) => Ok(false),
                Ok(R::DeviceBusy) => Err("Windows Hello сейчас занят. Попробуйте ещё раз".into()),
                Ok(_) => Err("Windows не подтвердила, что это вы".into()),
            })
        });
    }

    fn reg_text(root: HKEY, key: &str) -> Option<String> {
        let mut b = [0u16; 1024];
        let mut n = std::mem::size_of_val(&b) as u32;
        // SAFETY: размер буфера передан в байтах.
        let r = unsafe { RegGetValueW(root, &HSTRING::from(key), None, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as *mut _), Some(&mut n)) };
        r.is_ok().then(|| String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]))
    }

    /// Установленные браузеры: номер, как в переносе данных, и программа. Список ведёт сама Windows.
    pub fn browsers() -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = vec![];
        for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            for base in [r"SOFTWARE\Clients\StartMenuInternet", r"SOFTWARE\WOW6432Node\Clients\StartMenuInternet"] {
                let mut k = HKEY::default();
                // SAFETY: ключ закрывается ниже, буфер имени живёт до конца вызова.
                if unsafe { RegOpenKeyExW(root, &HSTRING::from(base), None, KEY_READ, &mut k) }.is_err() {
                    continue;
                }
                for i in 0..64 {
                    let (mut b, mut n) = ([0u16; 256], 256u32);
                    if unsafe { RegEnumKeyExW(k, i, Some(windows_core::PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) }.is_err() {
                        break;
                    }
                    let name = String::from_utf16_lossy(&b[..n as usize]);
                    let Some(cmd) = reg_text(root, &format!(r"{base}\{name}\shell\open\command")) else { continue };
                    let exe = match cmd.strip_prefix('"') {
                        Some(r) => r.split('"').next().unwrap_or("").to_string(),
                        None => cmd,
                    };
                    if let Some(id) = crate::import::browser_id(&exe).filter(|id| out.iter().all(|o| o.0 != *id) && std::path::Path::new(&exe).is_file()) {
                        out.push((id.into(), exe));
                    }
                }
                unsafe {
                    let _ = RegCloseKey(k);
                }
            }
        }
        out
    }

    pub fn run_browser(exe: &str) -> std::result::Result<(), String> {
        std::process::Command::new(exe).spawn().map(|_| ()).map_err(|_| "браузер не запустился. Откройте его сами".into())
    }

    /// Папки, куда обычно сохраняют файлы. «Загрузки» первые.
    pub fn usual_folders() -> Vec<std::path::PathBuf> {
        [FOLDERID_Downloads, FOLDERID_Documents, FOLDERID_Desktop]
            .iter()
            .filter_map(|id| {
                // SAFETY: строку выделяет Windows, освобождаем её сами.
                unsafe {
                    let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
                    let s = p.to_string().ok();
                    windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
                    s.map(Into::into)
                }
            })
            .collect()
    }

    thread_local! {
        /// Идущие загрузки: ими можно управлять, пока они не закончены.
        static LOADS: RefCell<HashMap<u32, ICoreWebView2DownloadOperation>> = RefCell::default();
        static NEXT: Cell<u32> = const { Cell::new(1) };
    }

    fn load_event(id: u32, tab: u32, op: &ICoreWebView2DownloadOperation) -> windows_core::Result<UserEvent> {
        // SAFETY: out-параметры живут до конца вызовов.
        unsafe {
            let (mut got, mut total) = (0i64, 0i64);
            op.BytesReceived(&mut got)?;
            op.TotalBytesToReceive(&mut total)?;
            let (mut u, mut p) = (windows_core::PWSTR::null(), windows_core::PWSTR::null());
            op.Uri(&mut u)?;
            op.ResultFilePath(&mut p)?;
            let mut s = COREWEBVIEW2_DOWNLOAD_STATE::default();
            op.State(&mut s)?;
            let mut why = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
            op.InterruptReason(&mut why)?;
            let state = match s {
                COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => "done",
                COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED if why == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED => "paused",
                COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED if why == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED => "canceled",
                COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED => "failed",
                _ => "going",
            };
            Ok(UserEvent::Download { id, tab, url: take_pwstr(u), path: take_pwstr(p), got: got.max(0) as u64, total: total.max(0) as u64, state })
        }
    }

    pub fn control_download(id: u32, what: &str) {
        if crate::fetch::control(id, what) {
            return;
        }
        let op = LOADS.with(|l| l.borrow().get(&id).cloned());
        // SAFETY: операция жива, пока лежит в списке.
        if let Some(op) = op {
            unsafe {
                let _ = match what {
                    "pause" => op.Pause(),
                    "resume" => op.Resume(),
                    _ => op.Cancel(),
                };
            }
        }
    }

    /// Действует лимит скорости: движок его не умеет, поэтому загрузку продолжает сам Vigil с теми же cookie.
    /// Способ запроса движок не сообщает. Если файл отдавали не по простому запросу, загрузка вернётся к движку.
    fn take_over(n: u32, tab: u32, args: &ICoreWebView2DownloadStartingEventArgs, op: &ICoreWebView2DownloadOperation, core: &ICoreWebView2, proxy: &EventLoopProxy<UserEvent>) -> windows_core::Result<bool> {
        // SAFETY: вызывается из обработчика в потоке окна, все объекты живы.
        unsafe {
            let (mut u, mut path, mut size) = (windows_core::PWSTR::null(), windows_core::PWSTR::null(), 0i64);
            op.Uri(&mut u)?;
            let url = take_pwstr(u);
            if !crate::fetch::wanted(&url, "GET") {
                return Ok(false);
            }
            args.ResultFilePath(&mut path)?;
            let path = take_pwstr(path);
            let _ = op.TotalBytesToReceive(&mut size);
            let mut page = windows_core::PWSTR::null();
            core.Source(&mut page)?;
            let referer = take_pwstr(page);
            let mut agent = windows_core::PWSTR::null();
            core.Settings()?.cast::<ICoreWebView2Settings2>()?.UserAgent(&mut agent)?;
            let agent = take_pwstr(agent);
            let jar = core.cast::<ICoreWebView2_2>()?.CookieManager()?;
            let (p, u) = (proxy.clone(), url.clone());
            let _ = p.send_event(UserEvent::Download { id: n, tab, url: url.clone(), path: path.clone(), got: 0, total: size.max(0) as u64, state: "going" });
            let done = GetCookiesCompletedHandler::create(Box::new(move |_, list| {
                let mut cookies = vec![];
                if let Some(l) = list {
                    let mut count = 0;
                    l.Count(&mut count)?;
                    for i in 0..count {
                        let c = l.GetValueAtIndex(i)?;
                        let text = |f: &dyn Fn(*mut windows_core::PWSTR) -> windows_core::Result<()>| {
                            let mut s = windows_core::PWSTR::null();
                            f(&mut s).map(|_| take_pwstr(s))
                        };
                        let mut secure = BOOL::default();
                        c.IsSecure(&mut secure)?;
                        cookies.push(crate::fetch::Cookie { name: text(&|s| c.Name(s))?, value: text(&|s| c.Value(s))?, domain: text(&|s| c.Domain(s))?, path: text(&|s| c.Path(s))?, secure: secure.as_bool() });
                    }
                }
                let (u2, p2, proxy) = (u.clone(), path.clone(), p.clone());
                let order = crate::fetch::Order { url: u.clone(), path: path.clone().into(), cookies, agent: agent.clone(), referer: referer.clone(), size: size.max(0) as u64 };
                crate::fetch::start(n, order, move |got, total, state| {
                    let _ = proxy.send_event(UserEvent::Download { id: n, tab, url: u2.clone(), path: p2.clone(), got, total, state });
                });
                Ok(())
            }));
            // Без адреса пришли бы cookie всех сайтов: перенаправление могло бы вести на соседний домен того же сайта.
            jar.GetCookies(windows_core::PCWSTR::null(), &done)?;
            args.SetCancel(true)?;
            Ok(true)
        }
    }

    /// Значок сайта, кнопки «назад» и «вперёд», масштаб, загрузки, всплывающие окна.
    unsafe fn basics(w: &WebView, id: u32, proxy: &EventLoopProxy<UserEvent>, by_user: &Arc<AtomicBool>, token: &mut i64) {
        // SAFETY: вызывается из потока окна, обработчики удерживает движок.
        unsafe {
            let core = w.webview();
            let p = proxy.clone();
            let _ = core.add_HistoryChanged(
                &HistoryChangedEventHandler::create(Box::new(move |_, _| {
                    let _ = p.send_event(UserEvent::Refresh);
                    Ok(())
                })),
                token,
            );
            let p = proxy.clone();
            let _ = w.controller().add_ZoomFactorChanged(
                &ZoomFactorChangedEventHandler::create(Box::new(move |c, _| {
                    let mut z = 1.0;
                    if let Some(c) = c {
                        c.ZoomFactor(&mut z)?;
                        let _ = p.send_event(UserEvent::Zoom(id, z));
                    }
                    Ok(())
                })),
                token,
            );
            if let Ok(c) = core.cast::<ICoreWebView2_18>() {
                let _ = c.add_LaunchingExternalUriScheme(
                    &LaunchingExternalUriSchemeEventHandler::create(Box::new(move |_, args| {
                        let Some(a) = args else { return Ok(()) };
                        let (mut u, mut yes) = (windows_core::PWSTR::null(), BOOL(0));
                        a.Uri(&mut u)?;
                        a.IsUserInitiated(&mut yes)?;
                        // Для остальных схем движок сам спросит человека, открывать ли программу.
                        if !crate::url::external_ok(&take_pwstr(u), yes.as_bool()) {
                            a.SetCancel(true)?;
                        }
                        Ok(())
                    })),
                    token,
                );
            }
            let flag = by_user.clone();
            // Регистрируется после обработчика wry, но выполняется раньше: тот откладывает решение сообщением.
            let _ = core.add_NewWindowRequested(
                &NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                    let mut yes = BOOL(1);
                    if let Some(a) = args {
                        a.IsUserInitiated(&mut yes)?;
                    }
                    flag.store(yes.as_bool(), Ordering::Release);
                    Ok(())
                })),
                token,
            );
            if let Ok(c) = core.cast::<ICoreWebView2_15>() {
                let p = proxy.clone();
                let _ = c.add_FaviconChanged(
                    &FaviconChangedEventHandler::create(Box::new(move |c, _| {
                        let Some(c) = c.and_then(|c| c.cast::<ICoreWebView2_15>().ok()) else { return Ok(()) };
                        let p = p.clone();
                        c.GetFavicon(
                            COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
                            &GetFaviconCompletedHandler::create(Box::new(move |_, s| {
                                let png = s.map(|s| read_all(s, 300_000)).unwrap_or_default();
                                let icon = if png.is_empty() { String::new() } else { format!("data:image/png;base64,{}", crate::encode64(&png)) };
                                let _ = p.send_event(UserEvent::Icon(id, icon));
                                Ok(())
                            })),
                        )
                    })),
                    token,
                );
            }
            if let Ok(c) = core.cast::<ICoreWebView2_4>() {
                let (p, core2) = (proxy.clone(), core.clone());
                let _ = c.add_DownloadStarting(
                    &DownloadStartingEventHandler::create(Box::new(move |_, args| {
                        let Some(args) = args else { return Ok(()) };
                        let op = args.DownloadOperation()?;
                        args.SetHandled(true)?; // показываем загрузки сами
                        let n = NEXT.with(|n| n.replace(n.get() + 1));
                        if take_over(n, id, &args, &op, &core2, &p).unwrap_or(false) {
                            return Ok(());
                        }
                        LOADS.with(|l| l.borrow_mut().insert(n, op.clone()));
                        let (p1, p2) = (p.clone(), p.clone());
                        let last = Cell::new(Instant::now());
                        let mut t = 0;
                        op.add_BytesReceivedChanged(
                            &BytesReceivedChangedEventHandler::create(Box::new(move |op, _| {
                                if let Some(op) = op.filter(|_| last.get().elapsed() > Duration::from_millis(250)) {
                                    last.set(Instant::now());
                                    let _ = p1.send_event(load_event(n, id, &op)?);
                                }
                                Ok(())
                            })),
                            &mut t,
                        )?;
                        op.add_StateChanged(
                            &StateChangedEventHandler::create(Box::new(move |op, _| {
                                if let Some(op) = op {
                                    let e = load_event(n, id, &op)?;
                                    if matches!(e, UserEvent::Download { state: "done" | "canceled", .. }) {
                                        LOADS.with(|l| l.borrow_mut().remove(&n));
                                    }
                                    let _ = p2.send_event(e);
                                }
                                Ok(())
                            })),
                            &mut t,
                        )?;
                        // Путь к файлу в операции появится позже, а в событии он уже есть.
                        let mut path = windows_core::PWSTR::null();
                        args.ResultFilePath(&mut path)?;
                        let mut e = load_event(n, id, &op)?;
                        if let UserEvent::Download { path: x, .. } = &mut e {
                            *x = take_pwstr(path);
                        }
                        let _ = p.send_event(e);
                        Ok(())
                    })),
                    token,
                );
            }
        }
    }

    fn read_all(s: windows::Win32::System::Com::IStream, most: usize) -> Vec<u8> {
        let (mut out, mut buf) = (vec![], [0u8; 4096]);
        while out.len() < most {
            let mut n = 0u32;
            // SAFETY: буфер и счётчик живут до конца вызова.
            let r = unsafe { s.Read(buf.as_mut_ptr() as *mut _, buf.len() as u32, Some(&mut n)) };
            if r.is_err() || n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n as usize]);
        }
        out
    }

    pub fn stop(w: &WebView) {
        // SAFETY: вызов из потока окна.
        unsafe {
            let _ = w.webview().Stop();
        }
    }

    pub fn devtools(w: &WebView) {
        // SAFETY: вызов из потока окна.
        unsafe {
            let _ = w.webview().OpenDevToolsWindow();
        }
    }

    /// Стандартное окошко поиска по странице.
    pub fn find(w: &WebView) {
        // SAFETY: вызов из потока окна.
        unsafe {
            let go = || -> windows_core::Result<()> {
                let o = w.environment().cast::<ICoreWebView2Environment15>()?.CreateFindOptions()?;
                o.SetSuppressDefaultFindDialog(false)?;
                w.webview().cast::<ICoreWebView2_28>()?.Find()?.Start(&o, &FindStartCompletedHandler::create(Box::new(|_| Ok(()))))
            };
            let _ = go();
        }
    }

    pub fn clear_data(w: &WebView, cookies: bool, cache: bool, passwords: bool) {
        let mut kinds = COREWEBVIEW2_BROWSING_DATA_KINDS(0);
        if cookies {
            kinds.0 |= COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_SITE.0;
        }
        if cache {
            kinds.0 |= COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE.0;
        }
        if passwords {
            kinds.0 |= COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE.0 | COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL.0;
        }
        // SAFETY: вызов из потока окна.
        unsafe {
            if let Ok(p) = w.webview().cast::<ICoreWebView2_13>().and_then(|c| c.Profile()).and_then(|p| p.cast::<ICoreWebView2Profile2>()) {
                let _ = p.ClearBrowsingData(kinds, &ClearBrowsingDataCompletedHandler::create(Box::new(|_| Ok(()))));
            }
        }
    }

    /// Открывает файл его программой или показывает в папке.
    pub fn open_file(path: &str, folder: bool) {
        let (file, args) = if folder { ("explorer.exe".to_string(), format!("/select,\"{path}\"")) } else { (path.to_string(), String::new()) };
        // SAFETY: строки живут до конца вызова.
        unsafe {
            ShellExecuteW(None, windows_core::w!("open"), &HSTRING::from(file), &HSTRING::from(args), None, SW_SHOWNORMAL);
        }
    }

    /// Сколько байт свободно на диске, где лежит папка.
    pub fn free_space(dir: &std::path::Path) -> Option<u64> {
        let mut free = 0u64;
        // SAFETY: указатель на свою переменную, строка живёт до конца вызова.
        unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(&HSTRING::from(dir.as_os_str()), Some(&mut free), None, None) }.ok()?;
        Some(free)
    }

    /// Просит открытые копии Vigil закрыться, как кнопкой окна, и ждёт. Нужно установщику: занятый файл не заменить.
    /// Работает и с прежними версиями, откуда бы они ни были запущены. true — ни одной не осталось.
    pub fn close_others(limit: std::time::Duration) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, WM_CLOSE};
        unsafe extern "system" fn ask(h: HWND, pids: LPARAM) -> windows_core::BOOL {
            // SAFETY: в pids лежит адрес вектора, который живёт дольше перебора.
            unsafe {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                if (*(pids.0 as *const Vec<u32>)).contains(&pid) {
                    // Окно могло быть спрятано в трей, поэтому эту просьбу получают и невидимые.
                    let _ = PostMessageW(Some(h), LEAVE, WPARAM(0), LPARAM(0));
                    if IsWindowVisible(h).as_bool() {
                        let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                }
            }
            true.into()
        }
        let me = std::process::id();
        let others = || -> Vec<u32> { running("vigil.exe").into_iter().filter(|p| *p != me).collect() };
        let end = std::time::Instant::now() + limit;
        let mut asked = std::time::Instant::now() - limit;
        loop {
            let pids = others();
            if pids.is_empty() {
                return true;
            }
            if std::time::Instant::now() >= end {
                return false;
            }
            // Свёрнутое окно могло ещё не открыться, поэтому просим не один раз.
            if asked.elapsed() > std::time::Duration::from_secs(4) {
                asked = std::time::Instant::now();
                // SAFETY: функция не сохраняет указатель.
                let _ = unsafe { EnumWindows(Some(ask), LPARAM(&pids as *const _ as isize)) };
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
    }

    fn running(name: &str) -> Vec<u32> {
        use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
        use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
        let session = |pid| {
            let mut s = 0;
            // SAFETY: указатель на свою переменную.
            unsafe { ProcessIdToSessionId(pid, &mut s) }.ok().map(|()| s)
        };
        let mine = session(std::process::id());
        let mut out = vec![];
        // SAFETY: снимок закрывается здесь же, размер записи задан.
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(snap, &mut e).is_ok();
            while more {
                let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
                if String::from_utf16_lossy(&e.szExeFile[..n]).eq_ignore_ascii_case(name) && session(e.th32ProcessID) == mine {
                    out.push(e.th32ProcessID);
                }
                more = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        out
    }

    /// Есть ли в Windows программа для ссылок такого вида.
    pub(super) fn handled(scheme: &str) -> bool {
        let mut n = 0u32;
        // SAFETY: запрашивается только размер значения, строка живёт до конца вызова.
        let r = unsafe {
            RegGetValueW(HKEY_CLASSES_ROOT, &HSTRING::from(format!("{scheme}\\shell\\open\\command")), None, RRF_RT_REG_SZ, None, None, Some(&mut n))
        };
        r.is_ok() && n > 2
    }

    pub fn steam_installed() -> bool {
        handled("steam")
    }

    /// Передаёт клиенту Steam готовую ссылку `steam://`.
    pub fn open_steam(link: &str) -> std::result::Result<(), String> {
        const NO: &str = "Клиент Steam не найден";
        if !link.starts_with("steam://nav/games/details/") || !steam_installed() {
            return Err(NO.into());
        }
        // SAFETY: строка живёт до конца вызова.
        let r = unsafe { ShellExecuteW(None, windows_core::w!("open"), &HSTRING::from(link), None, None, SW_SHOWNORMAL) };
        // Значения до 32 означают ошибку.
        if r.0 as usize > 32 { Ok(()) } else { Err("Windows не смогла запустить клиент Steam".into()) }
    }

    /// Версия WebView2Loader.dll рядом с программой. С версией самого движка она не связана.
    pub fn loader_version() -> String {
        use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO};
        let read = || -> Option<String> {
            let name = windows_core::w!("WebView2Loader.dll");
            // SAFETY: буфер нужного размера живёт дольше указателя на данные внутри него.
            unsafe {
                GetModuleHandleW(name).ok()?; // библиотека может быть и внутри exe
                let mut buf = vec![0u8; GetFileVersionInfoSizeW(name, None) as usize];
                GetFileVersionInfoW(name, None, buf.len() as u32, buf.as_mut_ptr() as *mut _).ok()?;
                let (mut p, mut n) = (std::ptr::null_mut(), 0);
                VerQueryValueW(buf.as_ptr() as *const _, windows_core::w!("\\"), &mut p, &mut n).ok().ok()?;
                let v = &*(p as *const VS_FIXEDFILEINFO);
                let (a, b) = (v.dwFileVersionMS, v.dwFileVersionLS);
                Some(format!("{}.{}.{}.{}", a >> 16, a & 0xffff, b >> 16, b & 0xffff))
            }
        };
        read().unwrap_or_default()
    }

    pub fn confirm(w: &Window, text: &str) -> bool {
        // SAFETY: строки живут до закрытия окна.
        unsafe { MessageBoxW(Some(HWND(w.hwnd() as *mut _)), &HSTRING::from(text), windows_core::w!("Vigil"), MB_YESNO | MB_ICONQUESTION) == IDYES }
    }

    fn names(dir: &std::path::Path) -> (HSTRING, std::path::PathBuf) {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        dir.hash(&mut h);
        (HSTRING::from(format!("Local\\Vigil-{:016x}", h.finish())), dir.join("open.txt"))
    }

    /// Вторая копия передаёт адрес первой и закрывается: иначе обе писали бы в одни и те же файлы.
    pub fn first_copy(dir: &std::path::Path, url: Option<&str>) -> bool {
        let (name, file) = names(dir);
        // SAFETY: событие намеренно живёт до конца процесса.
        unsafe {
            let Ok(e) = CreateEventW(None, false, false, &name) else { return true };
            if GetLastError() != ERROR_ALREADY_EXISTS {
                return true;
            }
            let _ = std::fs::write(file, url.unwrap_or(""));
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = SetEvent(e);
            false
        }
    }

    pub fn wait_copies(dir: &std::path::Path, proxy: EventLoopProxy<UserEvent>) {
        let (name, file) = names(dir);
        std::thread::spawn(move || {
            // SAFETY: своё имя события, дескриптор живёт до конца потока.
            unsafe {
                let Ok(e) = CreateEventW(None, false, false, &name) else { return };
                while WaitForSingleObject(e, INFINITE) == WAIT_OBJECT_0 {
                    let u = std::fs::read_to_string(&file).unwrap_or_default();
                    let _ = std::fs::remove_file(&file);
                    if proxy.send_event(UserEvent::External(u)).is_err() {
                        return;
                    }
                }
            }
        });
    }

    /// Записывает браузер в список Windows и открывает выбор основного. Само решение Windows оставляет человеку.
    pub fn register_browser() -> std::result::Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?.display().to_string();
        let app = r"Software\Clients\StartMenuInternet\Vigil";
        let caps = format!(r"{app}\Capabilities");
        let rows: [(String, &str, String); 11] = [
            (app.into(), "", "Vigil".into()),
            (format!(r"{app}\DefaultIcon"), "", format!("{exe},0")),
            (format!(r"{app}\shell\open\command"), "", format!("\"{exe}\"")),
            (caps.clone(), "ApplicationName", "Vigil".into()),
            (caps.clone(), "ApplicationDescription", "Браузер для игроков с голосовым переводчиком".into()),
            (format!(r"{caps}\URLAssociations"), "http", "VigilURL".into()),
            (format!(r"{caps}\URLAssociations"), "https", "VigilURL".into()),
            (r"Software\Classes\VigilURL".into(), "", "Vigil".into()),
            (r"Software\Classes\VigilURL".into(), "URL Protocol", String::new()),
            (r"Software\Classes\VigilURL\shell\open\command".into(), "", format!("\"{exe}\" \"%1\"")),
            (r"Software\RegisteredApplications".into(), "Vigil", caps.clone()),
        ];
        for (key, name, value) in rows {
            let wide: Vec<u16> = value.encode_utf16().chain([0]).collect();
            // SAFETY: длина передана в байтах вместе с завершающим нулём.
            let r = unsafe {
                RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name), REG_SZ.0, Some(wide.as_ptr() as *const _), (wide.len() * 2) as u32)
            };
            r.ok().map_err(|e| format!("Windows не дала записать настройки: {}", e.message()))?;
        }
        open_file("ms-settings:defaultapps?registeredAppUser=Vigil", false);
        Ok(())
    }

    /// Проверяет каждый запрос страницы и отвечает пустотой на рекламные.
    unsafe fn guard(w: &WebView, id: u32, proxy: EventLoopProxy<UserEvent>, shield: Arc<Shield>, token: &mut i64) {
        // SAFETY: вызывается из потока окна, все указатели живут до конца вызовов.
        unsafe {
            let core = w.webview();
            let env = w.environment();
            let all = windows_core::w!("*");
            // Новый способ видит и запросы из встроенных рамок других сайтов.
            let done = core.cast::<ICoreWebView2_22>().and_then(|c| {
                c.AddWebResourceRequestedFilterWithRequestSourceKinds(
                    all,
                    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL,
                    COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL,
                )
            });
            if done.is_err() {
                let _ = core.AddWebResourceRequestedFilter(all, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
            }
            let _ = core.add_WebResourceRequested(
                &WebResourceRequestedEventHandler::create(Box::new(move |c, args| {
                    let (Some(c), Some(args)) = (c, args) else { return Ok(()) };
                    let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
                    args.ResourceContext(&mut ctx)?;
                    let req = args.Request()?;
                    let mut u = windows_core::PWSTR::null();
                    req.Uri(&mut u)?;
                    let u = take_pwstr(u);
                    let mut kind = match ctx {
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "document",
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xhr",
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
                        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_CSP_VIOLATION_REPORT => "csp_report",
                        _ => "other",
                    };
                    if kind == "document" {
                        // Рамка внутри страницы тоже приходит как документ: отличаем по заголовку.
                        let mut v = windows_core::PWSTR::null();
                        let dest = req.Headers().and_then(|h| h.GetHeader(windows_core::w!("Sec-Fetch-Dest"), &mut v));
                        if dest.is_ok() && matches!(take_pwstr(v).as_str(), "iframe" | "frame") {
                            kind = "subdocument";
                        }
                    }
                    let mut page = windows_core::PWSTR::null();
                    c.Source(&mut page)?;
                    if shield.blocks(id, &u, &take_pwstr(page), kind) {
                        let none = env.CreateWebResourceResponse(None, 403, windows_core::w!("Blocked"), windows_core::w!(""))?;
                        args.SetResponse(&none)?;
                        if shield.announce() {
                            let _ = proxy.send_event(UserEvent::Blocked(id));
                        }
                    }
                    Ok(())
                })),
                token,
            );
        }
    }

    /// Собирает память и нагрузку процессов движка. Ответ приходит событием `Measured`.
    pub fn measure(views: &[(u32, &WebView)], any: &WebView, extra: Vec<u32>, proxy: &EventLoopProxy<UserEvent>) {
        // SAFETY: вызов из потока окна, обработчик выполняется в нём же.
        unsafe {
            let frames: Vec<(u32, u32)> = views
                .iter()
                .filter_map(|(id, v)| {
                    let mut f = 0;
                    v.webview().cast::<ICoreWebView2_20>().ok()?.FrameId(&mut f).ok()?;
                    Some((f, *id))
                })
                .collect();
            let Ok(env) = any.environment().cast::<ICoreWebView2Environment13>() else { return };
            let p = proxy.clone();
            let _ = env.GetProcessExtendedInfos(&GetProcessExtendedInfosCompletedHandler::create(Box::new(move |_, list| {
                let mut out: Vec<Proc> =
                    extra.iter().map(|pid| { let (mem, cpu) = usage(*pid); Proc { pid: *pid, kind: "ai", tabs: vec![], mem, cpu } }).collect();
                if let Some(list) = list {
                    let mut n = 0;
                    list.Count(&mut n)?;
                    for i in 0..n {
                        let x = list.GetValueAtIndex(i)?;
                        let info = x.ProcessInfo()?;
                        let (mut pid, mut kind) = (0i32, COREWEBVIEW2_PROCESS_KIND::default());
                        info.ProcessId(&mut pid)?;
                        info.Kind(&mut kind)?;
                        let mut tabs = vec![];
                        if let Ok(it) = x.AssociatedFrameInfos().and_then(|f| f.GetIterator()) {
                            loop {
                                let mut has = BOOL(0);
                                if it.HasCurrent(&mut has).is_err() || !has.as_bool() {
                                    break;
                                }
                                if let Some(root) = it.GetCurrent().ok().and_then(root_frame) {
                                    if let Some((_, id)) = frames.iter().find(|f| f.0 == root) {
                                        if !tabs.contains(id) {
                                            tabs.push(*id);
                                        }
                                    }
                                }
                                let mut more = BOOL(0);
                                if it.MoveNext(&mut more).is_err() || !more.as_bool() {
                                    break;
                                }
                            }
                        }
                        let kind = match kind {
                            COREWEBVIEW2_PROCESS_KIND_BROWSER => "browser",
                            COREWEBVIEW2_PROCESS_KIND_RENDERER => "page",
                            COREWEBVIEW2_PROCESS_KIND_GPU => "gpu",
                            _ => "other",
                        };
                        let (mem, cpu) = usage(pid as u32);
                        out.push(Proc { pid: pid as u32, kind, tabs, mem, cpu });
                    }
                }
                let _ = p.send_event(UserEvent::Measured(out));
                Ok(())
            })));
        }
    }

    /// Номер главной рамки, внутри которой лежит эта.
    fn root_frame(f: ICoreWebView2FrameInfo) -> Option<u32> {
        let mut f = f.cast::<ICoreWebView2FrameInfo2>().ok()?;
        // SAFETY: обычные вызовы COM по действительным указателям.
        unsafe {
            for _ in 0..12 {
                match f.ParentFrameInfo().and_then(|p| p.cast::<ICoreWebView2FrameInfo2>()) {
                    Ok(p) => f = p,
                    Err(_) => break,
                }
            }
            let mut id = 0;
            f.FrameId(&mut id).ok()?;
            Some(id)
        }
    }

    fn open_process(pid: u32) -> Option<HANDLE> {
        // SAFETY: дескриптор закрывает вызывающий.
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok() }
    }

    /// Собственная память процесса (байты) и процессорное время (мс).
    fn usage(pid: u32) -> (u64, u64) {
        let Some(h) = open_process(pid) else { return (0, 0) };
        // SAFETY: структуры нужного размера живут до конца вызовов.
        unsafe {
            let mut m = PROCESS_MEMORY_COUNTERS { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
            let ok = K32GetProcessMemoryInfo(h, &mut m, m.cb).as_bool();
            let (mut a, mut b, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
            let t = GetProcessTimes(h, &mut a, &mut b, &mut k, &mut u);
            let _ = CloseHandle(h);
            let ms = |f: FILETIME| (((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64) / 10_000;
            (if ok { m.PagefileUsage as u64 } else { 0 }, if t.is_ok() { ms(k) + ms(u) } else { 0 })
        }
    }

    pub fn thaw(w: &WebView) {
        // SAFETY: как выше.
        unsafe {
            if let Ok(c) = w.webview().cast::<ICoreWebView2_3>() {
                let _ = c.Resume();
            }
        }
    }

    /// Переносит страницу в другое окно вместе с играющим видео.
    pub fn adopt(w: &WebView, to: &Window) {
        let _ = w.reparent(to.hwnd() as isize);
    }

    const TOAST: u32 = WM_APP + 77;
    /// Просьба установщика закрыться совсем, даже если крестик прячет окно в трей.
    const LEAVE: u32 = WM_APP + 79;
    static CLICKS: OnceLock<Mutex<EventLoopProxy<UserEvent>>> = OnceLock::new();

    fn tray(h: HWND) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, ..Default::default() }
    }

    /// Обычное уведомление Windows. Значок в трее живёт, только пока оно видно.
    pub fn toast(w: &Window, title: &str, text: &str, proxy: &EventLoopProxy<UserEvent>) {
        CLICKS.get_or_init(|| Mutex::new(proxy.clone()));
        fn put(to: &mut [u16], s: &str) {
            let n = to.len() - 1;
            for (a, b) in to[..n].iter_mut().zip(s.encode_utf16()) {
                *a = b;
            }
        }
        // SAFETY: структура заполнена, окно живо.
        unsafe {
            let mut d = tray(HWND(w.hwnd() as *mut _));
            d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_INFO | NIF_TIP;
            d.uCallbackMessage = TOAST;
            d.hIcon = GetModuleHandleW(None).ok().and_then(|m| LoadIconW(Some(m.into()), windows_core::PCWSTR(1 as *const u16)).ok()).unwrap_or_default();
            d.dwInfoFlags = NIIF_USER;
            put(&mut d.szTip, "Vigil");
            put(&mut d.szInfoTitle, title);
            put(&mut d.szInfo, text);
            if !Shell_NotifyIconW(NIM_ADD, &d).as_bool() {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
            }
        }
    }

    pub fn pid(w: &WebView) -> u32 {
        let mut id = 0;
        // SAFETY: out-параметр живёт до конца вызова.
        unsafe {
            let _ = w.webview().BrowserProcessId(&mut id);
        }
        id
    }

    pub fn audible(w: &WebView) -> bool {
        let mut on = BOOL(0);
        // SAFETY: как выше.
        unsafe {
            if let Ok(c) = w.webview().cast::<ICoreWebView2_8>() {
                let _ = c.IsDocumentPlayingAudio(&mut on);
            }
        }
        on.as_bool()
    }

    /// Снимок видимой страницы для превью вкладки.
    pub fn shoot(w: &WebView, tab: u32, proxy: &EventLoopProxy<UserEvent>) {
        let p = proxy.clone();
        // SAFETY: поток в памяти держат и движок, и обработчик, который его потом читает.
        unsafe {
            let Some(s) = SHCreateMemStream(None) else { return };
            let out = s.clone();
            let _ = w.webview().CapturePreview(
                COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG,
                &s,
                &CapturePreviewCompletedHandler::create(Box::new(move |r| {
                    if r.is_ok() && out.Seek(0, windows::Win32::System::Com::STREAM_SEEK_SET, None).is_ok() {
                        let _ = p.send_event(UserEvent::Shot(tab, read_all(out, 4_000_000)));
                    }
                    Ok(())
                })),
            );
        }
    }

    pub fn set_muted(w: &WebView, m: bool) {
        // SAFETY: как выше.
        unsafe {
            if let Ok(c) = w.webview().cast::<ICoreWebView2_8>() {
                let _ = c.SetIsMuted(m);
            }
        }
    }

    pub fn background(w: &WebView, yes: bool) {
        let _ = w.set_memory_usage_level(if yes { MemoryUsageLevel::Low } else { MemoryUsageLevel::Normal });
    }

    /// Останавливает скрипты и таймеры скрытой вкладки. При показе WebView2 будит её сам.
    pub fn freeze(w: &WebView) {
        // SAFETY: как выше.
        unsafe {
            if let Ok(c) = w.webview().cast::<ICoreWebView2_3>() {
                let _ = c.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(()))));
            }
        }
    }

    /// Программа на весь экран, если это игра. Возвращает имя её файла.
    pub fn game_running() -> Option<Running> {
        // SAFETY: функции без особых требований; буферы живут до конца вызова.
        unsafe {
            let s = SHQueryUserNotificationState().ok()?;
            if s != QUNS_RUNNING_D3D_FULL_SCREEN && s != QUNS_BUSY {
                return None;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
            if pid == 0 || pid == std::process::id() {
                return None;
            }
            let path = image_path(pid)?;
            let name = path.rsplit('\\').next()?.to_string();
            super::is_game(&name).then_some(Running { name, path: Some(path) })
        }
    }

    /// Полный путь программы. Защищённые игры его не отдают.
    fn image_path(pid: u32) -> Option<String> {
        let h = open_process(pid)?;
        let (mut buf, mut n) = ([0u16; 1024], 1024u32);
        // SAFETY: дескриптор свой, буфер живёт до конца вызова.
        unsafe {
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, windows_core::PWSTR(buf.as_mut_ptr()), &mut n);
            let _ = CloseHandle(h);
            ok.ok()?;
        }
        Some(String::from_utf16_lossy(&buf[..n as usize]))
    }

    /// Запущенные программы с такими именами файлов (строчными буквами).
    pub fn processes(names: &[String]) -> Vec<Running> {
        let mut out = vec![];
        // SAFETY: снимок закрывается здесь же, размер структуры указан.
        unsafe {
            let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
            let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(snap, &mut e).is_ok();
            while more {
                let len = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
                let name = String::from_utf16_lossy(&e.szExeFile[..len]);
                if names.contains(&name.to_lowercase()) {
                    out.push(Running { path: image_path(e.th32ProcessID), name });
                }
                more = Process32NextW(snap, &mut e).is_ok();
            }
            let _ = CloseHandle(snap);
        }
        out
    }

    /// Окно выбора файла игры. Вызывать не из потока окна.
    pub fn pick_exe() -> Option<String> {
        pick_file(crate::tongue::t("Игра"), "exe", crate::tongue::t("Выберите файл игры"))
    }

    pub fn pick_csv() -> Option<String> {
        pick_file(crate::tongue::t("Файл с паролями"), "csv", crate::tongue::t("Выберите файл с паролями"))
    }

    fn pick_file(kind: &str, ext: &str, title: &str) -> Option<String> {
        let mut buf = [0u16; 2048];
        let filter: Vec<u16> = format!("{kind} (*.{ext})\0*.{ext}\0\0").encode_utf16().collect();
        let title = HSTRING::from(title);
        let mut o = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            lpstrFilter: windows_core::PCWSTR(filter.as_ptr()),
            lpstrFile: windows_core::PWSTR(buf.as_mut_ptr()),
            nMaxFile: buf.len() as u32,
            lpstrTitle: windows_core::PCWSTR(title.as_ptr()),
            Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY,
            ..Default::default()
        };
        // SAFETY: все строки и буфер живут до закрытия окна.
        let ok = unsafe { GetOpenFileNameW(&mut o).as_bool() };
        let n = buf.iter().position(|c| *c == 0).unwrap_or(0);
        (ok && n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
    }

    /// Выбор папки. Вызывается в отдельном потоке: окно выбора ждёт человека.
    pub fn pick_folder(title: &str) -> Option<String> {
        use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
        // SAFETY: COM готовится и освобождается в этом же потоке, строку от Windows освобождаем сами.
        unsafe {
            let ready = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
            let ask = || -> windows_core::Result<String> {
                let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
                d.SetOptions(d.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR)?;
                d.SetTitle(&HSTRING::from(title))?;
                d.Show(Some(GetForegroundWindow()))?;
                let name = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
                let s = name.to_string().unwrap_or_default();
                CoTaskMemFree(Some(name.0 as *const _));
                Ok(s)
            };
            let r = ask().ok().filter(|s| !s.is_empty());
            if ready {
                CoUninitialize();
            }
            r
        }
    }

    fn ext_error(e: &windows_core::Error) -> String {
        match e.code().0 as u32 {
            0x8007_0032 => "движок запущен без поддержки расширений. Закройте все окна Vigil и откройте его снова".into(),
            0x8007_0002 => "движок не принял manifest.json: расширение несовместимо или повреждено".into(),
            0x8007_0005 => "движок не принимает файлы с именем на подчёркивание".into(),
            0x8000_4005 => "движок не принял расширение: его файлы повреждены или рассчитаны на другой браузер".into(),
            c => format!("ошибка движка {c:08X}"),
        }
    }

    unsafe fn ext_read(e: &ICoreWebView2BrowserExtension) -> windows_core::Result<(String, String, bool)> {
        let (mut id, mut name, mut on) = (windows_core::PWSTR::null(), windows_core::PWSTR::null(), BOOL(0));
        // SAFETY: out-параметры живут до конца вызовов.
        unsafe {
            e.Id(&mut id)?;
            e.Name(&mut name)?;
            e.IsEnabled(&mut on)?;
        }
        Ok((take_pwstr(id), take_pwstr(name), on.as_bool()))
    }

    /// Расширения того профиля, которому принадлежит страница. Ответ приходит всегда и ровно один раз.
    pub fn extension(w: &WebView, ask: ExtAsk, done: ExtDone) {
        use std::rc::Rc;
        let done = Rc::new(Cell::new(Some(done)));
        let tell = move |r| {
            if let Some(f) = done.take() {
                f(r);
            }
        };
        let old = "нужен Microsoft Edge WebView2 Runtime 120 или новее. Обновите Windows или установите WebView2 заново с сайта Microsoft";
        // SAFETY: вызовы идут из потока окна, обработчики движок держит сам.
        let r = unsafe {
            let Ok(p) = w.webview().cast::<ICoreWebView2_13>().and_then(|c| c.Profile()).and_then(|p| p.cast::<ICoreWebView2Profile7>()) else {
                return tell(Err(old.into()));
            };
            let t = tell.clone();
            match ask {
                ExtAsk::Add(path) => p.AddBrowserExtension(
                    &HSTRING::from(path.as_path()),
                    &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |code, ext| {
                        t(code.and_then(|()| ext.ok_or_else(|| windows_core::Error::from(windows::Win32::Foundation::E_FAIL)).and_then(|e| ext_read(&e))).map(|e| vec![e]).map_err(|e| ext_error(&e)));
                        Ok(())
                    })),
                ),
                ask => p.GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |code, list| {
                    let all = code.and_then(|()| {
                        let (mut n, mut out) = (0u32, vec![]);
                        if let Some(list) = &list {
                            list.Count(&mut n)?;
                            for i in 0..n {
                                let e = list.GetValueAtIndex(i)?;
                                out.push((ext_read(&e)?, e));
                            }
                        }
                        Ok(out)
                    });
                    let all = match all {
                        Ok(a) => a,
                        Err(e) => {
                            t(Err(ext_error(&e)));
                            return Ok(());
                        }
                    };
                    let find = |id: &str| all.iter().find(|e| e.0 .0 == id).map(|e| e.1.clone());
                    let t2 = t.clone();
                    let said = move |code: windows_core::Result<()>| {
                        t2(code.map(|()| vec![]).map_err(|e| ext_error(&e)));
                        Ok(())
                    };
                    let r = match &ask {
                        ExtAsk::Set(id, on) => match find(id) {
                            Some(e) => e.Enable(*on, &BrowserExtensionEnableCompletedHandler::create(Box::new(said))),
                            None => {
                                t(Err("движок не нашёл это расширение. Удалите его и установите заново".into()));
                                Ok(())
                            }
                        },
                        ExtAsk::Remove(id) => match find(id) {
                            Some(e) => e.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(said))),
                            // Уже снято самим движком: удалять нечего.
                            None => {
                                t(Ok(vec![]));
                                Ok(())
                            }
                        },
                        _ => {
                            t(Ok(all.into_iter().map(|e| e.0).collect()));
                            Ok(())
                        }
                    };
                    if let Err(e) = r {
                        t(Err(ext_error(&e)));
                    }
                    Ok(())
                }))),
            }
        };
        if let Err(e) = r {
            tell(Err(ext_error(&e)));
        }
    }

    // ---------- оверлей и второй монитор ----------

    static EARS: OnceLock<Mutex<EventLoopProxy<UserEvent>>> = OnceLock::new();

    /// Кому рассказывать о горячих клавишах и мониторах.
    pub fn hear(proxy: &EventLoopProxy<UserEvent>) {
        EARS.get_or_init(|| Mutex::new(proxy.clone()));
    }

    fn tell(e: UserEvent) {
        if let Some(p) = EARS.get().and_then(|p| p.lock().ok()) {
            let _ = p.send_event(e);
        }
    }

    fn hwnd(w: &Window) -> HWND {
        HWND(w.hwnd() as *mut _)
    }

    /// Просмотр: мышь проходит сквозь окно к игре, фокус оно не берёт. Иначе обычная панель поверх остальных окон.
    /// Всё это свойства своего окна, в процесс игры Vigil не вмешивается.
    pub fn overlay(w: &Window, touch: bool, opacity: u8) {
        let h = hwnd(w);
        // SAFETY: окно живо и принадлежит этому потоку.
        unsafe {
            let mut ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32) | WS_EX_LAYERED | WS_EX_TOOLWINDOW;
            ex &= !WS_EX_APPWINDOW;
            for bit in [WS_EX_TRANSPARENT, WS_EX_NOACTIVATE] {
                if touch {
                    ex &= !bit;
                } else {
                    ex |= bit;
                }
            }
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex.0 as isize);
            let _ = SetLayeredWindowAttributes(h, windows::Win32::Foundation::COLORREF(0), (opacity.clamp(20, 100) as f32 * 2.55) as u8, LWA_ALPHA);
            let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
    }

    /// Показывает окно, не забирая фокус у игры.
    pub fn show_quiet(w: &Window, on: bool) {
        // SAFETY: как выше.
        unsafe {
            let _ = ShowWindow(hwnd(w), if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }

    /// Некоторые игры сами поднимаются поверх всех: возвращаем оверлей наверх, не трогая фокус.
    pub fn on_top(w: &Window) {
        // SAFETY: как выше.
        unsafe {
            let _ = SetWindowPos(hwnd(w), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    pub fn put(w: &Window, a: crate::screens::Area) {
        // SAFETY: как выше.
        unsafe {
            // Переезд на монитор с другим масштабом меняет размер окна, поэтому второй раз ставим уже там.
            for _ in 0..2 {
                let _ = SetWindowPos(hwnd(w), None, a.x, a.y, a.w, a.h, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
    }

    pub fn area(w: &Window) -> crate::screens::Area {
        let mut r = windows::Win32::Foundation::RECT::default();
        // SAFETY: out-параметр живёт до конца вызова.
        unsafe {
            let _ = GetWindowRect(hwnd(w), &mut r);
        }
        crate::screens::Area { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }
    }

    /// Какое окно сейчас впереди: туда вернётся фокус.
    pub fn front() -> isize {
        // SAFETY: функция без условий.
        unsafe { GetForegroundWindow().0 as isize }
    }

    pub fn bring(h: isize) -> bool {
        let h = HWND(h as *mut _);
        // SAFETY: несуществующее окно Windows отклонит.
        unsafe { IsWindow(Some(h)).as_bool() && SetForegroundWindow(h).as_bool() }
    }

    pub fn handle(w: &Window) -> isize {
        w.hwnd() as isize
    }

    pub fn escape_down() -> bool {
        // SAFETY: функция без условий.
        unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x1b) < 0 }
    }

    /// Русский ли язык у самой Windows.
    pub fn speaks_russian() -> bool {
        // SAFETY: функция без условий.
        unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() & 0x3ff == 0x19 }
    }

    /// Занимает сочетание для всей Windows. Ошибка означает, что его уже держит другая программа.
    pub fn hotkey(w: &Window, id: i32, c: Option<crate::keys::Combo>) -> std::result::Result<(), String> {
        use windows::Win32::UI::Input::KeyboardAndMouse::*;
        // SAFETY: как выше.
        unsafe {
            let _ = UnregisterHotKey(Some(hwnd(w)), id);
            let Some(c) = c else { return Ok(()) };
            let mut m = MOD_NOREPEAT;
            for (on, bit) in [(c.ctrl, MOD_CONTROL), (c.shift, MOD_SHIFT), (c.alt, MOD_ALT)] {
                if on {
                    m |= bit;
                }
            }
            RegisterHotKey(Some(hwnd(w)), id, m, c.vk).map_err(|_| format!("{c} уже занято другой программой. Выберите другое сочетание"))
        }
    }

    /// Свободной памяти почти не осталось: дальше Windows начнёт выгружать на диск и игру.
    pub fn tight() -> bool {
        use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
        let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        // SAFETY: структура нужного размера живёт до конца вызова.
        unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() && m.ullAvailPhys < 700 << 20
    }

    /// Игра забрала экран себе: окна поверх неё Windows не показывает.
    pub fn exclusive() -> bool {
        // SAFETY: функция без условий.
        unsafe { SHQueryUserNotificationState() }.is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN)
    }

    /// Наибольшая собственная память процесса за его жизнь, в байтах.
    pub fn peak(pid: u32) -> u64 {
        let Some(h) = open_process(pid) else { return 0 };
        // SAFETY: структура нужного размера живёт до конца вызова.
        unsafe {
            let mut m = PROCESS_MEMORY_COUNTERS { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
            let ok = K32GetProcessMemoryInfo(h, &mut m, m.cb).as_bool();
            let _ = CloseHandle(h);
            // Модель читается с диска через отображение файла: она видна только в рабочем наборе.
            if ok { m.PeakWorkingSetSize.max(m.PeakPagefileUsage) as u64 } else { 0 }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn pump(until: impl Fn() -> bool, secs: u64) -> bool {
            let end = Instant::now() + Duration::from_secs(secs);
            while !until() {
                if Instant::now() > end {
                    return false;
                }
                // SAFETY: обычный разбор сообщений своего потока.
                unsafe {
                    let mut m = MSG::default();
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&m);
                        DispatchMessageW(&m);
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            true
        }

        fn ask(w: &WebView, a: ExtAsk) -> std::result::Result<Vec<(String, String, bool)>, String> {
            let got = std::rc::Rc::new(RefCell::new(None));
            let g = got.clone();
            extension(w, a, Box::new(move |r| *g.borrow_mut() = Some(r)));
            assert!(pump(|| got.borrow().is_some(), 30), "движок не ответил за 30 секунд");
            let r = got.borrow_mut().take().unwrap();
            r
        }

        /// Что видно на странице после новой загрузки.
        fn probe(w: &WebView, url: &str) -> String {
            let _ = w.load_url("about:blank");
            pump(|| false, 1);
            let _ = w.load_url(url);
            pump(|| false, 2);
            let got = Arc::new(Mutex::new(None));
            let g = got.clone();
            let _ = w.evaluate_script_with_callback("location.host+' '+(document.documentElement.dataset.probe||'нет')", move |r| *g.lock().unwrap() = Some(r));
            pump(|| got.lock().unwrap().is_some(), 10);
            let r = got.lock().unwrap().take().unwrap_or_default();
            r
        }

        /// Настоящий WebView2: нужен рабочий стол Windows, поэтому запускается отдельно.
        /// `cargo test real_webview2 -- --ignored --nocapture`. Все данные во временной папке.
        #[test]
        #[ignore = "нужны Windows и WebView2 Runtime"]
        fn real_webview2_keeps_extensions_in_their_profile() {
            use std::io::{Read, Write};
            use tao::platform::windows::EventLoopBuilderExtWindows;
            use wry::{WebContext, WebViewBuilder, WebViewBuilderExtWindows};
            let d = std::env::temp_dir().join(format!("vigil-real-{:x}", crate::random_u64()));
            let make = |name: &str, manifest: &str| {
                let p = d.join(name);
                std::fs::create_dir_all(&p).unwrap();
                std::fs::write(p.join("manifest.json"), manifest).unwrap();
                std::fs::write(p.join("c.js"), "document.documentElement.dataset.probe='есть'").unwrap();
                p
            };
            let site = r#""content_scripts":[{"matches":["<all_urls>"],"js":["c.js"]}]"#;
            let good = make("good", &format!(r#"{{"manifest_version":3,"name":"Проба","version":"1.0",{site}}}"#));
            let old = make("old", &format!(r#"{{"manifest_version":2,"name":"Старая","version":"1.0",{site}}}"#));
            let broken = make("broken", "{");
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/", l.local_addr().unwrap());
            std::thread::spawn(move || {
                for mut s in l.incoming().flatten() {
                    let _ = s.read(&mut [0; 4096]);
                    let _ = s.write_all("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 4\r\nConnection: close\r\n\r\nsite".as_bytes());
                }
            });
            let events = tao::event_loop::EventLoopBuilder::<()>::with_user_event().with_any_thread(true).build();
            let window = tao::window::WindowBuilder::new().with_title("Vigil: проверка WebView2").with_inner_size(tao::dpi::LogicalSize::new(480.0, 300.0)).build(&events).unwrap();
            let mut ctx = WebContext::new(Some(d.join("profile")));
            let mut view = |name: Option<&str>, private: bool| {
                let mut b = WebViewBuilder::new_with_web_context(&mut ctx)
                    .with_url("about:blank")
                    .with_incognito(private)
                    .with_browser_extensions_enabled(true)
                    .with_custom_protocol("vigil".into(), |_, _| wry::http::Response::builder().header("content-type", "text/html").body(std::borrow::Cow::Borrowed(&b"own"[..])).unwrap());
                if let Some(n) = name {
                    b = b.with_profile_name(n);
                }
                b.build_as_child(&window).unwrap()
            };
            let (web, own, private) = (view(None, false), view(Some("vigil-ui"), false), view(Some("vigil-private"), true));
            const HOME: &str = "http://vigil.localhost/settings.html";
            println!("движок {}", wry::webview_version().unwrap());
            let mut bad = vec![];
            let mut check = |name: &str, got: String, ok: bool| {
                println!("{} {name}: {got}", if ok { "OK  " } else { "FAIL" });
                if !ok {
                    bad.push(name.to_string());
                }
            };
            let r = ask(&web, ExtAsk::Add(broken));
            check("повреждённый манифест отклонён", format!("{r:?}"), r.is_err());
            let r = ask(&web, ExtAsk::Add(d.join("нет")));
            check("пустая папка отклонена", format!("{r:?}"), r.is_err());
            let r = ask(&web, ExtAsk::Add(good.clone()));
            check("установка", format!("{r:?}"), r.as_ref().is_ok_and(|l| l[0].1 == "Проба" && l[0].2));
            let id = r.map(|l| l[0].0.clone()).unwrap_or_default();
            let has = |r: &std::result::Result<Vec<(String, String, bool)>, String>, on: Option<bool>| r.as_ref().is_ok_and(|l| l.iter().any(|e| e.0 == id && on.is_none_or(|o| e.2 == o)));
            let r = ask(&web, ExtAsk::List);
            check("видно в профиле сайтов", format!("{r:?}"), has(&r, Some(true)));
            let r = probe(&web, &url);
            check("работает на сайте", r.clone(), r.contains("есть"));
            let r = probe(&web, HOME);
            println!("     для сравнения, своя страница в профиле сайтов: {r}");
            let r = probe(&own, HOME);
            check("не работает на своих страницах", r.clone(), r.contains("vigil.localhost нет"));
            let r = ask(&own, ExtAsk::List);
            check("нет в профиле своих страниц", format!("{r:?}"), r.is_ok() && !has(&r, None));
            let r = probe(&private, &url);
            check("не работает в приватной вкладке", r.clone(), r.contains("127.0.0.1") && r.contains("нет"));
            let r = ask(&private, ExtAsk::List);
            check("нет в приватном профиле", format!("{r:?}"), !has(&r, None));
            let r = ask(&web, ExtAsk::Set(id.clone(), false));
            let l = ask(&web, ExtAsk::List);
            let p = probe(&web, &url);
            check("выключение", format!("{r:?} {p}"), r.is_ok() && has(&l, Some(false)) && p.contains("127.0.0.1") && p.contains("нет"));
            let r = ask(&web, ExtAsk::Set(id.clone(), true));
            let p = probe(&web, &url);
            check("включение", format!("{r:?} {p}"), r.is_ok() && p.contains("есть"));
            // Обновление: новые файлы на том же месте сохраняют номер.
            std::fs::write(good.join("manifest.json"), format!(r#"{{"manifest_version":3,"name":"Проба","version":"2.0",{site}}}"#)).unwrap();
            let r = ask(&web, ExtAsk::Add(good));
            check("обновление на том же месте", format!("{r:?}"), r.as_ref().is_ok_and(|l| l[0].0 == id));
            let r = ask(&web, ExtAsk::Remove(id.clone()));
            let l = ask(&web, ExtAsk::List);
            let p = probe(&web, &url);
            check("удаление", format!("{r:?} {p}"), r.is_ok() && l.is_ok() && !has(&l, None) && p.contains("127.0.0.1") && p.contains("нет"));
            let r = ask(&web, ExtAsk::Remove(id));
            check("повторное удаление безопасно", format!("{r:?}"), r.is_ok());
            // Ответ зависит от версии движка, поэтому только сообщаем.
            println!("     Manifest V2: {:?}", ask(&web, ExtAsk::Add(old)));
            drop((web, own, private));
            pump(|| false, 2);
            let _ = std::fs::remove_dir_all(&d);
            assert!(bad.is_empty(), "не прошло: {bad:?}");
        }

        #[test]
        fn frame_loses_only_the_title() {
            use windows::core::w;
            use windows::Win32::Foundation::RECT;
            // SAFETY: обычное тестовое окно системного класса.
            unsafe {
                let h = CreateWindowExW(Default::default(), w!("STATIC"), w!("t"), WS_OVERLAPPEDWINDOW, 50, 50, 600, 400, None, None, None, None).unwrap();
                let inner = |h| {
                    let (mut c, mut o) = (RECT::default(), RECT::default());
                    GetClientRect(h, &mut c).unwrap();
                    GetWindowRect(h, &mut o).unwrap();
                    ((o.right - o.left) - c.right, (o.bottom - o.top) - c.bottom)
                };
                let before = inner(h);
                frame(h);
                let after = inner(h);
                assert_eq!(before.0, after.0, "боковые рамки на месте");
                assert!(after.1 < before.1 && after.1 > 0, "{before:?} {after:?}");
                DestroyWindow(h).unwrap();
            }
        }

        #[test]
        fn links_need_a_program_and_only_ours_are_sent() {
            assert!(handled("http"));
            assert!(!handled("vigil-no-such-scheme"));
            assert!(open_steam("steam://run/730").is_err());
            assert!(open_steam("calc.exe").is_err());
        }

        #[test]
        fn measures_own_process() {
            let (mem, _) = usage(std::process::id());
            assert!(mem > 500_000, "{mem}");
            assert_eq!(usage(0), (0, 0));
        }

        #[test]
        fn single_copy() {
            let dir = std::env::temp_dir().join(format!("vigil-one-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            assert!(first_copy(&dir, None));
            assert!(!first_copy(&dir, Some("https://a.b/")));
            assert_eq!(std::fs::read_to_string(dir.join("open.txt")).unwrap(), "https://a.b/");
            let _ = std::fs::remove_dir_all(&dir);
        }

        #[test]
        fn shortcuts() {
            assert!(matches!(page_shortcut(0x74, false, false, false), Some(crate::app::Key::Reload)));
            assert!(shortcut(0x74, false, false, false).is_none());
            assert!(matches!(shortcut(0x48, true, false, false), Some(crate::app::Key::Open("history"))));
            assert!(matches!(shortcut(0x4e, true, true, false), Some(crate::app::Key::Private)));
            assert!(matches!(shortcut(0x50, false, false, true), Some(crate::app::Key::Pip)));
            assert!(matches!(shortcut(0x54, true, false, false), Some(crate::app::Key::NewTab)));
            assert!(shortcut(0x54, false, false, false).is_none());
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;
    #[cfg(target_os = "macos")]
    pub use super::mac::{capture, paper, quiet_restart, words, guard, hears, load_ended, load_started, prepare_rules, recognize, site_page, sound_pid, tight, tray, yield_cpu, control_download, devtools, find, register_browser, free_space, steam_installed, open_steam, game_running, processes, pick_exe, pick_csv, pick_folder, prove, browsers, run_browser, usual_folders, extension, speaks_russian, adopt, alert, attach, audible, shoot, clear_data, close_others, confirm, erase, measure, open_file, peak, pid, raise, set_muted, toast, Frames};
    #[cfg(not(target_os = "macos"))]
    pub fn attach(_: &WebView, _: Option<u32>, _: Option<u32>, _: &EventLoopProxy<UserEvent>, _: &str, _: &Arc<Shield>, _: &Arc<AtomicBool>) {}
    /// Для разработки: ответ подсказывает переменная.
    #[cfg(not(target_os = "macos"))]
    pub fn prove(_: &Window, _: &str, done: impl FnOnce(Result<bool, String>) + Send + 'static) {
        done(match std::env::var("VIGIL_TEST_PROVE").as_deref() {
            Ok("no") => Err("система не подтвердила, что это вы".into()),
            Ok("none") => Ok(false),
            _ => Ok(true),
        })
    }
    #[cfg(not(target_os = "macos"))]
    pub fn browsers() -> Vec<(String, String)> {
        std::env::var("VIGIL_TEST_INSTALLED").unwrap_or_default().split(',').filter(|s| !s.is_empty()).map(|s| (s.into(), "/bin/true".into())).collect()
    }
    #[cfg(not(target_os = "macos"))]
    pub fn run_browser(exe: &str) -> Result<(), String> {
        std::process::Command::new(exe).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    pub fn usual_folders() -> Vec<std::path::PathBuf> {
        vec![std::env::var_os("VIGIL_TEST_DOWNLOADS").map(Into::into).unwrap_or_else(std::env::temp_dir)]
    }
    #[cfg(not(target_os = "macos"))]
    pub fn pick_csv() -> Option<String> {
        std::env::var("VIGIL_TEST_CSV").ok()
    }
    pub fn loader_version() -> String {
        String::new()
    }
    #[cfg(not(target_os = "macos"))]
    pub fn control_download(_: u32, _: &str) {}
    pub fn stop(w: &WebView) {
        let _ = w.evaluate_script("stop()");
    }
    #[cfg(not(target_os = "macos"))]
    pub fn devtools(_: &WebView) {}
    #[cfg(not(target_os = "macos"))]
    pub fn find(_: &WebView) {}
    #[cfg(not(target_os = "macos"))]
    pub fn clear_data(_: &WebView, _: bool, _: bool, _: bool) {}
    #[cfg(not(target_os = "macos"))]
    pub fn open_file(_: &str, _: bool) {}
    #[cfg(not(target_os = "macos"))]
    pub fn confirm(_: &Window, _: &str) -> bool {
        true
    }
    pub fn first_copy(_: &std::path::Path, _: Option<&str>) -> bool {
        true
    }
    pub fn wait_copies(_: &std::path::Path, _: EventLoopProxy<UserEvent>) {}
    #[cfg(not(target_os = "macos"))]
    pub fn register_browser() -> Result<(), String> {
        Err("доступно только в Windows".into())
    }
    pub fn thaw(_: &WebView) {}
    #[cfg(not(target_os = "macos"))]
    pub fn toast(_: &Window, title: &str, text: &str, _: &EventLoopProxy<UserEvent>) {
        eprintln!("уведомление: {title} / {text}");
    }
    #[cfg(not(target_os = "macos"))]
    pub fn adopt(w: &WebView, to: &Window) {
        use gtk::prelude::*;
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewExtUnix;
        // Страница живёт в Fixed: у главного окна он внутри прокручиваемой обёртки, у плавающего создаётся здесь.
        let vbox = to.default_vbox().unwrap();
        let find = |w: gtk::Widget| -> Option<gtk::Fixed> {
            if let Ok(f) = w.clone().downcast::<gtk::Fixed>() {
                return Some(f);
            }
            let mut w = w.downcast::<gtk::Container>().ok()?;
            loop {
                let c = w.children().into_iter().next()?;
                match c.downcast::<gtk::Fixed>() {
                    Ok(f) => return Some(f),
                    Err(c) => w = c.downcast::<gtk::Container>().ok()?,
                }
            }
        };
        let fixed = vbox.children().into_iter().find_map(find).unwrap_or_else(|| {
            let f = gtk::Fixed::new();
            let clip = gtk::ScrolledWindow::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
            clip.set_policy(gtk::PolicyType::External, gtk::PolicyType::External);
            clip.add(&f);
            vbox.pack_start(&clip, true, true, 0);
            vbox.show_all();
            f
        });
        let _ = w.reparent(&fixed);
    }
    /// Для разработки: правдоподобные числа, чтобы проверить диспетчер и лимит памяти.
    #[cfg(not(target_os = "macos"))]
    pub fn measure(views: &[(u32, &WebView)], _: &WebView, _: Vec<u32>, proxy: &EventLoopProxy<UserEvent>) {
        let mut v: Vec<Proc> = views.iter().map(|(id, _)| Proc { pid: 100 + id, kind: "page", tabs: vec![*id], mem: (90 + *id as u64 * 57) << 20, cpu: 0 }).collect();
        v.push(Proc { pid: 1, kind: "browser", mem: 110 << 20, ..Default::default() });
        v.push(Proc { pid: 2, kind: "gpu", mem: 240 << 20, ..Default::default() });
        let _ = proxy.send_event(UserEvent::Measured(v));
    }
    #[cfg(not(target_os = "macos"))]
    pub struct Frames;
    #[cfg(not(target_os = "macos"))]
    impl Frames {
        pub fn new(proxy: EventLoopProxy<UserEvent>, waiting: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Self {
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_millis(12));
                if !waiting.swap(true, std::sync::atomic::Ordering::AcqRel) && proxy.send_event(UserEvent::Frame).is_err() {
                    return;
                }
            });
            Self
        }
        pub fn run(&self, _: bool) {}
    }
    pub fn moved(_: &WebView) {}
    pub fn resize(w: &Window, width: i32, height: i32) {
        w.set_inner_size(tao::dpi::PhysicalSize::new(width, height));
    }
    #[cfg(not(target_os = "macos"))]
    pub fn raise(w: &WebView) {
        use gtk::prelude::*;
        use wry::WebViewExtUnix;
        if let Some(w) = w.webview().window() {
            w.raise();
        }
    }
    pub fn own_frame(_: &Window) {}
    #[cfg(not(target_os = "macos"))]
    pub fn pid(_: &WebView) -> u32 {
        0
    }
    #[cfg(not(target_os = "macos"))]
    pub fn shoot(_: &WebView, _: u32, _: &EventLoopProxy<UserEvent>) {}
    #[cfg(not(target_os = "macos"))]
    pub fn audible(_: &WebView) -> bool {
        false
    }
    #[cfg(not(target_os = "macos"))]
    pub fn set_muted(_: &WebView, _: bool) {}
    pub fn background(_: &WebView, _: bool) {}
    // WebKit сам притормаживает скрытые страницы. Замораживать их нельзя: любое обращение к такой странице роняет программу.
    pub fn freeze(_: &WebView) {}
    #[cfg(not(target_os = "macos"))]
    pub fn free_space(_: &std::path::Path) -> Option<u64> {
        std::env::var("VIGIL_TEST_FREE").ok()?.parse().ok()
    }
    #[cfg(not(target_os = "macos"))]
    pub fn close_others(_: std::time::Duration) -> bool {
        true
    }
    /// Для разработки: файл, куда записывается ссылка вместо запуска Steam. Нет файла — нет и клиента.
    #[cfg(not(target_os = "macos"))]
    pub fn steam_installed() -> bool {
        std::env::var("VIGIL_TEST_STEAM").is_ok_and(|p| std::path::Path::new(&p).exists())
    }
    #[cfg(not(target_os = "macos"))]
    pub fn open_steam(link: &str) -> Result<(), String> {
        if !steam_installed() {
            return Err("Клиент Steam не найден".into());
        }
        std::fs::write(std::env::var("VIGIL_TEST_STEAM").unwrap_or_default(), link).map_err(|e| e.to_string())
    }
    /// Для разработки: файл с путём «игры на весь экран».
    #[cfg(not(target_os = "macos"))]
    pub fn game_running() -> Option<Running> {
        let path = std::fs::read_to_string(std::env::var("VIGIL_TEST_GAME").ok()?).ok()?.trim().to_string();
        let name = crate::profiles::file_name(&path).to_string();
        (!name.is_empty() && super::is_game(&name)).then_some(Running { name, path: Some(path) })
    }
    /// Для разработки: файл со списком запущенных программ, `?имя` — путь скрыт.
    #[cfg(not(target_os = "macos"))]
    pub fn processes(names: &[String]) -> Vec<Running> {
        let list = std::env::var("VIGIL_TEST_PROCS").ok().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        list.lines()
            .map(|l| match l.strip_prefix('?') {
                Some(n) => Running { name: n.into(), path: None },
                None => Running { name: crate::profiles::file_name(l).into(), path: Some(l.into()) },
            })
            .filter(|r| names.contains(&r.name.to_lowercase()))
            .collect()
    }
    #[cfg(not(target_os = "macos"))]
    pub fn pick_exe() -> Option<String> {
        std::env::var("VIGIL_TEST_PICK").ok()
    }
    #[cfg(not(target_os = "macos"))]
    pub fn pick_folder(_: &str) -> Option<String> {
        let f = std::env::var("VIGIL_TEST_FOLDER").ok()?;
        // Файл с путём внутри: проверка меняет ответ, не перезапуская браузер.
        std::fs::read_to_string(&f).ok().map(|s| s.trim().to_string()).or(Some(f)).filter(|s| !s.is_empty())
    }
    /// Для разработки: в WebKitGTK расширений нет, их заменяет файл со списком.
    #[cfg(not(target_os = "macos"))]
    pub fn extension(_: &WebView, ask: ExtAsk, done: ExtDone) {
        use serde_json::{json, Value};
        let Ok(f) = std::env::var("VIGIL_TEST_EXT") else { return done(Err("расширения работают только в Windows".into())) };
        let mut all: Vec<Value> = std::fs::read(&f).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let r = match ask {
            ExtAsk::List => Ok(all.iter().map(|e| (e["id"].as_str().unwrap().into(), e["name"].as_str().unwrap().into(), e["on"] == true)).collect()),
            ExtAsk::Add(p) if p.join("refuse").exists() => Err("движок отказался установить расширение".into()),
            ExtAsk::Add(p) => {
                let id = format!("id-{}", p.file_name().unwrap().to_string_lossy());
                let name = crate::ext::read(&p, 0).map(|c| c.name).unwrap_or_default();
                all.retain(|e| e["id"] != id.as_str());
                all.push(json!({"id": id, "name": name, "on": true}));
                Ok(vec![(id, name, true)])
            }
            ExtAsk::Set(id, on) => match all.iter_mut().find(|e| e["id"] == id.as_str()) {
                Some(e) => {
                    e["on"] = json!(on);
                    Ok(vec![])
                }
                None => Err("движок не нашёл это расширение".into()),
            },
            ExtAsk::Remove(id) => {
                all.retain(|e| e["id"] != id.as_str());
                Ok(vec![])
            }
        };
        std::fs::write(f, serde_json::to_vec(&all).unwrap()).unwrap();
        done(r)
    }
    pub fn hear(_: &EventLoopProxy<UserEvent>) {}
    pub fn overlay(w: &Window, touch: bool, _: u8) {
        let _ = w.set_ignore_cursor_events(!touch);
        w.set_always_on_top(true);
    }
    pub fn show_quiet(w: &Window, on: bool) {
        w.set_visible(on);
    }
    pub fn on_top(_: &Window) {}
    pub fn put(w: &Window, a: crate::screens::Area) {
        w.set_outer_position(tao::dpi::PhysicalPosition::new(a.x, a.y));
        w.set_inner_size(tao::dpi::PhysicalSize::new(a.w, a.h));
    }
    pub fn area(w: &Window) -> crate::screens::Area {
        let (p, s) = (w.outer_position().unwrap_or_default(), w.inner_size());
        crate::screens::Area { x: p.x, y: p.y, w: s.width as i32, h: s.height as i32 }
    }
    pub fn front() -> isize {
        0
    }
    pub fn bring(_: isize) -> bool {
        true
    }
    pub fn handle(_: &Window) -> isize {
        0
    }
    pub fn escape_down() -> bool {
        false
    }
    #[cfg(not(target_os = "macos"))]
    pub fn speaks_russian() -> bool {
        !std::env::var("LANG").unwrap_or_default().starts_with("en")
    }
    /// Для разработки: занятые сочетания перечислены в переменной.
    pub fn hotkey(_: &Window, _: i32, c: Option<crate::keys::Combo>) -> Result<(), String> {
        let busy = std::env::var("VIGIL_TEST_KEYS").unwrap_or_default();
        match c.map(|c| c.to_string()).filter(|c| busy.split(',').any(|b| b == c)) {
            Some(c) => Err(format!("{c} уже занято другой программой. Выберите другое сочетание")),
            None => Ok(()),
        }
    }
    #[cfg(not(target_os = "macos"))]
    pub fn tight() -> bool {
        false
    }
    pub fn exclusive() -> bool {
        false
    }
    #[cfg(not(target_os = "macos"))]
    pub fn peak(pid: u32) -> u64 {
        let s = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        let kb = s.lines().find_map(|l| l.strip_prefix("VmHWM:")).and_then(|l| l.split_whitespace().next()?.parse::<u64>().ok());
        kb.unwrap_or(0) * 1024
    }
}

pub use imp::*;

/// Окно без системной шапки: её рисует сам Vigil.
pub fn frame(b: tao::window::WindowBuilder) -> tao::window::WindowBuilder {
    #[cfg(target_os = "macos")]
    return mac::frame(b);
    #[cfg(not(target_os = "macos"))]
    b.with_decorations(cfg!(windows))
}

/// Окно с вкладками. В macOS у него системные кнопки слева.
pub fn main_frame(b: tao::window::WindowBuilder) -> tao::window::WindowBuilder {
    #[cfg(target_os = "macos")]
    return mac::main_frame(b);
    #[cfg(not(target_os = "macos"))]
    frame(b)
}

#[cfg(target_os = "macos")]
pub use mac::{kin, lights, lights_width, preconnect, shade};
/// Кнопки окна в Windows рисует Vigil, места слева им не нужно.
#[cfg(not(target_os = "macos"))]
pub fn lights(_: &tao::window::Window, _: f64) {}
#[cfg(not(target_os = "macos"))]
pub fn lights_width(_: &tao::window::Window) -> f64 {
    0.0
}
/// У WebView2 такой возможности нет: там заранее соединяется сама страница, когда курсор на ссылке.
#[cfg(not(target_os = "macos"))]
pub fn preconnect(_: &wry::WebView, _: &str) {}
#[cfg(not(target_os = "macos"))]
pub fn shade(_: &wry::WebView) {}
