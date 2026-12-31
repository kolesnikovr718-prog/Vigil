//! Блокировка рекламы: списки фильтров EasyList и движок от браузера Brave.
use crate::config::write_atomic;
use crate::http;
use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::Engine;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

const LISTS: [(&str, &str); 3] = [
    ("easylist", "https://easylist.to/easylist/easylist.txt"),
    ("easyprivacy", "https://easylist.to/easylist/easyprivacy.txt"),
    ("ru", "https://easylist-downloads.adblockplus.org/advblock.txt"),
];
const MAX_AGE: Duration = Duration::from_secs(3 * 24 * 3600);

#[derive(Default)]
struct Rules {
    on: bool,
    /// Сайты, на которых блокировка выключена.
    off: HashSet<String>,
}

pub struct Shield {
    dir: PathBuf,
    engine: RwLock<Option<Engine>>,
    rules: RwLock<Rules>,
    hits: Mutex<HashMap<u32, u32>>,
    /// Событие о новых блокировках уже в пути.
    pub pending: AtomicBool,
}

pub fn host(url: &str) -> String {
    let rest = url.split_once("://").map_or("", |x| x.1);
    let h = rest.split(['/', '?', '#']).next().unwrap_or("");
    let h = h.rsplit('@').next().unwrap_or("").split(':').next().unwrap_or("");
    h.trim_start_matches("www.").to_lowercase()
}

fn compile(lists: impl IntoIterator<Item = String>) -> Engine {
    let mut set = FilterSet::new(false);
    for l in lists {
        set.add_filter_list(l, ParseOptions::default());
    }
    Engine::new_with_filter_set(set)
}

impl Shield {
    pub fn new(dir: &Path) -> Arc<Self> {
        Arc::new(Self {
            dir: dir.join("filters"),
            engine: RwLock::new(None),
            rules: RwLock::default(),
            hits: Mutex::default(),
            pending: AtomicBool::new(false),
        })
    }

    pub fn configure(&self, on: bool, off: &[String]) {
        *self.rules.write().unwrap() = Rules { on, off: off.iter().cloned().collect() };
    }

    /// Включает сохранённые списки сразу, а устаревшие обновляет из сети.
    pub fn load(self: &Arc<Self>, custom: String) {
        let me = self.clone();
        std::thread::spawn(move || {
            me.rebuild(&custom);
            if me.update() {
                me.rebuild(&custom);
            }
        });
    }

    fn rebuild(&self, custom: &str) {
        let mut lists: Vec<String> =
            LISTS.iter().filter_map(|(n, _)| std::fs::read_to_string(self.dir.join(format!("{n}.txt"))).ok()).collect();
        if lists.is_empty() && custom.trim().is_empty() {
            return;
        }
        lists.push(custom.to_string());
        let e = compile(lists);
        *self.engine.write().unwrap() = Some(e);
    }

