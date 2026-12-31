//! Закладки деревом: у каждой записи постоянный номер, папка и место среди соседей.
//!
//! Место хранится строкой, между любыми двумя помещается третья. Поэтому перестановка меняет одну запись,
//! и правки с двух компьютеров не сдвигают друг друга.
use crate::config::Link;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mark {
    pub id: String,
    /// Номер папки; пусто — на верхнем уровне.
    pub parent: String,
    pub title: String,
    /// Пусто — это папка.
    pub url: String,
    pub pos: String,
}

impl Mark {
    pub fn is_folder(&self) -> bool {
        self.url.is_empty()
    }
}

pub const TITLE: usize = 200;
pub const URL: usize = 4000;

// ---------- место ----------

const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const WIDTH: usize = 5;

fn digit(c: u8) -> usize {
    DIGITS.iter().position(|d| *d == c).unwrap_or(0)
}

/// Записи сравниваются как дроби, поэтому нуль на конце недопустим: он не меняет числа.
pub fn pos_ok(p: &str) -> bool {
    !p.is_empty() && p.len() <= 200 && p.bytes().all(|c| c.is_ascii_alphanumeric()) && !p.ends_with('0')
}

/// Место между `a` и `b`; пустая `a` — перед первой, None — после последней. Нужно a < b.
pub fn between(a: &str, b: Option<&str>) -> String {
    let (a, b) = (a.as_bytes(), b.map(str::as_bytes));
    let mut out = vec![];
    let (mut i, mut b) = (0, b);
    loop {
        let lo = a.get(i).map_or(0, |c| digit(*c));
        let hi = b.map_or(62, |b| b.get(i).map_or(0, |c| digit(*c)));
        if hi > lo + 1 {
            out.push(DIGITS[(lo + hi) / 2]);
            break;
        }
        out.push(DIGITS[lo]);
        if hi > lo {
            b = None; // дальше ограничивает только нижняя граница
        }
        i += 1;
    }
    String::from_utf8(out).unwrap()
}

/// Место после последней. Не растёт в длину, сколько бы закладок ни добавляли подряд.
pub fn after(last: &str) -> String {
    let mut n = 0u64;
    for i in 0..WIDTH {
        n = n * 62 + last.as_bytes().get(i).map_or(0, |c| digit(*c)) as u64;
    }
    if last.is_empty() {
        n = 31 * 62u64.pow(WIDTH as u32 - 1);
    }
    n += 1;
    if n >= 62u64.pow(WIDTH as u32) {
        return between(last, None);
    }
    let mut out = [b'0'; WIDTH];
    for c in out.iter_mut().rev() {
        *c = DIGITS[(n % 62) as usize];
        n /= 62;
    }
    String::from_utf8_lossy(&out).trim_end_matches('0').to_string()
}

fn order(a: &Mark, b: &Mark) -> Ordering {
    // Одинаковое место у двух закладок бывает после правок на двух компьютерах: решает номер, везде одинаково.
    a.pos.cmp(&b.pos).then_with(|| a.id.cmp(&b.id))
}

// ---------- дерево ----------

/// Приводит список в порядок: папка, затем её содержимое. Закладка из удалённой папки встаёт на верхний уровень,
/// а папки, вложенные друг в друга по кругу, размыкаются. Все копии приходят к одному и тому же.
pub fn arrange(all: &mut Vec<Mark>) {
    let mut have = HashSet::new();
    all.retain(|m| !m.id.is_empty() && have.insert(m.id.clone()));
    let folders: HashSet<String> = all.iter().filter(|m| m.is_folder()).map(|m| m.id.clone()).collect();
    for m in all.iter_mut() {
        if !m.parent.is_empty() && !folders.contains(&m.parent) {
            m.parent.clear();
        }
        if !pos_ok(&m.pos) {
            m.pos = after("");
        }
    }
    let mut up: BTreeMap<String, String> = all.iter().filter(|m| m.is_folder()).map(|m| (m.id.clone(), m.parent.clone())).collect();
    let ids: Vec<String> = up.keys().cloned().collect();
    for start in ids {
        let (mut path, mut at) = (vec![start.clone()], up[&start].clone());
        while !at.is_empty() && !path.contains(&at) {
            path.push(at.clone());
            at = up[&at].clone();
        }
        if at.is_empty() {
            continue;
        }
        // Круг: наверх выходит папка с наименьшим номером.
        let ring = &path[path.iter().position(|x| *x == at).unwrap()..];
        let out = ring.iter().min().unwrap().clone();
        up.insert(out.clone(), String::new());
        all.iter_mut().find(|m| m.id == out).unwrap().parent.clear();
    }
    let mut kids: HashMap<String, Vec<Mark>> = HashMap::new();
    for m in all.drain(..) {
        kids.entry(m.parent.clone()).or_default().push(m);
    }
    for l in kids.values_mut() {
        l.sort_by(|a, b| order(b, a)); // с конца: верхняя снимается со стопки первой
    }
    let mut stack = kids.remove("").unwrap_or_default();
    while let Some(m) = stack.pop() {
        if m.is_folder() {
            stack.append(&mut kids.remove(&m.id).unwrap_or_default());
        }
        all.push(m);
    }
}

