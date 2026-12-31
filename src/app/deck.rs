//! Живые вкладки и окошки: что где играет, снимки страниц для превью, цвета пространств, содержимое меню-окошек.
use super::*;
use crate::pins;

/// Сколько цветов на выбор у пространств и папок. Сами цвета записаны в `base.css`, классы c1…c8.
pub(super) const TINTS: u8 = 8;
/// Картинки для папок: имена значков из `common.js`.
pub(super) const GLYPHS: [&str; 12] = ["folder", "game", "star", "heart", "music", "film", "chat", "work", "book", "code", "cart", "bolt"];
/// Сколько снимков страниц держать в памяти.
const SHOTS: usize = 14;

/// Что звучит на странице, со слов её помощника.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Media {
    pub on: bool,
    /// Слышно ли это: не выключен ли звук в самом плеере.
    pub loud: bool,
    /// Музыка, видео или эфир, а не короткий сигнал сайта.
    pub long: bool,
    pub title: String,
    pub by: String,
    pub volume: f64,
}

fn short(v: &Value, most: usize) -> String {
    v.as_str().unwrap_or_default().trim().chars().take(most).collect()
}

/// Ответ страницы. Сайт мог написать туда что угодно, поэтому всё обрезается и приводится к нужному виду.
fn media(m: &Value) -> Media {
    Media {
        on: m["on"] == true,
        loud: m["loud"] == true,
        long: m["long"] == true,
        title: short(&m["title"], 160),
        by: short(&m["by"], 100),
        volume: m["volume"].as_f64().unwrap_or(1.0).clamp(0.0, 1.0),
    }
}

/// Страницы, к которым возвращаются: без поиска, входа и того, что и так стоит в закладках. Один сайт не занимает весь ряд.
fn recent<'a>(all: &'a [Visit], marks: &[String]) -> Vec<&'a Visit> {
    const SEARCH: [&str; 7] = ["google.", "yandex.", "ya.ru", "duckduckgo.com", "bing.com", "accounts.", "login."];
    let mut out: Vec<&Visit> = vec![];
    for v in all.iter().take(300) {
        let h = host(&v.url);
        let h = h.trim_start_matches("www.");
        let path = v.url.split_once("://").and_then(|x| x.1.split_once('/')).map_or("", |x| x.1).to_lowercase();
        let service = SEARCH.iter().any(|s| h.starts_with(s)) || ["login", "signin", "oauth", "search?"].iter().any(|w| path.contains(w));
        let same = out.iter().filter(|o| host(&o.url).trim_start_matches("www.") == h).count();
        if h.is_empty() || service || same >= 2 || marks.iter().any(|m| m == v.url.trim_end_matches('/')) || out.iter().any(|o| o.title == v.title) {
            continue;
        }
        out.push(v);
        if out.len() == 8 {
            break;
        }
    }
    out
}

/// Цвет, который ещё не занят другими пространствами, а если заняты все, следующий по кругу.
pub(super) fn free_tint(used: &[u8]) -> u8 {
    (1..=TINTS).find(|t| !used.contains(t)).unwrap_or(used.len() as u8 % TINTS + 1)
}

/// Цвет из файла: отсутствующий или испорченный заменяется цветом по порядку.
pub(super) fn tint_of(saved: Option<&u8>, i: usize) -> u8 {
    saved.copied().filter(|t| (1..=TINTS).contains(t)).unwrap_or(i as u8 % TINTS + 1)
}

impl App {
    // ---------- звук ----------

    pub(super) fn heard(&mut self, id: u32, m: &Value) {
        let now = media(m);
        let game = short(&m["game"], 80);
        let Some(t) = self.tab_mut(id) else { return };
        let (private, channel) = (t.private, chat::channel(&t.url));
        if t.media.as_ref() != Some(&now) {
            t.loud = now.on && now.loud;
            let (on, long) = (now.on, now.long);
            t.media = Some(now);
            if on && long {
                self.player = id;
            }
            self.push_state();
        }
        // Во что играет любимый стример, видно только на странице его эфира: запоминаем это для карточек игр.
        if let Some(c) = channel.filter(|_| !private && !game.is_empty()).and_then(|c| crate::onair::login(&c)) {
            if self.settings.read().unwrap().news.streamers.contains(&c) && self.channels.get(&c) != Some(&game) {
                self.channels.insert(c, game);
                self.saver.put("channels.json", serde_json::to_vec(&self.channels).unwrap_or_default());
            }
        }
    }

