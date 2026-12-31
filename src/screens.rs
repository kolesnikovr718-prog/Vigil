//! Где стоять окну на мониторах и как делить второй монитор на панели. Чистый расчёт, без окон.
//!
//! Место хранится в логических точках от угла своего монитора. Поэтому перестановка экранов в Windows,
//! другой масштаб или разрешение не уносят окно за край.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub scale: f64,
    pub main: bool,
}

/// Прямоугольник в настоящих точках экрана.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    pub screen: String,
    pub x: f64,
    pub y: f64,
    /// 0 — окно ещё ни разу не ставили.
    pub w: f64,
    pub h: f64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Role {
    /// Небольшая панель в углу основного монитора.
    Overlay,
    /// Почти весь монитор, по возможности не основной.
    Second,
}

impl Role {
    fn least(self) -> (f64, f64) {
        match self {
            Role::Overlay => (260.0, 160.0),
            Role::Second => (560.0, 380.0),
        }
    }
}

/// Монитор, на котором окно окажется сейчас. Нужного нет — берётся доступный, а сам выбор не забывается.
pub fn home<'a>(p: &Place, all: &'a [Screen], role: Role) -> Option<&'a Screen> {
    let main = all.iter().find(|s| s.main).or(all.first());
    all.iter().find(|s| s.name == p.screen).or_else(|| match role {
        Role::Overlay => main,
        Role::Second => all.iter().find(|s| !s.main).or(main),
    })
}

/// Место окна целиком в пределах монитора.
pub fn fit(p: &Place, all: &[Screen], role: Role) -> Option<Area> {
    let s = home(p, all, role)?;
    let (sw, sh) = (s.w as f64 / s.scale, s.h as f64 / s.scale);
    let (mut x, mut y, mut w, mut h) = (p.x, p.y, p.w, p.h);
    let good = [x, y, w, h].iter().all(|v| v.is_finite()) && w > 0.0 && h > 0.0;
    if !good {
        match role {
            Role::Overlay => {
                w = (sw * 0.28).clamp(360.0, 720.0);
                h = w * 9.0 / 16.0;
                (x, y) = (sw - w - 24.0, 24.0);
            }
            Role::Second => {
                (w, h) = (sw * 0.9, sh * 0.85);
                (x, y) = ((sw - w) / 2.0, (sh - h) / 2.0);
            }
        }
    }
    let least = role.least();
    let (w, h) = (w.max(least.0).min(sw), h.max(least.1).min(sh));
    let (x, y) = (x.min(sw - w).max(0.0), y.min(sh - h).max(0.0));
    let px = |v: f64| (v * s.scale).round() as i32;
    Some(Area { x: s.x + px(x), y: s.y + px(y), w: px(w).min(s.w), h: px(h).min(s.h) })
}

/// Запоминает, куда человек поставил окно: монитор тот, где лежит большая его часть.
pub fn remember(a: Area, all: &[Screen]) -> Option<Place> {
    let over = |s: &Screen| {
        let w = (a.x + a.w).min(s.x + s.w) - a.x.max(s.x);
        let h = (a.y + a.h).min(s.y + s.h) - a.y.max(s.y);
        w.max(0) as i64 * h.max(0) as i64
    };
    let s = all.iter().filter(|s| over(s) > 0).max_by_key(|s| over(s))?;
    let dip = |v: i32| v as f64 / s.scale;
    Some(Place { screen: s.name.clone(), x: dip(a.x - s.x), y: dip(a.y - s.y), w: dip(a.w), h: dip(a.h) })
}

/// Новое место, если его выбрал человек. Пока выбранного монитора нет, окно стоит на чужом вынужденно,
/// а сразу после смены мониторов окна двигает сама Windows: в обоих случаях прежний выбор остаётся.
pub fn chosen(was: &Place, a: Area, all: &[Screen], settled: bool) -> Option<Place> {
    let lost = !was.screen.is_empty() && !all.iter().any(|s| s.name == was.screen);
    if lost || !settled { None } else { remember(a, all) }
}

// ---------- панели второго монитора ----------

pub const HEAD: f64 = 46.0;
pub const TITLE: f64 = 36.0;
pub const GAP: f64 = 8.0;

