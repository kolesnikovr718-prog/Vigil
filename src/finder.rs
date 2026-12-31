//! Поиск по тексту прочитанных страниц. Всё лежит в одном файле на этом компьютере и никуда не уходит.
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

const FILE: &str = "pages.db";
/// Сколько страниц помним и сколько текста берём с каждой.
const PAGES: i64 = 3000;
pub const LETTERS: usize = 20_000;

#[derive(Clone)]
pub struct Finder {
    file: PathBuf,
    base: Arc<Mutex<Option<Connection>>>,
}

impl Finder {
    pub fn new(dir: &Path) -> Self {
        Self { file: dir.join(FILE), base: Arc::default() }
    }

    /// `make` — создать файл, если его нет: пустой поиск следов оставлять не должен.
    fn with<T>(&self, make: bool, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Option<T> {
        let mut b = self.base.lock().unwrap_or_else(|e| e.into_inner());
        if b.is_none() {
            if !make && !self.file.exists() {
                return None;
            }
            let c = open(&self.file).or_else(|_| {
                // Повреждённый указатель восстановить нельзя, но и терять в нём нечего.
                let _ = std::fs::remove_file(&self.file);
                open(&self.file)
            });
            *b = c.ok();
        }
        f(b.as_ref()?).ok()
    }

    pub fn put(&self, url: &str, title: &str, text: &str, time: i64) {
        let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LETTERS).collect();
        if text.chars().count() < 80 {
            return;
        }
        self.with(true, |c| {
            c.execute("DELETE FROM pages WHERE url = ?1", [url])?;
            c.execute("INSERT INTO pages(title, body, url, time) VALUES(?1, ?2, ?3, ?4)", params![title, text, url, time])?;
            c.execute("DELETE FROM pages WHERE rowid IN (SELECT rowid FROM pages ORDER BY rowid DESC LIMIT -1 OFFSET ?1)", [PAGES])
        });
    }

    pub fn forget(&self, url: &str) {
        self.with(false, |c| c.execute("DELETE FROM pages WHERE url = ?1", [url]));
    }

    pub fn clear(&self) {
        *self.base.lock().unwrap_or_else(|e| e.into_inner()) = None;
        for end in ["", "-journal", "-wal", "-shm"] {
            let _ = std::fs::remove_file(self.file.with_file_name(format!("{FILE}{end}")));
        }
    }

    /// Страницы, где есть все слова. Найденное в отрывке стоит между \u{1} и \u{2}.
    pub fn find(&self, words: &str) -> Vec<Value> {
        let q = query(words);
        if q.is_empty() {
            return vec![];
        }
        self.with(false, |c| {
            let mut s = c.prepare("SELECT url, title, time, snippet(pages, 1, char(1), char(2), '…', 24) FROM pages WHERE pages MATCH ?1 ORDER BY bm25(pages, 6.0, 1.0) LIMIT 40")?;
            let rows = s.query_map([q], |r| Ok(json!({"url": r.get::<_, String>(0)?, "title": r.get::<_, String>(1)?, "time": r.get::<_, i64>(2)?, "piece": r.get::<_, String>(3)?})))?;
            rows.collect()
        })
        .unwrap_or_default()
    }
}

fn open(p: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open(p)?;
    // Удалённое затирается, а не остаётся в файле.
    c.execute_batch(
        "PRAGMA secure_delete=ON; PRAGMA synchronous=NORMAL;
         CREATE VIRTUAL TABLE IF NOT EXISTS pages USING fts5(title, body, url UNINDEXED, time UNINDEXED, tokenize='unicode61 remove_diacritics 2');
         INSERT INTO pages(pages, rank) VALUES('secure-delete', 1);",
    )?;
    Ok(c)
}

/// Слова человека в запрос. Окончание отбрасывается: «патча» находит «патч» и «патчи».
fn query(s: &str) -> String {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(8)
        .map(|w| {
            let n = w.chars().count();
            let cut = if w.chars().any(|c| ('а'..='я').contains(&c.to_ascii_lowercase()) || c.is_alphabetic() && !c.is_ascii()) && n > 4 { if n > 6 { 2 } else { 1 } } else { 0 };
            format!("\"{}\"*", w.chars().take(n - cut).collect::<String>())
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_words_from_the_page_and_forgets_on_request() {
        let dir = std::env::temp_dir().join(format!("vigil-find-{}", crate::random_u64()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = Finder::new(&dir);
        assert!(f.find("слово").is_empty() && !dir.join(FILE).exists(), "поиск не создаёт файл");
        let filler = "обычный текст страницы ".repeat(6);
        f.put("https://a.ru/1", "Гайд", &format!("{filler} Крутите дымы на мираже через окно {filler}"), 1);
        f.put("https://a.ru/2", "Patch notes", &format!("{filler} Berserker's Call cooldown reduced {filler}"), 2);
        f.put("https://a.ru/3", "Пусто", "коротко", 3);
        let urls = |q: &str| f.find(q).iter().map(|v| v["url"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!(urls("дым на Мираже"), ["https://a.ru/1"]);
        assert_eq!(urls("berserk COOLDOWN"), ["https://a.ru/2"]);
        assert!(f.find("cooldown")[0]["piece"].as_str().unwrap().contains("\u{1}cooldown\u{2}"));
        // Знаки языка запросов остаются обычным текстом.
        for q in ["\"", "a OR", "NEAR(", "title:x", "*", "- -", "дым\" OR \"1"] {
            f.find(q);
        }
        f.put("https://a.ru/1", "Гайд", &format!("{filler} другое содержание"), 4);
        assert!(urls("мираже").is_empty(), "прежний текст страницы заменён");
        f.forget("https://a.ru/2");
        assert!(urls("cooldown").is_empty());
        f.clear();
        assert!(!dir.join(FILE).exists() && f.find("содержание").is_empty());
    }
}
