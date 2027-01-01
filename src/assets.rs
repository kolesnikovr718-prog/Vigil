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
    "import.html", "import.js", "start.html", "start.js", "loads.js", "player.js", "profiles.html", "profiles.js", "bookmarks.html", "bookmarks.js", "passwords.html", "passwords.js", "extensions.html", "extensions.js", "alerts.html", "alerts.js", "base.css", "common.js",
    "strip.html", "side.html", "side.js", "pins.js", "loose.html", "loose.js", "card.html", "card.js",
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
    // Надписи с сочетаниями меняются и в страницах, и в словаре: перевод продолжает их узнавать.
    let body = match std::str::from_utf8(&body) {
        // Метка на странице включает вид macOS ещё до первого кадра.
        Ok(s) if cfg!(target_os = "macos") && (p.ends_with(".js") || p.ends_with(".html")) => crate::keys::label(s).replacen("<html lang=\"ru\">", "<html lang=\"ru\" class=\"mac\">", 1).into_bytes().into(),
        _ => body,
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

/// Значок сайта, вложенный в адрес: такой можно и нарисовать, и разобрать на цвета.
#[cfg_attr(windows, allow(dead_code))]
pub fn icon_data(b: &[u8]) -> Option<String> {
    let kind = image_type(b).or_else(|| match b {
        [0, 0, 1, 0, ..] => Some("image/x-icon"),
        _ => String::from_utf8_lossy(&b[..b.len().min(600)]).contains("<svg").then_some("image/svg+xml"),
    })?;
    Some(format!("data:{kind};base64,{}", crate::encode64(b)))
}

/// (id, название, bg, surface, text, accent, glass, светлая)
/// accent — основной цвет действий, glass — второй цвет «витража».
pub const PRESETS: [(&str, &str, [&str; 5], bool); 9] = [
    ("sobor", "Ночной собор", ["#171624", "#24223a", "#e4e0ee", "#d3a94f", "#5f86d9"], false),
    ("messa", "Багровая месса", ["#1d0f16", "#301a24", "#efe0dc", "#e8657a", "#b98a5a"], false),
    ("sklep", "Склеп", ["#161b1a", "#242c2a", "#dbe2dc", "#8fb58a", "#8d9fb0"], false),
    ("voron", "Воронье крыло", ["#000000", "#15151d", "#d9d8e6", "#9a86e8", "#3f9c96"], false),
    ("vitrazh", "Витраж", ["#1b1230", "#2c1d4a", "#f0e6f7", "#f0a63a", "#d1499a"], false),
    ("izvestnyak", "Известняк", ["#cdd0d3", "#e3e5e7", "#1f1b2b", "#7a1f3d", "#2f4f86"], true),
    // Под игры: цвета по настроению самих игр, без чужих картинок и знаков.
    ("dota", "Dota 2", ["#15100f", "#271b19", "#efe4da", "#e8604c", "#7fa85c"], false),
    ("cs", "Counter-Strike 2", ["#10151b", "#1d2731", "#e4eaef", "#f2a531", "#5a9bd6"], false),
    ("poe", "Path of Exile 2", ["#0f0d0b", "#221a14", "#e9dfcc", "#c99455", "#6f9a9c"], false),
];

/// Цвета панелей, пока открыта страница игры. Порядок тот же, что у тем.
const LOOKS: [(&str, [&str; 5]); 13] = [
    ("dota2", ["#15100f", "#271b19", "#efe4da", "#e8604c", "#7fa85c"]),
    ("cs2", ["#10151b", "#1d2731", "#e4eaef", "#f2a531", "#5a9bd6"]),
    ("poe2", ["#0f0d0b", "#221a14", "#e9dfcc", "#c99455", "#6f9a9c"]),
    ("lol", ["#081420", "#122536", "#ece7d6", "#c9a557", "#3fa7b5"]),
    ("valorant", ["#10161d", "#1f2a35", "#f1ece6", "#ff6470", "#7fa3b5"]),
    ("apex", ["#160f10", "#2a1c1d", "#f0e6e2", "#ea5a4a", "#c08d4c"]),
    ("souls", ["#100f0c", "#23201a", "#ebe4d2", "#cfae5e", "#8a8f6a"]),
    ("minecraft", ["#11170f", "#20291c", "#e8eee2", "#7fc25a", "#a07b52"]),
    ("wow", ["#0f1420", "#1c2436", "#efe8d5", "#e2b03c", "#4f8fd0"]),
    ("overwatch", ["#12161f", "#212938", "#eef0f4", "#f79a2e", "#5aa9e0"]),
    ("fortnite", ["#130f24", "#231c3f", "#f0edfa", "#b18bff", "#3fb8e8"]),
    ("pubg", ["#14130f", "#27251c", "#eee9dc", "#efb02f", "#8b8f78"]),
    ("tarkov", ["#0f100f", "#1f211f", "#e2e3da", "#b7ad84", "#7d8a86"]),
];

fn paint(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// Смесь двух цветов: 0 — первый, 1 — второй.
fn mix(a: [u8; 3], b: [u8; 3], k: f32) -> [u8; 3] {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * k).round() as u8)
}

/// Надпись на кнопке выбирается по контрасту, чтобы любой свой цвет оставался читаемым.
fn over(accent: [u8; 3]) -> &'static str {
    if contrast(accent, [0x12, 0x10, 0x18]) >= contrast(accent, [255; 3]) { "#121018" } else { "#ffffff" }
}

