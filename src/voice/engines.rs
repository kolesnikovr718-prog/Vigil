//! Локальный ИИ: загрузка whisper.cpp / llama.cpp с моделями и управление их процессами.
//!
//! Модели живут в отдельных процессах с пониженным приоритетом: они не мешают игре,
//! их сбой не роняет браузер, а после простоя вся их память возвращается системе.
//!
//! Что скачивать и каким оно должно быть, записано в `pins.rs`, то есть внутри самой программы:
//! подменённый на сервере файл не пройдёт проверку, даже если вместе с ним подменят и его описание.
use super::pins::{self, Pin};
use super::plan::{Device, Plan};
use crate::config::Voice;
use crate::http;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };
/// Список проверенных файлов рядом с ними: по нему видно порчу после установки.
const LIST: &str = "vigil-files.json";
/// Больше этого из архива не распаковываем: защита от архивов-бомб.
const UNPACKED_MAX: u64 = 2 << 30;

pub fn stt_file(quality: &str) -> &'static str {
    match quality {
        "fast" => "ggml-base-q5_1.bin",
        "best" => "ggml-large-v3-turbo-q5_0.bin",
        _ => "ggml-small-q5_1.bin",
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Whisper,
    Llama,
}

/// Работающий процесс и адрес, по которому к нему обращаться.
#[derive(Clone)]
pub struct Endpoint {
    pub base: String,
    pub key: String,
}

/// Состояние установленной части.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Health {
    Missing,
    /// Скачано браузером, совпадает с проверенным.
    Checked,
    /// Положено вручную или прежней версией: работает, но сверить не с чем.
    Manual,
    /// Скачано браузером, но файлы изменились или пропали.
    Broken,
}

impl Health {
    fn word(self) -> &'static str {
        match self {
            Health::Missing => "missing",
            Health::Checked => "checked",
            Health::Manual => "manual",
            Health::Broken => "broken",
        }
    }
}

struct Server {
    child: Child,
    at: Endpoint,
    used: Instant,
    signature: String,
    /// Просили ли видеокарту и что из этого вышло.
    gpu: bool,
    device: Device,
    threads: usize,
}

pub struct Engines {
    dir: PathBuf,
    whisper: Mutex<Option<Server>>,
    llama: Mutex<Option<Server>>,
    installing: AtomicBool,
    cancel: AtomicBool,
    /// Браузер закрывается: новые модели не запускаются, а начатый запуск прерывается.
    closing: AtomicBool,
    plan: Mutex<Plan>,
    /// Секунды простоя, после которых модель выгружается; 0 — никогда.
    idle: AtomicU64,
    /// Почему видеокарта не подошла. До смены настройки больше её не пробуем.
    refused: Mutex<Option<String>>,
    /// Файлы движка, уже сверенные в этом запуске: повторный старт не пересчитывает сотни мегабайт.
    proven: Mutex<Vec<Value>>,
    /// Детектор голоса подвёл в этом запуске: распознаём без него, как раньше.
    unhearing: AtomicBool,
    #[cfg(windows)]
    job: Option<job::Job>,
}

/// Название перевода macOS среди моделей.
pub const SYSTEM: &str = "system";
const HELP: &str = "локальные модели не установлены: откройте «Настройки → Переводчик»";
const CLOSING: &str = "браузер закрывается";
const HURT: &str = "файлы движка перевода повреждены: откройте «Настройки → Переводчик» и нажмите «Скачать модели»";

pub fn cores() -> usize {
    std::thread::available_parallelism().map_or(4, |n| n.get())
}

