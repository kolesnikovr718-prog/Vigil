//! Настройки пользователя. Хранятся в `%APPDATA%\Vigil\settings.json`.
use crate::marks::Mark;
use crate::screens::Place;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Каким изданием настроек записан файл. До 0.6.0 такого поля не было.
    #[serde(default = "none")]
    pub version: u32,
    pub theme: Theme,
    pub voice: Voice,
    pub news: News,
    pub perf: Perf,
    pub general: General,
    pub stage: Stage,
}

const VERSION: u32 = 17;

fn none() -> u32 {
    0
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            theme: Theme::default(),
            voice: Voice::default(),
            news: News::default(),
            perf: Perf::default(),
            general: General::default(),
            stage: Stage::default(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Theme {
    /// sobor | messa | sklep | voron | vitrazh | izvestnyak
    pub preset: String,
    /// Свои цвета поверх темы: bg, surface, text, accent, glass.
    pub colors: BTreeMap<String, String>,
    /// alegreya | ruslan | cormorant | oldstandard
    pub heading_font: String,
    pub font_size: u8,
    /// Размер панелей браузера в процентах; 0 — по размеру экрана.
    pub scale: u16,
    /// cut (скос) | square | round
    pub corners: String,
    pub compact: bool,
    /// Плавные переходы вкладок, панели и страниц.
    pub motion: bool,
    /// В полном экране панели прячутся за край и выезжают под курсором.
    pub immerse: bool,
    /// Витраж, который собирается, пока открывается окно.
    pub splash: bool,
    /// Панели принимают цвета игры, страница которой открыта.
    pub game_tint: bool,
    /// Тихие звуки кнопок, вкладок и уведомлений.
    pub sounds: bool,
    /// Их громкость, в процентах.
    pub sound_level: u8,
    /// top | bottom | left
    pub tabs: String,
    /// Боковая панель закреплена: стоит всегда и отодвигает страницу. Иначе она выезжает у левого края.
    pub side: bool,
    /// Выезжать, когда курсор у левого края окна.
    pub side_peek: bool,
    /// С названиями, а не только со значками.
    pub side_wide: bool,
    /// Ширина панели с названиями: её меняют, потянув за край.
    pub side_size: u16,
    /// На какой высоте ручка панели, в процентах.
    pub side_grip: u8,
    pub background_dim: u8,
    /// Порядок блоков домашней страницы; отсутствующие скрыты.
    pub home_blocks: Vec<String>,
    pub custom_css: String,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            preset: "sobor".into(),
            colors: BTreeMap::new(),
            heading_font: "alegreya".into(),
            font_size: 16,
            scale: 0,
            corners: "round".into(),
            compact: false,
            motion: true,
            immerse: true,
            splash: true,
            game_tint: true,
            sounds: false,
            sound_level: 40,
            tabs: "top".into(),
            side: false,
            side_peek: true,
            side_wide: true,
            side_size: 224,
            side_grip: 50,
            background_dim: 60,
            home_blocks: ["search", "today", "bookmarks", "games", "recent", "news"].map(String::from).to_vec(),
            custom_css: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Where {
    Local,
    Cloud,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Voice {
    pub target: String,
    /// "auto" или код языка.
    pub source: String,
    pub stt: Where,
    pub mt: Where,
    pub tts: Where,
    /// Качество локального распознавания: fast | balanced | best
    pub stt_quality: String,
    /// Модель локального перевода: fast | balanced | best
    pub mt_quality: String,
    pub use_gpu: bool,
    /// eco | balanced | fast: сколько сил компьютера отдать локальному переводу.
    pub preset: String,
    /// Через сколько минут простоя выгружать модели; 0 — не выгружать.
    pub idle_minutes: u32,
    pub cloud_url: String,
    pub cloud_stt_model: String,
    pub cloud_mt_model: String,
    pub cloud_tts_model: String,
    pub cloud_tts_voice: String,
    /// Выбранный голос Windows для каждого языка.
    pub voices: BTreeMap<String, String>,
    pub speak: bool,
    /// Разным людям в видео разные голоса перевода.
    pub speakers: bool,
    /// Субтитры поверх видео: off | text (только перевод) | both (оригинал и перевод)
    pub captions: String,
    pub rate: f32,
    pub volume: f32,
    /// Громкость оригинала, пока идёт перевод: доля от громкости в плеере (0..1).
    pub original: f32,
    /// Во сколько раз оригинал ещё тише, пока звучит голос перевода (0..1).
    pub duck: f32,
    pub glossary: Vec<(String, String)>,
    /// auto | off | код игры
    pub game: String,
    /// На что человек согласился: какому серверу и какие данные можно отправлять.
    pub cloud_consent: Consent,
    /// Разрешить облаку общий звук всех вкладок и его расшифровку.
    pub cloud_shared_audio: bool,
    /// Человек уже видел, что перевод на слух слышит все вкладки.
    pub shared_known: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Consent {
    pub host: String,
    /// audio | text | speech | patch | chat
    pub kinds: Vec<String>,
}

impl Default for Voice {
    fn default() -> Self {
        Self {
            target: "ru".into(),
            source: "auto".into(),
            stt: Where::Local,
            mt: Where::Local,
            tts: Where::Local,
            stt_quality: "balanced".into(),
            mt_quality: "fast".into(),
            use_gpu: true,
            preset: "balanced".into(),
            idle_minutes: 3,
            cloud_url: "https://api.openai.com/v1".into(),
            cloud_stt_model: String::new(),
            cloud_mt_model: String::new(),
            cloud_tts_model: String::new(),
            cloud_tts_voice: "onyx".into(),
            voices: BTreeMap::new(),
            speak: true,
            speakers: true,
            captions: "text".into(),
            rate: 1.15,
            volume: 1.0,
            original: 1.0,
            duck: 0.25,
            glossary: vec![],
            game: "auto".into(),
            cloud_consent: Consent::default(),
            cloud_shared_audio: false,
            shared_known: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Feed {
    pub name: String,
    pub url: String,
    pub on: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct News {
    pub feeds: Vec<Feed>,
    pub games: Vec<Title>,
    pub notify_patches: bool,
    pub wishes: Vec<Wish>,
    /// Страна магазина Steam: от неё зависит цена.
    pub country: String,
    /// Каналы Twitch, о начале эфира которых сообщать.
    pub streamers: Vec<String>,
}

/// Игра в разделе «Игры». Её `id` свой и не меняется, даже если сменить AppID или источник патчей.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Title {
    pub id: String,
    pub name: String,
    /// Номер игры в Steam: для ссылок и библиотеки.
    pub steam: Option<u32>,
    /// Откуда брать патчи: `steam:<AppID>`, `feed:<адрес ленты>` или пусто.
    pub source: String,
    pub pin: bool,
    /// Следить за патчами и за новостями.
    pub patches: bool,
    pub news: bool,
    /// Игровой профиль, связанный с игрой.
    pub profile: String,
    pub interests: Vec<Interest>,
}

impl Default for Title {
    fn default() -> Self {
        Self {
            id: String::new(), name: String::new(), steam: None, source: String::new(), pin: false, patches: true, news: false,
            profile: String::new(), interests: vec![],
        }
    }
}

/// За чем человек следит в патчах игры.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct Interest {
    /// hero | class | weapon | item | mode | term
    pub kind: String,
    pub name: String,
    /// Другие написания, которые добавил человек.
    pub also: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Wish {
    pub id: u32,
    pub name: String,
    /// Сообщить при цене не выше этой; 0 — при любой скидке.
    #[serde(default)]
    pub below: u32,
}

/// Игровой профиль. Хранит только свои отличия: обычные настройки при переключении не меняются.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// Полный путь к игре для автоматического включения; пусто — только вручную.
    pub path: String,
    /// Имя файла из прежних версий: совпадает с игрой, открытой на весь экран.
    pub exe: String,
    /// freeze | unload | keep
    pub tabs: String,
    /// Заглушить все вкладки.
    pub mute: bool,
    /// Освободить видеопамять от моделей перевода.
    pub stop_ai: bool,
    /// Через сколько минут выгружать вкладки; None — как обычно, 0 — никогда.
    pub sleep_minutes: Option<u32>,
    /// Отложить фоновые дела Vigil: ленты, патчи, скидки, уведомления.
    pub pause: bool,
    /// Режим локального перевода; пусто — как обычно.
    pub preset: String,
    /// Свой оверлей профиля; None — общий.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlay: Option<Overlay>,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            id: String::new(), name: String::new(), path: String::new(), exe: String::new(), tabs: "freeze".into(), mute: false,
            stop_ai: true, sleep_minutes: None, pause: true, preset: String::new(), overlay: None,
        }
    }
}

/// Оверлей поверх игры и окно второго монитора.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stage {
    /// Сочетания для всей Windows; пусто — не занимать.
    pub key_show: String,
    pub key_touch: String,
    pub overlay: Overlay,
    pub second: Second,
}

impl Default for Stage {
    fn default() -> Self {
        Self { key_show: "Ctrl+Shift+F9".into(), key_touch: "Ctrl+Shift+F10".into(), overlay: Overlay::default(), second: Second::default() }
    }
}

/// Что показывать в панели. Адреса из приватных вкладок сюда не попадают.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Source {
    /// video | chat | guide
    pub kind: String,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Overlay {
    pub place: Place,
    /// Непрозрачность в процентах.
    pub opacity: u8,
    /// Не останавливать видео, пока оверлей скрыт.
    pub keep_sound: bool,
    pub source: Source,
    /// Показывать вместе с привязанной игрой. Действует только в профиле.
    pub auto: bool,
}

impl Default for Overlay {
    fn default() -> Self {
        Self { place: Place::default(), opacity: 90, keep_sound: false, source: Source::default(), auto: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Second {
    pub place: Place,
    pub full: bool,
    pub keep_sound: bool,
    /// Стрим, чат, гайд.
    pub show: [bool; 3],
    pub side: f64,
    pub split: f64,
    /// Что было открыто в панелях прошлый раз.
    pub last: [String; 3],
}

impl Default for Second {
    fn default() -> Self {
        Self { place: Place::default(), full: false, keep_sound: false, show: [true, true, true], side: 0.66, split: 0.55, last: Default::default() }
    }
}

impl Default for News {
    fn default() -> Self {
        let f = |name: &str, url: &str| Feed { name: name.into(), url: url.into(), on: true };
        // Идентификаторы постоянные: пока файла настроек нет, список собирается заново при каждом запуске.
        let g = |id: &str, app: u32, name: &str| Title { id: id.into(), name: name.into(), steam: Some(app), source: format!("steam:{app}"), ..Title::default() };
        Self {
            feeds: vec![
                f("StopGame", "https://rss.stopgame.ru/rss_news.xml"),
                f("PlayGround", "https://www.playground.ru/rss/news.xml"),
                f("PC Gamer", "https://www.pcgamer.com/rss/"),
            ],
            games: vec![
                g("cs2", 730, "Counter-Strike 2"),
                g("dota2", 570, "Dota 2"),
                g("apex", 1172470, "Apex Legends"),
                g("poe2", 2694490, "Path of Exile 2"),
            ],
            notify_patches: true,
            wishes: vec![],
            country: "ru".into(),
            streamers: vec![],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Perf {
    /// Через сколько минут выгружать неактивную вкладку из памяти (0 = никогда).
    pub sleep_minutes: u32,
    /// Замораживать фоновые вкладки, когда запущена полноэкранная игра.
    pub game_mode: bool,
    /// Когда ограничивать скорость загрузок: off | game | always, и до скольких КБ/с.
    pub load_when: String,
    pub load_limit: u32,
    /// Пропускать рекламные вставки в роликах YouTube, а с ними саморекламу и просьбы подписаться.
    pub sponsor: bool,
    pub sponsor_more: bool,
    /// Держать новую вкладку готовой, чтобы она открывалась мгновенно.
    pub instant_tab: bool,
    /// off | balanced | strict: встроенная защита WebView2 от слежки.
    pub tracking: String,
    pub adblock: bool,
    /// Сайты без блокировки рекламы.
    pub adblock_off: Vec<String>,
    pub filters: String,
    /// Готовить соединение, когда курсор задержался на ссылке.
    pub preload: bool,
    /// Понижать качество видео в скрытых вкладках.
    pub low_quality: bool,
    /// Сайты, вкладки которых не засыпают.
    pub never_sleep: Vec<String>,
    /// Включать профили самому, когда запущена их игра.
    pub auto_profiles: bool,
    /// Порог памяти браузера в мегабайтах, после которого засыпают лишние вкладки; 0 — без порога.
    pub memory_limit: u32,
    pub profiles: Vec<Profile>,
}

impl Default for Perf {
    fn default() -> Self {
        Self { sleep_minutes: 20, game_mode: true, load_when: "game".into(), load_limit: 2048, sponsor: true, sponsor_more: false, instant_tab: true, tracking: "strict".into(), adblock: true, adblock_off: vec![],
            filters: String::new(), preload: true, low_quality: false, never_sleep: vec![], auto_profiles: false, memory_limit: 0, profiles: vec![] }
    }
}

/// Закладка с папкой, записанной названиями: так они приходят из других браузеров и прежних версий.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Link {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub url: String,
    /// Папка от верхней к вложенной; пусто — без папки.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folder: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Visit {
    pub title: String,
    pub url: String,
    pub time: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// google | yandex | duckduckgo | bing
    pub search: String,
    pub restore: bool,
    pub bookmarks: Vec<Mark>,
    /// Сайты, закреплённые на домашней странице. Пока человек их не трогал, там стоят первые закладки.
    pub tiles: Option<Vec<Tile>>,
    /// Растёт с каждым обменом. По нему видно, что файл настроек восстановлен из старой копии.
    pub sync_rev: u64,
    /// Предлагать сохранять пароли.
    pub passwords: bool,
    /// Масштаб отдельных сайтов.
    pub zoom: BTreeMap<String, f64>,
    /// Что человек разрешил и запретил сайтам: адрес сайта, вид, ответ.
    pub sites: BTreeMap<String, BTreeMap<String, bool>>,
    pub wipe: Wipe,
    /// Запоминать текст открытых страниц для поиска по истории.
    pub page_text: bool,
    /// Самому искать и ставить новые версии Vigil.
    pub updates: bool,
    pub doh: Doh,
    /// Крестик прячет окно в трей, а не закрывает браузер.
    pub tray: bool,
    /// Человек уже видел, что окно прячется в трей.
    pub tray_known: bool,
    /// auto | ru | en
    pub lang: String,
}

/// Плитка домашней страницы.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tile {
    pub title: String,
    pub url: String,
}

/// Сколько сайтов помещается на домашней странице.
pub const TILES: usize = 32;

impl General {
    /// Плитки, которые человек видит сейчас.
    pub fn tiles(&self) -> Vec<Tile> {
        self.tiles.clone().unwrap_or_else(|| self.bookmarks.iter().filter(|b| !b.is_folder()).take(16).map(|b| Tile { title: b.title.clone(), url: b.url.clone() }).collect())
    }
}

/// Список плиток, присланный страницей: только сайты, без повторов и пустых названий.
fn tidy(list: Vec<Tile>) -> Result<Vec<Tile>, String> {
    let mut out: Vec<Tile> = vec![];
    for t in list {
        let u = t.url.trim();
        if !(u.starts_with("https://") || u.starts_with("http://")) || u.len() > 4000 || u.split_once("://").is_none_or(|x| x.1.starts_with('/') || x.1.is_empty()) {
            return Err("нужен адрес сайта, например twitch.tv".into());
        }
        if out.iter().any(|o| o.url == u) {
            return Err("этот сайт уже закреплён".into());
        }
        let name: String = t.title.trim().chars().take(100).collect();
        out.push(Tile { title: if name.is_empty() { crate::shield::host(u).trim_start_matches("www.").to_string() } else { name }, url: u.into() });
    }
    if out.len() > TILES {
        return Err(format!("на главной помещается до {TILES} сайтов"));
    }
    Ok(out)
}

/// Что стирать при каждом закрытии.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wipe {
    pub history: bool,
    pub cookies: bool,
    pub cache: bool,
}

/// Зашифрованный DNS.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Doh {
    /// off (как в Windows) | automatic (если сервер ответит) | secure (только он)
    pub mode: String,
    pub url: String,
}

impl Default for Doh {
    fn default() -> Self {
        Self { mode: "off".into(), url: "https://cloudflare-dns.com/dns-query".into() }
    }
}

impl Default for General {
    fn default() -> Self {
        // Номера постоянные: на двух новых компьютерах это одни и те же закладки.
        let l = |n: u8, title: &str, url: &str| Mark { id: format!("start-{n}"), title: title.into(), url: url.into(), pos: format!("V{n}"), parent: String::new() };
        Self {
            sync_rev: 0,
            search: "google".into(),
            restore: true,
            passwords: true,
            zoom: BTreeMap::new(),
            sites: BTreeMap::new(),
            wipe: Wipe::default(),
            // В тексте открытой почты и переписки бывает личное: запоминаем его только по просьбе.
            page_text: false,
            updates: true,
            doh: Doh::default(),
            tray: false,
            tray_known: false,
            lang: "auto".into(),
            tiles: None,
            bookmarks: vec![
                l(1, "Twitch", "https://www.twitch.tv/"),
                l(2, "YouTube", "https://www.youtube.com/"),
                l(3, "Steam", "https://store.steampowered.com/"),
                l(4, "SteamDB", "https://steamdb.info/"),
                l(5, "ProtonDB", "https://www.protondb.com/"),
            ],
        }
    }
}

pub fn data_dir() -> PathBuf {
    if let Some(p) = std::env::var_os("VIGIL_DATA") {
        return p.into();
    }
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("HOME").map(|h| Path::new(&h).join(if cfg!(target_os = "macos") { "Library/Application Support" } else { ".config" }))
    };
    base.unwrap_or_else(|| ".".into()).join("Vigil")
}

/// Запись через временный файл: сбой посреди записи не портит старые данные.
pub fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("tmp");
    let write = || {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data)?;
        // Без этого после обрыва питания на месте файла могли бы оказаться нули.
        f.sync_all()?;
        drop(f);
        let mut tries = 0;
        loop {
            match std::fs::rename(&tmp, path) {
                // Антивирус может на миг придержать прежний файл.
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied && tries < 6 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(40));
                }
                r => return r,
            }
        }
    };
    write().inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

impl Settings {
    #[cfg(test)]
    pub fn load(dir: &Path) -> Self {
        Self::open(dir).0
    }

    /// Настройки и то, что о них нужно сказать человеку. Перед переделкой прежний файл копируется в `backup`.
    pub fn open(dir: &Path) -> (Self, Option<String>) {
        let version = std::fs::read(dir.join("settings.json")).ok().and_then(|r| serde_json::from_slice::<serde_json::Value>(&r).ok()).map(|v| v["version"].as_u64().unwrap_or(0) as u32);
        if let Some(v) = version.filter(|v| *v != VERSION) {
            crate::store::keep_version(dir, "settings.json", v);
        }
        let (s, note) = crate::store::load(dir, "settings.json", "Настройки и закладки", Self::upgrade);
        (s.unwrap_or_default(), note)
    }

    /// Переносит настройки прежних версий, меняя только то, что в них больше не действует.
    fn upgrade(mut s: serde_json::Value) -> serde_json::Value {
        use serde_json::json;
        let version = s["version"].as_u64().unwrap_or(0);
        if !s.is_object() {
            return s;
        }
        if version < 6 {
            // Раньше это включалось само и при сворачивании окна дёргало видео.
            if s["perf"].is_object() {
                s["perf"]["low_quality"] = json!(false);
            }
            if s["theme"]["corners"] == "lancet" {
                s["theme"]["corners"] = json!("cut");
            }
        }
        if version < 7 && s["voice"].is_object() {
            // Два переключателя стали одним выбором. Громкости остаются прежними.
            let v = &s["voice"];
            let mode = match (v["subtitles"] == false, v["show_original"] == true) {
                (true, _) => "off",
                (_, true) => "both",
                _ => "text",
            };
            s["voice"]["captions"] = json!(mode);
        }
        if version < 8 {
            if let Some(list) = s.pointer_mut("/perf/profiles").and_then(|p| p.as_array_mut()) {
                for (i, p) in list.iter_mut().enumerate().filter(|(_, p)| p["id"].is_null()) {
                    let exe = p["exe"].as_str().unwrap_or_default().to_string();
                    p["id"] = json!(format!("p{i}"));
                    p["name"] = json!(exe.strip_suffix(".exe").unwrap_or(&exe));
                }
                // Кто уже настроил правила для игр, у того они продолжают включаться сами.
                if !list.is_empty() && s["perf"]["game_mode"] != false {
                    s["perf"]["auto_profiles"] = json!(true);
                }
            }
        }
        // Список отслеживаемых игр стал разделом «Игры»: номер Steam теперь отдельно от своего идентификатора.
        if let Some(list) = s.pointer_mut("/news/games").and_then(|p| p.as_array_mut()) {
            for g in list.iter_mut().filter(|g| g["id"].is_number()) {
                let (app, name) = (g["id"].clone(), g["name"].clone());
                // Идентификатор одинаков при каждом чтении старого файла, пока новый ещё не записан.
                *g = json!({"id": format!("g{app}"), "name": name, "steam": app, "source": format!("steam:{app}")});
            }
        }
        // Закладки стали деревом. По полю, а не по версии: файл могла переписать и прежняя версия.
        if let Some(list) = s.pointer_mut("/general/bookmarks").filter(|l| l.as_array().is_some_and(|l| l.iter().any(|b| b["id"].is_null()))) {
            let (mut marks, mut old) = (vec![], vec![]);
            for b in list.as_array().into_iter().flatten() {
                match serde_json::from_value::<Mark>(b.clone()) {
                    Ok(m) if !m.id.is_empty() => marks.push(m),
                    _ => old.extend(serde_json::from_value::<Link>(b.clone()).ok().filter(|l| !l.url.is_empty())),
                }
            }
            crate::marks::append(&mut marks, old, crate::marks::steady());
            *list = json!(marks);
        }
        if version < 13 && s["general"].is_object() && s["general"]["lang"].is_null() {
            // До этой версии Vigil был только на русском: после обновления язык сам не меняется.
            s["general"]["lang"] = json!("ru");
        }
        if version < 14 && s["theme"].is_object() {
            // Панель закрепов теперь выезжает сама, а на домашней странице первыми стоят игры.
            s["theme"]["side"] = json!(false);
            if s["theme"]["home_blocks"] == json!(["search", "bookmarks", "news", "patches"]) {
                s["theme"]["home_blocks"] = json!(["search", "bookmarks", "games", "news"]);
            }
        }
        if version < 15 && s["theme"].is_object() {
            // Окошки и карточки уже скруглены, теперь так же выглядят поля и кнопки. Прямые углы человек выбирал сам.
            if s["theme"]["corners"] == "cut" {
                s["theme"]["corners"] = json!("round");
            }
            if let Some(b) = s.pointer_mut("/theme/home_blocks").and_then(|b| b.as_array_mut()).filter(|b| b.contains(&json!("games")) && !b.contains(&json!("recent"))) {
                let at = b.iter().position(|x| x == "games").map_or(b.len(), |i| i + 1);
                b.insert(at, json!("recent"));
            }
        }
        if version < 16 && s["theme"].is_object() {
            // Сводка дня встаёт под поиском. Кто поиск убрал, собирал страницу сам.
            if let Some(b) = s.pointer_mut("/theme/home_blocks").and_then(|b| b.as_array_mut()).filter(|b| b.contains(&json!("search")) && !b.contains(&json!("today"))) {
                let at = b.iter().position(|x| x == "search").map_or(0, |i| i + 1);
                b.insert(at, json!("today"));
            }
        }
        // Файл более новой версии остаётся со своим номером: иначе её переносы не сработали бы при возвращении.
        if version < 17 && s["general"].is_object() {
            // Раньше текст страниц запоминался без спроса. Накопленное Vigil сотрёт при запуске.
            s["general"]["page_text"] = json!(false);
        }
        if version < VERSION as u64 {
            s["version"] = json!(VERSION);
        }
        s
    }

    #[cfg(test)]
    pub fn save(&self, dir: &Path) -> io::Result<()> {
        write_atomic(&dir.join("settings.json"), &serde_json::to_vec_pretty(self)?)
    }

    /// Меняет одно поле по пути вида `theme.preset`. Неверный тип отклоняется целиком.
    pub fn set(&mut self, path: &str, value: serde_json::Value) -> Result<(), String> {
        let mut root = serde_json::to_value(&*self).map_err(|e| e.to_string())?;
        let mut cur = &mut root;
        for key in path.split('.') {
            cur = cur.get_mut(key).ok_or_else(|| format!("нет настройки {path}"))?;
        }
        if path == "general.bookmarks" || path == "general.sync_rev" {
            return Err("закладки меняются своими командами".into());
        }
        if path == "general.doh.url" && !value.as_str().is_some_and(crate::care::dns_ok) {
            return Err("нужен адрес сервера вида https://dns.example/dns-query".into());
        }
        *cur = value;
        let mut new: Self = serde_json::from_value(root).map_err(|e| format!("{path}: {e}"))?;
        if path == "general.tiles" {
            new.general.tiles = new.general.tiles.map(tidy).transpose()?;
        }
        *self = new;
        Ok(())
    }
}

/// API-ключ шифруется средствами Windows (DPAPI): прочитать его может только этот пользователь.
pub mod secret {
    use super::*;

    fn path(dir: &Path) -> PathBuf {
        dir.join("cloud.key")
    }

    pub fn save(dir: &Path, key: &str) -> io::Result<()> {
        save_to(&path(dir), key)
    }

    pub fn save_to(path: &Path, key: &str) -> io::Result<()> {
        if key.is_empty() {
            forget(path);
            return match std::fs::remove_file(path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        let sealed = seal(key.as_bytes())?;
        forget(path);
        write_atomic(path, &sealed)?;
        #[cfg(unix)]
        std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        Ok(())
    }

    /// None — ключа нет. Ошибка — ключ есть, но расшифровать его нельзя, например после переноса на другой компьютер.
    pub fn load(dir: &Path) -> Result<Option<String>, String> {
        const BAD: &str = "сохранённый API-ключ не расшифровался: он привязан к учётной записи Windows. Введите ключ заново в «Настройки → Переводчик»";
        load_from(&path(dir)).map_err(|e| if e.is_empty() { BAD.into() } else { e })
    }

    /// Пустая ошибка: файл есть, но не расшифровался.
    pub fn load_from(path: &Path) -> Result<Option<String>, String> {
        let raw = match std::fs::read(path) {
            Ok(r) => r,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(_) => return Err("файл с API-ключом не читается".into()),
        };
        let k = open(&raw).ok().and_then(|k| String::from_utf8(k).ok()).filter(|k| !k.is_empty());
        k.map(Some).ok_or_else(String::new)
    }

    #[cfg(windows)]
    fn dpapi(data: &[u8], protect: bool) -> io::Result<Vec<u8>> {
        use windows::Win32::Foundation::{LocalFree, HLOCAL};
        use windows::Win32::Security::Cryptography::*;
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: input живёт дольше вызова; out выделяет Windows, освобождаем сами.
        unsafe {
            if protect {
                CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            } else {
                CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            }
            .map_err(io::Error::other)?;
            let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(Some(HLOCAL(out.pbData as *mut _)));
            Ok(v)
        }
    }
    #[cfg(windows)]
    fn seal(d: &[u8]) -> io::Result<Vec<u8>> {
        dpapi(d, true)
    }
    #[cfg(windows)]
    fn open(d: &[u8]) -> io::Result<Vec<u8>> {
        dpapi(d, false)
    }
    // Сам ключ лежит в «Связке ключей», а в файле только номер записи. Тесты чужую связку не трогают.
    #[cfg(all(target_os = "macos", not(test)))]
    const CHAIN: &str = "Vigil";
    #[cfg(all(target_os = "macos", not(test)))]
    fn seal(d: &[u8]) -> io::Result<Vec<u8>> {
        let id = format!("{:016x}", crate::random_u64());
        security_framework::passwords::set_generic_password(CHAIN, &id, d).map_err(io::Error::other)?;
        Ok(format!("keychain:{id}").into_bytes())
    }
    #[cfg(all(target_os = "macos", not(test)))]
    fn open(d: &[u8]) -> io::Result<Vec<u8>> {
        match d.strip_prefix(b"keychain:") {
            Some(id) => security_framework::passwords::get_generic_password(CHAIN, &String::from_utf8_lossy(id)).map_err(io::Error::other),
            None => Ok(d.to_vec()), // ключ, записанный прежней сборкой
        }
    }
    /// Запись, на которую больше никто не ссылается, из связки убирается.
    #[cfg(all(target_os = "macos", not(test)))]
    fn forget(path: &Path) {
        if let Some(id) = std::fs::read(path).ok().as_deref().and_then(|d| d.strip_prefix(b"keychain:")) {
            let _ = security_framework::passwords::delete_generic_password(CHAIN, &String::from_utf8_lossy(id));
        }
    }
    #[cfg(not(all(target_os = "macos", not(test))))]
    fn forget(_: &Path) {}

    // Прочие сборки нужны только для разработки: ключ хранится как есть.
    #[cfg(not(any(windows, all(target_os = "macos", not(test)))))]
    fn seal(d: &[u8]) -> io::Result<Vec<u8>> {
        Ok(d.to_vec())
    }
    #[cfg(not(any(windows, all(target_os = "macos", not(test)))))]
    fn open(d: &[u8]) -> io::Result<Vec<u8>> {
        Ok(d.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tiles_start_as_bookmarks_and_then_live_on_their_own() {
        let mut s = Settings::default();
        assert_eq!(s.general.tiles().iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Twitch", "YouTube", "Steam", "SteamDB", "ProtonDB"]);
        s.set("general.tiles", json!([{"title": " Kick ", "url": "https://kick.com/"}, {"title": "", "url": "https://www.faceit.com/ru"}])).unwrap();
        s.general.bookmarks.clear();
        assert_eq!(s.general.tiles().iter().map(|t| t.title.as_str()).collect::<Vec<_>>(), ["Kick", "faceit.com"]);
        for bad in [json!([{"url": "javascript:alert(1)"}]), json!([{"url": "https://"}]), json!([{"url": "https:///x"}]), json!([{"url": "https://a.b"}, {"url": "https://a.b"}]), json!("x")] {
            assert!(s.set("general.tiles", bad).is_err());
        }
        assert_eq!(s.general.tiles().len(), 2, "плохой список прежний не портит");
        s.set("general.tiles", json!([])).unwrap();
        assert!(s.general.tiles().is_empty(), "убрали все: закладки назад не лезут");
    }

    #[test]
    fn set_changes_one_field_and_rejects_bad_types() {
        let mut s = Settings::default();
        s.set("voice.target", json!("de")).unwrap();
        assert_eq!(s.voice.target, "de");
        assert!(s.set("voice.rate", json!("fast")).is_err());
        assert!(s.set("voice.nope", json!(1)).is_err());
        assert_eq!(s.voice.target, "de");
    }

    #[test]
    fn key_survives_a_round_trip_and_can_be_removed() {
        let d = std::env::temp_dir().join(format!("vigil-key-{}", crate::random_u64()));
        secret::save(&d, "sk-тест").unwrap();
        assert_eq!(secret::load(&d).unwrap().as_deref(), Some("sk-тест"));
        if cfg!(windows) {
            let raw = std::fs::read(d.join("cloud.key")).unwrap();
            assert!(!String::from_utf8_lossy(&raw).contains("sk-"));
        }
        secret::save(&d, "").unwrap();
        assert_eq!(secret::load(&d), Ok(None));
        // Чужой или испорченный файл: понятная ошибка, а не «ключа нет».
        std::fs::write(d.join("cloud.key"), [0xff, 0xfe, 1, 2]).unwrap();
        assert!(secret::load(&d).unwrap_err().contains("заново"));
    }

    #[test]
    fn settings_of_0_5_are_kept_and_only_outdated_parts_change() {
        let d = std::env::temp_dir().join(format!("vigil-set-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        let old = r#"{"theme":{"preset":"voron","corners":"lancet","ornament":true,"font_size":18},"voice":{"target":"de","stt":"cloud"},
            "perf":{"low_quality":true,"memory_limit":2048},"general":{"bookmarks":[{"title":"A","url":"https://a/"}]}}"#;
        std::fs::write(d.join("settings.json"), old).unwrap();
        let mut s = Settings::load(&d);
        assert_eq!((s.theme.preset.as_str(), s.theme.corners.as_str(), s.theme.font_size), ("voron", "round", 18));
        assert_eq!((s.voice.target.as_str(), s.voice.stt), ("de", Where::Cloud));
        assert_eq!((s.perf.low_quality, s.perf.memory_limit, s.general.bookmarks.len()), (false, 2048, 1));
        assert!(s.voice.cloud_consent.host.is_empty() && !s.voice.cloud_shared_audio);
        // Включённое уже в новой версии остаётся включённым.
        s.set("perf.low_quality", json!(true)).unwrap();
        s.save(&d).unwrap();
        assert!(Settings::load(&d).perf.low_quality);
    }

    #[test]
    fn settings_of_0_7_behave_the_same_after_the_update() {
        let d = std::env::temp_dir().join(format!("vigil-set-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        let old = r#"{"version":7,"perf":{"sleep_minutes":60,"memory_limit":2048,"game_mode":true,
            "profiles":[{"exe":"cs2.exe","tabs":"unload","mute":true,"stop_ai":false}]},"voice":{"stt_quality":"best","use_gpu":false,"captions":"both"}}"#;
        std::fs::write(d.join("settings.json"), old).unwrap();
        let s = Settings::load(&d);
        let p = &s.perf.profiles[0];
        assert_eq!((p.id.as_str(), p.name.as_str(), p.exe.as_str(), p.path.as_str()), ("p0", "cs2", "cs2.exe", ""));
        assert_eq!((p.tabs.as_str(), p.mute, p.stop_ai, p.pause, p.sleep_minutes, p.preset.as_str()), ("unload", true, false, true, None, ""));
        assert!(s.perf.auto_profiles);
        assert_eq!((s.perf.sleep_minutes, s.perf.memory_limit), (60, 2048));
        assert_eq!((s.voice.preset.as_str(), s.voice.idle_minutes, s.voice.stt_quality.as_str(), s.voice.use_gpu), ("balanced", 3, "best", false));
        assert_eq!(s.voice.captions, "both");
        // У кого правил не было, автоматика выключена.
        std::fs::write(d.join("settings.json"), r#"{"version":7,"perf":{"game_mode":true}}"#).unwrap();
        assert!(!Settings::load(&d).perf.auto_profiles);
        assert!(!Settings::default().perf.auto_profiles);
        // Файл без раздела игр не теряет остальные настройки.
        std::fs::write(d.join("settings.json"), r#"{"version":7,"theme":{"preset":"voron"}}"#).unwrap();
        assert_eq!(Settings::load(&d).theme.preset, "voron");
    }

    #[test]
    fn side_panel_starts_hidden_and_own_home_blocks_stay() {
        let d = std::env::temp_dir().join(format!("vigil-set-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        let read = |t: &str| {
            std::fs::write(d.join("settings.json"), t).unwrap();
            let t = Settings::load(&d).theme;
            (t.side, t.side_peek, t.home_blocks.join(" "))
        };
        let old = r#"{"version":13,"theme":{"side":true,"home_blocks":["search","bookmarks","news","patches"]}}"#;
        assert_eq!(read(old), (false, true, "search today bookmarks games recent news".into()));
        assert_eq!(read(r#"{"version":13,"theme":{"side":true,"home_blocks":["news"]}}"#).2, "news");
        // Скошенные углы стояли сами, прямые человек выбирал. Скрытые игры не возвращаются вместе с новым блоком.
        let form = |t: &str| {
            std::fs::write(d.join("settings.json"), t).unwrap();
            Settings::load(&d).theme.corners
        };
        assert_eq!(form(r#"{"version":14,"theme":{"corners":"cut"}}"#), "round");
        assert_eq!(form(r#"{"version":14,"theme":{"corners":"square"}}"#), "square");
        assert_eq!(form(r#"{"version":15,"theme":{"corners":"cut"}}"#), "cut");
        // Закреплённая заново панель остаётся закреплённой.
        assert!(read(r#"{"version":14,"theme":{"side":true}}"#).0);
    }

    #[test]
    fn update_from_0_9_survives_interruptions_and_can_be_undone() {
        let d = std::env::temp_dir().join(format!("vigil-set-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        let old = r#"{"version":9,"general":{"bookmarks":[{"title":"A","url":"https://a/"}],"zoom":{"a.b":1.5}},
            "news":{"games":[{"id":"g730","name":"CS","steam":730,"source":"steam:730","pin":true,"interests":[{"kind":"weapon","name":"AWP","also":["авик"]}],"profile":"p0"}]},
            "perf":{"auto_profiles":true,"profiles":[{"id":"p0","name":"Турнир","path":"C:\\g.exe","preset":"eco"}]},"voice":{"target":"de","volume":1.3}}"#;
        std::fs::write(d.join("settings.json"), old).unwrap();
        // Запуск прервали до первой записи: повторный даёт то же самое.
        let a = serde_json::to_value(Settings::load(&d)).unwrap();
        let b = serde_json::to_value(Settings::load(&d)).unwrap();
        assert_eq!(a, b);
        assert_eq!(std::fs::read_to_string(d.join("settings.json")).unwrap(), old);
        assert_eq!(std::fs::read_to_string(d.join("backup/settings-v9.json")).unwrap(), old);
        let s = Settings::load(&d);
        let g = &s.news.games[0];
        assert_eq!((g.id.as_str(), g.pin, g.interests[0].also[0].as_str(), g.profile.as_str()), ("g730", true, "авик", "p0"));
        assert_eq!((s.perf.profiles[0].preset.as_str(), s.voice.target.as_str(), s.general.zoom["a.b"]), ("eco", "de", 1.5));
        assert_eq!((s.general.bookmarks[0].title.as_str(), s.general.bookmarks[0].parent.len()), ("A", 0));
        // Записали новое, потом файл испортился: копия прошлого запуска на месте.
        s.save(&d).unwrap();
        Settings::load(&d);
        std::fs::write(d.join("settings.json"), "{\"version\":10,\"perf\":").unwrap();
        let (s, note) = Settings::open(&d);
        assert_eq!(s.news.games[0].id, "g730");
        assert!(note.is_some());
    }

    #[test]
    fn data_of_1_1_gets_the_overlay_and_loses_nothing() {
        let d = std::env::temp_dir().join(format!("vigil-set-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        let old = r#"{"version":11,"theme":{"preset":"sobor"},"general":{"bookmarks":[{"id":"a","parent":"","title":"A","url":"https://a/","pos":"V1"}]},
            "perf":{"auto_profiles":true,"profiles":[{"id":"p","name":"Игра","path":"C:\\g.exe","tabs":"unload","mute":true}]}}"#;
        std::fs::write(d.join("settings.json"), old).unwrap();
        let s = Settings::load(&d);
        assert_eq!((s.version, s.general.bookmarks[0].id.as_str(), s.perf.profiles[0].mute), (VERSION, "a", true));
        assert!(s.perf.profiles[0].overlay.is_none(), "оверлей сам не включается");
        assert!(!s.stage.overlay.auto && s.stage.overlay.source.url.is_empty());
        assert_eq!((s.stage.key_show.as_str(), s.stage.key_touch.as_str()), ("Ctrl+Shift+F9", "Ctrl+Shift+F10"));
        assert_eq!(std::fs::read_to_string(d.join("backup/settings-v11.json")).unwrap(), old);
    }

    #[test]
    fn bookmarks_of_1_0_become_a_tree_and_keep_their_ids() {
        let d = std::env::temp_dir().join(format!("vigil-set-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        let old = r#"{"version":10,"theme":{"preset":"voron"},"general":{"bookmarks":[{"title":"A","url":"https://a/"},{"title":"B","url":"https://b/","folder":["Игры","Dota"]},
            {"title":"C","url":"https://c/","folder":["Игры"]},{"title":"A","url":"https://a/"}]}}"#;
        std::fs::write(d.join("settings.json"), old).unwrap();
        let (a, b) = (Settings::load(&d), Settings::load(&d));
        assert_eq!(a.general.bookmarks, b.general.bookmarks, "прерванный запуск не меняет номера");
        let m = &a.general.bookmarks;
        assert_eq!(m.iter().map(|m| m.title.as_str()).collect::<Vec<_>>(), ["A", "Игры", "Dota", "B", "C", "A"]);
        assert_eq!(crate::marks::path(m, &m[3].id), ["Игры", "Dota"]);
        assert_ne!(m[0].id, m[5].id);
        assert_eq!((a.version, a.theme.preset.as_str()), (VERSION, "voron"));
        assert_eq!(std::fs::read_to_string(d.join("backup/settings-v10.json")).unwrap(), old);
        a.save(&d).unwrap();
        assert_eq!(&Settings::load(&d).general.bookmarks, m);
        // Пустой список остаётся пустым, стартовые закладки не возвращаются.
        std::fs::write(d.join("settings.json"), r#"{"version":10,"general":{"bookmarks":[]}}"#).unwrap();
        assert!(Settings::load(&d).general.bookmarks.is_empty());
    }

    #[test]
    fn settings_of_a_newer_version_are_copied_before_use() {
        let d = std::env::temp_dir().join(format!("vigil-set-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        let new = r#"{"version":99,"voice":{"target":"fr"},"future":{"a":1}}"#;
        std::fs::write(d.join("settings.json"), new).unwrap();
        let s = Settings::load(&d);
        assert_eq!((s.voice.target.as_str(), s.version), ("fr", 99));
        assert_eq!(std::fs::read_to_string(d.join("backup/settings-v99.json")).unwrap(), new);
    }

    #[test]
    fn games_of_0_8_become_hub_entries() {
        let d = std::env::temp_dir().join(format!("vigil-set-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        let old = r#"{"version":8,"news":{"games":[{"id":730,"name":"Counter-Strike 2"},{"id":570,"name":"Dota 2"}],"notify_patches":false,
            "wishes":[{"id":5,"name":"W","below":300}],"feeds":[{"name":"F","url":"https://f/","on":false}]},
            "perf":{"auto_profiles":true,"profiles":[{"id":"a","name":"Турнир","path":"C:\\g.exe","preset":"eco","sleep_minutes":5}]},
            "voice":{"preset":"fast","target":"de","captions":"both"}}"#;
        std::fs::write(d.join("settings.json"), old).unwrap();
        let s = Settings::load(&d);
        let g = &s.news.games;
        assert_eq!((g[0].name.as_str(), g[0].steam, g[0].source.as_str()), ("Counter-Strike 2", Some(730), "steam:730"));
        assert!(g[0].patches && !g[0].news && !g[0].pin && g[0].interests.is_empty());
        assert!(!g[0].id.is_empty() && g[0].id != g[1].id);
        assert!(!s.news.notify_patches && !s.news.feeds[0].on);
        assert_eq!((s.news.wishes[0].id, s.news.wishes[0].below), (5, 300));
        let p = &s.perf.profiles[0];
        assert_eq!((p.id.as_str(), p.name.as_str(), p.preset.as_str(), p.sleep_minutes, s.perf.auto_profiles), ("a", "Турнир", "eco", Some(5), true));
        assert_eq!((s.voice.preset.as_str(), s.voice.target.as_str(), s.voice.captions.as_str()), ("fast", "de", "both"));
        // Идентификаторы больше не меняются.
        s.save(&d).unwrap();
        assert_eq!(Settings::load(&d).news.games, s.news.games);
    }

    #[test]
    fn settings_of_0_6_keep_volumes_and_subtitles() {
        let d = std::env::temp_dir().join(format!("vigil-set-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        for (subs, orig, want) in [(true, false, "text"), (true, true, "both"), (false, true, "off")] {
            let old = json!({"version": 6, "perf": {"low_quality": true}, "voice": {"subtitles": subs, "show_original": orig, "speak": false,
                "volume": 1.3, "duck": 0.4, "shared_known": true, "cloud_consent": {"host": "a.b", "kinds": ["text"]}}});
            std::fs::write(d.join("settings.json"), old.to_string()).unwrap();
            let mut s = Settings::load(&d);
            assert_eq!(s.voice.captions, want);
            assert_eq!((s.voice.volume, s.voice.duck, s.voice.original), (1.3, 0.4, 1.0));
            assert!(!s.voice.speak && s.voice.shared_known && s.perf.low_quality);
            assert_eq!(s.voice.cloud_consent.kinds, ["text"]);
            // Выбор, сделанный уже в новой версии, при следующем запуске не меняется.
            s.set("voice.captions", json!("both")).unwrap();
            s.save(&d).unwrap();
            assert_eq!(Settings::load(&d).voice.captions, "both");
        }
        std::fs::write(d.join("settings.json"), "[]").unwrap();
        assert_eq!(Settings::load(&d).voice.captions, "text");
    }

    #[test]
    fn old_settings_files_still_load() {
        let s: Settings = serde_json::from_str(r#"{"theme":{"preset":"sklep"}}"#).unwrap();
        assert_eq!(s.theme.preset, "sklep");
        assert_eq!(s.theme.font_size, 16);
    }
}