    /// Звук из встроенных рамок помощник не видит, о нём знает только движок.
    pub(super) fn listen_tabs(&mut self) {
        let mut moved = false;
        for t in &mut self.tabs {
            let now = t.view.as_ref().is_some_and(|v| !t.muted && platform::audible(v)) || t.media.as_ref().is_some_and(|m| m.on && m.loud);
            moved |= std::mem::replace(&mut t.loud, now) != now;
        }
        if moved {
            self.push_state();
        }
    }

    /// Мини-плеер: то, что играло последним.
    pub(super) fn now_playing(&self) -> Value {
        let Some(t) = self.tab(self.player).filter(|t| t.view.is_some()) else { return Value::Null };
        let Some(m) = t.media.as_ref().filter(|m| m.long) else { return Value::Null };
        json!({
            "tab": t.id, "title": if m.title.is_empty() { &t.title } else { &m.title }, "by": if m.by.is_empty() { host(&t.url).trim_start_matches("www.").to_string() } else { m.by.clone() },
            "icon": t.icon, "on": m.on, "volume": m.volume, "muted": t.muted,
        })
    }

    pub(super) fn steer(&mut self, tab: u32, a: &Value) -> Result<Value, String> {
        let js = match a["value"].as_str() {
            Some("toggle") => "__vgTab.media('toggle')".to_string(),
            Some("volume") => format!("__vgTab.media('volume',{})", a["to"].as_f64().unwrap_or(1.0).clamp(0.0, 1.0)),
            _ => return Err("нет такой команды".into()),
        };
        self.eval(tab, &format!("window.__vgTab&&{js}"));
        Ok(Value::Null)
    }

    // ---------- снимки и превью ----------

    /// Снимает страницу, пока она ещё на экране: скрытую движок уже не рисует.
    pub(super) fn shoot(&self, id: u32) {
        let Some(v) = self.tab(id).filter(|t| t.broken.is_empty() && !t.loading).and_then(|t| t.view.as_ref()) else { return };
        if !self.gaming && !self.away(id) && self.shown {
            platform::shoot(v, id, &self.proxy);
        }
    }

    pub(super) fn shot(&mut self, id: u32, jpeg: &[u8]) {
        if self.index(id).is_none() || jpeg.is_empty() {
            return;
        }
        let pic = format!("data:image/jpeg;base64,{}", crate::encode64(jpeg));
        if let Some(u) = self.tab(id).filter(|t| !t.private && t.url.starts_with("http")).map(|t| t.url.clone()) {
            self.looks.retain(|l| l.0 != u);
            self.looks.push((u, pic.clone()));
            if self.looks.len() > SHOTS {
                self.looks.remove(0);
            }
        }
        self.shots.retain(|s| s.0 != id);
        self.shots.push((id, pic));
        if self.shots.len() > SHOTS {
            self.shots.remove(0);
        }
        // Снимок делается при уходе со страницы, и новая вкладка уже успела спросить список без него.
        if let Some(t) = self.tab(self.active).filter(|t| t.view.is_some() && t.url.contains("/home.html")) {
            self.push(&t.view.as_ref(), "recent", &self.recent());
        }
    }

    /// Курсор задержался на вкладке. Превью не забирает клавиатуру и не мешает открытому меню.
    pub(super) fn peep(&mut self, from: From, a: &Value) {
        let id = a["tab"].as_u64().unwrap_or(0) as u32;
        let open = self.menu_at.is_some();
        if id == 0 || self.index(id).is_none() {
            if open && self.menu_kind == "peek" {
                self.hide_menu(false);
            }
            return;
        }
        if open && self.menu_kind != "peek" || self.carried.is_some() || self.gaming {
            return;
        }
        self.open_menu(from, "peek", id, a["x"].as_f64().unwrap_or(0.0), a["y"].as_f64().unwrap_or(0.0));
    }

