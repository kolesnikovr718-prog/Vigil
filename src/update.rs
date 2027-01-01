//! Обновление самого Vigil. Описание новой версии подписано ключом Ed25519: без верной подписи и совпавшей суммы ничего не ставится.
//! Адрес и открытый ключ задаются при сборке: VIGIL_UPDATE_URL и VIGIL_UPDATE_KEY. Без них браузер об обновлениях не спрашивает.
use crate::http;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const URL: Option<&str> = option_env!("VIGIL_UPDATE_URL");
const KEY: Option<&str> = option_env!("VIGIL_UPDATE_KEY");
const LIMIT: u64 = 400 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct New {
    pub version: String,
    pub notes: String,
    url: String,
    size: u64,
    sha256: String,
}

pub fn ready() -> bool {
    URL.is_some_and(|u| u.starts_with("https://") || cfg!(debug_assertions) || u.starts_with("http://127.0.0.1:")) && KEY.and_then(unhex).is_some_and(|k| k.len() == 32)
}

fn system() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "mac-arm64",
        ("macos", _) => "mac-x64",
        ("windows", _) => "windows-x64",
        _ => "other",
    }
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    (s.len() % 2 == 0 && s.is_ascii()).then(|| (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect())?
}

fn number(v: &str) -> Option<[u32; 3]> {
    let mut p = v.trim_start_matches('v').split('.').map(|x| x.parse::<u32>().ok());
    let n = [p.next()??, p.next()??, p.next()??];
    p.next().is_none().then_some(n)
}

/// Проверяет подпись и достаёт сведения для этой системы. `None` — обновляться не на что.
fn read(text: &[u8], sign: &str, key: &str, now: &str, system: &str) -> Result<Option<New>, String> {
    let (key, sign) = (unhex(key).ok_or("ключ обновлений испорчен")?, unhex(sign).ok_or("подпись обновления испорчена")?);
    ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, key).verify(text, &sign).map_err(|_| "подпись обновления не сошлась, оно не установлено")?;
    let v: Value = serde_json::from_slice(text).map_err(|_| "описание обновления не разобрать")?;
    let version = v["version"].as_str().unwrap_or_default().to_string();
    // Старая версия с настоящей подписью вернула бы закрытые дыры, поэтому назад не идём.
    if number(&version).ok_or("в описании обновления нет версии")? <= number(now).unwrap_or_default() {
        return Ok(None);
    }
    let f = &v["files"][system];
    if f.is_null() {
        return Ok(None);
    }
    let (url, sha256, size) = (f["url"].as_str().unwrap_or_default(), f["sha256"].as_str().unwrap_or_default(), f["size"].as_u64().unwrap_or(0));
    if !(url.starts_with("https://") || url.starts_with("http://127.0.0.1:")) || sha256.len() != 64 || size == 0 || size > LIMIT {
        return Err("в описании обновления неверный файл".into());
    }
    Ok(Some(New { version, notes: v["notes"].as_str().unwrap_or_default().chars().take(4000).collect(), url: url.into(), size, sha256: sha256.to_lowercase() }))
}

pub fn check() -> Result<Option<New>, String> {
    let (Some(url), Some(key), true) = (URL, KEY, ready()) else { return Err("в этой сборке не задан адрес обновлений".into()) };
    let text = http::get(url, None, 20)?;
    let sign = http::get(&format!("{url}.sig"), None, 20)?;
    read(&text, &String::from_utf8_lossy(&sign), key, env!("CARGO_PKG_VERSION"), system())
}

fn home(dir: &Path) -> PathBuf {
    dir.join("update")
}

/// Скачивает и готовит установку. Рабочий браузер при этом не меняется.
pub fn fetch(dir: &Path, new: &New, told: impl Fn(u64, u64)) -> Result<(), String> {
    let home = home(dir);
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).map_err(|e| e.to_string())?;
    let r = load(&home, new, &told).and_then(|f| unpack(&home, &f)).and_then(|_| fs::write(home.join("ready"), &new.version).map_err(|e| e.to_string()));
    if r.is_err() {
        let _ = fs::remove_dir_all(&home);
    }
    r
}

