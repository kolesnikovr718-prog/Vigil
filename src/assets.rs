//! Встроенные страницы интерфейса и сборка темы. Всё лежит внутри exe.
use crate::config::Theme;
use std::borrow::Cow;
use std::path::Path;
use wry::http::{Response, StatusCode};

macro_rules! files {
    ($($name:literal),* $(,)?) => {
        fn embedded(p: &str) -> Option<&'static [u8]> {
            match p { $($name => Some(include_bytes!(concat!("../ui/", $name))),)* _ => None }
        }
    };
}

files!(
    "shell.html", "shell.js", "panel.html", "panel.js", "home.html", "home.js", "news.html", "news.js", "settings.html",
    "settings.js", "patches.html", "patches.js", "games.html", "games.js", "tasks.html", "tasks.js", "menu.html", "menu.js", "history.html", "history.js", "downloads.html", "downloads.js",
    "import.html", "import.js", "profiles.html", "profiles.js", "bookmarks.html", "bookmarks.js", "extensions.html", "extensions.js", "overlay.html", "second.html", "stage.js", "alerts.html", "alerts.js", "base.css", "common.js",
    "strip.html", "side.html", "side.js", "pins.js", "loose.html", "loose.js", "card.html", "card.js",
    "fonts/alegreya-sans-latin-400-normal.woff2", "fonts/alegreya-sans-cyrillic-400-normal.woff2",
    "fonts/alegreya-sans-latin-700-normal.woff2", "fonts/alegreya-sans-cyrillic-700-normal.woff2",
    "fonts/alegreya-sc-latin-500-normal.woff2", "fonts/alegreya-sc-cyrillic-500-normal.woff2",
    "fonts/cormorant-unicase-latin-700-normal.woff2", "fonts/cormorant-unicase-cyrillic-700-normal.woff2",
    "fonts/ruslan-display-latin-400-normal.woff2", "fonts/ruslan-display-cyrillic-400-normal.woff2",
    "fonts/old-standard-tt-latin-700-normal.woff2", "fonts/old-standard-tt-cyrillic-700-normal.woff2",
    "fonts/unifrakturcook-latin-700-normal.woff2",
);

pub const PAGE_JS: &str = include_str!("../ui/inject_page.js");
pub const TAB_JS: &str = include_str!("../ui/inject_tab.js");
pub const PIP_JS: &str = include_str!("../ui/inject_pip.js");
pub const DUB_JS: &str = include_str!("../ui/inject_dub.js");
pub const CHAT_JS: &str = include_str!("../ui/inject_chat.js");
pub const SUBS_JS: &str = include_str!("../ui/inject_subs.js");

const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; font-src 'self'; \
                   img-src 'self' https: http: data:; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

/// Сайт не должен ни встраивать наши страницы, ни узнавать по картинке, какой у человека фон.
pub fn foreign(h: &wry::http::HeaderMap) -> bool {
    let get = |n: &str| h.get(n).and_then(|v| v.to_str().ok());
    get("sec-fetch-site").is_some_and(|s| matches!(s, "cross-site" | "same-site"))
        || ["origin", "referer"].iter().filter_map(|n| get(n)).any(|v| {
            v.starts_with("http") && v != crate::url::ORIGIN && !crate::url::is_internal(v)
        })
}

pub fn refuse() -> Response<Cow<'static, [u8]>> {
    not_found()
}