    /// true, если хотя бы один список изменился.
    fn update(&self) -> bool {
        let mut changed = false;
        for (name, url) in LISTS {
            let path = self.dir.join(format!("{name}.txt"));
            let fresh = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().unwrap_or_default() < MAX_AGE);
            if fresh {
                continue;
            }
            // Страница с ошибкой вместо списка не должна стереть рабочий файл.
            if let Ok(b) = http::get(url, None, 60) {
                if b.len() > 20_000 && b.starts_with(b"[Adblock") && write_atomic(&path, &b).is_ok() {
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn ready(&self) -> bool {
        self.engine.read().unwrap().is_some()
    }

    fn active_on(&self, page: &str) -> bool {
        let r = self.rules.read().unwrap();
        r.on && page.starts_with("http") && !r.off.contains(&host(page))
    }

    /// Нужно ли отменить запрос. Вызывается на каждый файл страницы, поэтому ничего лишнего не делает.
    pub fn blocks(&self, tab: u32, url: &str, page: &str, kind: &str) -> bool {
        if kind == "document" || !(url.starts_with("http") || url.starts_with("ws")) || !self.active_on(page) {
            return false;
        }
        let engine = self.engine.read().unwrap();
        let Some(e) = engine.as_ref() else { return false };
        let hit = Request::new(url, page, kind, "get").is_ok_and(|r| e.check_network_request(&r).should_block());
        if hit {
            *self.hits.lock().unwrap().entry(tab).or_default() += 1;
        }
        hit
    }

    pub fn count(&self, tab: u32) -> u32 {
        self.hits.lock().unwrap().get(&tab).copied().unwrap_or(0)
    }

    pub fn reset(&self, tab: u32) {
        self.hits.lock().unwrap().remove(&tab);
    }

    /// Стили, которые прячут пустые места от рекламы на этой странице.
    pub fn css(&self, page: &str) -> String {
        if !self.active_on(page) {
            return String::new();
        }
        let engine = self.engine.read().unwrap();
        let Some(e) = engine.as_ref() else { return String::new() };
        sheet(e.url_cosmetic_resources(page).hide_selectors)
    }

    /// Общие правила по классам и id, которые реально есть на странице.
    pub fn css_for(&self, page: &str, classes: &[String], ids: &[String]) -> String {
        if !self.active_on(page) {
            return String::new();
        }
        let engine = self.engine.read().unwrap();
        let Some(e) = engine.as_ref() else { return String::new() };
        let r = e.url_cosmetic_resources(page);
        if r.generichide {
            return String::new();
        }
        sheet(e.hidden_class_id_selectors(classes, ids, &r.exceptions))
    }

    /// Возвращает true один раз, пока событие не обработано.
    pub fn announce(&self) -> bool {
        !self.pending.swap(true, Ordering::AcqRel)
    }
}

/// Каждое правило отдельно: ошибка в одном селекторе не отключает остальные.
fn sheet(selectors: impl IntoIterator<Item = String>) -> String {
    selectors.into_iter().map(|s| format!("{s}{{display:none!important}}\n")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shield(rules: &str) -> Arc<Shield> {
        let s = Shield::new(&std::env::temp_dir().join(format!("vigil-sh-{}", crate::random_u64())));
        s.rebuild(rules);
        s.configure(true, &["trusted.example".into()]);
        s
    }

    #[test]
    fn blocks_ads_and_keeps_the_rest() {
        let s = shield("||ads.example^\n||track.example^$third-party\n/banner/*$image\n@@||ads.example/ok.js");
        let p = "https://www.news.example/a";
        assert!(s.blocks(1, "https://ads.example/x.js", p, "script"));
        assert!(!s.blocks(1, "https://ads.example/ok.js", p, "script"));
        assert!(s.blocks(1, "https://cdn.news.example/banner/1.png", p, "image"));
        assert!(!s.blocks(1, "https://cdn.news.example/banner/1.js", p, "script"));
        assert!(!s.blocks(1, "https://track.example/", "https://track.example/", "image"));
        assert_eq!(s.count(1), 2);
        // Сам переход на страницу не отменяем никогда.
        assert!(!s.blocks(1, "https://ads.example/", p, "document"));
        assert!(!s.blocks(1, "https://ads.example/x.js", "https://trusted.example/", "script"));
        s.configure(false, &[]);
        assert!(!s.blocks(1, "https://ads.example/x.js", p, "script"));
    }

    #[test]
    fn hides_empty_places() {
        let s = shield("news.example##.promo-box\n##.ad-slot\n###side-ad");
        let p = "https://news.example/";
        assert!(s.css(p).contains(".promo-box"));
        assert!(!s.css("https://other.example/").contains(".promo-box"));
        let c = s.css_for(p, &["ad-slot".into(), "content".into()], &["side-ad".into()]);
        assert!(c.contains(".ad-slot") && c.contains("#side-ad") && !c.contains("content"));
    }

    #[test]
    fn host_of_url() {
        assert_eq!(host("https://www.a.b:8080/x?y#z"), "a.b");
        assert_eq!(host("https://a.b@evil.c/"), "evil.c");
        assert_eq!(host("about:blank"), "");
    }

    /// Запускается вручную: VIGIL_LISTS=папка со списками, проверка скорости на настоящих правилах.
    #[test]
    #[ignore]
    fn speed_on_real_lists() {
        let d = std::env::var("VIGIL_LISTS").unwrap();
        let lists: Vec<String> = std::fs::read_dir(d).unwrap().map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap()).collect();
        let t = std::time::Instant::now();
        let s = shield("");
        *s.engine.write().unwrap() = Some(compile(lists));
        println!("сборка {:?}", t.elapsed());
        let urls = ["https://www.google-analytics.com/analytics.js", "https://securepubads.g.doubleclick.net/tag/js/gpt.js",
            "https://i.ytimg.com/vi/x/hq.jpg", "https://static.twitchcdn.net/assets/a.js", "https://an.yandex.ru/system/context.js"];
        let t = std::time::Instant::now();
        for _ in 0..2000 {
            for u in urls {
                s.blocks(1, u, "https://www.pcgamer.com/", "script");
            }
        }
        println!("запрос {:?}", t.elapsed() / 10_000);
        for u in urls {
            println!("{} {u}", s.blocks(1, u, "https://www.pcgamer.com/", "script"));
        }
    }
}
