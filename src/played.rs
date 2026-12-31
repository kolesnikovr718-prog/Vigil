//! Сколько времени шли игры. Считается по часам UTC, а какой это был день, решает страница: она знает часовой пояс.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Дольше двух недель сводке ничего не нужно.
const KEEP: i64 = 14 * 24;

#[derive(Default, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Played {
    /// Час от начала эпохи → игра → секунды.
    pub hours: BTreeMap<i64, BTreeMap<String, u32>>,
}

impl Played {
    pub fn add(&mut self, name: &str, seconds: u32, now: i64) {
        let hour = now.div_euclid(3600);
        let s = self.hours.entry(hour).or_default().entry(name.to_string()).or_default();
        *s = (*s + seconds).min(3600);
        self.hours.retain(|h, _| *h > hour - KEEP);
    }

    /// Имя программы без расширения и папок: «cs2.exe» → «cs2».
    pub fn title(exe: &str) -> String {
        let n = crate::profiles::file_name(exe);
        n.strip_suffix(".exe").or(n.strip_suffix(".EXE")).unwrap_or(n).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_add_up_and_old_ones_go_away() {
        let mut p = Played::default();
        let now = 1_000 * 3600;
        for _ in 0..500 {
            p.add("cs2", 10, now);
        }
        assert_eq!(p.hours[&1000]["cs2"], 3600, "в часе не бывает больше часа");
        p.add("Dota 2", 30, now + 3600);
        assert_eq!(p.hours.len(), 2);
        p.add("Dota 2", 30, now + 400 * 3600);
        assert_eq!(p.hours.len(), 1);
        assert_eq!(Played::title(r"C:\Games\cs2.exe"), "cs2");
    }
}