pub fn serve(path: &str, theme: &Theme, dir: &Path) -> Response<Cow<'static, [u8]>> {
    let p = path.trim_start_matches('/');
    let (kind, body): (&str, Cow<'static, [u8]>) = match p {
        "theme.css" => ("text/css; charset=utf-8", theme_css(theme, dir).into_bytes().into()),
        "background" => match std::fs::read(dir.join("background")) {
            Ok(b) => (image_type(&b).unwrap_or("application/octet-stream"), b.into()),
            Err(_) => return not_found(),
        },
        "tongue.js" => ("text/javascript; charset=utf-8", format!("const TONGUE={};\n{}", crate::tongue::BOOK, include_str!("../ui/tongue.js")).into_bytes().into()),
        _ if p.ends_with(".html") && crate::tongue::english() => match embedded(p) {
            Some(b) => ("text/html; charset=utf-8", crate::tongue::page(b).into()),
            None => return not_found(),
        },
        _ => match embedded(p) {
            Some(b) => (
                match p.rsplit('.').next() {
                    Some("html") => "text/html; charset=utf-8",
                    Some("js") => "text/javascript; charset=utf-8",
                    Some("css") => "text/css; charset=utf-8",
                    _ => "font/woff2",
                },
                b.into(),
            ),
            None => return not_found(),
        },
    };
    Response::builder()
        .header("content-type", kind)
        .header("content-security-policy", CSP)
        .header("x-content-type-options", "nosniff")
        .header("cache-control", if p.starts_with("fonts/") { "max-age=31536000" } else { "no-store" })
        .body(body)
        .unwrap()
}

fn not_found() -> Response<Cow<'static, [u8]>> {
    Response::builder().status(StatusCode::NOT_FOUND).body(Cow::Borrowed(&b""[..])).unwrap()
}