pub fn new_id() -> String {
    format!("{:016x}{:016x}", crate::random_u64(), crate::random_u64())
}

/// Названия папок от верхней до этой записи.
pub fn path(all: &[Mark], id: &str) -> Vec<String> {
    let by: HashMap<&str, &Mark> = all.iter().map(|m| (m.id.as_str(), m)).collect();
    let mut out = vec![];
    let mut at = by.get(id).map_or("", |m| m.parent.as_str());
    while let Some(m) = by.get(at).filter(|_| out.len() <= by.len()) {
        out.push(m.title.clone());
        at = &m.parent;
    }
    out.reverse();
    out
}

fn last_pos<'a>(all: &'a [Mark], parent: &str) -> &'a str {
    all.iter().filter(|m| m.parent == parent).map(|m| m.pos.as_str()).max().unwrap_or("")
}

fn clip(s: &str) -> String {
    s.trim().chars().take(TITLE).collect()
}

fn check(all: &[Mark], parent: &str) -> Result<(), String> {
    if parent.is_empty() || all.iter().any(|m| m.id == parent && m.is_folder()) { Ok(()) } else { Err("этой папки уже нет".into()) }
}

fn web(u: &str) -> Result<String, String> {
    let u = u.trim();
    let low = u.to_ascii_lowercase();
    let rest = low.strip_prefix("https://").or_else(|| low.strip_prefix("http://"));
    if u.len() <= URL && !u.contains(char::is_whitespace) && rest.is_some_and(|r| !r.is_empty()) {
        Ok(u.into())
    } else {
        Err("адрес должен начинаться с http:// или https://".into())
    }
}

/// Пустой адрес создаёт папку. Возвращает номер.
pub fn add(all: &mut Vec<Mark>, parent: &str, title: &str, url: &str) -> Result<String, String> {
    check(all, parent)?;
    let (url, mut title) = (if url.is_empty() { String::new() } else { web(url)? }, clip(title));
    if title.is_empty() {
        if url.is_empty() {
            return Err("нужно название папки".into());
        }
        title = clip(&url);
    }
    let id = new_id();
    all.push(Mark { id: id.clone(), parent: parent.into(), title, url, pos: after(last_pos(all, parent)) });
    arrange(all);
    Ok(id)
}

pub fn edit(all: &mut [Mark], id: &str, title: &str, url: &str) -> Result<(), String> {
    let m = all.iter_mut().find(|m| m.id == id).ok_or("этой закладки уже нет")?;
    let title = clip(title);
    if m.is_folder() {
        if title.is_empty() {
            return Err("нужно название папки".into());
        }
    } else {
        m.url = web(url)?;
    }
    m.title = if title.is_empty() { clip(&m.url) } else { title };
    Ok(())
}

