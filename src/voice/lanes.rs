//! Очередь к локальной модели перевода. Видео и эфир идут первыми, чат ждёт и не занимает последнее место.
use std::sync::{Condvar, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rank {
    /// Видео и эфир: опоздавший перевод никому не нужен.
    Video = 0,
    /// Страница, выделенное, чтение вслух.
    Page = 1,
    Chat = 2,
}

/// Чья это работа и нужна ли она ещё.
pub struct Job<'a> {
    pub rank: Rank,
    pub gone: &'a (dyn Fn() -> bool + Sync),
}

impl Job<'static> {
    pub const PLAIN: Self = Job { rank: Rank::Page, gone: &|| false };
}

pub const GONE: &str = "перевод больше не нужен";

#[derive(Default)]
struct State {
    used: usize,
    chat: usize,
    waiting: [usize; 3],
}

#[derive(Default)]
pub struct Lanes {
    state: Mutex<State>,
    wake: Condvar,
}

pub struct Turn<'a>(&'a Lanes, Rank);

impl Lanes {
    /// Ждёт места. Ошибка, если за это время работа стала не нужна.
    pub fn enter(&self, places: usize, job: &Job) -> Result<Turn<'_>, String> {
        let r = job.rank as usize;
        let mut s = self.state.lock().unwrap();
        s.waiting[r] += 1;
        loop {
            if (job.gone)() {
                s.waiting[r] -= 1;
                self.wake.notify_all();
                return Err(GONE.into());
            }
            let first = s.waiting[..r].iter().all(|n| *n == 0);
            // Чат оставляет одно место свободным, если их хотя бы два.
            let room = s.used < places && (job.rank != Rank::Chat || s.chat < places.saturating_sub(1).max(1));
            if first && room {
                s.waiting[r] -= 1;
                s.used += 1;
                s.chat += (job.rank == Rank::Chat) as usize;
                return Ok(Turn(self, job.rank));
            }
            s = self.wake.wait_timeout(s, Duration::from_millis(100)).unwrap().0;
        }
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut s = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
        s.used -= 1;
        s.chat -= (self.1 == Rank::Chat) as usize;
        self.0.wake.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{mpsc, Arc};

    const NEVER: &(dyn Fn() -> bool + Sync) = &|| false;

    #[test]
    fn video_goes_before_a_crowd_of_chat() {
        let l = Arc::new(Lanes::default());
        let busy = l.enter(1, &Job { rank: Rank::Chat, gone: NEVER }).unwrap();
        let (tx, rx) = mpsc::channel();
        let mut all = vec![];
        for rank in [Rank::Chat, Rank::Chat, Rank::Page, Rank::Video] {
            let (l, tx) = (l.clone(), tx.clone());
            all.push(std::thread::spawn(move || {
                let _t = l.enter(1, &Job { rank, gone: NEVER }).unwrap();
                tx.send(rank).unwrap();
                std::thread::sleep(Duration::from_millis(5));
            }));
            std::thread::sleep(Duration::from_millis(30));
        }
        drop(busy);
        all.into_iter().for_each(|t| t.join().unwrap());
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [Rank::Video, Rank::Page, Rank::Chat, Rank::Chat]);
    }

    #[test]
    fn chat_never_takes_the_last_place() {
        let l = Lanes::default();
        let _one = l.enter(2, &Job { rank: Rank::Chat, gone: NEVER }).unwrap();
        let t = std::time::Instant::now();
        let late = move || t.elapsed() > Duration::from_millis(150);
        assert!(l.enter(2, &Job { rank: Rank::Chat, gone: &late }).is_err());
        assert!(l.enter(2, &Job { rank: Rank::Video, gone: NEVER }).is_ok());
    }

    #[test]
    fn unneeded_work_leaves_the_queue() {
        let l = Arc::new(Lanes::default());
        let hold = l.enter(1, &Job { rank: Rank::Video, gone: NEVER }).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let (l2, s2) = (l.clone(), stop.clone());
        let t = std::thread::spawn(move || l2.enter(1, &Job { rank: Rank::Video, gone: &|| s2.load(Ordering::SeqCst) }).map(|_| ()));
        std::thread::sleep(Duration::from_millis(30));
        stop.store(true, Ordering::SeqCst);
        assert_eq!(t.join().unwrap(), Err(GONE.to_string()));
        drop(hold);
        assert!(l.enter(1, &Job { rank: Rank::Chat, gone: NEVER }).is_ok(), "ушедший не держит остальных");
    }
}