/// Цвета панелей для игры: фон, панели, текст, акцент, второй цвет и надпись на акценте.
/// Светлая тема остаётся светлой: от игры в ней только оттенок.
pub fn tint(t: &Theme, game: &str) -> Option<[String; 6]> {
    let look = LOOKS.iter().find(|l| l.0 == game)?.1.map(|c| hex(c).unwrap_or_default());
    let (own, light) = palette(t);
    let own = own.map(|c| hex(&c).unwrap_or_default());
    let mut c = look;
    if light {
        let dark = |mut x: [u8; 3]| {
            for _ in 0..20 {
                if contrast(x, own[0]) >= 4.6 {
                    break;
                }
                x = mix(x, [0; 3], 0.12);
            }
            x
        };
        let bg = mix(own[0], look[3], 0.08);
        c = [bg, mix(own[1], look[3], 0.05), own[2], dark(look[3]), dark(look[4])];
    }
    if c == own {
        return None;
    }
    let on = over(c[3]).to_string();
    let [a, b, d, e, f] = c.map(paint);
    Some([a, b, d, e, f, on])
}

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
    let on = over(hex(&c[3]).unwrap());
    let heading = match t.heading_font.as_str() {
        "ruslan" => "'Ruslan Display'",
        "cormorant" => "'Cormorant Unicase'",
        "oldstandard" => "'Old Standard TT'",
        _ => "'Alegreya SC'",
    };
    // Форма вкладок, карточек и кнопок.
    let (tab, card, radius) = match t.corners.as_str() {
        "round" => ("inset(0 round 10px 10px 0 0)", "inset(0 round 12px)", 8),
        "square" => ("none", "none", 0),
        _ => (
            "polygon(10px 0,calc(100% - 10px) 0,100% 10px,100% 100%,0 100%,0 10px)",
            "polygon(14px 0,100% 0,100% calc(100% - 14px),calc(100% - 14px) 100%,0 100%,0 14px)",
            0,
        ),
    };
    // Окошки и карточки чуть круглее полей и кнопок, но форма у всех одна.
    let pop = if radius > 0 { radius + 4 } else { 0 };
    // Своя картинка важнее рисунка темы. Рисунок лежит под текстом и сам уже достаточно тёмный.
    let own = dir.join("background").is_file();
    let art = ["dota", "cs", "poe"].into_iter().find(|p| *p == t.preset && !own && !light);
    let bg = if own { "url(/background)".to_string() } else { art.map_or("none".into(), |p| format!("var(--art-{p})")) };
    // Заголовки темы, пока человек не выбрал шрифт сам.
    let titles = match art.filter(|_| t.heading_font == "alegreya") {
        Some("cs") => "h1,h2{font-family:var(--ui);font-weight:750;letter-spacing:-.01em}",
        Some("poe") => ":root{--heading:'Old Standard TT'}h1,h2{font-weight:700}",
        _ => "",
    };
    let low = match t.corners.as_str() {
        "round" => "inset(0 round 0 0 10px 10px)",
        "square" => "none",
        _ => "polygon(0 0,100% 0,100% calc(100% - 10px),calc(100% - 10px) 100%,10px 100%,0 calc(100% - 10px))",
    };
    let still = if t.motion { "" } else { "*,*::before,*::after,::view-transition-group(*){animation:none!important;transition:none!important}" };
    format!(
        ":root{{color-scheme:{};--bg:{};--surface:{};--text:{};--accent:{};--glass:{};--on-accent:{on};--heading:{heading};\
         --fs:{}px;--gap:{}px;--radius:{radius}px;--pop-r:{pop}px;--tab-clip:{tab};--card-clip:{card};--bgimg:{bg};--dim:{}%;--tab-low:{low};--still:{}}}\n{titles}{still}\n{}",
        if light { "light" } else { "dark" },
        c[0], c[1], c[2], c[3], c[4],
        t.font_size.clamp(12, 24),
        if t.compact { 10 } else { 18 },
        if art.is_some() { 0 } else { t.background_dim.min(100) },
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
    fn game_colors_stay_readable_in_every_theme() {
        for p in PRESETS {
            let t = Theme { preset: p.0.into(), ..Theme::default() };
            for g in &crate::games::GAMES {
                let Some(c) = tint(&t, g.id) else { continue };
                let c = c.map(|x| hex(&x).unwrap());
                assert!(contrast(c[2], c[0]) > 7.0 && contrast(c[2], c[1]) > 7.0, "{} в {}: текст", g.id, p.0);
                assert!(contrast(c[3], c[0]) > 4.5, "{} в {}: акцент", g.id, p.0);
                assert!(contrast(c[5], c[3]) > 4.0, "{} в {}: кнопка", g.id, p.0);
                assert_eq!(luminance(c[0]) > 0.35, p.3, "{} меняет светлую тему на тёмную", g.id);
            }
        }
        assert!(tint(&Theme { preset: "dota".into(), ..Theme::default() }, "dota2").is_none(), "цвета уже такие");
        assert!(tint(&Theme::default(), "chess").is_none());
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
    fn shortcuts_are_written_the_way_the_system_does() {
        let page = |p: &str| String::from_utf8(serve(p, &Theme::default(), &std::env::temp_dir()).into_body().into_owned()).unwrap();
        let (js, book) = (page("/shell.js"), page("/tongue.js"));
        let mac = cfg!(target_os = "macos");
        assert_eq!((js.contains("(⌘T)"), js.contains("(Ctrl+T)")), (mac, !mac));
        assert_eq!((book.contains("(⌘T)"), book.contains("(Ctrl+T)")), (mac, !mac), "словарь должен узнавать те же надписи");
        assert_eq!(crate::keys::label("Ctrl+Shift+N"), if mac { "⇧⌘N" } else { "Ctrl+Shift+N" });
    }

    #[test]
    fn serves_only_known_files() {
        let d = std::env::temp_dir();
        assert_eq!(serve("/home.html", &Theme::default(), &d).status(), 200);
        assert_eq!(serve("/../settings.json", &Theme::default(), &d).status(), 404);
    }
}
