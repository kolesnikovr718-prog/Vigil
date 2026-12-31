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

/// Сочетание для всей Windows. Собственные клавиши Vigil и то, без чего нельзя работать, отдавать нельзя.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Combo {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub vk: u32,
}

const NAMED: [(&str, u32); 16] = [
    ("Space", 0x20), ("PageUp", 0x21), ("PageDown", 0x22), ("End", 0x23), ("Home", 0x24), ("Insert", 0x2d), ("Pause", 0x13), ("ScrollLock", 0x91),
    ("Num0", 0x60), ("Num1", 0x61), ("Num2", 0x62), ("Num3", 0x63), ("Num4", 0x64), ("Num5", 0x65), ("Num6", 0x66), ("Num7", 0x67),
];

pub fn parse(s: &str) -> Result<Combo, String> {
    let mut c = Combo { ctrl: false, shift: false, alt: false, vk: 0 };
    for part in s.split('+').map(str::trim) {
        let up = part.to_ascii_uppercase();
        let set = match up.as_str() {
            "CTRL" => &mut c.ctrl,
            "SHIFT" => &mut c.shift,
            "ALT" => &mut c.alt,
            _ => {
                let f = up.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=24).contains(n)).map(|n| 0x6f + n);
                let one = (up.len() == 1).then(|| up.as_bytes()[0]).filter(u8::is_ascii_alphanumeric).map(u32::from);
                let vk = f.or(one).or_else(|| NAMED.iter().find(|n| n.0.eq_ignore_ascii_case(part)).map(|n| n.1));
                let Some(vk) = vk.filter(|_| c.vk == 0) else { return Err(format!("не понимаю сочетание «{s}»")) };
                c.vk = vk;
                continue;
            }
        };
        *set = true;
    }
    if c.vk == 0 { Err("нужна ещё одна клавиша, кроме Ctrl, Shift и Alt".into()) } else { Ok(c) }
}

impl std::fmt::Display for Combo {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        for (on, name) in [(self.ctrl, "Ctrl+"), (self.shift, "Shift+"), (self.alt, "Alt+")] {
            if on {
                f.write_str(name)?;
            }
        }
        match self.vk {
            0x70..=0x87 => write!(f, "F{}", self.vk - 0x6f),
            vk => match NAMED.iter().find(|n| n.1 == vk) {
                Some(n) => f.write_str(n.0),
                None => write!(f, "{}", vk as u8 as char),
            },
        }
    }
}

/// Можно ли занять сочетание. `other` — второе сочетание оверлея.
pub fn check(s: &str, other: &str) -> Result<Combo, String> {
    let c = parse(s)?;
    let f = (0x70..=0x87).contains(&c.vk);
    if !c.ctrl && !c.alt && !(f && c.shift) {
        return Err("без Ctrl или Alt сочетание мешало бы печатать и играть".into());
    }
    if c.vk == 0x7b && !c.ctrl && !c.alt {
        return Err("F12 занята Windows".into());
    }
    if shortcut(c.vk, c.ctrl, c.shift, c.alt).is_some() || page_shortcut(c.vk, c.ctrl, c.shift, c.alt).is_some() {
        return Err(format!("{c} уже занято в Vigil"));
    }
    // Правка текста, закрытие окна, меню окна и диспетчер задач.
    let system = match (c.ctrl, c.shift, c.alt) {
        (true, false, false) => matches!(c.vk, 0x41 | 0x43 | 0x53 | 0x56 | 0x58 | 0x59 | 0x5a | 0x73),
        (true, true, false) => matches!(c.vk, 0x56 | 0x5a | 0x49),
        (false, false, true) => matches!(c.vk, 0x73 | 0x20),
        _ => false,
    };
    if system {
        return Err(format!("{c} нужно самой Windows и сайтам"));
    }
    if parse(other).is_ok_and(|o| o == c) {
        return Err(format!("{c} уже выбрано для другого действия оверлея"));
    }
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combinations_survive_a_round_trip() {
        for s in ["Ctrl+Shift+F9", "Alt+Q", "Ctrl+Alt+7", "Shift+F2", "Ctrl+PageUp", "Ctrl+Shift+Alt+Num3"] {
            assert_eq!(parse(s).unwrap().to_string(), s);
        }
        assert_eq!(parse(" shift + ctrl+f9 ").unwrap().to_string(), "Ctrl+Shift+F9");
        for bad in ["", "Ctrl", "Ctrl+", "Ctrl+Щ", "Ctrl+A+B", "F25", "Win+A", "Ctrl+Esc"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn own_and_system_keys_are_protected() {
        for bad in ["Ctrl+T", "Ctrl+Shift+N", "Alt+V", "Alt+P", "Ctrl+F", "Ctrl+C", "Ctrl+Shift+Z", "Alt+F4", "Alt+Space", "Q", "Shift+Q", "F9", "Ctrl+1", "Ctrl+Shift+F10"] {
            assert!(check(bad, "Ctrl+Shift+F10").is_err(), "{bad}");
        }
        for ok in ["Ctrl+Shift+F9", "Alt+Q", "Shift+F9", "Ctrl+Alt+O"] {
            assert!(check(ok, "Ctrl+Shift+F10").is_ok(), "{ok}");
        }
        assert!(check("Ctrl+T", "").unwrap_err().contains("Vigil"));
    }

    #[test]
    fn defaults_are_allowed() {
        let s = crate::config::Stage::default();
        assert!(check(&s.key_show, &s.key_touch).is_ok() && check(&s.key_touch, &s.key_show).is_ok());
    }
}