fn load(home: &Path, new: &New, told: &dyn Fn(u64, u64)) -> Result<PathBuf, String> {
    let file = home.join(if cfg!(windows) { "Vigil-setup.exe" } else { "Vigil.zip" });
    let mut res = http::agent().get(&new.url).call().map_err(|e| format!("обновление не скачалось: {e}"))?;
    if res.status().as_u16() != 200 {
        return Err(format!("обновление не скачалось: сервер ответил кодом {}", res.status().as_u16()));
    }
    let mut src = res.body_mut().as_reader().take(new.size + 1);
    let mut dst = fs::File::create(&file).map_err(|e| e.to_string())?;
    let (mut hash, mut buf, mut done, mut last) = (Sha256::new(), vec![0u8; 128 << 10], 0u64, 0u64);
    loop {
        let n = src.read(&mut buf).map_err(|e| format!("обновление не скачалось: {e}"))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        dst.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        done += n as u64;
        if done - last > 1 << 20 {
            last = done;
            told(done, new.size);
        }
    }
    let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if done != new.size || sum != new.sha256 {
        return Err("файл обновления повреждён или подменён, он удалён".into());
    }
    Ok(file)
}

#[cfg(target_os = "macos")]
fn unpack(home: &Path, file: &Path) -> Result<(), String> {
    use std::process::Command;
    let ok = Command::new("/usr/bin/ditto").args(["-xk"]).arg(file).arg(home).status().is_ok_and(|s| s.success());
    let app = home.join("Vigil.app");
    if !ok || !app.join("Contents/MacOS/Vigil").is_file() {
        return Err("архив обновления не распаковался".into());
    }
    if !Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict"]).arg(&app).status().is_ok_and(|s| s.success()) {
        return Err("программа в обновлении повреждена".into());
    }
    let _ = fs::remove_file(file);
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn unpack(_: &Path, _: &Path) -> Result<(), String> {
    Ok(())
}

/// Версия, которая скачана, проверена и ждёт установки.
pub fn waiting(dir: &Path) -> Option<String> {
    let v = fs::read_to_string(home(dir).join("ready")).ok()?;
    if number(&v)? > number(env!("CARGO_PKG_VERSION"))? {
        return Some(v);
    }
    let _ = fs::remove_dir_all(home(dir));
    None
}