/// Панель вместе со строкой названия, в логических точках окна.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Cell {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Стрим, чат и гайд. `side` — доля стрима, `split` — доля чата в остатке. На широком экране стрим слева,
/// на повёрнутом сверху.
pub fn cells(w: f64, h: f64, show: [bool; 3], side: f64, split: f64) -> [Option<Cell>; 3] {
    let share = |v: f64| if v.is_finite() { v.clamp(0.15, 0.85) } else { 0.5 };
    let all = Cell { x: 0.0, y: HEAD, w: w.max(1.0), h: (h - HEAD).max(1.0) };
    let cut = |c: Cell, k: f64, wide: bool| {
        let whole = if wide { c.w } else { c.h };
        let a = ((whole - GAP) * k).max(1.0);
        let b = (whole - GAP - a).max(1.0);
        if wide {
            (Cell { w: a, ..c }, Cell { x: c.x + a + GAP, w: b, ..c })
        } else {
            (Cell { h: a, ..c }, Cell { y: c.y + a + GAP, h: b, ..c })
        }
    };
    let wide = w >= h;
    let rest = |c: Cell, alone: bool| match (show[1], show[2]) {
        (true, true) => {
            // Рядом со стримом чат над гайдом, а без стрима они стоят рядом.
            let (a, b) = cut(c, share(split), wide == alone);
            (Some(a), Some(b))
        }
        (a, b) => (a.then_some(c), b.then_some(c)),
    };
    if !show[0] {
        let (a, b) = rest(all, true);
        return [None, a, b];
    }
    if !show[1] && !show[2] {
        return [Some(all), None, None];
    }
    let (a, c) = cut(all, share(side), wide);
    let (b, d) = rest(c, false);
    [Some(a), b, d]
}

// ---------- скрытые панели ----------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rest {
    Run,
    /// Поставить видео на паузу и заморозить страницу.
    Pause,
    /// Видео нет, можно просто заморозить.
    Freeze,
}

