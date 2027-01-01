#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Vigil — готический браузер для геймеров с голосовым переводчиком.

mod app;
mod assets;
mod care;
mod chime;
mod config;
mod digest;
mod ext;
mod fetch;
mod finder;
mod games;
mod gate;
mod http;
mod hub;
mod import;
mod interest;
mod keys;
mod marks;
mod log;
mod news;
mod omni;
mod onair;
mod patch;
mod played;
mod profiles;
mod pins;
mod platform;
mod rest;
mod screens;
mod shield;
mod steam;
mod sponsor;
mod store;
mod sync;
#[cfg(test)]
mod testserver;
mod tongue;
mod update;
mod url;
mod vault;
mod voice;
mod watch;

use app::{App, UserEvent};
use std::time::{Duration, Instant};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Theme, WindowBuilder};

/// Случайность из системного источника, которым std засеивает HashMap.
pub fn random_u64() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    std::collections::hash_map::RandomState::new().build_hasher().finish()
}

pub fn encode64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { T[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    s
}

/// Самая старая версия WebView2 Runtime, с которой запускается эта сборка.
const ENGINE: u32 = 145;

fn main() {
    let dir = config::data_dir();
    // Пока настройки не прочитаны, говорим на языке Windows.
    tongue::set("auto");
    // Так установщик просит закрыться уже открытый браузер.
    if std::env::args().nth(1).as_deref() == Some("--close") {
        std::process::exit(if platform::close_others(Duration::from_secs(25)) { 0 } else { 1 });
    }
    // Перезапуск после падения движка: ждём, пока прежняя копия отпустит свои файлы.
    if std::env::args().nth(1).as_deref() == Some("--after") {
        platform::close_others(Duration::from_secs(20));
    }
    let first = std::env::args().nth(1).filter(|a| a.starts_with("http://") || a.starts_with("https://"));
    if !platform::first_copy(&dir, first.as_deref()) {
        return;
    }
    if let Err(e) = store::ready(&dir) {
        return fatal(&e);
    }
    log::open(&dir, &format!("Vigil {}, WebView2 {}", env!("CARGO_PKG_VERSION"), wry::webview_version().unwrap_or_default()));
    if wry::webview_version().is_err() {
        log::note("запуск", "движок WebView2 не найден");
        return no_engine();
    }
    // Прошлый раз очистка при выходе не закончилась: доделываем, пока файлы движка никто не держит.
    if care::repay(&dir) {
        log::note("очистка", "доделана при запуске");
    }
    let fresh = !dir.join("settings.json").exists() && !dir.join("backup/settings.json").exists();
    // Читаются один раз: повторное чтение не узнало бы, что файл был испорчен.
    let (mut settings, note) = config::Settings::open(&dir);
    tongue::set(&settings.general.lang);
    if fresh && tongue::english() {
        settings.voice.target = "en".into();
    }
    care::set_dns(&dir, &settings.general.doh.mode, &settings.general.doh.url);
    #[cfg(target_os = "macos")]
    platform::quiet_restart();
    let events = EventLoopBuilder::<UserEvent>::with_user_event().build();
    #[cfg(windows)]
    let icon = {
        use tao::platform::windows::IconExtWindows;
        tao::window::Icon::from_resource(1, None).ok()
    };
    #[cfg(not(windows))]
    let icon = None;
    let window = platform::main_frame(WindowBuilder::new())
        .with_window_icon(icon)
        .with_title("Vigil")
        .with_theme(Some(Theme::Dark))
        .with_visible(false)
        .with_background_color(App::backdrop(&settings))
        .with_min_inner_size(LogicalSize::new(640.0, 420.0))
        .build(&events);
    let window = match window {
        Ok(w) => w,
        Err(e) => return fatal(&tongue::f("Не удалось открыть окно: {}", &[&e.to_string()])),
    };
    platform::own_frame(&window);
    platform::wait_copies(&dir, events.create_proxy());
    let pip = platform::frame(WindowBuilder::new())
        .with_title(tongue::t("Vigil: видео"))
        .with_visible(false)
        .with_always_on_top(true)
        .with_background_color((0, 0, 0, 255))
        .with_min_inner_size(LogicalSize::new(220.0, 124.0))
        .build(&events);
    let pip = match pip {
        Ok(w) => w,
        Err(e) => return fatal(&tongue::f("Не удалось открыть окно: {}", &[&e.to_string()])),
    };
    platform::own_frame(&pip);
    let extra = |title: &str, top: bool, w: f64, h: f64| {
        platform::frame(WindowBuilder::new())
            .with_title(tongue::t(title))
            .with_visible(false)
            .with_always_on_top(top)
            .with_theme(Some(Theme::Dark))
            .with_background_color(App::backdrop(&settings))
            .with_min_inner_size(LogicalSize::new(w, h))
            .build(&events)
    };
    let over = app::stage::OVERLAY.then(|| extra("Vigil: оверлей", true, 260.0, 160.0)).transpose();
    let (over, second) = match (over, extra("Vigil: второй монитор", false, 560.0, 380.0)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => return fatal(&tongue::f("Не удалось открыть окно: {}", &[&e.to_string()])),
    };
    if let Some(w) = &over {
        platform::own_frame(w);
    }
    platform::own_frame(&second);
    let mut app = App::new(window, pip, app::stage::Stage::new(over, second), events.create_proxy(), dir, first, settings, note, fresh);
    if !app.ok() {
        let old = wry::webview_version().ok().filter(|v| v.split('.').next().and_then(|n| n.parse::<u32>().ok()).is_some_and(|n| n < ENGINE));
        return fatal(&match old {
            Some(v) => format!("Движок Microsoft Edge WebView2 Runtime устарел: версия {v}, нужна {ENGINE} или новее.\n\nПодключитесь к интернету и обновите Windows или установите WebView2 заново с сайта Microsoft, затем запустите Vigil снова. Ваши данные на месте."),
            None => "Движок WebView2 не запустился.\n\nЗакройте другие копии Vigil, перезагрузите компьютер и попробуйте ещё раз. Если не поможет, переустановите Microsoft Edge WebView2 Runtime. Ваши данные на месте.".into(),
        });
    }
    const TICK: Duration = Duration::from_secs(3);
    // Первый раз раньше обычного: если интерфейс задержался, окно всё равно покажется.
    let mut next = Instant::now() + Duration::from_millis(900);
    events.run(move |event, target, flow| {
        let (mut quit, mut close) = (false, false);
        match event {
            Event::WindowEvent { window_id, ref event, .. } if app.loose_event(window_id, event) => {}
            Event::WindowEvent { window_id, ref event, .. } if window_id == app.pip_id() => match event {
                WindowEvent::CloseRequested => app.leave_pip(false),
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => app.pip_layout(),
                _ => {}
            },
            Event::WindowEvent { window_id, ref event, .. } if app.stage_event(window_id, event) => {}
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } | Event::UserEvent(UserEvent::Quit) => close = true,
            Event::UserEvent(UserEvent::Leave) => quit = true,
            Event::WindowEvent { event: WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }, .. } => app.layout(),
            Event::WindowEvent { event: WindowEvent::Moved(_), .. } => app.moved(),
            // Ссылка из другой программы и щелчок по значку в Dock.
            #[cfg(target_os = "macos")]
            Event::Opened { urls } => urls.into_iter().for_each(|u| app.handle(UserEvent::External(u.to_string()))),
            #[cfg(target_os = "macos")]
            Event::Reopen { .. } => app.handle(UserEvent::External(String::new())),
            Event::UserEvent(e) => app.handle(e),
            _ => {}
        }
        if *flow == ControlFlow::Exit {
            return;
        }
        // Крестик может только спрятать окно в трей.
        quit |= close && !app.leaving() && !app.tuck();
        if app.left() || quit && !app.leaving() && app.may_quit() && app.leave() {
            app.shutdown();
            *flow = ControlFlow::Exit;
            return;
        }
        if app.leaving() {
            *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(60));
            return;
        }
        app.open_windows(target);
        if Instant::now() >= next {
            app.tick();
            next = Instant::now() + TICK;
        }
        *flow = ControlFlow::WaitUntil(next);
    });
}