    /// Блок «Продолжить» на главной: что смотрели и читали последним.
    pub(super) fn recent(&self) -> Value {
        let marks: Vec<String> = self.settings.read().unwrap().general.bookmarks.iter().map(|b| b.url.trim_end_matches('/').to_string()).collect();
        recent(&self.history, &marks)
            .into_iter()
            .map(|v| json!({"title": v.title, "url": v.url, "time": v.time, "shot": self.looks.iter().find(|l| l.0 == v.url).map(|l| l.1.as_str())}))
            .collect()
    }

    fn peek_items(&self, id: u32) -> Value {
        let Some(t) = self.tab(id) else { return Value::Null };
        let u = url::display(&t.url);
        json!({
            "kind": "peek", "title": if t.title.is_empty() { &u } else { &t.title }, "url": u, "icon": t.icon, "asleep": t.view.is_none(),
            "loud": t.loud, "muted": t.muted, "private": t.private,
            // Открытую страницу и так видно.
            "shot": self.shots.iter().find(|s| s.0 == id && id != self.active).map(|s| s.1.as_str()),
        })
    }

    // ---------- окошки, которые живут в меню ----------

    pub(super) fn popup_items(&self, kind: &str, id: u32) -> Option<Value> {
        Some(match kind {
            "peek" => self.peek_items(id),
            "loads" => json!({"kind": "loads", "items": self.downloads_json()}),
            "voice" => self.voice_box(),
            "spaces" => self.space_menu(),
            "look" => {
                let p = self.pins.iter().find(|p| p.id == id && p.folder)?;
                json!([{"head": p.title, "raw": true}, {"tints": TINTS, "now": p.tint, "none": true, "id": "look.tint."}, {"glyphs": GLYPHS, "now": if p.glyph.is_empty() { "folder" } else { &p.glyph }, "id": "look.glyph."}])
            }
            _ => return None,
        })
    }

    /// Окошко перевода голосом.
    fn voice_box(&self) -> Value {
        let v = &self.settings.read().unwrap().voice;
        json!({
            "kind": "voice", "session": self.session(v), "levels": self.level_state(), "source": v.source, "target": v.target, "captions": v.captions,
            "langs": lang::LANGS.iter().map(|l| json!([l.code, l.native])).collect::<Vec<_>>(), "talking": self.talking,
        })
    }

    /// Открытые окошки показывают то, что происходит сейчас.
    pub(super) fn refresh_popup(&self) {
        if self.menu_at.is_some() && self.menu_kind == "voice" {
            self.push(&self.menu, "voicebox", &self.voice_box());
        }
    }

    /// Озвучка перевода началась или закончилась: волна в панели двигается вместе с голосом.
    pub(super) fn talk(&mut self, on: bool) {
        self.talking = on;
        for v in [&self.shell, &self.strip, &self.menu] {
            self.push(v, "talking", &json!(on));
        }
    }

    // ---------- пространства ----------

    pub(super) fn spaces_state(&self) -> Value {
        self.spaces.iter().map(|s| json!([s.id, s.name, s.tint])).collect()
    }

    fn space_menu(&self) -> Value {
        let mut all: Vec<Value> = self
            .spaces
            .iter()
            .map(|s| {
                let n = self.tabs.iter().filter(|t| t.space == s.id && t.pin == 0).count();
                json!({"id": format!("space.go.{}", s.id), "text": s.name, "raw": true, "tint": s.tint, "on": s.id == self.space, "key": if n > 0 { n.to_string() } else { String::new() }})
            })
            .collect();
        let now = self.spaces.iter().find(|s| s.id == self.space).map_or(0, |s| s.tint);
        let item = |id: &str, icon: &str, text: &str, key: &str| json!({"id": id, "icon": icon, "text": text, "key": crate::keys::label(key)});
        all.extend([
            json!({"tints": TINTS, "now": now, "id": "space.tint."}),
            json!({"sep": true}),
            item("space.new", "plus", "Новое пространство…", ""),
            item("private", "mask", "Приватная вкладка", "Ctrl+Shift+N"),
            item("page.tasks", "clock", "Все вкладки и память", "Shift+Esc"),
        ]);
        json!(all)
    }

