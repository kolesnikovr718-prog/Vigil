//! Горячие клавиши: что понимают страницы и какие сочетания можно отдать оверлею.
use crate::app::Key;

/// Клавиши, которые внутри сайта понимает сам движок. В панелях браузера их надо передать открытой вкладке.
pub fn page_shortcut(vk: u32, ctrl: bool, shift: bool, alt: bool) -> Option<Key> {
    Some(match (ctrl, shift, alt, vk) {
        (false, false, false, 0x74) | (true, false, false, 0x52) => Key::Reload,
        (true, false, false, 0x46) => Key::Find,
        (true, false, false, 0x50) => Key::Print,
        (false, false, false, 0x7b) => Key::DevTools,
        (false, false, true, 0x25) => Key::Back,
        (false, false, true, 0x27) => Key::Forward,
        (true, _, false, 0xbb | 0x6b) => Key::Zoom(1),
        (true, _, false, 0xbd | 0x6d) => Key::Zoom(-1),
        (true, false, false, 0x30 | 0x60) => Key::Zoom(0),
        _ => return None,
    })
}

pub fn shortcut(vk: u32, ctrl: bool, shift: bool, alt: bool) -> Option<Key> {
    Some(match (ctrl, shift, alt, vk) {
        (true, false, false, 0x48) => Key::Open("history"),
        (true, false, false, 0x4a) => Key::Open("downloads"),
        (true, true, false, 0x4f) => Key::Open("bookmarks"),
        (true, true, false, 0x2e) => Key::Open("settings"),
        (true, false, false, 0x54) => Key::NewTab,
        (true, true, false, 0x54) => Key::Reopen,
        (true, false, false, 0x57) => Key::Close,
        (true, false, false, 0x4c) | (false, false, false, 0x75) => Key::Address,
        (true, false, false, 0x44) => Key::Bookmark,
        (true, false, false, 0x09) => Key::Next,
        (true, true, false, 0x09) => Key::Prev,
        (true, false, false, 0x31..=0x39) => Key::Nth((vk - 0x31) as usize),
        (false, false, false, 0x7a) => Key::Fullscreen,
        (false, false, true, 0x56) => Key::Live,
        (false, false, true, 0x54) => Key::Page,
        (false, false, true, 0x53) => Key::Selection,
        (true, true, false, 0x4e) => Key::Private,
        (false, false, true, 0x50) => Key::Pip,
        (false, true, false, 0x1b) => Key::Tasks,
        _ => return None,
    })
}

/// Как сочетание написано в интерфейсе: в macOS вместо Ctrl работает ⌘.
pub fn label(s: &str) -> std::borrow::Cow<'_, str> {
    if !cfg!(target_os = "macos") {
        return s.into();
    }
    const MAC: [(&str, &str); 11] = [
        ("Ctrl+H", "⌘Y"), ("F12", "⌥⌘I"), ("Alt+←", "⌘["), ("Alt+→", "⌘]"), ("Ctrl+Shift+", "⇧⌘"), ("Ctrl+", "⌘"), ("Alt+", "⌥"), ("Shift+Esc", "⇧Esc"), ("(F5)", "(⌘R)"), ("F11", "⌃⌘F"), ("WebView2", "WebKit"),
    ];
    MAC.iter().fold(s.to_string(), |s, (a, b)| s.replace(a, b)).into()
}
