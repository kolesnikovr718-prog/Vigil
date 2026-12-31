//! Какой вкладке пора отдохнуть, когда браузер занял больше памяти, чем просили.
use std::time::Duration;

pub struct Candidate {
    pub id: u32,
    /// Сколько вкладку не открывали.
    pub idle: Duration,
    /// Сколько прошло с её последнего пробуждения.
    pub awake: Duration,
}

/// Между двумя усыплениями: освобождённая память видна не сразу.
pub const PAUSE: Duration = Duration::from_secs(30);
/// Только что разбуженную вкладку не трогаем, иначе она засыпала бы и просыпалась по кругу.
pub const SPARE: Duration = Duration::from_secs(300);
const IDLE: Duration = Duration::from_secs(60);

/// Порог мягкий: он запускает усыпление по одной вкладке, а не держит память в границах любой ценой.
pub fn relieve(total: u64, threshold: u64, since_last: Duration, list: &[Candidate]) -> Option<u32> {
    if threshold == 0 || total <= threshold || since_last < PAUSE {
        return None;
    }
    list.iter().filter(|c| c.idle >= IDLE && c.awake >= SPARE).max_by_key(|c| c.idle).map(|c| c.id)
}

/// Сайт из списка исключений, вместе с поддоменами.
pub fn exempt(host: &str, list: &[String]) -> bool {
    !host.is_empty()
        && list.iter().any(|x| {
            let x = x.trim().trim_start_matches("www.");
            let h = host.trim_start_matches("www.");
            !x.is_empty() && (h == x || h.strip_suffix(x).is_some_and(|r| r.ends_with('.')))
        })
}

/// Путь вкладки по страницам. WebView2 не умеет сохранять свою историю переходов, поэтому после выгрузки
/// «Назад» работает по этим адресам. Живёт только в памяти.
#[derive(Default, Debug)]
pub struct Trail {
    /// Переходы, которые помнит и сам движок.
    past: Vec<String>,
    /// Переходы до выгрузки: движок их уже забыл.
    behind: Vec<String>,
    /// Откуда вернулись по своим записям: для «Вперёд».
    ahead: Vec<String>,
}

const STEPS: usize = 30;

impl Trail {
    pub fn moved(&mut self, from: &str, to: &str) {
        if from == to || from.is_empty() {
            return;
        }
        if self.past.last().is_some_and(|p| p == to) {
            self.past.pop();
        } else if self.past.is_empty() && self.behind.last().is_some_and(|p| p == to) {
            self.behind.pop();
        } else {
            if self.ahead.last().is_some_and(|p| p == to) {
                self.ahead.pop();
            } else {
                self.ahead.clear();
            }
            self.past.push(from.to_string());
            if self.past.len() > STEPS {
                self.past.remove(0);
            }
        }
    }

    pub fn slept(&mut self) {
        self.behind.append(&mut self.past);
        let extra = self.behind.len().saturating_sub(STEPS);
        self.behind.drain(..extra);
    }

    /// Куда вернуться, когда движку возвращаться уже некуда.
    pub fn back(&self) -> Option<&str> {
        self.behind.last().map(String::as_str)
    }

    /// Возвращаемся сами, движок об этом не узнает.
    pub fn returning(&mut self, from: &str) {
        self.ahead.push(from.to_string());
    }

    pub fn ahead(&self) -> Option<&str> {
        self.ahead.last().map(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_works_after_the_tab_was_unloaded() {
        let mut t = Trail::default();
        t.moved("a", "b");
        t.moved("b", "c");
        t.moved("c", "b"); // обычное «Назад»
        assert_eq!(t.back(), None, "пока вкладка жива, возвращается сам движок");
        t.slept();
        assert_eq!(t.back(), Some("a"));
        t.moved("b", "d"); // после пробуждения ушли дальше и вернулись
        t.moved("d", "b");
        t.moved("b", "a"); // наше «Назад»
        assert_eq!(t.back(), None);
        t.moved("a", "a");
        (0..100).for_each(|i| t.moved(&format!("{i}"), &format!("{}", i + 1)));
        t.slept();
        assert_eq!((t.behind.len(), t.back()), (STEPS, Some("99")));
    }

    #[test]
    fn forward_works_after_returning_to_a_page_of_another_profile() {
        let mut t = Trail::default();
        t.moved("home", "a");
        t.slept(); // сайт открылся в другой области
        t.moved("a", "b");
        t.moved("b", "a");
        assert_eq!((t.back(), t.ahead()), (Some("home"), None));
        t.returning("a");
        t.moved("a", "home");
        t.slept();
        assert_eq!((t.back(), t.ahead()), (None, Some("a")));
        t.moved("home", "a");
        t.slept();
        assert_eq!((t.back(), t.ahead()), (Some("home"), None));
        t.returning("a");
        t.moved("a", "home");
        t.moved("home", "c");
        assert_eq!(t.ahead(), None, "ушли в другую сторону");
    }

    fn c(id: u32, idle: u64, awake: u64) -> Candidate {
        Candidate { id, idle: Duration::from_secs(idle), awake: Duration::from_secs(awake) }
    }
    const LONG: Duration = Duration::from_secs(1000);

    #[test]
    fn longest_unused_goes_first_and_not_too_often() {
        let list = [c(1, 100, 9000), c(2, 900, 9000), c(3, 20, 9000)];
        assert_eq!(relieve(11, 10, LONG, &list), Some(2));
        assert_eq!(relieve(10, 10, LONG, &list), None);
        assert_eq!(relieve(11, 0, LONG, &list), None, "порог выключен");
        assert_eq!(relieve(11, 10, Duration::from_secs(5), &list), None);
        assert_eq!(relieve(11, 10, LONG, &[c(3, 20, 9000)]), None, "недавно открывали");
    }

    #[test]
    fn woken_tab_is_not_sent_back_to_sleep_at_once() {
        assert_eq!(relieve(99, 10, LONG, &[c(1, 200, 200)]), None);
        assert_eq!(relieve(99, 10, LONG, &[c(1, 200, 200), c(2, 70, 400)]), Some(2));
    }

    #[test]
    fn exceptions_cover_subdomains_but_not_lookalikes() {
        let list = ["www.mail.ru".to_string(), "discord.com".into(), " ".into()];
        for (h, want) in [("mail.ru", true), ("e.mail.ru", true), ("www.discord.com", true), ("notdiscord.com", false), ("discord.com.evil", false), ("", false)] {
            assert_eq!(exempt(h, &list), want, "{h}");
        }
    }
}
