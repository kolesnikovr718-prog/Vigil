//! Запуск сервиса и управление аккаунтами из командной строки.
use std::path::Path;
use std::sync::Arc;
use vigil_sync::{serve, Store};

const HELP: &str = "vigil-sync: сервис синхронизации Vigil

  vigil-sync serve [--data sync.db] [--listen 127.0.0.1:8787] [--behind-tls]
  vigil-sync add <логин> [--data sync.db]        пароль читается из стандартного ввода
  vigil-sync password <логин> [--data sync.db]   сменить пароль и вывести все устройства
  vigil-sync remove <логин> [--data sync.db]     удалить аккаунт со всеми данными

Сервис говорит по обычному HTTP и поэтому слушает только этот компьютер. Для доступа по сети
поставьте перед ним прокси с HTTPS (пример в README) и добавьте --behind-tls, если прокси на другой машине.";

fn run() -> Result<(), String> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut take = |name: &str, default: &str| match args.iter().position(|a| a == name) {
        Some(i) if i + 1 < args.len() => {
            args.remove(i);
            Ok(args.remove(i))
        }
        Some(_) => Err(format!("после {name} нужно значение")),
        None => Ok(default.to_string()),
    };
    let (data, listen) = (take("--data", "sync.db")?, take("--listen", "127.0.0.1:8787")?);
    let open = args.iter().position(|a| a == "--behind-tls").map(|i| args.remove(i)).is_some();
    let store = || Store::open(Path::new(&data)).map_err(|e| format!("не открыть базу {data}: {e}"));
    let password = || {
        eprintln!("Введите пароль (от 10 знаков) и нажмите Enter:");
        let mut s = String::new();
        std::io::stdin().read_line(&mut s).map_err(|e| e.to_string())?;
        Ok::<_, String>(s.trim_end_matches(['\r', '\n']).to_string())
    };
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["serve"] => {
            let local = listen.parse::<std::net::SocketAddr>().is_ok_and(|a| a.ip().is_loopback());
            if !local && !open {
                return Err(format!("{listen} виден из сети, а соединение не зашифровано: пароли и закладки можно было бы перехватить.\nСлушайте 127.0.0.1 за прокси с HTTPS или добавьте --behind-tls, если прокси на другой машине."));
            }
            let (_, threads) = serve(Arc::new(store()?), &listen)?;
            println!("Сервис слушает http://{listen}, база {data}. Остановить: Ctrl+C");
            for t in threads {
                let _ = t.join();
            }
            Ok(())
        }
        ["add", login] => store()?.add_user(login, &password()?).map(|()| println!("Аккаунт создан")),
        ["password", login] => store()?.set_password(login, &password()?).map(|()| println!("Пароль сменён, устройства выведены")),
        ["remove", login] => store()?.remove_user(login).map(|()| println!("Аккаунт удалён")),
        _ => Err(HELP.into()),
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
