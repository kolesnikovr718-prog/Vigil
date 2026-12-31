//! Закрепы в боковой панели: сайты и папки одного уровня.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pin {
    pub id: u32,
    /// Папка, в которой лежит; 0 — просто в панели.
    pub parent: u32,
    pub folder: bool,
    pub open: bool,
    pub title: String,
    pub url: String,
    pub icon: String,
    /// Цвет папки: 0 — без цвета.
    pub tint: u8,
    /// Значок папки; пусто — обычная папка.
    pub glyph: String,
}

const MOST: usize = 300;

fn name(s: &str) -> String {
    s.trim().chars().take(80).collect()
}

fn next(all: &[Pin]) -> u32 {
    all.iter().map(|p| p.id).max().unwrap_or(0) + 1
}

fn is_folder(all: &[Pin], id: u32) -> bool {
    all.iter().any(|p| p.id == id && p.folder)
}

/// Чужие и повторяющиеся номера, папка в папке, пропавший родитель: файл мог испортиться или быть исправлен руками.
pub fn tidy(all: &mut Vec<Pin>) {
    let mut seen = std::collections::HashSet::new();
    all.retain(|p| p.id > 0 && (p.folder || p.url.starts_with("http")) && seen.insert(p.id));
    all.truncate(MOST);
    let folders: Vec<u32> = all.iter().filter(|p| p.folder).map(|p| p.id).collect();
    for p in all.iter_mut() {
        if p.folder || !folders.contains(&p.parent) {
            p.parent = 0;
        }
    }
}

pub fn add(all: &mut Vec<Pin>, title: &str, url: &str, icon: &str, parent: u32) -> Result<u32, String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("закрепить можно только сайт".into());
    }
    if all.len() >= MOST {
        return Err("закрепов слишком много".into());
    }
    let id = next(all);
    let title = if title.trim().is_empty() { url } else { title };
    let parent = if is_folder(all, parent) { parent } else { 0 };
    all.push(Pin { id, parent, title: name(title), url: url.into(), icon: icon.into(), ..Default::default() });
    Ok(id)
}

pub fn folder(all: &mut Vec<Pin>, title: &str) -> Result<u32, String> {
    let title = name(title);
    if title.is_empty() {
        return Err("нужно название папки".into());
    }
    if all.len() >= MOST {
        return Err("закрепов слишком много".into());
    }
    let id = next(all);
    all.push(Pin { id, folder: true, open: true, title, ..Default::default() });
    Ok(id)
}

pub fn rename(all: &mut [Pin], id: u32, title: &str) {
    let title = name(title);
    if let Some(p) = all.iter_mut().find(|p| p.id == id).filter(|_| !title.is_empty()) {
        p.title = title;
    }
}

/// Цвет и значок папки.
pub fn paint(all: &mut [Pin], id: u32, tint: Option<u8>, glyph: Option<&str>) {
    if let Some(p) = all.iter_mut().find(|p| p.id == id && p.folder) {
        p.tint = tint.unwrap_or(p.tint);
        if let Some(g) = glyph {
            p.glyph = if g == "folder" { String::new() } else { g.into() };
        }
    }
}

/// Папка исчезает, а то, что в ней лежало, остаётся на её месте.
pub fn remove(all: &mut Vec<Pin>, id: u32) {
    let Some(at) = all.iter().position(|p| p.id == id) else { return };
    if all.remove(at).folder {
        let (inside, mut rest): (Vec<Pin>, Vec<Pin>) = std::mem::take(all).into_iter().partition(|p| p.parent == id);
        let at = at.min(rest.len());
        let tail = rest.split_off(at);
        *all = rest;
        all.extend(inside.into_iter().map(|p| Pin { parent: 0, ..p }));
        all.extend(tail);
    }
}

/// `before` — перед каким закрепом поставить; 0 — в конец папки или панели.
pub fn shift(all: &mut Vec<Pin>, id: u32, parent: u32, before: u32) {
    let Some(at) = all.iter().position(|p| p.id == id) else { return };
    if before == id || parent == id {
        return;
    }
    let mut p = all.remove(at);
    p.parent = if p.folder || !is_folder(all, parent) { 0 } else { parent };
    let to = all.iter().position(|x| x.id == before).unwrap_or(all.len());
    all.insert(to, p);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some() -> (Vec<Pin>, u32) {
        let mut v = vec![];
        add(&mut v, "A", "https://a/", "", 0).unwrap();
        let f = folder(&mut v, " Нейронки ").unwrap();
        add(&mut v, "B", "https://b/", "", f).unwrap();
        add(&mut v, "C", "https://c/", "", f).unwrap();
        add(&mut v, "D", "https://d/", "", 0).unwrap();
        (v, f)
    }
    fn look(v: &[Pin]) -> String {
        v.iter().map(|p| format!("{}{}", if p.parent > 0 { "-" } else { "" }, p.title)).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn folder_disappears_but_its_sites_stay_in_place() {
        let (mut v, f) = some();
        assert_eq!(look(&v), "A Нейронки -B -C D");
        remove(&mut v, f);
        assert_eq!(look(&v), "A B C D");
    }

    #[test]
    fn only_folders_are_painted() {
        let (mut v, f) = some();
        let a = v[0].id;
        paint(&mut v, f, Some(3), Some("game"));
        paint(&mut v, a, Some(3), Some("game"));
        let look = |id: u32| v.iter().find(|p| p.id == id).map(|p| (p.tint, p.glyph.clone())).unwrap();
        assert_eq!((look(f), look(a)), ((3, "game".into()), (0, String::new())));
        // Файл прежней версии без цвета и значка читается как раньше.
        let old: Pin = serde_json::from_str(r#"{"id":1,"folder":true,"title":"A"}"#).unwrap();
        assert_eq!((old.tint, old.glyph.as_str()), (0, ""));
    }

    #[test]
    fn sites_move_between_folders_and_folders_do_not_nest() {
        let (mut v, f) = some();
        let id = |v: &[Pin], t: &str| v.iter().find(|p| p.title == t).unwrap().id;
        let (a, c, d) = (id(&v, "A"), id(&v, "C"), id(&v, "D"));
        shift(&mut v, d, f, c);
        assert_eq!(look(&v), "A Нейронки -B -D -C");
        shift(&mut v, c, 0, a);
        assert_eq!(look(&v), "C A Нейронки -B -D");
        let g = folder(&mut v, "Игры").unwrap();
        shift(&mut v, g, f, 0);
        assert_eq!(v.iter().find(|p| p.id == g).unwrap().parent, 0, "папка в папку не кладётся");
        shift(&mut v, a, a, a);
        shift(&mut v, 999, 0, 0);
        assert_eq!(v.len(), 6);
    }

    #[test]
    fn broken_file_and_odd_addresses_are_harmless() {
        let mut v = vec![];
        assert!(add(&mut v, "x", "vigil://localhost/settings.html", "", 0).is_err());
        assert!(add(&mut v, "x", "javascript:alert(1)", "", 0).is_err());
        assert!(folder(&mut v, "  ").is_err());
        let mut v = vec![
            Pin { id: 1, parent: 9, url: "https://a/".into(), ..Default::default() },
            Pin { id: 1, url: "https://b/".into(), ..Default::default() },
            Pin { id: 2, url: "file:///etc".into(), ..Default::default() },
            Pin { id: 3, folder: true, parent: 3, ..Default::default() },
        ];
        tidy(&mut v);
        assert_eq!(v.iter().map(|p| (p.id, p.parent)).collect::<Vec<_>>(), [(1, 0), (3, 0)]);
    }
}
