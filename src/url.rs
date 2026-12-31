//! Разбор адресной строки и проверка внутренних страниц.

pub fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn page(name: &str) -> String {
    format!("vigil://localhost/{name}.html")
}

/// Только эти страницы получают доступ к настройкам и командам браузера.
/// В Windows протокол `vigil://` превращается в `http://vigil.localhost/`.
pub fn is_internal(u: &str) -> bool {
    u.strip_prefix(ORIGIN).is_some_and(|r| r.starts_with('/'))
}

/// Источник своих страниц целиком: схема, имя и порт. Сравнивается точно, без частичных совпадений.
pub const ORIGIN: &str = if cfg!(windows) { "http://vigil.localhost" } else { "vigil://localhost" };

/// Выполнить только на своей странице. Проверка внутри скрипта закрывает и тот миг,
/// когда вкладка уже ушла на сайт, а окно об этом ещё не узнало.
pub fn only_own(js: &str) -> String {
    format!("if(location.protocol+'//'+location.host==='{ORIGIN}'){{{js}}}")
}

/// Можно ли отдать ссылку программе вне браузера. Спрашивает человека сам движок,
/// а здесь отсекаются схемы, которыми сайты запускают системные средства Windows.
pub fn external_ok(u: &str, by_user: bool) -> bool {
    let scheme = u.split(':').next().unwrap_or("").to_ascii_lowercase();
    const NEVER: [&str; 16] = [
        "file", "javascript", "vbscript", "data", "blob", "about", "vigil", "shell", "ms-msdt", "search-ms", "search",
        "ms-officecmd", "ms-appinstaller", "ms-cxh", "ms-cxh-full", "mk",
    ];
    by_user && !scheme.is_empty() && !NEVER.contains(&scheme.as_str())
}

/// Как адрес выглядит для пользователя и в сохранённой сессии.
pub fn display(u: &str) -> String {
    match u.strip_prefix("http://vigil.localhost/") {
        Some(rest) => format!("vigil://localhost/{rest}"),
        None => u.to_string(),
    }
}

/// Обратное преобразование: WebView2 не умеет переходить на `vigil://` напрямую.
pub fn native(u: &str) -> String {
    match u.strip_prefix("vigil://localhost/") {
        Some(rest) if cfg!(windows) => format!("http://vigil.localhost/{rest}"),
        _ => u.to_string(),
    }
}

pub fn resolve(input: &str, engine: &str) -> String {
    let t = input.trim();
    if t.is_empty() {
        return page("home");
    }
    let low = t.to_lowercase();
    if ["http://", "https://", "vigil://localhost/"].iter().any(|p| low.starts_with(p)) {
        return t.to_string();
    }
    let host = t.split(['/', '?', '#']).next().unwrap_or("");
    let (name, port) = host.rsplit_once(':').map_or((host, None), |(n, p)| (n, Some(p)));
    let port_ok = port.is_none_or(|p| p.parse::<u16>().is_ok());
    let local = name == "localhost" || name.parse::<std::net::Ipv4Addr>().is_ok();
    let tld = name.rsplit('.').next().unwrap_or("");
    let domain = name.contains('.')
        && !name.starts_with('.')
        && tld.chars().count() >= 2
        && tld.chars().all(char::is_alphabetic)
        && name.chars().all(|c| c.is_alphanumeric() || c == '.' || c == '-');
    if !t.contains(char::is_whitespace) && port_ok && (local || domain) {
        return format!("{}{t}", if local { "http://" } else { "https://" });
    }
    let q = encode(t);
    match engine {
        "yandex" => format!("https://yandex.ru/search/?text={q}"),
        "duckduckgo" => format!("https://duckduckgo.com/?q={q}"),
        "bing" => format!("https://www.bing.com/search?q={q}"),
        _ => format!("https://www.google.com/search?q={q}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn address_or_search() {
        for (i, want) in [
            ("twitch.tv/x", "https://twitch.tv/x"),
            ("https://a.b", "https://a.b"),
            ("localhost:3000/a", "http://localhost:3000/a"),
            ("192.168.0.1", "http://192.168.0.1"),
            ("пример.рф", "https://пример.рф"),
            ("патч 1.2", "https://www.google.com/search?q=%D0%BF%D0%B0%D1%82%D1%87%201.2"),
            ("cs2", "https://www.google.com/search?q=cs2"),
            ("1.2", "https://www.google.com/search?q=1.2"),
            ("javascript:alert(1)", "https://www.google.com/search?q=javascript%3Aalert%281%29"),
            ("", "vigil://localhost/home.html"),
        ] {
            assert_eq!(resolve(i, "google"), want);
        }
    }

    #[test]
    fn games_open_but_system_tools_do_not() {
        for u in ["steam://run/730", "discord://-/channels/1", "mailto:a@b.c", "tel:123"] {
            assert!(external_ok(u, true), "{u}");
            assert!(!external_ok(u, false), "без щелчка {u}");
        }
        for u in ["ms-msdt:/id", "SEARCH-MS:query=x", "file:///c:/x.exe", "vigil://localhost/settings.html", "shell:startup", ""] {
            assert!(!external_ok(u, true), "{u}");
        }
    }

    #[test]
    fn only_own_pages_are_trusted() {
        assert!(is_internal(&format!("{ORIGIN}/home.html")));
        for u in ["vigil://localhost", "http://vigil.localhost", "https://vigil.localhost/", "http://vigil.localhost:8080/", "http://vigil.localhost@evil/", "https://vigil.localhost.evil.com/", "vigil://localhost.evil/", "http://evil/?vigil://localhost/", "about:blank", ""] {
            assert!(!is_internal(u), "{u}");
        }
    }
}