/// Переносит в папку `parent` перед записью `before`; пусто — в конец.
pub fn shift(all: &mut Vec<Mark>, id: &str, parent: &str, before: &str) -> Result<(), String> {
    check(all, parent)?;
    let folder = all.iter().find(|m| m.id == id).ok_or("этой закладки уже нет")?.is_folder();
    if folder && (id == parent || inside(all, id).contains(parent)) {
        return Err("папку нельзя вложить в неё саму".into());
    }
    let mut near: Vec<(String, String)> = {
        let mut l: Vec<&Mark> = all.iter().filter(|m| m.parent == parent && m.id != id).collect();
        l.sort_by(|a, b| order(a, b));
        l.iter().map(|m| (m.id.clone(), m.pos.clone())).collect()
    };
    let i = near.iter().position(|n| n.0 == before).unwrap_or(near.len());
    let prev = i.checked_sub(1).map_or("", |p| near[p].1.as_str()).to_string();
    let pos = match near.get(i) {
        None => after(&prev),
        Some(n) if prev < n.1 => between(&prev, Some(&n.1)),
        Some(_) => {
            // Соседи стоят на одном месте: раздвигаем их.
            let mut p = prev;
            let pos = after(&p);
            p.clone_from(&pos);
            for n in &mut near[i..] {
                if n.1 <= p {
                    n.1 = after(&p);
                }
                p.clone_from(&n.1);
            }
            for (id, pos) in near.drain(i..) {
                all.iter_mut().find(|m| m.id == id).unwrap().pos = pos;
            }
            pos
        }
    };
    let m = all.iter_mut().find(|m| m.id == id).unwrap();
    (m.parent, m.pos) = (parent.into(), pos);
    arrange(all);
    Ok(())
}

/// Всё, что лежит внутри папки, на любой глубине.
fn inside(all: &[Mark], id: &str) -> HashSet<String> {
    let mut got = HashSet::from([id.to_string()]);
    loop {
        let n = got.len();
        got.extend(all.iter().filter(|m| got.contains(&m.parent)).map(|m| m.id.clone()).collect::<Vec<_>>());
        if got.len() == n {
            got.remove(id);
            return got;
        }
    }
}

/// Удаляет запись, а папку вместе с содержимым. Возвращает номера удалённых.
pub fn remove(all: &mut Vec<Mark>, id: &str) -> Vec<String> {
    let mut gone = inside(all, id);
    gone.insert(id.to_string());
    let out: Vec<String> = all.iter().filter(|m| gone.contains(&m.id)).map(|m| m.id.clone()).collect();
    all.retain(|m| !gone.contains(&m.id));
    out
}

/// Добавляет закладки, у которых папка записана названиями. Нужны для переноса и для файлов прежних версий.
/// `id` даёт номер по пути, названию, адресу и счёту одинаковых.
pub fn append(all: &mut Vec<Mark>, links: Vec<Link>, mut id: impl FnMut(&[String], &str, &str) -> String) {
    let mut dirs: HashMap<Vec<String>, String> = HashMap::from([(vec![], String::new())]);
    for m in all.iter().filter(|m| m.is_folder()) {
        let mut p = path(all, &m.id);
        p.push(m.title.clone());
        dirs.entry(p).or_insert_with(|| m.id.clone());
    }
    let mut last: HashMap<String, String> = HashMap::new();
    let mut put = |all: &mut Vec<Mark>, id: String, parent: String, title: String, url: String| {
        let l = last.entry(parent.clone()).or_insert_with(|| last_pos(all, &parent).to_string());
        *l = after(l);
        all.push(Mark { id, parent, title, url, pos: l.clone() });
    };
    for l in links {
        for n in 1..=l.folder.len() {
            if !dirs.contains_key(&l.folder[..n]) {
                let (up, name) = (dirs[&l.folder[..n - 1]].clone(), l.folder[n - 1].clone());
                let new = id(&l.folder[..n - 1], &name, "");
                dirs.insert(l.folder[..n].to_vec(), new.clone());
                put(all, new, up, name, String::new());
            }
        }
        let new = id(&l.folder, &l.title, &l.url);
        put(all, new, dirs[&l.folder].clone(), l.title, l.url);
    }
    arrange(all);
}