    pub(super) fn space_pick(&mut self, what: &str) {
        if let Some(id) = what.strip_prefix("go.").and_then(|x| x.parse().ok()) {
            self.switch_space(id);
        } else if let Some(t) = what.strip_prefix("tint.").and_then(|x| x.parse().ok()).filter(|t| (1..=TINTS).contains(t)) {
            let now = self.space;
            if let Some(s) = self.spaces.iter_mut().find(|s| s.id == now) {
                s.tint = t;
            }
            self.dirty = true;
            self.push_state();
        } else if what == "new" {
            // Название вводят там же, где пространства переключают.
            let v = if self.layout_kind() == "bottom" { &self.strip } else { &self.shell };
            if let Some(v) = v {
                let _ = v.focus();
            }
            self.push(v, "newspace", &Value::Null);
        }
    }

    pub(super) fn look_pick(&mut self, what: &str, id: u32) {
        if let Some(t) = what.strip_prefix("tint.").and_then(|x| x.parse::<u8>().ok()).filter(|t| *t <= TINTS) {
            pins::paint(&mut self.pins, id, Some(t), None);
        } else if let Some(g) = what.strip_prefix("glyph.").filter(|g| GLYPHS.contains(g)) {
            pins::paint(&mut self.pins, id, None, Some(g));
        }
        self.save_pins();
        self.push_state();
    }

    // ---------- вид субтитров и чата ----------

    /// Цвета темы для субтитров и перевода чата на чужих страницах.
    pub(super) fn dress(&self) -> String {
        let (c, light) = assets::palette(&self.settings.read().unwrap().theme);
        json!({"bg": c[0], "text": c[2], "accent": c[3], "light": light}).to_string()
    }

    /// Тему сменили во время перевода: страницы переодеваются сразу.
    pub(super) fn redress(&self) {
        let look = self.dress();
        if let Some(s) = &self.sound {
            self.eval(s.tab, &format!("window.__vgSubs&&__vgSubs.look({look})"));
        }
        for t in self.tabs.iter().filter(|t| t.chat.is_some()) {
            self.eval(t.id, &format!("window.__vgChat&&__vgChat.look({look})"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn site_cannot_flood_the_player() {
        let m = media(&json!({"on": true, "loud": "да", "long": true, "title": "я".repeat(5000), "by": 7, "volume": 99}));
        assert_eq!((m.on, m.loud, m.long, m.title.chars().count(), m.by.as_str(), m.volume), (true, false, true, 160, "", 1.0));
        assert_eq!(media(&json!({"volume": -3})).volume, 0.0);
    }

    #[test]
    fn recent_pages_are_worth_returning_to() {
        let v = |t: &str, u: &str| Visit { title: t.into(), url: u.into(), time: 1 };
        let all = [
            v("поиск", "https://www.google.com/search?q=1"), v("вход", "https://site.gg/login?next=1"), v("Ролик", "https://www.youtube.com/watch?v=1"),
            v("Ролик", "https://www.youtube.com/watch?v=1&t=5"), v("Второй", "https://www.youtube.com/watch?v=2"), v("Третий", "https://www.youtube.com/watch?v=3"),
            v("Закладка", "https://www.twitch.tv/"), v("Гайд", "https://wiki.gg/guide"),
        ];
        let got: Vec<&str> = recent(&all, &["https://www.twitch.tv".into()]).iter().map(|v| v.title.as_str()).collect();
        assert_eq!(got, ["Ролик", "Второй", "Гайд"]);
    }

    #[test]
    fn every_space_gets_its_own_color() {
        assert_eq!(free_tint(&[]), 1);
        assert_eq!(free_tint(&[1, 2, 4]), 3);
        assert!((1..=TINTS).contains(&free_tint(&[1, 2, 3, 4, 5, 6, 7, 8, 1, 2])));
        // До этой версии цветов в файле не было, а испорченный цвет не должен ломать вид.
        let saved = [0u8, 5, 200];
        let all: Vec<u8> = (0..4).map(|i| tint_of(saved.get(i), i)).collect();
        assert_eq!(all, [1, 5, 3, 4]);
    }

    #[test]
    fn every_folder_picture_exists() {
        let js = include_str!("../../ui/common.js");
        for g in GLYPHS {
            assert!(js.contains(&format!("{g}: '")), "нет значка {g}");
        }
        let css = include_str!("../../ui/base.css");
        for t in 1..=TINTS {
            assert!(css.contains(&format!(".c{t}{{--tint:")), "нет цвета {t}");
        }
    }
}