pub fn image_type(b: &[u8]) -> Option<&'static str> {
    match b {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

/// (id, название, bg, surface, text, accent, glass, светлая)
/// accent — основной цвет действий, glass — второй цвет «витража».
pub const PRESETS: [(&str, &str, [&str; 5], bool); 6] = [
    ("sobor", "Ночной собор", ["#171624", "#24223a", "#e4e0ee", "#d3a94f", "#5f86d9"], false),
    ("messa", "Багровая месса", ["#1d0f16", "#301a24", "#efe0dc", "#e8657a", "#b98a5a"], false),
    ("sklep", "Склеп", ["#161b1a", "#242c2a", "#dbe2dc", "#8fb58a", "#8d9fb0"], false),
    ("voron", "Воронье крыло", ["#000000", "#15151d", "#d9d8e6", "#9a86e8", "#3f9c96"], false),
    ("vitrazh", "Витраж", ["#1b1230", "#2c1d4a", "#f0e6f7", "#f0a63a", "#d1499a"], false),
    ("izvestnyak", "Известняк", ["#cdd0d3", "#e3e5e7", "#1f1b2b", "#7a1f3d", "#2f4f86"], true),
];

/// Цвет попадает в CSS, поэтому принимается только #rrggbb.
fn hex(s: &str) -> Option<[u8; 3]> {
    let h = s.strip_prefix('#')?;
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    let b = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    Some([b(0)?, b(2)?, b(4)?])
}

fn luminance(c: [u8; 3]) -> f32 {
    let f = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

pub fn palette(t: &Theme) -> ([String; 5], bool) {
    let p = PRESETS.iter().find(|p| p.0 == t.preset).unwrap_or(&PRESETS[0]);
    let mut c = p.2.map(String::from);
    for (i, k) in ["bg", "surface", "text", "accent", "glass"].iter().enumerate() {
        if let Some(v) = t.colors.get(*k).filter(|v| hex(v).is_some()) {
            c[i] = v.clone();
        }
    }
    let light = luminance(hex(&c[0]).unwrap()) > 0.35;
    (c, light)
}

pub fn theme_css(t: &Theme, dir: &Path) -> String {
    let (c, light) = palette(t);
    // Надпись на кнопке выбирается по контрасту, чтобы любой свой цвет оставался читаемым.
    let accent = hex(&c[3]).unwrap();
    let on = if contrast(accent, [0x12, 0x10, 0x18]) >= contrast(accent, [255; 3]) { "#121018" } else { "#ffffff" };
    let heading = match t.heading_font.as_str() {
        "ruslan" => "'Ruslan Display'",
        "cormorant" => "'Cormorant Unicase'",
        "oldstandard" => "'Old Standard TT'",
        _ => "'Alegreya SC'",
    };
    // Форма вкладок, карточек и кнопок.
    let (tab, card, radius) = match t.corners.as_str() {
        "round" => ("inset(0 round 10px 10px 0 0)", "inset(0 round 14px)", 9),
        "square" => ("none", "none", 0),
        _ => (
            "polygon(10px 0,calc(100% - 10px) 0,100% 10px,100% 100%,0 100%,0 10px)",
            "polygon(14px 0,100% 0,100% calc(100% - 14px),calc(100% - 14px) 100%,0 100%,0 14px)",
            0,
        ),
    };
    let bg = if dir.join("background").is_file() { "url(/background)" } else { "none" };
    let low = match t.corners.as_str() {
        "round" => "inset(0 round 0 0 10px 10px)",
        "square" => "none",
        _ => "polygon(0 0,100% 0,100% calc(100% - 10px),calc(100% - 10px) 100%,10px 100%,0 calc(100% - 10px))",
    };
    let still = if t.motion { "" } else { "*,*::before,*::after,::view-transition-group(*){animation:none!important;transition:none!important}" };
    format!(
        ":root{{color-scheme:{};--bg:{};--surface:{};--text:{};--accent:{};--glass:{};--on-accent:{on};--heading:{heading};\
         --fs:{}px;--gap:{}px;--radius:{radius}px;--tab-clip:{tab};--card-clip:{card};--bgimg:{bg};--dim:{}%;--tab-low:{low};--still:{}}}\n{still}\n{}",
        if light { "light" } else { "dark" },
        c[0], c[1], c[2], c[3], c[4],
        t.font_size.clamp(12, 24),
        if t.compact { 10 } else { 18 },
        t.background_dim.min(100),
        if t.motion { 0 } else { 1 },
        t.custom_css
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_is_readable() {
        for p in PRESETS {
            let c = p.2.map(|x| hex(x).unwrap());
            assert!(contrast(c[2], c[0]) > 7.0, "{} текст", p.0);
            assert!(contrast(c[2], c[1]) > 7.0, "{} текст на панели", p.0);
            assert!(contrast(c[3], c[0]) > 4.5, "{} акцент", p.0);
            assert!(contrast(c[4], c[0]) > 3.0, "{} стекло", p.0);
            let mut t = Theme::default();
            t.preset = p.0.into();
            assert_eq!(palette(&t).1, p.3);
        }
    }

    #[test]
    fn colors_cannot_inject_css() {
        let mut t = Theme::default();
        t.colors.insert("bg".into(), "red;}body{display:none".into());
        t.colors.insert("accent".into(), "#ёё".into());
        assert_eq!(palette(&t).0[0], "#171624");
        t.colors.insert("bg".into(), "#ffffff".into());
        assert!(palette(&t).1);
    }

    #[test]
    fn sites_cannot_load_browser_files() {
        let h = |k: &'static str, v: &str| {
            let mut m = wry::http::HeaderMap::new();
            m.insert(k, v.parse().unwrap());
            m
        };
        assert!(foreign(&h("sec-fetch-site", "cross-site")));
        assert!(foreign(&h("referer", "https://evil.example/")));
        assert!(foreign(&h("origin", "http://vigil.localhost.evil.example")));
        assert!(!foreign(&h("sec-fetch-site", "same-origin")));
        assert!(!foreign(&h("sec-fetch-site", "none")));
        assert!(!foreign(&h("referer", &format!("{}/home.html", crate::url::ORIGIN))));
        assert!(!foreign(&Default::default()));
    }

    #[test]
    fn serves_only_known_files() {
        let d = std::env::temp_dir();
        assert_eq!(serve("/home.html", &Theme::default(), &d).status(), 200);
        assert_eq!(serve("/../settings.json", &Theme::default(), &d).status(), 404);
    }
}