/// Что делать с панелью. `keep` — человек просил не останавливать звук скрытой панели.
pub fn rest(video: bool, visible: bool, keep: bool) -> Rest {
    match (visible, video) {
        (true, _) => Rest::Run,
        (_, true) if keep => Rest::Run,
        (_, true) => Rest::Pause,
        _ => Rest::Freeze,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(name: &str, x: i32, y: i32, w: i32, h: i32, scale: f64) -> Screen {
        Screen { name: name.into(), x, y, w, h, scale, main: name == "1" }
    }
    fn inside(a: Area, s: &Screen) -> bool {
        a.x >= s.x && a.y >= s.y && a.x + a.w <= s.x + s.w && a.y + a.h <= s.y + s.h
    }

    #[test]
    fn window_returns_to_its_place_on_every_scale() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let all = [s("1", 0, 0, 1920, 1080, 1.0), s("2", 1920, -200, 2560, 1440, scale)];
            let put = Area { x: 2100, y: 0, w: 1300, h: 900 };
            let p = remember(put, &all).unwrap();
            assert_eq!(p.screen, "2");
            assert_eq!(fit(&p, &all, Role::Second), Some(put), "масштаб {scale}");
        }
    }

    #[test]
    fn lost_monitor_moves_the_window_and_the_choice_survives() {
        let both = [s("1", 0, 0, 1920, 1080, 1.0), s("2", 1920, 0, 2560, 1440, 1.5)];
        let p = remember(Area { x: 2000, y: 100, w: 2300, h: 1300 }, &both).unwrap();
        let one = fit(&p, &both[..1], Role::Second).unwrap();
        assert!(inside(one, &both[0]), "{one:?}");
        // Монитор вернулся: окно снова на нём, потому что само место не менялось.
        assert_eq!(fit(&p, &both, Role::Second), Some(Area { x: 2000, y: 100, w: 2300, h: 1300 }));
        assert_eq!(fit(&p, &[], Role::Second), None);
    }

    #[test]
    fn windows_own_moves_do_not_replace_the_choice() {
        let both = [s("1", 0, 0, 1920, 1080, 1.0), s("2", 1920, 0, 1920, 1080, 1.5)];
        let was = Place { screen: "2".into(), x: 40.0, y: 30.0, w: 900.0, h: 600.0 };
        let forced = Area { x: 1, y: 0, w: 1279, h: 668 };
        assert_eq!(chosen(&was, forced, &both[..1], true), None, "выбранный монитор отключён");
        assert_eq!(chosen(&was, forced, &both, false), None, "мониторы только что сменились");
        assert_eq!(chosen(&was, forced, &both, true).unwrap().screen, "1", "перетащил человек");
        assert_eq!(chosen(&Place::default(), forced, &both[..1], true).unwrap().screen, "1");
    }

    #[test]
    fn swapped_screens_and_new_resolution_keep_it_visible() {
        let p = Place { screen: "2".into(), x: 1500.0, y: 900.0, w: 900.0, h: 500.0 };
        for all in [
            vec![s("1", 0, 0, 1920, 1080, 1.0), s("2", -2560, 0, 2560, 1440, 1.0)],
            vec![s("1", 0, 0, 1920, 1080, 1.0), s("2", 0, -768, 1366, 768, 1.0)],
            vec![s("1", 0, 0, 3840, 2160, 2.25), s("2", 3840, 0, 1280, 720, 1.5)],
        ] {
            let a = fit(&p, &all, Role::Overlay).unwrap();
            assert!(inside(a, &all[1]), "{a:?} {all:?}");
        }
    }

    #[test]
    fn first_time_and_broken_numbers_give_a_sane_place() {
        let all = [s("1", 0, 0, 1366, 768, 1.0), s("2", 1366, 0, 1080, 1920, 1.0)];
        for p in [Place::default(), Place { w: f64::NAN, h: 10.0, ..Place::default() }, Place { x: 1e12, y: -1e12, w: 1e12, h: 1e12, screen: "2".into() }] {
            for role in [Role::Overlay, Role::Second] {
                let a = fit(&p, &all, role).unwrap();
                assert!(all.iter().any(|s| inside(a, s)), "{p:?} {role:?} {a:?}");
            }
        }
        assert_eq!(home(&Place::default(), &all, Role::Second).unwrap().name, "2");
        assert_eq!(home(&Place::default(), &all, Role::Overlay).unwrap().name, "1");
        assert_eq!(home(&Place::default(), &all[..1], Role::Second).unwrap().name, "1");
        assert_eq!(remember(Area { x: -5000, y: 0, w: 10, h: 10 }, &all), None);
    }

    #[test]
    fn panels_fill_the_window_without_overlapping() {
        for (w, h) in [(1920.0, 1080.0), (1080.0, 1920.0), (560.0, 380.0)] {
            for n in 1..8u8 {
                let show = [n & 1 > 0, n & 2 > 0, n & 4 > 0];
                for (side, split) in [(0.65, 0.5), (0.0, 1.0), (f64::NAN, 0.3)] {
                    let c = cells(w, h, show, side, split);
                    let on: Vec<Cell> = c.iter().flatten().copied().collect();
                    assert_eq!(c.map(|c| c.is_some()), show);
                    let area: f64 = on.iter().map(|c| c.w * c.h).sum();
                    assert!(on.iter().all(|c| c.w >= 1.0 && c.h >= 1.0 && c.x + c.w <= w + 0.01 && c.y + c.h <= h + 0.01 && c.y >= HEAD));
                    assert!(area <= w * (h - HEAD) + 0.01 && area > w * (h - HEAD) * 0.9);
                    for (i, a) in on.iter().enumerate() {
                        for b in &on[i + 1..] {
                            assert!(a.x + a.w <= b.x || b.x + b.w <= a.x || a.y + a.h <= b.y || b.y + b.h <= a.y);
                        }
                    }
                }
            }
        }
        assert_eq!(cells(1000.0, 800.0, [false; 3], 0.5, 0.5), [None; 3]);
    }

    #[test]
    fn hidden_panels_rest_unless_sound_is_wanted() {
        assert_eq!(rest(true, true, false), Rest::Run);
        assert_eq!(rest(true, false, true), Rest::Run);
        assert_eq!(rest(true, false, false), Rest::Pause);
        assert_eq!(rest(false, false, true), Rest::Freeze);
    }
}
