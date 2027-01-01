//! Память о прошлом: сеансы по дням, текст прочитанных страниц, а ещё пропуск вставок и лимит загрузок.
use super::*;
use crate::{fetch, sponsor};

/// Сколько хранятся сеансы.
const KEEP: i64 = 14 * 86_400;
const MOST: usize = 60;

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub(super) struct Past {
    pub(super) from: i64,
    till: i64,
    tabs: Vec<PastTab>,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
struct PastTab {
    #[serde(skip)]
    id: u32,
    title: String,
    url: String,
    icon: String,
    /// Вкладка осталась открытой до конца сеанса.
    open: bool,
}

/// Дописывает сеанс: закрытые вкладки остаются в нём, открытые обновляются.
fn follow(all: &mut Vec<Past>, started: i64, now: i64, tabs: Vec<PastTab>) {
    // Вигил может не закрываться неделями: тогда новый сеанс начинается после полусуток.
    let fresh = all.last().is_none_or(|p| p.from < started || now - p.from > 43_200);
    if fresh {
        if tabs.is_empty() {
            return;
        }
        all.push(Past { from: now, till: now, tabs: vec![] });
    }
    let Some(p) = all.last_mut() else { return };
    p.till = now;
    for t in &mut p.tabs {
        t.open = false;
    }
    for mut t in tabs {
        t.open = true;
        match p.tabs.iter_mut().find(|o| o.id == t.id && o.id > 0 || o.url == t.url) {
            Some(o) => *o = t,
            None => p.tabs.push(t),
        }
    }
    // Закрытые давно уступают место новым.
    while p.tabs.len() > 150 {
        let i = p.tabs.iter().position(|t| !t.open).unwrap_or(0);
        p.tabs.remove(i);
    }
    all.retain(|p| now - p.till < KEEP);
    let extra = all.len().saturating_sub(MOST);
    all.drain(..extra);
}

/// Убирает страницу из всех сеансов. Сеанс, в котором ничего не осталось, исчезает сам.
fn drop_page(all: &mut Vec<Past>, url: &str) -> bool {
    let count = |all: &[Past]| all.iter().map(|p| p.tabs.len()).sum::<usize>();
    let was = count(all);
    for p in all.iter_mut() {
        p.tabs.retain(|t| t.url != url);
    }
    let changed = count(all) != was;
    if changed {
        all.retain(|p| !p.tabs.is_empty());
    }
    changed
}

impl App {
    /// Страницу удалили из истории: в сеансах и их копии её тоже быть не должно.
    pub(super) fn forget_page(&mut self, url: &str) {
        if drop_page(&mut self.past, url) {
            self.save_past();
        }
        let _ = std::fs::remove_file(self.dir.join("backup/days.json"));
    }

    pub(super) fn load_past(&mut self) {
        self.past = store::load(&self.dir, "days.json", "Прошлые сеансы", |v| v).0.unwrap_or_default();
        self.launched = news::now();
        self.limit_loads();
        if !self.settings.read().unwrap().general.page_text {
            self.finder.clear();
        }
    }

    pub(super) fn follow_past(&mut self) {
        // Закладки домашней страницы и настройки возвращать незачем.
        let tabs: Vec<PastTab> = self
            .tabs
            .iter()
            .filter(|t| !t.private && !self.made(t.id) && t.url.starts_with("http"))
            .map(|t| PastTab { id: t.id, title: t.title.clone(), url: t.url.clone(), icon: t.icon.clone(), open: true })
            .collect();
        follow(&mut self.past, self.launched, news::now(), tabs);
        self.save_past();
    }

    fn save_past(&self) {
        self.saver.put("days.json", serde_json::to_vec(&self.past).unwrap_or_default());
    }

    pub(super) fn forget_past(&mut self) {
        self.past.clear();
        self.save_past();
        let _ = std::fs::remove_file(self.dir.join("backup/days.json"));
        self.finder.clear();
        self.played = Default::default();
        self.save_played();
        let _ = std::fs::remove_file(self.dir.join("backup/played.json"));
        self.icons.clear();
    }

    pub(super) fn past_list(&self) -> Value {
        self.past.iter().rev().filter(|p| !p.tabs.is_empty()).map(|p| json!({"from": p.from, "till": p.till, "now": p.from >= self.launched, "tabs": p.tabs})).collect()
    }

    /// Возвращает вкладки сеанса спящими: страницы загрузятся, когда их откроют.
    pub(super) fn past_open(&mut self, from: i64, all: bool) -> Result<Value, String> {
        let p = self.past.iter().find(|p| p.from == from).cloned().ok_or("этого сеанса уже нет")?;
        let have: Vec<String> = self.tabs.iter().map(|t| t.url.clone()).collect();
        let list: Vec<PastTab> = p.tabs.into_iter().filter(|t| (all || t.open) && !have.contains(&t.url)).collect();
        let (n, mut first) = (list.len(), None);
        for t in list {
            let id = self.add_tab(t.url, t.title);
            let space = self.space;
            if let Some(x) = self.tab_mut(id) {
                (x.icon, x.space) = (t.icon, space);
            }
            first.get_or_insert(id);
        }
        self.dirty = true;
        if let Some(id) = first {
            self.select(id);
        }
        self.push_state();
        Ok(json!(n))
    }

    // ---------- текст страниц ----------

    /// Страница открылась: через пару секунд, когда дорисуется, её текст попадёт в поиск, а ролику найдутся вставки.
    pub(super) fn arrived(&mut self, id: u32, reloaded: bool) {
        self.find_sponsors(id, reloaded);
        if !self.settings.read().unwrap().general.page_text {
            return;
        }
        let Some(t) = self.tab(id).filter(|t| !t.private && t.url.starts_with("http") && t.broken.is_empty()) else { return };
        let (u, p) = (t.url.clone(), self.proxy.clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(3500));
            let _ = p.send_event(UserEvent::Settled(id, u));
        });
    }

    pub(super) fn settled(&mut self, id: u32, u: String) {
        let Some(t) = self.tab(id).filter(|t| t.url == u && !t.private) else { return };
        let (Some(v), title, finder) = (&t.view, t.title.clone(), self.finder.clone()) else { return };
        // Страницы с полем пароля не запоминаем: там бывает личное.
        let js = format!("(()=>{{try{{if(document.contentType!=='text/html'||document.querySelector('input[type=password]'))return '';const e=document.querySelector('article')||document.querySelector('main,[role=main]')||document.body;return (e.innerText.length>400?e:document.body).innerText.slice(0,{})}}catch{{return ''}}}})()", crate::finder::LETTERS * 2);
        let _ = v.evaluate_script_with_callback(&js, move |r| {
            let Ok(text) = serde_json::from_str::<String>(&r) else { return };
            let (f, u, title) = (finder.clone(), u.clone(), title.clone());
            if !text.is_empty() {
                std::thread::spawn(move || f.put(&u, &title, &text, news::now()));
            }
        });
    }

    // ---------- вставки в роликах ----------

    fn find_sponsors(&mut self, id: u32, reloaded: bool) {
        let (on, more) = {
            let p = &self.settings.read().unwrap().perf;
            (p.sponsor, p.sponsor_more)
        };
        let Some(t) = self.tab(id).filter(|t| on && !t.private) else { return };
        let Some(v) = sponsor::video(&t.url) else { return };
        if let Some((_, list)) = self.cuts.iter().find(|c| c.0 == v) {
            if reloaded {
                self.send_cuts(id, &v, &list.clone());
            }
            return;
        }
        let p = self.proxy.clone();
        std::thread::spawn(move || {
            if let Ok(list) = sponsor::segments(&v, more) {
                let _ = p.send_event(UserEvent::Cuts(id, v, list));
            }
        });
    }

    pub(super) fn cuts_found(&mut self, id: u32, v: String, list: Vec<[f64; 2]>) {
        self.send_cuts(id, &v, &list);
        self.cuts.retain(|c| c.0 != v);
        self.cuts.push((v, list));
        let extra = self.cuts.len().saturating_sub(60);
        self.cuts.drain(..extra);
    }

    fn send_cuts(&self, id: u32, v: &str, list: &[[f64; 2]]) {
        if !list.is_empty() {
            let words = [tongue::t("Рекламная вставка пропущена"), tongue::t("Вернуть")];
            self.eval(id, &format!("window.__vgTab&&__vgTab.skip({},{},{})", json!(v), json!(list), json!(words)));
        }
    }

    // ---------- скорость загрузок ----------

    pub(super) fn limit_loads(&self) {
        let p = &self.settings.read().unwrap().perf;
        let on = match p.load_when.as_str() {
            "always" => true,
            "game" => self.gaming,
            _ => false,
        };
        fetch::set_limit(if on { p.load_limit as u64 * 1024 } else { 0 });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(id: u32, url: &str) -> PastTab {
        PastTab { id, url: url.into(), ..PastTab::default() }
    }

    #[test]
    fn deleted_page_leaves_every_session() {
        let tab = |u: &str| PastTab { url: u.into(), ..Default::default() };
        let mut all = vec![Past { from: 1, till: 2, tabs: vec![tab("https://a/")] }, Past { from: 3, till: 4, tabs: vec![tab("https://a/"), tab("https://b/")] }];
        assert!(!drop_page(&mut all, "https://c/") && all.len() == 2);
        assert!(drop_page(&mut all, "https://a/"));
        assert_eq!((all.len(), all[0].from, all[0].tabs.len()), (1, 3, 1), "пустой сеанс исчез, чужая вкладка осталась");
    }

    #[test]
    fn a_day_keeps_closed_tabs_and_starts_anew_after_a_launch() {
        let mut all = vec![];
        follow(&mut all, 100, 100, vec![]);
        assert!(all.is_empty(), "пустой сеанс не нужен");
        follow(&mut all, 100, 110, vec![tab(1, "https://a"), tab(2, "https://b")]);
        follow(&mut all, 100, 120, vec![tab(1, "https://a/2")]);
        let state = |p: &Past| p.tabs.iter().map(|t| (t.url.clone(), t.open)).collect::<Vec<_>>();
        assert_eq!(state(&all[0]), [("https://a/2".into(), true), ("https://b".into(), false)]);
        // Новый запуск: прежний сеанс остаётся как был.
        follow(&mut all, 500, 510, vec![tab(1, "https://c")]);
        assert_eq!((all.len(), all[0].tabs.len(), all[0].till), (2, 2, 120));
        follow(&mut all, 500, 510 + 50_000, vec![tab(1, "https://c")]);
        assert_eq!(all.len(), 3);
        follow(&mut all, 500, 510 + KEEP, vec![tab(1, "https://c")]);
        assert!(all.iter().all(|p| p.till >= 50_000), "старое забывается");
    }
}
