//! Края окна: панели, которые прячутся в полном экране, и подсказки адресной строки.
use super::*;
use crate::omni::{self, Known, Row};

/// Полный экран без рамок.
#[derive(Default)]
pub(super) struct Edge {
    /// Панели сейчас видны.
    pub out: bool,
    /// Человек печатает в адресной строке: прятать её нельзя.
    hold: bool,
    /// До какого времени панели видны без повода: после входа в полный экран и после горячей клавиши.
    until: Option<Instant>,
    /// Сколько раз подряд курсор застали у края.
    near: u8,
    /// Слежение за курсором; живёт, пока окно во весь экран.
    live: Option<Arc<AtomicBool>>,
}

const EVERY: Duration = Duration::from_millis(70);

/// Должны ли панели быть видны. `reach` — сколько места они занимают от края, `x` или `y` — расстояние до него.
fn wanted(out: bool, away: f64, reach: f64) -> bool {
    away <= if out { reach + 26.0 } else { 1.5 }
}

impl App {
    /// Окно во весь экран, и страница занимает его целиком.
    pub(super) fn immersed(&self) -> bool {
        !self.video_fullscreen && self.window.fullscreen().is_some() && self.settings.read().unwrap().theme.immerse
    }

    /// Панели спрятаны за край.
    pub(super) fn bare(&self) -> bool {
        self.immersed() && !self.edge.out
    }

    /// Включает и выключает слежение за курсором вместе с полным экраном.
    pub(super) fn edge_watch(&mut self) {
        let on = self.immersed();
        if on == self.edge.live.is_some() {
            return;
        }
        if !on {
            if let Some(l) = self.edge.live.take() {
                l.store(false, Ordering::Release);
            }
            self.edge.out = false;
            self.slides.retain(|s| !matches!(s.who, From::Shell | From::Strip));
            return;
        }
        // Панели не исчезают сразу: видно, куда они уходят.
        self.edge.out = true;
        self.edge.until = Some(Instant::now() + Duration::from_millis(1300));
        let live = Arc::new(AtomicBool::new(true));
        self.edge.live = Some(live.clone());
        let p = self.proxy.clone();
        std::thread::spawn(move || {
            while live.load(Ordering::Acquire) && p.send_event(UserEvent::Edge).is_ok() {
                std::thread::sleep(EVERY);
            }
        });
    }

    /// Где курсор: у края с панелями или уже далеко от него.
    pub(super) fn edge_check(&mut self) {
        if self.edge.live.is_none() || self.minimized || !self.immersed() {
            return;
        }
        let k = self.window.scale_factor();
        let size: LogicalSize<f64> = self.window.inner_size().to_logical(k);
        let kind = self.layout_kind();
        let long = |who| {
            let s: LogicalSize<f64> = self.bounds(who).size.to_logical(k);
            if kind == "left" { s.width } else { s.height }
        };
        let held = self.edge.hold || self.menu_at.is_some() || self.card_now.is_some() && self.edge.out || self.edge.until.is_some_and(|t| t > Instant::now());
        let seen = self.cursor().filter(|_| self.window.is_focused()).filter(|(x, y)| *x >= -1.0 && *y >= -1.0 && *x <= size.width + 1.0 && *y <= size.height + 1.0);
        let Some((x, y)) = seen else {
            self.edge.near = 0;
            if !held && self.edge.out && self.window.is_focused() {
                self.show_bars(false);
            }
            return;
        };
        let out = self.edge.out;
        let want = match kind {
            "left" => wanted(out, x, long(From::Shell)),
            "bottom" => wanted(out, y, long(From::Shell)) || wanted(out, size.height - y, long(From::Strip)),
            _ => wanted(out, y, long(From::Shell)),
        };
        let side = kind != "left" && x <= 1.5 && !self.peek;
        // Один случайный кадр у края ещё не просьба показать панели.
        self.edge.near = if want && !out || side { self.edge.near.saturating_add(1) } else { 0 };
        if out && !want && !held {
            self.show_bars(false);
        } else if self.edge.near >= 2 {
            if side {
                self.peek_side(true);
            } else {
                self.show_bars(true);
            }
            self.edge.near = 0;
        }
    }

    /// Выдвигает панели из-за края или прячет их обратно.
    pub(super) fn show_bars(&mut self, on: bool) {
        if on == self.edge.out || !self.immersed() {
            return;
        }
        if !on {
            self.hide_menu(false);
        }
        let k = self.window.scale_factor();
        let at = |a: &Self, who| {
            let p: LogicalPosition<f64> = a.bounds(who).position.to_logical(k);
            if a.upright(who) { p.y } else { p.x }
        };
        let now = Instant::now();
        let was: Vec<(From, f64)> = [From::Shell, From::Strip]
            .into_iter()
            .filter(|w| self.view(*w).is_some())
            .map(|w| (w, at(self, w) + self.slides.iter().find(|s| s.who == w).map_or(0.0, |s| s.offset(now))))
            .collect();
        self.edge.out = on;
        if on {
            self.lift();
        }
        for (who, from) in was {
            let to = at(self, who);
            self.slide(who, from - to, 0.0, 0, if on { 300.0 } else { 240.0 });
            self.place(who);
            if let Some(v) = self.view(who) {
                let _ = v.set_visible(true);
            }
        }
    }

    /// Горячая клавиша обратилась к панелям: показываем их, хотя курсор далеко.
    pub(super) fn call_bars(&mut self) {
        if self.immersed() {
            self.edge.until = Some(Instant::now() + Duration::from_millis(1500));
            self.show_bars(true);
        }
    }