/// Номер, который получится одинаковым при каждом чтении одного и того же старого файла.
pub fn steady() -> impl FnMut(&[String], &str, &str) -> String {
    let mut seen: HashMap<String, u32> = HashMap::new();
    move |dir, title, url| {
        let key = serde_json::json!([dir, title, url]).to_string();
        let n = seen.entry(key.clone()).or_default();
        *n += 1;
        let h = Sha256::digest(format!("{n}{key}"));
        h[..16].iter().map(|b| format!("{b:02x}")).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(all: &[Mark]) -> Vec<String> {
        all.iter().map(|m| { let mut p = path(all, &m.id); p.push(m.title.clone()); p.join("/") }).collect()
    }
    fn link(t: &str, dir: &[&str]) -> Link {
        Link { title: t.into(), url: format!("https://{t}/"), folder: dir.iter().map(|x| x.to_string()).collect() }
    }

    #[test]
    fn there_is_always_room_between_two() {
        let (mut a, b) = (after(""), after(&after("")));
        assert!(a < b);
        for _ in 0..300 {
            let m = between(&a, Some(&b));
            assert!(a < m && m < b && pos_ok(&m), "{a} {m} {b}");
            a = m;
        }
        let mut b = after("");
        for _ in 0..300 {
            let m = between("", Some(&b));
            assert!(m < b && pos_ok(&m), "{m} {b}");
            b = m;
        }
        let mut p = String::new();
        for _ in 0..20000 {
            let n = after(&p);
            assert!(n > p && pos_ok(&n) && n.len() <= WIDTH);
            p = n;
        }
        assert!(after("zzzzz") > "zzzzz".to_string());
        assert!(between("1", Some("11")) > "1".to_string() && between("1", Some("11")) < "11".to_string());
    }

    #[test]
    fn folders_are_made_moved_and_removed_with_contents() {
        let mut all = vec![];
        append(&mut all, vec![link("a", &[]), link("b", &["Игры", "Dota"]), link("c", &["Игры"]), link("d", &[])], steady());
        assert_eq!(tree(&all), ["a", "Игры", "Игры/Dota", "Игры/Dota/b", "Игры/c", "d"]);
        let id = |all: &[Mark], t: &str| all.iter().find(|m| m.title == t).unwrap().id.clone();
        let (games, dota, a, d) = (id(&all, "Игры"), id(&all, "Dota"), id(&all, "a"), id(&all, "d"));
        assert!(shift(&mut all, &games, &dota, "").is_err(), "в саму себя");
        shift(&mut all, &d, "", &a).unwrap();
        shift(&mut all, &dota, "", &games).unwrap();
        assert_eq!(tree(&all), ["d", "a", "Dota", "Dota/b", "Игры", "Игры/c"]);
        let new = add(&mut all, &games, "Папка", "").unwrap();
        add(&mut all, &new, "", "https://e/").unwrap();
        assert!(add(&mut all, "", "x", "javascript:alert(1)").is_err());
        assert!(add(&mut all, "нет", "x", "https://x/").is_err());
        edit(&mut all, &games, "Шутеры", "").unwrap();
        assert_eq!(tree(&all)[4..], ["Шутеры", "Шутеры/c", "Шутеры/Папка", "Шутеры/Папка/https://e/"]);
        assert_eq!(remove(&mut all, &games).len(), 4);
        assert_eq!(tree(&all), ["d", "a", "Dota", "Dota/b"]);
    }

    #[test]
    fn neighbours_on_one_place_are_moved_apart() {
        let m = |id: &str| Mark { id: id.into(), title: id.into(), url: "https://x/".into(), pos: "V".into(), ..Mark::default() };
        let mut all = vec![m("1"), m("2"), m("3"), m("4")];
        shift(&mut all, "4", "", "2").unwrap();
        assert_eq!(tree(&all), ["1", "4", "2", "3"]);
        assert_eq!(all.iter().map(|m| &m.pos).collect::<HashSet<_>>().len(), 4);
    }

    #[test]
    fn rings_and_orphans_end_up_on_top_the_same_way() {
        let f = |id: &str, up: &str, url: &str| Mark { id: id.into(), parent: up.into(), title: id.into(), url: url.into(), pos: "V".into() };
        let mut a = vec![f("x", "y", ""), f("y", "x", ""), f("z", "gone", "https://z/"), f("w", "y", "https://w/"), f("v", "z", "https://v/")];
        let mut b = a.clone();
        b.reverse();
        arrange(&mut a);
        arrange(&mut b);
        assert_eq!(a, b);
        assert_eq!(tree(&a), ["v", "x", "x/y", "x/y/w", "z"]);
    }
}
