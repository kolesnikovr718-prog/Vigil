//! Какой игровой профиль действует и почему. Чистая логика без окон и процессов.
use crate::config::Profile;

/// Запущенная программа. Путь Windows отдаёт не всегда: защищённые игры его скрывают.
#[derive(Clone, Debug, PartialEq)]
pub struct Running {
    pub name: String,
    pub path: Option<String>,
}

/// Выбор человека. Он важнее любых совпадений, пока не вернётся `Auto`.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Choice {
    #[default]
    Auto,
    /// Обычные настройки, что бы ни было запущено.
    Usual,
    Use(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    Manual,
    /// Запущен файл игры, к которому привязан профиль.
    Started,
    /// Игра открыта на весь экран: так совпадают профили прежних версий, где известно только имя файла.
    Fullscreen,
}

fn clean(path: &str) -> String {
    path.trim().trim_matches('"').replace('/', "\\").to_lowercase()
}

pub fn file_name(path: &str) -> &str {
    path.trim().trim_matches('"').rsplit(['\\', '/']).next().unwrap_or("")
}

fn matches(p: &Profile, running: &[Running], full: Option<&str>) -> Option<Why> {
    if !p.path.trim().is_empty() {
        let want = clean(&p.path);
        return running.iter().any(|r| r.path.as_deref().is_some_and(|x| clean(x) == want)).then_some(Why::Started);
    }
    (!p.exe.is_empty() && full.is_some_and(|f| f.eq_ignore_ascii_case(&p.exe))).then_some(Why::Fullscreen)
}

/// При нескольких совпадениях действует тот, что выше в списке.
pub fn resolve<'a>(list: &'a [Profile], auto: bool, choice: &Choice, running: &[Running], full: Option<&str>) -> Option<(&'a Profile, Why)> {
    match choice {
        Choice::Usual => return None,
        Choice::Use(id) => {
            if let Some(p) = list.iter().find(|p| p.id == *id) {
                return Some((p, Why::Manual));
            }
        }
        Choice::Auto => {}
    }
    if !auto {
        return None;
    }
    list.iter().find_map(|p| Some((p, matches(p, running, full)?)))
}

/// Игра запущена, но её путь Windows не показывает: такой профиль можно включить только вручную.
pub fn hidden_path(p: &Profile, running: &[Running]) -> bool {
    !p.path.trim().is_empty() && running.iter().any(|r| r.path.is_none() && r.name.eq_ignore_ascii_case(file_name(&p.path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(id: &str, path: &str, exe: &str) -> Profile {
        Profile { id: id.into(), name: id.into(), path: path.into(), exe: exe.into(), ..Profile::default() }
    }
    fn run(path: &str) -> Running {
        Running { name: file_name(path).into(), path: Some(path.into()) }
    }
    fn id(r: Option<(&Profile, Why)>) -> Option<(String, Why)> {
        r.map(|(p, w)| (p.id.clone(), w))
    }

    #[test]
    fn order_decides_between_two_running_games() {
        let list = [p("cs", r"C:\Games\cs2.exe", ""), p("dota", r"D:\Steam\dota2.exe", "")];
        let both = [run(r"D:\Steam\dota2.exe"), run(r"c:\games\CS2.exe")];
        assert_eq!(id(resolve(&list, true, &Choice::Auto, &both, None)), Some(("cs".into(), Why::Started)));
        let swapped = [list[1].clone(), list[0].clone()];
        assert_eq!(id(resolve(&swapped, true, &Choice::Auto, &both, None)).unwrap().0, "dota");
        // Первая игра закрылась: очередь второй. Закрылась и она: обычные настройки.
        assert_eq!(id(resolve(&list, true, &Choice::Auto, &both[..1], None)).unwrap().0, "dota");
        assert_eq!(resolve(&list, true, &Choice::Auto, &[], None), None);
    }

    #[test]
    fn manual_choice_wins_until_auto_returns() {
        let list = [p("cs", r"C:\Games\cs2.exe", ""), p("quiet", "", "")];
        let now = [run(r"C:\Games\cs2.exe")];
        let by = |c: Choice| id(resolve(&list, true, &c, &now, None));
        assert_eq!(by(Choice::Use("quiet".into())), Some(("quiet".into(), Why::Manual)));
        assert_eq!(by(Choice::Usual), None);
        assert_eq!(by(Choice::Auto), Some(("cs".into(), Why::Started)));
        // Удалённый профиль не оставляет браузер в подвешенном состоянии.
        assert_eq!(by(Choice::Use("gone".into())), Some(("cs".into(), Why::Started)));
    }

    #[test]
    fn automatic_mode_is_only_by_request() {
        let list = [p("cs", r"C:\Games\cs2.exe", "")];
        let now = [run(r"C:\Games\cs2.exe")];
        assert_eq!(resolve(&list, false, &Choice::Auto, &now, Some("cs2.exe")), None);
        assert_eq!(id(resolve(&list, false, &Choice::Use("cs".into()), &now, None)).unwrap().1, Why::Manual);
    }

    #[test]
    fn same_name_in_another_folder_is_another_game() {
        let list = [p("a", r"C:\A\game.exe", "")];
        assert_eq!(resolve(&list, true, &Choice::Auto, &[run(r"C:\B\game.exe")], Some("game.exe")), None);
        let secret = [Running { name: "Game.exe".into(), path: None }];
        assert_eq!(resolve(&list, true, &Choice::Auto, &secret, None), None);
        assert!(hidden_path(&list[0], &secret) && !hidden_path(&list[0], &[run(r"C:\A\game.exe")]));
    }

    #[test]
    fn profiles_of_older_versions_match_by_fullscreen_name() {
        let list = [p("p0", "", "cs2.exe")];
        assert_eq!(id(resolve(&list, true, &Choice::Auto, &[], Some("CS2.exe"))).unwrap().1, Why::Fullscreen);
        assert_eq!(resolve(&list, true, &Choice::Auto, &[run(r"C:\cs2.exe")], None), None);
    }
}