/// Vigil работает поверх WebView2 Runtime. В Windows 11 он есть всегда, в Windows 10 иногда удалён.
#[cfg(windows)]
fn no_engine() {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, IDYES, MB_ICONERROR, MB_YESNO};
    let text = "Не найден Microsoft Edge WebView2 Runtime: без него Vigil не может показывать сайты.\n\n\
                Открыть страницу загрузки на сайте Microsoft? Для установки нужен интернет. Выберите «Evergreen Bootstrapper», \
                установите его и запустите Vigil снова. Права администратора не требуются.";
    // SAFETY: строки живут до закрытия окна.
    let r = unsafe { MessageBoxW(None, &HSTRING::from(tongue::say(text)), &HSTRING::from("Vigil"), MB_YESNO | MB_ICONERROR) };
    if r == IDYES {
        platform::open_file("https://developer.microsoft.com/microsoft-edge/webview2/#download-section", false);
    }
}
#[cfg(not(windows))]
fn no_engine() {
    eprintln!("не найден движок веб-страниц");
}

#[cfg(windows)]
fn fatal(text: &str) {
    use windows::core::HSTRING;
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR};
    // SAFETY: строки живут до закрытия окна.
    unsafe {
        MessageBoxW(None, &HSTRING::from(tongue::say(text)), &HSTRING::from("Vigil"), MB_ICONERROR);
    }
}
#[cfg(not(windows))]
fn fatal(text: &str) {
    #[cfg(target_os = "macos")]
    platform::alert(&tongue::say(text), false);
    eprintln!("{text}");
}
