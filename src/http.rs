//! Один общий HTTP-клиент на системном TLS.
use serde_json::Value;
use std::io::Read;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::Agent;

pub fn agent() -> &'static Agent {
    static A: OnceLock<Agent> = OnceLock::new();
    A.get_or_init(|| {
        Agent::config_builder()
            .tls_config(
                TlsConfig::builder()
                    .provider(TlsProvider::NativeTls)
                    .root_certs(RootCerts::PlatformVerifier)
                    .build(),
            )
            .timeout_connect(Some(Duration::from_secs(10)))
            .http_status_as_error(false)
            .user_agent(concat!("Mozilla/5.0 (Windows NT 10.0; Win64; x64) Vigil/", env!("CARGO_PKG_VERSION")))
            .build()
            .new_agent()
    })
}

fn status_text(code: u16, body: &str) -> String {
    let detail = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| {
            let e = &v["error"];
            e["message"].as_str().or(e.as_str()).map(String::from)
        })
        .unwrap_or_default();
    let base = match code {
        401 | 403 => "сервер отклонил ключ или доступ".to_string(),
        404 => "сервер не нашёл этот адрес или модель".to_string(),
        429 => "превышен лимит запросов или закончился баланс".to_string(),
        _ => format!("сервер ответил кодом {code}"),
    };
    if detail.is_empty() {
        base
    } else {
        format!("{base}: {}", detail.chars().take(200).collect::<String>())
    }
}

/// Человеку важно, что делать, а не как называется ошибка сокета.
fn offline(e: ureq::Error) -> String {
    use ureq::Error::*;
    match e {
        HostNotFound => "нет связи: сервер не найден, проверьте интернет".into(),
        ConnectionFailed => "нет связи: сервер не принял соединение".into(),
        Timeout(_) => "нет связи: сервер не ответил вовремя".into(),
        Io(e) if e.to_string().contains("lookup") => "нет связи: сервер не найден, проверьте интернет".into(),
        Io(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => "нет связи: сервер не принял соединение".into(),
        e => format!("нет связи: {e}"),
    }
}

type Resp = ureq::http::Response<ureq::Body>;

/// До какого времени фоновые запросы уступают сеть открываемой странице, в миллисекундах от запуска.
static YIELD: AtomicU64 = AtomicU64::new(0);
/// Дольше фон не ждёт: страница может грузиться бесконечно.
const PATIENCE: u64 = 20_000;

fn clock() -> u64 {
    static T: OnceLock<Instant> = OnceLock::new();
    T.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Человек открывает страницу (`true`) или она загрузилась. На медленной связи новости и патчи отнимали бы у неё канал.
pub fn give_way(on: bool) {
    YIELD.store(if on { clock() + PATIENCE } else { 0 }, Ordering::Relaxed);
}

fn stand_aside() {
    while clock() < YIELD.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(80));
    }
}

/// Перенаправление увело бы ключ или данные на сервер, на который согласия не было.
const STAY: u32 = 0;

fn finish(res: Result<Resp, ureq::Error>, limit: u64) -> Result<Vec<u8>, String> {
    let mut res = res.map_err(offline)?;
    let code = res.status().as_u16();
    let mut buf = vec![];
    res.body_mut()
        .as_reader()
        .take(limit)
        .read_to_end(&mut buf)
        .map_err(|e| format!("ответ оборвался: {e}"))?;
    judge(code, buf)
}

fn judge(code: u16, buf: Vec<u8>) -> Result<Vec<u8>, String> {
    if (300..400).contains(&code) {
        return Err("сервер перенаправляет запрос на другой адрес: укажите его в настройках напрямую".into());
    }
    if !(200..300).contains(&code) {
        return Err(status_text(code, &String::from_utf8_lossy(&buf)));
    }
    Ok(buf)
}

pub fn get(url: &str, key: Option<&str>, timeout: u64) -> Result<Vec<u8>, String> {
    // С ключом ходят по просьбе человека, а на этот же компьютер запросы сеть не занимают.
    let back = key.is_none() && !url.starts_with("http://127.0.0.1");
    if back {
        stand_aside();
    }
    // Чтение тоже останавливается, поэтому ожидание прибавляется к сроку.
    let c = agent().get(url).config().timeout_global(Some(Duration::from_secs(timeout) + if back { Duration::from_millis(PATIENCE) } else { Duration::ZERO }));
    let mut r = if key.is_some() { c.max_redirects(STAY).max_redirects_will_error(false) } else { c }.build();
    if let Some(k) = key {
        r = r.header("authorization", format!("Bearer {k}"));
    }
    if !back {
        return finish(r.call(), 24 << 20);
    }
    let mut res = r.call().map_err(offline)?;
    let code = res.status().as_u16();
    let (mut src, mut buf) = (res.body_mut().as_reader().take(24 << 20), vec![]);
    loop {
        stand_aside();
        if src.by_ref().take(32 << 10).read_to_end(&mut buf).map_err(|e| format!("ответ оборвался: {e}"))? == 0 {
            break;
        }
    }
    drop(src);
    judge(code, buf)
}