/// Ставит подготовленную версию. Вызывается, когда браузер уже всё сохранил и закрывается.
pub fn apply(dir: &Path, again: bool) -> Result<(), String> {
    waiting(dir).ok_or("обновления нет")?;
    #[cfg(target_os = "macos")]
    {
        let exe = std::env::current_exe().and_then(|e| e.canonicalize()).map_err(|e| e.to_string())?;
        let app = exe.ancestors().nth(3).filter(|a| a.extension().is_some_and(|x| x == "app")).ok_or("Vigil запущен не из программы Vigil.app")?;
        swap(app, &home(dir).join("Vigil.app"))?;
        let _ = fs::remove_dir_all(home(dir));
        if again {
            let _ = std::process::Command::new("/bin/sh")
                .args(["-c", "while /bin/kill -0 \"$1\" 2>/dev/null; do /bin/sleep 0.2; done; /usr/bin/open \"$0\""])
                .arg(app)
                .arg(std::process::id().to_string())
                .spawn();
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let (exe, setup) = (std::env::current_exe().map_err(|e| e.to_string())?, home(dir).join("Vigil-setup.exe"));
        // Установщик сам дождётся закрытия браузера. Потом запускаем Vigil, даже если установка не удалась: останется прежняя версия.
        let after = if again { format!(" & start \"\" \"{}\"", exe.display()) } else { String::new() };
        std::process::Command::new("cmd").raw_arg(format!("/C \"\"{}\" /S{after}\"", setup.display())).creation_flags(0x0800_0000).spawn().map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    let _ = again;
    Ok(())
}

/// Меняет программу целиком: сначала копия рядом, потом два переименования. При сбое прежняя возвращается на место.
#[cfg(target_os = "macos")]
fn swap(app: &Path, new: &Path) -> Result<(), String> {
    let beside = |n: &str| app.with_file_name(n);
    let (fresh, old) = (beside(".Vigil-update-new.app"), beside(".Vigil-update-old.app"));
    for p in [&fresh, &old] {
        if p.exists() {
            fs::remove_dir_all(p).map_err(|e| e.to_string())?;
        }
    }
    let no = |e: std::io::Error| format!("нет прав заменить {}: {e}", app.display());
    if !std::process::Command::new("/usr/bin/ditto").arg(new).arg(&fresh).status().is_ok_and(|s| s.success()) {
        let _ = fs::remove_dir_all(&fresh);
        return Err(format!("нет прав записать рядом с {}", app.display()));
    }
    fs::rename(app, &old).map_err(no)?;
    if let Err(e) = fs::rename(&fresh, app) {
        let _ = fs::rename(&old, app);
        let _ = fs::remove_dir_all(&fresh);
        return Err(no(e));
    }
    let _ = fs::remove_dir_all(&old);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{Ed25519KeyPair, KeyPair};

    fn hex(b: &[u8]) -> String {
        b.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn only_a_newer_signed_version_is_accepted() {
        let pair = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let key = hex(pair.public_key().as_ref());
        let text = |v: &str, url: &str| format!(r#"{{"version":"{v}","notes":"Что нового","files":{{"mac-arm64":{{"url":"{url}","size":10,"sha256":"{}"}}}}}}"#, "a".repeat(64));
        let sign = |t: &str| hex(pair.sign(t.as_bytes()).as_ref());
        let good = text("1.10.0", "https://a.com/v.zip");
        let r = |t: &str, s: &str, sys: &str| read(t.as_bytes(), s, &key, "1.9.3", sys);
        assert_eq!(r(&good, &sign(&good), "mac-arm64").unwrap().unwrap().version, "1.10.0");
        assert_eq!(r(&good, &sign(&good), "windows-x64").unwrap(), None, "для этой системы файла нет");
        for old in ["1.9.3", "1.2.0"] {
            let t = text(old, "https://a.com/v.zip");
            assert_eq!(r(&t, &sign(&t), "mac-arm64").unwrap(), None);
        }
        // Чужая подпись, правка после подписи, другой ключ, незащищённый адрес.
        assert!(r(&good.replace("a.com", "b.com"), &sign(&good), "mac-arm64").is_err());
        let other = Ed25519KeyPair::from_seed_unchecked(&[8; 32]).unwrap();
        assert!(r(&good, &hex(other.sign(good.as_bytes()).as_ref()), "mac-arm64").is_err());
        assert!(r(&good, "", "mac-arm64").is_err() && r(&good, "zz", "mac-arm64").is_err());
        let http = text("2.0.0", "http://a.com/v.zip");
        assert!(r(&http, &sign(&http), "mac-arm64").is_err());
    }

    #[test]
    fn damaged_file_is_not_kept() {
        let (url, _) = crate::testserver::start(|_, _| "0123456789".into());
        let dir = std::env::temp_dir().join(format!("vigil-up-{}", crate::random_u64()));
        fs::create_dir_all(&dir).unwrap();
        let new = |sha: String, size| New { version: "99.0.0".into(), notes: String::new(), url: url.clone(), size, sha256: sha };
        let good = hex(&Sha256::digest(b"0123456789"));
        for n in [new("b".repeat(64), 10), new(good.clone(), 9), new(good, 11)] {
            assert!(fetch(&dir, &n, |_, _| ()).unwrap_err().contains("повреждён"));
            assert!(!home(&dir).exists() && waiting(&dir).is_none());
        }
    }

    /// Весь путь на Windows: описание, подпись, загрузка, установщик. Нужны адрес и ключ при сборке и сервер с файлами.
    #[test]
    #[ignore = "ставит Vigil в эту систему"]
    fn real_update() {
        let dir = std::env::temp_dir().join(format!("vigil-real-{}", crate::random_u64()));
        fs::create_dir_all(&dir).unwrap();
        let new = check().unwrap().expect("новая версия");
        fetch(&dir, &new, |_, _| ()).unwrap();
        assert_eq!(waiting(&dir), Some(new.version));
        apply(&dir, false).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn swap_replaces_the_whole_program() {
        let dir = std::env::temp_dir().join(format!("vigil-swap-{}", crate::random_u64()));
        let (app, new) = (dir.join("Vigil.app"), dir.join("up/Vigil.app"));
        for (p, f) in [(&app, "old"), (&new, "new")] {
            fs::create_dir_all(p).unwrap();
            fs::write(p.join(f), f).unwrap();
        }
        swap(&app, &new).unwrap();
        assert!(app.join("new").exists() && !app.join("old").exists());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2, "временных копий не осталось");
    }
}