impl Engines {
    pub fn new(data: &Path) -> Arc<Self> {
        let dir = data.join("ai");
        recover(&dir);
        let me = Arc::new(Self {
            dir,
            whisper: Mutex::new(None),
            llama: Mutex::new(None),
            installing: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            closing: AtomicBool::new(false),
            plan: Mutex::new(Plan::new(&Voice::default(), "balanced", cores(), false)),
            idle: AtomicU64::new(180),
            refused: Mutex::default(),
            proven: Mutex::default(),
            unhearing: AtomicBool::new(false),
            #[cfg(windows)]
            job: job::Job::new(),
        });
        let weak = Arc::downgrade(&me);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(20));
            let Some(e) = weak.upgrade() else { return };
            let idle = e.idle.load(Ordering::Relaxed);
            if idle == 0 {
                continue;
            }
            for slot in [&e.whisper, &e.llama] {
                // try_lock: если модель сейчас запускается, она точно не простаивает.
                if let Ok(mut s) = slot.try_lock() {
                    if s.as_ref().is_some_and(|s| s.used.elapsed() > Duration::from_secs(idle)) {
                        kill(&mut s);
                    }
                }
            }
        });
        me
    }

    fn stt_model(&self, quality: &str) -> PathBuf {
        self.dir.join("models").join(stt_file(quality))
    }

    /// Проверенная модель важнее, но подойдёт и любая другая, положенная вручную.
    /// Выбранная модель перевода, а пока её нет — любая другая: перевод не должен пропадать из-за настройки.
    fn mt_model(&self, quality: &str) -> Option<PathBuf> {
        self.mt_chosen(quality).or_else(|| pins::TRANSLATORS.iter().map(|p| self.dir.join("models").join(p.1.file)).find(|p| p.is_file()))
    }

    /// Выбранная модель или положенная вручную. `None` — выбранную ещё нужно скачать.
    fn mt_chosen(&self, quality: &str) -> Option<PathBuf> {
        let known = self.dir.join("models").join(pins::translator(quality).file);
        if known.is_file() {
            return Some(known);
        }
        let mut all: Vec<PathBuf> = fs::read_dir(self.dir.join("models"))
            .ok()?
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "gguf") && !pins::TRANSLATORS.iter().any(|t| p.ends_with(t.1.file)))
            .collect();
        all.sort();
        all.into_iter().next()
    }

    /// Скачанные модели перевода, которые сейчас не выбраны: их файлы и общий размер.
    fn spare(&self, quality: &str) -> Vec<(PathBuf, u64)> {
        // Пока выбранной нет, работает другая, и лишней она не считается.
        if self.mt_chosen(quality).is_none() {
            return vec![];
        }
        let keep = pins::translator(quality).file;
        pins::TRANSLATORS.iter().filter(|t| t.1.file != keep).map(|t| self.dir.join("models").join(t.1.file)).filter_map(|p| Some((p.clone(), size(&p)?))).collect()
    }

    pub fn drop_spare(&self, quality: &str) -> Result<(), String> {
        let spare = self.spare(quality);
        if !spare.is_empty() {
            self.stop_all();
        }
        spare.iter().try_for_each(|(p, _)| fs::remove_file(p).map_err(|e| format!("файл не удалился: {e}")))
    }

    fn detector(&self) -> PathBuf {
        self.dir.join("models").join(pins::DETECTOR.file)
    }

    /// Есть ли исправный детектор голоса. Он необязателен: без него распознаётся всё, что громче шума.
    pub fn detects(&self) -> bool {
        !self.unhearing.load(Ordering::Relaxed) && matches!(self.model_health(Some(self.detector())), Health::Checked | Health::Manual)
    }

    pub fn give_up_detector(&self) {
        self.unhearing.store(true, Ordering::Relaxed);
    }

    fn folder(&self, kind: Kind) -> PathBuf {
        self.dir.join(match kind {
            Kind::Whisper => "whisper",
            Kind::Llama => "llama",
        })
    }

    /// Сверяет движок со списком. `deep` пересчитывает суммы, без него проверяются только размеры.
    fn engine_health(&self, kind: Kind, deep: bool) -> Health {
        let dir = self.folder(kind);
        if let Some(l) = read_list(&dir) {
            return if self.exe(kind).is_some() && intact(&dir, &l, deep) { Health::Checked } else { Health::Broken };
        }
        if self.exe(kind).is_some() { Health::Manual } else { Health::Missing }
    }

    fn model_health(&self, path: Option<PathBuf>) -> Health {
        let Some(p) = path.filter(|p| p.is_file()) else { return Health::Missing };
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        let models = self.dir.join("models");
        let Some(Value::Object(l)) = read_list(&models) else { return Health::Manual };
        let Some(want) = l.get(&name) else { return Health::Manual };
        // Сумму гигабайтной модели считаем, только если файл трогали после проверки.
        let same = stamp(&p) == want["stamp"] || size(&p) == want["size"].as_u64() && hash_file(&p).ok().as_deref() == want["sha256"].as_str();
        if same { Health::Checked } else { Health::Broken }
    }

    fn exe(&self, kind: Kind) -> Option<PathBuf> {
        let (d, name) = match kind {
            Kind::Whisper => ("whisper", format!("whisper-server{EXE}")),
            Kind::Llama => ("llama", format!("llama-server{EXE}")),
        };
        find_file(&self.dir.join(d), &name, 4)
    }

    pub fn ready(&self, kind: Kind, quality: &str) -> bool {
        self.exe(kind).is_some()
            && match kind {
                Kind::Whisper => self.stt_model(quality).is_file(),
                Kind::Llama => self.mt_model("").is_some(),
            }
    }

    /// Выбран перевод самой macOS.
    pub fn system(&self) -> bool {
        cfg!(target_os = "macos") && self.plan().mt == SYSTEM
    }

    pub fn status(&self, quality: &str, mt: &str) -> Value {
        let part = |name: &str, h: Health| json!({"name": name, "health": h.word()});
        json!({
            "parts": [
                part("Движок распознавания", self.engine_health(Kind::Whisper, false)),
                part("Модель речи", self.model_health(Some(self.stt_model(quality)))),
                part("Детектор голоса", self.model_health(Some(self.detector()))),
                part("Движок перевода", self.engine_health(Kind::Llama, false)),
                part("Модель перевода", self.model_health(self.mt_chosen(mt))),
            ],
            "mt_chosen": cfg!(target_os = "macos") && mt == SYSTEM || self.mt_chosen(mt).is_some(),
            "spare": self.spare(mt).iter().map(|s| s.1).sum::<u64>(),
            // Чего здесь не бывает, того интерфейс и не просит скачать.
            "hears": !cfg!(target_os = "macos"),
            "vad": self.detector().is_file(),
            "stt": self.can(Kind::Whisper, quality),
            "mt": self.can(Kind::Llama, quality),
            "installing": self.installing.load(Ordering::Relaxed),
            "folder": self.dir.display().to_string(),
        })
    }

    pub fn plan(&self) -> Plan {
        self.plan.lock().unwrap().clone()
    }

    /// Новые параметры. Запущенный движок с прежними перезапустится при следующем обращении к нему.
    pub fn set_plan(&self, p: Plan) {
        let mut now = self.plan.lock().unwrap();
        if now.gpu != p.gpu {
            *self.refused.lock().unwrap() = None;
        }
        *now = p;
    }

    /// Есть ли чем это сделать: своей моделью или, в macOS, средствами самой системы.
    pub fn can(&self, kind: Kind, quality: &str) -> bool {
        #[cfg(target_os = "macos")]
        if kind == Kind::Whisper && crate::platform::hears() || kind == Kind::Llama && self.system() {
            return true;
        }
        self.ready(kind, quality)
    }

    /// Памяти не хватает всему компьютеру: выгружает модели, которыми давно не пользовались.
    pub fn trim(&self, unused: Duration) {
        for slot in [&self.whisper, &self.llama] {
            if let Ok(mut s) = slot.try_lock() {
                if s.as_ref().is_some_and(|s| s.used.elapsed() > unused) {
                    kill(&mut s);
                }
            }
        }
    }

    pub fn set_idle(&self, minutes: u32) {
        self.idle.store(minutes as u64 * 60, Ordering::Relaxed);
    }

    pub fn has_speech(&self, quality: &str) -> bool {
        self.stt_model(quality).is_file()
    }

    /// Что запущено прямо сейчас и на чём оно работает.
    pub fn running(&self) -> Value {
        let one = |slot: &Mutex<Option<Server>>| {
            slot.try_lock().ok().and_then(|s| {
                s.as_ref().map(|s| json!({"threads": s.threads, "device": s.device.name, "gpu": s.device.on_gpu(), "asked": s.gpu}))
            })
        };
        json!({"stt": one(&self.whisper), "mt": one(&self.llama), "refused": *self.refused.lock().unwrap()})
    }

    /// Возвращает адрес модели, при необходимости запуская её. Уже запущенная используется повторно.
    pub fn endpoint(&self, kind: Kind) -> Result<Endpoint, String> {
        let slot = match kind {
            Kind::Whisper => &self.whisper,
            Kind::Llama => &self.llama,
        };
        let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
        if self.closing.load(Ordering::SeqCst) {
            return Err(CLOSING.into());
        }
        let plan = self.plan();
        let signature = |vad: bool| match kind {
            Kind::Whisper => format!("{}/{}/{}/{vad}", plan.quality, plan.gpu, plan.threads),
            Kind::Llama => format!("{:?}/{}/{}/{}", self.mt_model(&plan.mt), plan.parallel, plan.gpu, plan.threads),
        };
        let mut vad = kind == Kind::Whisper && self.detects();
        if let Some(s) = slot.as_mut() {
            let alive = matches!(s.child.try_wait(), Ok(None));
            if alive && s.signature == signature(vad) {
                s.used = Instant::now();
                return Ok(s.at.clone());
            }
            if !alive && s.gpu && s.device.on_gpu() {
                self.refuse("движок остановился во время работы на видеокарте");
            }
            kill(&mut slot);
        }
        let mut gpu = plan.gpu && self.refused.lock().unwrap().is_none();
        let s = loop {
            match self.launch(kind, &plan, gpu, vad, signature(vad)) {
                Ok(s) => break s,
                // Движок, положенный вручную, может быть старше и не знать про детектор.
                Err(e) if vad && e != HELP && e != HURT && e != CLOSING => {
                    self.give_up_detector();
                    vad = false;
                }
                // Видеокарта не подошла или на ней не хватило памяти: тот же компьютер, но процессор. Не облако.
                Err(e) if gpu && e != HELP && e != HURT && e != CLOSING => {
                    self.refuse(&e);
                    gpu = false;
                }
                Err(e) => return Err(e),
            }
        };
        let at = s.at.clone();
        *slot = Some(s);
        Ok(at)
    }

    fn refuse(&self, why: &str) {
        *self.refused.lock().unwrap() = Some(why.chars().take(300).collect());
    }

    /// Файлы движка целы. Сумма пересчитывается только после их изменения.
    fn proven(&self, kind: Kind) -> bool {
        let dir = self.folder(kind);
        let Some(Value::Object(l)) = read_list(&dir) else { return self.engine_health(kind, true) != Health::Broken };
        let now = json!([dir.display().to_string(), l.keys().map(|k| stamp(&dir.join(k))).collect::<Vec<_>>()]);
        if self.proven.lock().unwrap().contains(&now) {
            return true;
        }
        let ok = self.engine_health(kind, true) != Health::Broken;
        if ok {
            self.proven.lock().unwrap().push(now);
        }
        ok
    }

    fn launch(&self, kind: Kind, plan: &Plan, gpu: bool, vad: bool, signature: String) -> Result<Server, String> {
        let quality = plan.quality.as_str();
        let exe = self.exe(kind).ok_or(HELP)?;
        let model = match kind {
            Kind::Whisper => Some(self.stt_model(quality)),
            Kind::Llama => self.mt_model(&plan.mt),
        };
        if !self.proven(kind) || self.model_health(model) == Health::Broken {
            return Err(HURT.into());
        }
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .map_err(|e| e.to_string())?
            .port();
        // Случайный секрет: открытые сайты не смогут обращаться к модели на localhost.
        let key = format!("{:016x}{:016x}", crate::random_u64(), crate::random_u64());
        let threads = plan.threads.to_string();
        let port_s = port.to_string();
        let mut c = Command::new(&exe);
        c.args(["--host", "127.0.0.1", "--port", &port_s, "-t", &threads]);
        let base = match kind {
            Kind::Whisper => {
                let m = self.stt_model(quality);
                if !m.is_file() {
                    return Err(HELP.into());
                }
                let path = format!("/{key}");
                c.arg("-m").arg(m).args(["--request-path", &path, "-nf", "-sns", "-l", "auto"]);
                if !gpu {
                    c.arg("-ng");
                }
                if vad {
                    // Порог ниже обычного, а запас вокруг речи больше: лишний раз распознать шум дешевле, чем
                    // потерять слова, сказанные поверх музыки. Включается детектор в самом запросе.
                    c.arg("-vm").arg(self.detector()).args(["-vt", "0.4", "-vspd", "200", "-vsd", "300", "-vp", "200"]);
                }
                format!("http://127.0.0.1:{port}{path}")
            }
            Kind::Llama => {
                c.arg("-m").arg(self.mt_model(&plan.mt).ok_or(HELP)?);
                c.args(["-c", &plan.context().to_string(), "-np", &plan.parallel.to_string(), "--api-key", &key]);
                // Без этого сервер складывает в память каждый прошлый запрос, до 8 ГБ. Наши запросы не повторяются.
                c.args(["--cache-ram", "0"]);
                if plan.parallel > 1 {
                    c.arg("-kvu");
                }
                // Иначе потоки между шагами ждут работу в пустом цикле и греют процессор, даже когда считает видеокарта.
                c.args(["--poll", "0"]);
                // Отображённый файл модели Windows держит в памяти и после того, как веса скопированы на видеокарту
                // или переложены для процессора: это лишний гигабайт. Через переменную, а не ключом: движок,
                // положенный вручную, может быть старше и с незнакомым ключом не запустился бы.
                c.env("LLAMA_ARG_LOAD_MODE", "none");
                // Обычный журнал новых сборок не говорит, на чём считает движок, а без этого не заметить отказ видеокарты.
                c.env("LLAMA_ARG_LOG_VERBOSITY", "4").env("LLAMA_LOG_VERBOSITY", "4");
                c.args(["-ngl", if gpu { "99" } else { "0" }]);
                format!("http://127.0.0.1:{port}")
            }
        };
        // Движок может печатать распознанное и переводимое, поэтому на диск его вывод не попадает.
        // Последняя строка нужна, только чтобы объяснить неудачный запуск.
        c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
        if let Some(d) = exe.parent() {
            c.current_dir(d);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const BELOW_NORMAL: u32 = 0x4000;
            c.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL);
        }
        let mut child = c.spawn().map_err(|e| format!("не удалось запустить модель: {e}"))?;
        #[cfg(target_os = "macos")]
        {
            crate::platform::yield_cpu(child.id());
            // Если Vigil упадёт или его снимут принудительно, движок не должен остаться и держать память.
            let _ = Command::new("/bin/sh")
                .args(["-c", "while kill -0 $0 2>/dev/null; do kill -0 $1 2>/dev/null || exit; sleep 3; done; kill $1", &std::process::id().to_string(), &child.id().to_string()])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        }
        #[cfg(windows)]
        if let Some(j) = &self.job {
            j.adopt(&child);
        }
        let (last, ready) = (Arc::new(Mutex::new(String::new())), Arc::new(AtomicBool::new(false)));
        let device = Arc::new(Mutex::new(Device::default()));
        if let Some(err) = child.stderr.take() {
            let (last, ready, device) = (last.clone(), ready.clone(), device.clone());
            std::thread::spawn(move || {
                use std::io::BufRead;
                let mut r = std::io::BufReader::new(err);
                let mut line = vec![];
                while r.by_ref().take(8192).read_until(b'\n', &mut line).is_ok_and(|n| n > 0) {
                    let t = String::from_utf8_lossy(&line).trim().chars().take(240).collect::<String>();
                    // После запуска вывод только сливается: в нём может быть переводимый текст.
                    if !t.is_empty() && !ready.load(Ordering::Relaxed) {
                        device.lock().unwrap().learn(&t);
                        *last.lock().unwrap() = t;
                    }
                    line.clear();
                }
            });
        }
        let started = Instant::now();
        loop {
            let up = match kind {
                Kind::Whisper => std::net::TcpStream::connect(("127.0.0.1", port)).is_ok(),
                Kind::Llama => http::get(&format!("{base}/health"), None, 2).is_ok(),
            };
            if up {
                ready.store(true, Ordering::Relaxed);
                last.lock().unwrap().clear();
                break;
            }
            if let Ok(Some(st)) = child.try_wait() {
                let why = last.lock().unwrap().replace(&key, "…");
                return Err(format!("модель закрылась при запуске ({st}). {why}"));
            }
            if self.closing.load(Ordering::SeqCst) {
                let _ = child.kill();
                let _ = child.wait();
                return Err(CLOSING.into());
            }
            if started.elapsed() > Duration::from_secs(90) {
                let _ = child.kill();
                let _ = child.wait();
                return Err("модель не запустилась за 90 секунд".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let device = device.lock().unwrap().clone();
        Ok(Server { child, at: Endpoint { base, key }, used: Instant::now(), signature, gpu, device, threads: plan.threads })
    }

    pub fn pids(&self) -> Vec<u32> {
        [&self.whisper, &self.llama].iter().filter_map(|s| s.try_lock().ok()?.as_ref().map(|s| s.child.id())).collect()
    }

    /// Последняя остановка перед выходом. Не ждёт, пока догрузится модель, которую только что запустили.
    pub fn close(&self) {
        self.closing.store(true, Ordering::SeqCst);
        self.cancel_install();
        self.stop_all();
    }

    pub fn stop_all(&self) {
        for s in [&self.whisper, &self.llama] {
            if let Ok(mut s) = s.lock() {
                kill(&mut s);
            }
        }
    }

    pub fn cancel_install(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Докачивает недостающее. `progress(название, готово, всего)`.
    pub fn install(&self, qualities: &[&str], mt: &str, gpu: bool, progress: impl Fn(&str, u64, u64)) -> Result<(), String> {
        if self.installing.swap(true, Ordering::SeqCst) {
            return Err("загрузка уже идёт".into());
        }
        self.cancel.store(false, Ordering::Relaxed);
        let r = self.install_inner(qualities, mt, gpu, &progress);
        self.installing.store(false, Ordering::SeqCst);
        r
    }

    /// Чего нет или что испорчено, скачивается заново. Рабочее и положенное вручную не трогаем.
    fn install_inner(&self, qualities: &[&str], mt: &str, gpu: bool, p: &dyn Fn(&str, u64, u64)) -> Result<(), String> {
        let models = self.dir.join("models");
        fs::create_dir_all(&models).map_err(|e| disk("папка моделей", &e))?;
        let bad = |h| matches!(h, Health::Missing | Health::Broken);
        // Готового распознавателя речи для macOS нет, поэтому ставится только перевод текста.
        #[cfg(target_os = "macos")]
        {
            let _ = (qualities, gpu);
            if bad(self.engine_health(Kind::Llama, true)) {
                self.fetch_engine(Kind::Llama, &pins::LLAMA_MAC, p)?;
            }
        }
        #[cfg(not(target_os = "macos"))]
        for (kind, pin) in [(Kind::Whisper, &pins::WHISPER), (Kind::Llama, if gpu { &pins::LLAMA_VULKAN } else { &pins::LLAMA_CPU })] {
            if bad(self.engine_health(kind, true)) {
                self.fetch_engine(kind, pin, p)?;
            }
        }
        #[cfg(not(target_os = "macos"))]
        for q in qualities {
            let stt = pins::speech(q);
            if bad(self.model_health(Some(models.join(stt.file)))) {
                self.fetch_model(stt, p)?;
            }
        }
        #[cfg(not(target_os = "macos"))]
        if bad(self.model_health(Some(self.detector()))) {
            self.fetch_model(&pins::DETECTOR, p)?;
        }
        self.unhearing.store(false, Ordering::Relaxed);
        // Перевод macOS ничего не требует скачивать, но запасная модель нужна, если языка в системе нет.
        if bad(self.model_health(self.mt_chosen(mt))) {
            self.fetch_model(pins::translator(mt), p)?;
        }
        Ok(())
    }

    fn fetch_model(&self, pin: &Pin, p: &dyn Fn(&str, u64, u64)) -> Result<(), String> {
        let models = self.dir.join("models");
        let (to, part) = (models.join(pin.file), models.join(format!("{}.part", pin.file)));
        self.fetch(pin, &part, p)?;
        self.stop_all(); // занятый файл Windows заменить не даст
        fs::rename(&part, &to).map_err(|e| format!("{}: файл не встал на место: {e}", pin.label))?;
        let mut l = read_list(&models).filter(Value::is_object).unwrap_or_else(|| json!({}));
        l[pin.file] = json!({"size": pin.size, "sha256": pin.sha256, "stamp": stamp(&to)});
        write_list(&models, &l)
    }

    fn fetch_engine(&self, kind: Kind, pin: &Pin, p: &dyn Fn(&str, u64, u64)) -> Result<(), String> {
        let zip = self.dir.join(format!("{}.part", pin.file));
        let r = self.fetch(pin, &zip, p).and_then(|_| self.unpack_engine(kind, &zip));
        let _ = fs::remove_file(&zip);
        r
    }

    /// Распаковывает рядом и меняет папки местами, только когда новая готова целиком.
    fn unpack_engine(&self, kind: Kind, zip: &Path) -> Result<(), String> {
        let dir = self.folder(kind);
        let (new, old) = (dir.with_extension("new"), dir.with_extension("old"));
        let _ = fs::remove_dir_all(&new);
        let r = unpack(zip, &new).and_then(|l| {
            let name = match kind {
                Kind::Whisper => format!("whisper-server{EXE}"),
                Kind::Llama => format!("llama-server{EXE}"),
            };
            find_file(&new, &name, 4).ok_or_else(|| format!("в архиве нет {name}"))?;
            write_list(&new, &l)
        });
        if let Err(e) = r {
            let _ = fs::remove_dir_all(&new);
            return Err(format!("архив не распаковался: {e}"));
        }
        self.stop_all();
        swap(&new, &dir, &old)
    }

    /// Скачивает во временный файл и сверяет размер и сумму. После обрыва связи продолжает с того же места:
    /// скачанное остаётся на диске и для следующей попытки. Испорченный файл удаляется.
    fn fetch(&self, pin: &Pin, part: &Path, p: &dyn Fn(&str, u64, u64)) -> Result<(), String> {
        let (mut best, mut idle) = (size(part).unwrap_or(0), 0);
        for _ in 0..40 {
            match self.fetch_to(pin, part, p) {
                Ok(()) => return Ok(()),
                Err(Stop::Final(e)) => {
                    let _ = fs::remove_file(part);
                    return Err(e);
                }
                Err(Stop::Later(e)) => return Err(e),
                Err(Stop::Lost(e)) => {
                    let now = size(part).unwrap_or(0);
                    idle = if now > best { 0 } else { idle + 1 };
                    best = best.max(now);
                    if idle >= RETRIES {
                        return Err(e);
                    }
                }
            }
            for _ in 0..(PAUSE_MS / 50) << idle {
                if self.cancel.load(Ordering::Relaxed) {
                    return Err(CANCELLED.into());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        Err(format!("{}: связь всё время обрывается, получено {} из {}. Нажмите «Скачать модели» ещё раз, загрузка продолжится", pin.label, gb(best), gb(pin.size)))
    }

    fn fetch_to(&self, pin: &Pin, part: &Path, p: &dyn Fn(&str, u64, u64)) -> Result<(), Stop> {
        let label = pin.label;
        let write = |e: std::io::Error| Stop::Later(disk(label, &e));
        let (mut hash, mut buf, mut done) = (Sha256::new(), vec![0u8; 256 << 10], 0u64);
        if self.cancel.load(Ordering::Relaxed) {
            return Err(Stop::Later(CANCELLED.into()));
        }
        // Уже скачанное пересчитываем: сумма нужна по всему файлу.
        if size(part).is_some_and(|s| s <= pin.size) {
            let mut f = fs::File::open(part).map_err(write)?;
            loop {
                match f.read(&mut buf).map_err(write)? {
                    0 => break,
                    n => hash.update(&buf[..n]),
                }
            }
            done = size(part).unwrap_or(0);
        }
        // Модели ещё нужно место, чтобы встать рядом с прежней, а архиву, чтобы распаковаться.
        let need = pin.size + pin.size / 2 - done;
        if let Some(have) = free_space(part.parent().unwrap_or(&self.dir)).filter(|h| *h < need) {
            return Err(Stop::Later(format!("{label}: не хватает места на диске. Нужно {}, свободно {}. Освободите место и нажмите «Скачать модели» ещё раз", gb(need), gb(have))));
        }
        if done < pin.size {
            let mut ask = http::agent().get(pin.url);
            if done > 0 {
                ask = ask.header("Range", format!("bytes={done}-"));
            }
            let mut res = ask.call().map_err(|e| Stop::Lost(format!("{label}: нет связи с {}. Проверьте интернет и нажмите «Скачать модели» ещё раз: уже скачанное не пропадёт ({e})", site(pin.url))))?;
            let code = res.status().as_u16();
            let from = format!("bytes {done}-");
            if done > 0 && !(code == 206 && res.headers().get("content-range").and_then(|v| v.to_str().ok()).is_some_and(|v| v.starts_with(&from))) {
                if !(200..300).contains(&code) && code != 416 {
                    return Err(Stop::Lost(format!("{label}: {} ответил кодом {code}. Попробуйте позже", site(pin.url))));
                }
                // Сайт не умеет продолжать: начинаем сначала.
                (hash, done) = (Sha256::new(), 0);
                if code != 200 {
                    let _ = fs::remove_file(part);
                    return Err(Stop::Lost(format!("{label}: {} не смог продолжить загрузку", site(pin.url))));
                }
            } else if !(200..300).contains(&code) {
                return Err(Stop::Lost(format!("{label}: {} ответил кодом {code}. Попробуйте позже", site(pin.url))));
            }
            let mut src = res.body_mut().as_reader();
            let mut dst = fs::OpenOptions::new().create(true).write(true).append(done > 0).truncate(done == 0).open(part).map_err(write)?;
            let mut last = Instant::now();
            p(label, done, pin.size);
            loop {
                if self.cancel.load(Ordering::Relaxed) {
                    return Err(Stop::Later(CANCELLED.into()));
                }
                let n = src.read(&mut buf).map_err(|e| Stop::Lost(format!("{label}: связь оборвалась, получено {} из {}. Нажмите «Скачать модели» ещё раз, загрузка продолжится ({e})", gb(done), gb(pin.size))))?;
                if n == 0 {
                    break;
                }
                done += n as u64;
                if done > pin.size {
                    break; // лишнее на диск не пишем
                }
                hash.update(&buf[..n]);
                dst.write_all(&buf[..n]).map_err(write)?;
                if last.elapsed() > Duration::from_millis(250) {
                    p(label, done, pin.size);
                    last = Instant::now();
                }
            }
            dst.sync_all().map_err(write)?;
        }
        if done < pin.size {
            return Err(Stop::Lost(format!("{label}: пришло {} из {}. Прежняя установка не тронута, нажмите «Скачать модели» ещё раз, загрузка продолжится", gb(done), gb(pin.size))));
        }
        if done != pin.size || hex(hash) != pin.sha256 {
            return Err(Stop::Final(format!("{label}: файл пришёл повреждённым или подменённым и удалён. Прежняя установка не тронута, попробуйте ещё раз")));
        }
        p(label, done, pin.size);
        Ok(())
    }
}

/// Почему загрузка не закончилась.
enum Stop {
    /// Связь пропала: можно продолжить самим.
    Lost(String),
    /// Продолжать сейчас нет смысла, но скачанное пригодится.
    Later(String),
    /// Файл негоден.
    Final(String),
}

const CANCELLED: &str = "загрузка остановлена, скачанное сохранено";
/// Сколько раз подряд пробовать, если не пришло ни байта.
const RETRIES: u32 = if cfg!(test) { 1 } else { 4 };
const PAUSE_MS: u64 = if cfg!(test) { 50 } else { 2000 };

fn gb(n: u64) -> String {
    let mb = n as f64 / 1_048_576.0;
    if mb < 1000.0 { format!("{mb:.0} МБ") } else { format!("{:.1} ГБ", mb / 1024.0).replace('.', ",") }
}

fn site(url: &str) -> &str {
    url.split('/').nth(2).unwrap_or(url)
}

fn disk(label: &str, e: &std::io::Error) -> String {
    if crate::store::full(e) {
        format!("{label}: на диске закончилось место. Освободите его и нажмите «Скачать модели» ещё раз")
    } else {
        format!("{label}: не удалось записать файл: {e}")
    }
}

fn free_space(dir: &Path) -> Option<u64> {
    crate::platform::free_space(dir)
}

fn hex(h: Sha256) -> String {
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn hash_file(p: &Path) -> std::io::Result<String> {
    let (mut f, mut h, mut buf) = (fs::File::open(p)?, Sha256::new(), vec![0u8; 1 << 20]);
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok(hex(h));
        }
        h.update(&buf[..n]);
    }
}

fn size(p: &Path) -> Option<u64> {
    fs::metadata(p).ok().map(|m| m.len())
}

/// Размер и время изменения: если они прежние, сумму можно не пересчитывать.
fn stamp(p: &Path) -> Value {
    let Ok(m) = fs::metadata(p) else { return Value::Null };
    let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
    json!([m.len(), t])
}

fn read_list(dir: &Path) -> Option<Value> {
    // Испорченный список означает испорченную установку, а не ручную.
    fs::read(dir.join(LIST)).ok().map(|b| serde_json::from_slice(&b).unwrap_or(Value::Null))
}

fn write_list(dir: &Path, l: &Value) -> Result<(), String> {
    crate::config::write_atomic(&dir.join(LIST), l.to_string().as_bytes()).map_err(|e| e.to_string())
}

fn intact(dir: &Path, list: &Value, deep: bool) -> bool {
    let Some(l) = list.as_object().filter(|l| !l.is_empty()) else { return false };
    l.iter().all(|(name, want)| {
        let p = dir.join(name);
        size(&p) == want["size"].as_u64() && (!deep || hash_file(&p).ok().as_deref() == want["sha256"].as_str())
    })
}

/// Сборки для macOS лежат в tar.gz. Сумма архива к этому времени уже сверена с записанной в программе.
#[cfg(target_os = "macos")]
fn untar(tar: &Path, to: &Path) -> Result<Value, String> {
    fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let r = Command::new("/usr/bin/tar").arg("-xzf").arg(tar).arg("-C").arg(to).output().map_err(|e| e.to_string())?;
    if !r.status.success() {
        return Err(String::from_utf8_lossy(&r.stderr).trim().chars().take(200).collect());
    }
    let (mut list, mut dirs) = (serde_json::Map::new(), vec![to.to_path_buf()]);
    while let Some(d) = dirs.pop() {
        for f in fs::read_dir(&d).map_err(|e| e.to_string())?.flatten() {
            let (p, kind) = (f.path(), f.file_type().map_err(|e| e.to_string())?);
            if kind.is_dir() {
                dirs.push(p);
            } else if kind.is_file() {
                let name = p.strip_prefix(to).unwrap_or(&p).to_string_lossy().into_owned();
                list.insert(name, json!({"size": size(&p), "sha256": hash_file(&p).map_err(|e| e.to_string())?}));
            }
        }
    }
    Ok(Value::Object(list))
}

/// Распаковывает архив строго внутрь `to`. Возвращает список файлов с их суммами.
fn unpack(zip: &Path, to: &Path) -> Result<Value, String> {
    let e = |e: std::io::Error| e.to_string();
    #[cfg(target_os = "macos")]
    if zip.to_string_lossy().contains(".tar.gz") {
        return untar(zip, to);
    }
    let mut z = zip::ZipArchive::new(fs::File::open(zip).map_err(e)?).map_err(|e| e.to_string())?;
    let (mut list, mut total) = (serde_json::Map::new(), 0u64);
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|e| e.to_string())?;
        // Имя с «..», с диском или от корня вывело бы запись за пределы папки.
        let name = f.enclosed_name().ok_or("опасный путь внутри архива")?;
        if f.name().map_or(true, |n| n.contains(':')) || f.is_symlink() {
            return Err("опасный путь внутри архива".into());
        }
        let path = to.join(&name);
        if f.is_dir() {
            fs::create_dir_all(&path).map_err(e)?;
            continue;
        }
        fs::create_dir_all(path.parent().unwrap_or(to)).map_err(e)?;
        let mut out = fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(e)?;
        let n = std::io::copy(&mut f.by_ref().take(UNPACKED_MAX - total + 1), &mut out).map_err(e)?;
        total += n;
        if total > UNPACKED_MAX {
            return Err("архив подозрительно большой".into());
        }
        out.sync_all().map_err(e)?;
        drop(out);
        let sha = hash_file(&path).map_err(e)?;
        list.insert(name.to_string_lossy().replace('\\', "/"), json!({"size": n, "sha256": sha}));
    }
    Ok(Value::Object(list))
}

/// Новая папка встаёт на место прежней. Если не вышло, прежняя возвращается.
fn swap(new: &Path, dir: &Path, old: &Path) -> Result<(), String> {
    let _ = fs::remove_dir_all(old);
    let had = dir.exists();
    if had {
        fs::rename(dir, old).map_err(|e| format!("прежняя установка занята, перезапустите браузер: {e}"))?;
    }
    if let Err(e) = fs::rename(new, dir) {
        if had {
            let _ = fs::rename(old, dir);
        }
        return Err(format!("новая установка не встала на место, прежняя сохранена: {e}"));
    }
    let _ = fs::remove_dir_all(old);
    Ok(())
}

/// Доводит до порядка установку, прерванную выключением или сбоем.
fn recover(dir: &Path) {
    for name in ["whisper", "llama"] {
        let d = dir.join(name);
        let (new, old) = (d.with_extension("new"), d.with_extension("old"));
        if old.is_dir() {
            // Сбой случился между двумя переименованиями: новой папки на месте ещё нет.
            if !d.exists() {
                let _ = fs::rename(&old, &d);
            } else {
                let _ = fs::remove_dir_all(&old);
            }
        }
        let _ = fs::remove_dir_all(&new);
        // Журналы прежних версий могли содержать переведённый текст.
        let _ = fs::remove_file(dir.join(format!("{name}.log")));
    }
    for d in [dir.to_path_buf(), dir.join("models")] {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            // Недокачанная модель продолжится с того же места, если такую ещё скачивают.
            let known = e.file_name().to_str().is_some_and(|n| pins::models().any(|p| n.strip_suffix(".part") == Some(p.file)));
            if e.path().extension().is_some_and(|x| x == "part") && !known {
                let _ = fs::remove_file(e.path());
            }
        }
    }
}

impl Drop for Engines {
    fn drop(&mut self) {
        self.stop_all();
    }
}

fn kill(s: &mut Option<Server>) {
    if let Some(mut s) = s.take() {
        let _ = s.child.kill();
        let _ = s.child.wait();
    }
}

fn find_file(dir: &Path, name: &str, depth: u8) -> Option<PathBuf> {
    let mut dirs = vec![];
    for e in fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            dirs.push(p);
        } else if e.file_name().eq_ignore_ascii_case(name) {
            return Some(p);
        }
    }
    if depth == 0 {
        return None;
    }
    dirs.iter().find_map(|d| find_file(d, name, depth - 1))
}