/// Ответ вместе с кодом, без перенаправлений: в адресе может быть ключ.
pub fn get_raw(url: &str, timeout: u64) -> Result<(u16, Vec<u8>), String> {
    let r = agent().get(url).config().timeout_global(Some(Duration::from_secs(timeout))).max_redirects(STAY).max_redirects_will_error(false).build();
    let mut res = r.call().map_err(offline)?;
    let mut buf = vec![];
    res.body_mut().as_reader().take(24 << 20).read_to_end(&mut buf).map_err(|e| format!("ответ оборвался: {e}"))?;
    Ok((res.status().as_u16(), buf))
}

/// Запрос к сервису синхронизации: код ответа важен, перенаправления запрещены, иначе токен ушёл бы на чужой адрес.
pub fn service(method: &str, url: &str, key: Option<&str>, body: Option<&Value>) -> Result<(u16, Vec<u8>), String> {
    let wait = Some(Duration::from_secs(30));
    let auth = key.map(|k| format!("Bearer {k}"));
    let res = if method == "GET" {
        let mut r = agent().get(url).config().timeout_global(wait).max_redirects(STAY).max_redirects_will_error(false).build();
        if let Some(a) = auth {
            r = r.header("authorization", a);
        }
        r.call()
    } else {
        let mut r = agent().post(url).config().timeout_global(wait).max_redirects(STAY).max_redirects_will_error(false).build().header("content-type", "application/json");
        if let Some(a) = auth {
            r = r.header("authorization", a);
        }
        r.send(body.unwrap_or(&Value::Null).to_string().as_bytes())
    };
    let mut res = res.map_err(offline)?;
    let mut buf = vec![];
    res.body_mut().as_reader().take(64 << 20).read_to_end(&mut buf).map_err(|e| format!("нет связи: ответ оборвался: {e}"))?;
    Ok((res.status().as_u16(), buf))
}

pub fn get_json(url: &str, key: Option<&str>) -> Result<Value, String> {
    serde_json::from_slice(&get(url, key, 20)?).map_err(|_| "сервер прислал непонятный ответ".into())
}

pub fn post(url: &str, key: Option<&str>, kind: &str, body: &[u8], timeout: u64) -> Result<Vec<u8>, String> {
    let mut r = agent()
        .post(url)
        .config()
        .timeout_global(Some(Duration::from_secs(timeout)))
        .max_redirects(STAY)
        .max_redirects_will_error(false)
        .build()
        .header("content-type", kind);
    if let Some(k) = key {
        r = r.header("authorization", format!("Bearer {k}"));
    }
    finish(r.send(body), 64 << 20)
}

pub fn post_json(url: &str, key: Option<&str>, body: &Value, timeout: u64) -> Result<Vec<u8>, String> {
    post(url, key, "application/json", body.to_string().as_bytes(), timeout)
}

/// multipart/form-data с одним WAV-файлом.
pub fn multipart(fields: &[(&str, &str)], wav: &[u8]) -> (String, Vec<u8>) {
    let b = format!("vigil{:016x}", crate::random_u64());
    let mut out = Vec::with_capacity(wav.len() + 1024);
    for (k, v) in fields {
        let v = v.replace(['\r', '\n'], " ");
        out.extend(
            format!("--{b}\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").into_bytes(),
        );
    }
    out.extend(
        format!("--{b}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a.wav\"\r\nContent-Type: audio/wav\r\n\r\n")
            .into_bytes(),
    );
    out.extend_from_slice(wav);
    out.extend(format!("\r\n--{b}--\r\n").into_bytes());
    (format!("multipart/form-data; boundary={b}"), out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn background_waits_for_the_page() {
        give_way(true);
        let t = Instant::now();
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(300));
            give_way(false);
        });
        stand_aside();
        let waited = t.elapsed().as_millis();
        assert!((250..2000).contains(&waited), "{waited}");
        let t = Instant::now();
        stand_aside();
        assert!(t.elapsed().as_millis() < 50, "без открываемой страницы ждать нечего");
    }
}