    pub(super) fn hold_bars(&mut self, on: bool) {
        self.edge.hold = on;
    }

    /// Панель ездит вверх и вниз, а не вбок.
    pub(super) fn upright(&self, who: From) -> bool {
        who == From::Strip || who == From::Shell && self.layout_kind() != "left"
    }

    // ---------- цвета и звуки ----------

    /// Панели принимают цвета игры, о которой открытая страница.
    pub(super) fn retint(&mut self) {
        let new = {
            let s = self.settings.read().unwrap();
            let t = self.tab(self.active).filter(|t| s.theme.game_tint && t.url.starts_with("http") && t.broken.is_empty());
            match t {
                // Пока новая страница грузится, её названия ещё нет: прежние цвета не мигают.
                Some(t) if t.loading && t.title.is_empty() => return,
                // Адрес поиска тоже говорит об игре, поэтому смотрим и на него.
                Some(t) => games::detect(&format!("{} {}", t.title, t.url.split(['?', '#']).next().unwrap_or("").replace(['-', '_', '/', '.'], " "))).and_then(|g| assets::tint(&s.theme, g.id)).map_or(Value::Null, |c| json!(c)),
                None => Value::Null,
            }
        };
        if new != self.tint {
            self.tint = new;
            for v in [&self.shell, &self.panel, &self.strip, &self.side, &self.menu, &self.card] {
                self.push(v, "tint", &self.tint);
            }
        }
    }

    /// Звук интерфейса. Во время игры и перевода голосом молчим.
    pub(super) fn chime(&self, s: chime::Sound) {
        let t = &self.settings.read().unwrap().theme;
        if t.sounds && !self.gaming && self.sound.is_none() {
            chime::play(s, t.sound_level.min(100) as f32 / 100.0);
        }
    }

    pub(super) fn end_splash(&mut self) {
        if self.splash.take().is_some() {
            self.layout();
            self.lift();
        }
    }

    // ---------- подсказки адреса ----------

    fn known(&self) -> (Known<'_>, String) {
        let engine = self.settings.read().unwrap().general.search.clone();
        let web = |u: &str| u.starts_with("http") && !url::is_internal(u);
        let tabs = self.tabs.iter().filter(|t| t.id != self.active && web(&t.url)).map(|t| (t.id, t.title.as_str(), t.url.as_str())).collect();
        (Known { tabs, marks: vec![], past: self.history.iter().map(|v| (v.title.as_str(), v.url.as_str())).collect() }, engine)
    }

    /// Человек печатает в адресной строке. Возвращает адреса строк: по ним ходят стрелками.
    pub(super) fn suggest(&mut self, a: &Value) -> Value {
        let typed = a["value"].as_str().unwrap_or_default();
        let marks = self.settings.read().unwrap().general.bookmarks.clone();
        let rows = {
            let (mut known, engine) = self.known();
            known.marks = marks.iter().filter(|m| m.url.starts_with("http")).map(|m| (m.title.as_str(), m.url.as_str())).collect();
            let name = match engine.as_str() {
                "yandex" => "Яндекс",
                "duckduckgo" => "DuckDuckGo",
                "bing" => "Bing",
                _ => "Google",
            };
            let mut rows = omni::rows(typed, name, &url::resolve(typed, &engine), !tongue::english(), &known);
            for r in &mut rows {
                r.icon = self.icons.get(&host(&r.url)).cloned().unwrap_or_default();
            }
            rows
        };
        if rows.is_empty() || a["w"].as_f64().is_none() {
            self.suggest_off();
            return json!([]);
        }
        self.omni = rows;
        let w = a["w"].as_f64().unwrap_or(400.0);
        self.omni_look = json!({"kind": "omni", "typed": typed.trim(), "w": w, "rows": self.omni});
        self.open_menu(From::Shell, "omni", 0, a["x"].as_f64().unwrap_or(0.0), a["y"].as_f64().unwrap_or(0.0));
        json!(self.omni.iter().map(|r| json!({"kind": r.kind, "text": if r.kind == "calc" { &r.sub } else if r.kind == "find" { &r.title } else { &r.url }})).collect::<Vec<_>>())
    }

    pub(super) fn suggest_off(&mut self) {
        if self.menu_at.is_some() && self.menu_kind == "omni" {
            self.hide_menu(false);
        }
    }

    /// Выбрали строку мышью или клавишей Enter.
    pub(super) fn suggest_pick(&mut self, n: usize) {
        let Some(Row { kind, title, url: u, tab, .. }) = self.omni.get(n).cloned() else { return };
        self.suggest_off();
        match kind {
            "calc" => {
                // Ответ остаётся в строке: его можно скопировать или считать дальше.
                if let Some(s) = &self.shell {
                    let _ = s.focus();
                }
                self.push(&self.shell, "fill", &json!(title));
            }
            "tab" if self.index(tab).is_some() => {
                self.push(&self.shell, "unfocus", &Value::Null);
                self.select(tab);
            }
            _ => {
                self.push(&self.shell, "unfocus", &Value::Null);
                self.navigate(&u);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_come_only_from_the_very_edge_and_leave_with_a_margin() {
        assert!(wanted(false, 0.0, 90.0) && !wanted(false, 4.0, 90.0));
        assert!(wanted(true, 100.0, 90.0) && !wanted(true, 130.0, 90.0));
    }
}