/// Windows сама закроет дочерние процессы, даже если браузер аварийно завершится.
#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::*;

    pub struct Job(HANDLE);
    // SAFETY: дескриптор задания можно использовать из любого потока.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        pub fn new() -> Option<Self> {
            // SAFETY: структура нужного размера живёт до конца вызова.
            unsafe {
                let h = CreateJobObjectW(None, None).ok()?;
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(
                    h,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    std::mem::size_of_val(&info) as u32,
                )
                .ok()?;
                Some(Self(h))
            }
        }
        pub fn adopt(&self, c: &std::process::Child) {
            // SAFETY: оба дескриптора действительны.
            unsafe {
                let _ = AssignProcessToJobObject(self.0, HANDLE(c.as_raw_handle()));
            }
        }
    }
    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: закрываем собственный дескриптор один раз.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> PathBuf {
        std::env::temp_dir().join(format!("vigil-eng-{}", crate::random_u64()))
    }

    fn sha(b: &[u8]) -> String {
        let mut h = Sha256::new();
        h.update(b);
        hex(h)
    }

    fn leak(s: String) -> &'static str {
        Box::leak(s.into_boxed_str())
    }

    fn zip(at: &Path, files: &[(&str, &str)]) {
        let mut z = zip::ZipWriter::new(fs::File::create(at).unwrap());
        for (n, body) in files {
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(body.as_bytes()).unwrap();
        }
        z.finish().unwrap();
    }

    fn server() -> &'static str {
        leak(format!("Release/whisper-server{EXE}"))
    }

    #[test]
    fn missing_models_give_a_useful_error() {
        let e = Engines::new(&dir()).endpoint(Kind::Whisper).map(|_| ()).unwrap_err();
        assert!(e.contains("Настройки"), "{e}");
    }

    #[test]
    fn corrupted_download_is_deleted_and_working_model_stays() {
        let (url, _) = crate::testserver::start(|_, _| "подменённый файл".into());
        let e = Engines::new(&dir());
        let models = e.dir.join("models");
        fs::create_dir_all(&models).unwrap();
        fs::write(models.join("m.bin"), "рабочая").unwrap();
        let good = "настоящий файл";
        for (size, sum) in [(good.len(), sha(good.as_bytes())), ("подменённый файл".len(), sha(good.as_bytes())), (4, sha("подм".as_bytes()))] {
            let pin = Pin { label: "Модель", file: "m.bin", url: leak(url.clone()), size: size as u64, sha256: leak(sum) };
            let err = e.fetch_model(&pin, &|_, _, _| ()).unwrap_err();
            assert!(err.contains("повреждённым"), "{err}");
            assert_eq!(fs::read_to_string(models.join("m.bin")).unwrap(), "рабочая");
            assert!(!models.join("m.bin.part").exists());
        }
        // Правильный файл принимается и записывается как проверенный.
        let body = "подменённый файл";
        let pin = Pin { label: "Модель", file: "m.bin", url: leak(url), size: body.len() as u64, sha256: leak(sha(body.as_bytes())) };
        e.fetch_model(&pin, &|_, _, _| ()).unwrap();
        assert_eq!(e.model_health(Some(models.join("m.bin"))), Health::Checked);
        fs::write(models.join("m.bin"), "испортился").unwrap();
        assert_eq!(e.model_health(Some(models.join("m.bin"))), Health::Broken);
    }

    #[test]
    fn cancelled_download_does_not_start_again() {
        let (url, _) = crate::testserver::start(|_, _| "x".into());
        let e = Engines::new(&dir());
        fs::create_dir_all(&e.dir).unwrap();
        e.cancel_install();
        let pin = Pin { label: "Файл", file: "f", url: leak(url), size: 1, sha256: leak(sha(b"x")) };
        assert!(e.fetch(&pin, &e.dir.join("f.part"), &|_, _, _| ()).unwrap_err().contains("остановлена"));
        assert!(!e.dir.join("f.part").exists());
    }

    #[test]
    fn archive_cannot_write_outside_its_folder() {
        let d = dir();
        fs::create_dir_all(&d).unwrap();
        for bad in ["../evil.exe", "a/../../evil.exe", "/evil.exe", "C:/evil.exe", "..\\evil.exe"] {
            let (z, to) = (d.join("a.zip"), d.join("in/out"));
            let _ = fs::remove_dir_all(d.join("in"));
            zip(&z, &[("ok.txt", "1"), (bad, "2")]);
            let r = unpack(&z, &to);
            assert!(!d.join("evil.exe").exists() && !d.join("in/evil.exe").exists(), "{bad}");
            assert!(r.is_err() || to.join("evil.exe").exists() || fs::read_dir(&to).unwrap().count() == 2, "{bad}");
        }
    }

    #[test]
    fn broken_archive_keeps_the_working_engine() {
        let e = Engines::new(&dir());
        let (w, z) = (e.dir.join("whisper"), e.dir.join("a.zip"));
        fs::create_dir_all(w.join("Release")).unwrap();
        fs::write(w.join(server()), "старый").unwrap();
        assert_eq!(e.engine_health(Kind::Whisper, true), Health::Manual, "положен вручную");
        fs::write(&z, "это не архив").unwrap();
        assert!(e.unpack_engine(Kind::Whisper, &z).is_err());
        zip(&z, &[("Release/readme.txt", "без программы")]);
        assert!(e.unpack_engine(Kind::Whisper, &z).unwrap_err().contains("нет whisper-server"));
        assert_eq!(fs::read_to_string(w.join(server())).unwrap(), "старый");
        assert!(!e.dir.join("whisper.new").exists());

        zip(&z, &[(server(), "новый"), ("Release/ggml.dll", "библиотека")]);
        e.unpack_engine(Kind::Whisper, &z).unwrap();
        assert_eq!(e.engine_health(Kind::Whisper, true), Health::Checked);
        // Подмена того же размера видна по сумме, и такой движок не запустится.
        fs::write(w.join("Release/ggml.dll"), "библиотекА").unwrap();
        assert_eq!(e.engine_health(Kind::Whisper, false), Health::Checked);
        assert_eq!(e.engine_health(Kind::Whisper, true), Health::Broken);
        let err = e.endpoint(Kind::Whisper).map(|_| ()).unwrap_err();
        assert!(err.contains("повреждены"), "{err}");
    }

    /// Поддельный движок: с видеокартой падает, без неё отвечает.
    #[cfg(unix)]
    #[test]
    fn broken_gpu_falls_back_to_the_processor_and_says_why() {
        use std::os::unix::fs::PermissionsExt;
        let e = Engines::new(&dir());
        fs::create_dir_all(e.dir.join("models")).unwrap();
        fs::create_dir_all(e.dir.join("llama")).unwrap();
        fs::write(e.dir.join("models/m.gguf"), "m").unwrap();
        let exe = e.dir.join("llama/llama-server");
        fs::write(&exe, r#"#!/usr/bin/env python3
import sys, http.server
a = sys.argv
if a[a.index('-ngl') + 1] != '0':
    print('ggml_vulkan: Device memory allocation failed', file=sys.stderr); sys.exit(1)
open(__file__ + '.args', 'a').write(' '.join(a[1:]) + chr(10))
class H(http.server.BaseHTTPRequestHandler):
    def log_message(s, *x): pass
    def do_GET(s): s.send_response(200); s.send_header('content-length', '0'); s.end_headers()
http.server.HTTPServer(('127.0.0.1', int(a[a.index('--port') + 1])), H).serve_forever()
"#).unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        let first = e.endpoint(Kind::Llama).unwrap();
        let now = e.running();
        assert!(now["refused"].as_str().unwrap().contains("memory allocation failed"), "{now}");
        assert_eq!((now["mt"]["gpu"].as_bool(), now["mt"]["asked"].as_bool()), (Some(false), Some(false)));
        // Повторное обращение не запускает движок заново, смена режима запускает один раз.
        assert_eq!(e.endpoint(Kind::Llama).unwrap().base, first.base);
        let eco = Plan::new(&Voice::default(), "eco", 16, false);
        e.set_plan(eco);
        assert_ne!(e.endpoint(Kind::Llama).unwrap().base, first.base);
        let runs = fs::read_to_string(e.dir.join("llama/llama-server.args")).unwrap();
        let runs: Vec<&str> = runs.lines().collect();
        assert_eq!(runs.len(), 2);
        assert!(runs[0].contains("-c 4096 -np 2") && runs[0].contains("-kvu") && !runs[1].contains("-kvu") && runs[1].contains("-c 4096 -np 1") && runs[1].contains("-t 4"), "{runs:?}");
        assert!(runs.iter().all(|r| r.contains("--cache-ram 0") && r.contains("--poll 0") && r.contains("-ngl 0")));
    }

    /// Сервер, который каждый раз обрывает связь на середине остатка.
    fn flaky(body: &'static [u8], ranges: bool) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/m", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let mut s = s;
                let mut buf = [0u8; 4096];
                let n = s.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                let from = head.lines().find_map(|l| l.strip_prefix("range: bytes=")?.trim_end_matches('-').parse::<usize>().ok()).filter(|_| ranges);
                let at = from.unwrap_or(0);
                let rest = &body[at..];
                let line = from.map_or("200 OK".to_string(), |a| format!("206 Partial Content\r\ncontent-range: bytes {a}-{}/{}", body.len() - 1, body.len()));
                let _ = write!(s, "HTTP/1.1 {line}\r\nconnection: close\r\ncontent-length: {}\r\n\r\n", rest.len());
                let _ = s.write_all(&rest[..if ranges { rest.len().div_ceil(2) } else { rest.len() }]);
            }
        });
        url
    }

    #[test]
    fn broken_download_continues_from_the_same_place() {
        let body: &'static [u8] = Box::leak((0..900u32).flat_map(|i| i.to_le_bytes()).collect::<Vec<u8>>().into_boxed_slice());
        let e = Engines::new(&dir());
        fs::create_dir_all(&e.dir).unwrap();
        let part = e.dir.join("m.part");
        for ranges in [true, false] {
            let pin = Pin { label: "Модель", file: "m", url: leak(flaky(body, ranges)), size: body.len() as u64, sha256: leak(sha(body)) };
            // Начало уже скачано раньше. Сайт, который не умеет продолжать, отдаёт всё сначала.
            fs::write(&part, &body[..700]).unwrap();
            e.fetch(&pin, &part, &|_, _, _| ()).unwrap();
            assert_eq!(fs::read(&part).unwrap(), body, "продолжение: {ranges}");
        }
        // Начало от другого файла: сумма не сойдётся, и такой файл не останется.
        fs::write(&part, vec![7u8; 700]).unwrap();
        let pin = Pin { label: "Модель", file: "m", url: leak(flaky(body, true)), size: body.len() as u64, sha256: leak(sha(body)) };
        assert!(e.fetch(&pin, &part, &|_, _, _| ()).unwrap_err().contains("повреждённым"));
        assert!(!part.exists());
    }

    #[test]
    fn chosen_model_wins_but_translation_works_with_any() {
        let e = Engines::new(&dir());
        let m = e.dir.join("models");
        fs::create_dir_all(&m).unwrap();
        let (small, big) = (pins::translator("fast").file, pins::translator("best").file);
        fs::write(m.join(small), "1").unwrap();
        assert!(e.mt_chosen("best").is_none() && e.mt_model("best").unwrap().ends_with(small));
        assert!(e.spare("best").is_empty(), "единственная рабочая модель не лишняя");
        fs::write(m.join(big), "22").unwrap();
        assert!(e.mt_model("best").unwrap().ends_with(big) && e.mt_model("fast").unwrap().ends_with(small));
        e.drop_spare("best").unwrap();
        assert!(m.join(big).exists() && !m.join(small).exists());
    }

    #[test]
    fn unfinished_download_explains_itself() {
        let d = dir();
        let e = Engines::new(&d);
        fs::create_dir_all(&e.dir).unwrap();
        let part = e.dir.join("m.part");
        let pin = |url: &str| Pin { label: "Модель перевода", file: "m", url: Box::leak(url.to_string().into_boxed_str()), size: 9, sha256: "00" };
        let (url, _) = crate::testserver::start(|_, _| "12345".into());
        let r = e.fetch(&pin(&url), &part, &|_, _, _| {}).unwrap_err();
        assert!(r.contains("продолжится") && r.contains("Скачать модели"), "{r}");
        let r = e.fetch(&pin("http://127.0.0.1:1/m"), &part, &|_, _, _| {}).unwrap_err();
        assert!(r.contains("нет связи с 127.0.0.1") && r.contains("Проверьте интернет"), "{r}");
        assert!(disk("Модель", &std::io::Error::from(std::io::ErrorKind::StorageFull)).contains("закончилось место"));
        assert_eq!((gb(1_133_080_448).as_str(), gb(59_707_625).as_str()), ("1,1 ГБ", "57 МБ"));
    }

    #[test]
    #[cfg(unix)]
    fn closing_does_not_wait_for_a_model_that_is_still_loading() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir();
        let e = Engines::new(&d);
        fs::create_dir_all(e.dir.join("llama")).unwrap();
        fs::create_dir_all(e.dir.join("models")).unwrap();
        fs::write(e.dir.join("models/m.gguf"), "x").unwrap();
        let exe = e.dir.join("llama/llama-server");
        fs::write(&exe, "#!/bin/sh\necho $$ > \"$0.pid\"\nexec sleep 60\n").unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        let e2 = e.clone();
        let t = std::thread::spawn(move || e2.endpoint(Kind::Llama).map(|_| ()));
        let pid = loop {
            match fs::read_to_string(e.dir.join("llama/llama-server.pid")).ok().filter(|p| p.ends_with('\n')) {
                Some(p) => break p.trim().to_string(),
                None => std::thread::sleep(Duration::from_millis(20)),
            }
        };
        let at = Instant::now();
        e.close();
        assert!(at.elapsed() < Duration::from_secs(5));
        assert_eq!(t.join().unwrap(), Err(CLOSING.into()));
        assert!(!Path::new(&format!("/proc/{pid}")).exists());
        assert_eq!(e.endpoint(Kind::Llama).map(|_| ()), Err(CLOSING.into()));
    }

    #[test]
    fn interrupted_install_is_rolled_back_on_start() {
        let d = dir();
        let ai = d.join("ai");
        fs::create_dir_all(ai.join("whisper.old/Release")).unwrap();
        fs::write(ai.join("whisper.old").join(server()), "рабочий").unwrap();
        fs::create_dir_all(ai.join("whisper.new")).unwrap();
        fs::create_dir_all(ai.join("models")).unwrap();
        fs::write(ai.join("models/m.gguf.part"), "половина").unwrap();
        fs::write(ai.join("llama.log"), "текст").unwrap();
        let e = Engines::new(&d);
        assert_eq!(e.engine_health(Kind::Whisper, true), Health::Manual);
        for gone in ["whisper.old", "whisper.new", "models/m.gguf.part", "llama.log"] {
            assert!(!ai.join(gone).exists(), "{gone}");
        }
    }

    #[test]
    fn models_put_by_hand_are_found_and_named_so() {
        let e = Engines::new(&dir());
        let m = e.dir.join("models");
        fs::create_dir_all(&m).unwrap();
        fs::write(m.join("ggml-small-q5_1.bin"), "a").unwrap();
        fs::write(m.join("my-own.gguf"), "b").unwrap();
        fs::create_dir_all(e.dir.join("whisper")).unwrap();
        fs::write(e.dir.join(format!("whisper/whisper-server{EXE}")), "c").unwrap();
        let s = e.status("balanced", "fast");
        assert_eq!((s["stt"].as_bool(), s["mt"].as_bool()), (Some(true), Some(false)));
        let health: Vec<&str> = s["parts"].as_array().unwrap().iter().map(|p| p["health"].as_str().unwrap()).collect();
        assert_eq!(health, ["manual", "manual", "missing", "missing", "manual"]);
        assert_eq!(s["vad"].as_bool(), Some(false));
    }

    /// Поддельный движок речи. `old` не знает ключа детектора, `sick` не справляется с запросом, где он включён.
    #[cfg(unix)]
    fn listener(kind: &str, detector: bool) -> crate::voice::ai::Ai {
        use std::os::unix::fs::PermissionsExt;
        let d = dir();
        let e = Engines::new(&d);
        fs::create_dir_all(e.dir.join("models")).unwrap();
        fs::create_dir_all(e.dir.join("whisper")).unwrap();
        fs::write(e.dir.join("models/ggml-small-q5_1.bin"), "m").unwrap();
        if detector {
            fs::write(e.detector(), "d").unwrap();
        }
        let exe = e.dir.join("whisper/whisper-server");
        fs::write(&exe, r#"#!/usr/bin/env python3
import sys, http.server
a = sys.argv
KIND = '@'
open(__file__ + '.log', 'a').write('start ' + ' '.join(a[1:]) + chr(10))
if KIND == 'old' and '-vm' in a:
    print('error: unknown argument: -vm', file=sys.stderr); sys.exit(1)
class H(http.server.BaseHTTPRequestHandler):
    def log_message(s, *x): pass
    def do_POST(s):
        body = s.rfile.read(int(s.headers['content-length']))
        i = body.find(b'name="vad"')
        vad = body[i:].split(b'\r\n')[2].decode() if i >= 0 else 'none'
        open(__file__ + '.log', 'a').write('vad ' + vad + chr(10))
        bad = KIND == 'sick' and vad == 'true'
        out = b'{"error":"failed to process audio"}' if bad else b'{"text":"' + (b'' if vad == 'true' else b'hello') + b'","language":"english"}'
        s.send_response(500 if bad else 200); s.send_header('content-length', str(len(out))); s.end_headers(); s.wfile.write(out)
http.server.HTTPServer(('127.0.0.1', int(a[a.index('--port') + 1])), H).serve_forever()
"#.replace('@', kind)).unwrap();
        fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
        crate::voice::ai::Ai::new(Arc::default(), e, d)
    }

    #[cfg(unix)]
    fn story(ai: &crate::voice::ai::Ai) -> (usize, Vec<String>) {
        let log = fs::read_to_string(ai.engines.dir.join("whisper/whisper-server.log")).unwrap();
        (log.lines().filter(|l| l.starts_with("start")).count(), log.lines().filter_map(|l| l.strip_prefix("vad ").map(String::from)).collect())
    }

    #[cfg(unix)]
    #[test]
    fn detector_is_asked_about_live_sound_but_not_in_a_benchmark() {
        let (ai, wav) = (listener("new", true), crate::voice::segment::wav(&[0.1; 1600]));
        assert_eq!(ai.transcribe(&wav, &ai.voice()).unwrap().text, "", "без голоса текста нет");
        assert_eq!(ai.transcribe_all(&wav, &ai.voice()).unwrap().text, "hello");
        assert_eq!(story(&ai), (1, vec!["true".into(), "false".into()]));
        // Детектора нет: всё работает как прежде.
        let ai = listener("new", false);
        assert_eq!(ai.transcribe(&wav, &ai.voice()).unwrap().text, "hello");
        assert_eq!(story(&ai), (1, vec!["false".into()]));
    }

    #[cfg(unix)]
    #[test]
    fn failing_detector_never_costs_a_phrase() {
        let wav = crate::voice::segment::wav(&[0.1; 1600]);
        for (kind, asked) in [("sick", vec!["true", "false", "false"]), ("old", vec!["false", "false"])] {
            let ai = listener(kind, true);
            for _ in 0..2 {
                assert_eq!(ai.transcribe(&wav, &ai.voice()).unwrap().text, "hello", "{kind}");
            }
            assert!(!ai.engines.detects());
            assert_eq!(story(&ai), (2, asked.into_iter().map(String::from).collect()), "{kind}");
        }
    }
}
