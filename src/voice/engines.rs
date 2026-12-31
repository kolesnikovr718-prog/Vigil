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
    #[cfg(windows)]
    job: Option<job::Job>,
}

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
    fn mt_model(&self) -> Option<PathBuf> {
        let known = self.dir.join("models").join(pins::TRANSLATOR.file);
        if known.is_file() {
            return Some(known);
        }
        let mut all: Vec<PathBuf> = fs::read_dir(self.dir.join("models"))
            .ok()?
            .filter_map(|e| Some(e.ok()?.path()))
            .filter(|p| p.extension().is_some_and(|x| x == "gguf"))
            .collect();
        all.sort();
        all.into_iter().next()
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
                Kind::Llama => self.mt_model().is_some(),
            }
    }

    pub fn status(&self, quality: &str) -> Value {
        let part = |name: &str, h: Health| json!({"name": name, "health": h.word()});
        json!({
            "parts": [
                part("Движок распознавания", self.engine_health(Kind::Whisper, false)),
                part("Модель речи", self.model_health(Some(self.stt_model(quality)))),
                part("Движок перевода", self.engine_health(Kind::Llama, false)),
                part("Модель перевода", self.model_health(self.mt_model())),
            ],
            "stt": self.ready(Kind::Whisper, quality),
            "mt": self.ready(Kind::Llama, quality),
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
        let signature = match kind {
            Kind::Whisper => format!("{}/{}/{}", plan.quality, plan.gpu, plan.threads),
            Kind::Llama => format!("{}/{}/{}", plan.parallel, plan.gpu, plan.threads),
        };
        if let Some(s) = slot.as_mut() {
            let alive = matches!(s.child.try_wait(), Ok(None));
            if alive && s.signature == signature {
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
            match self.launch(kind, &plan, gpu, signature.clone()) {
                Ok(s) => break s,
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

    fn launch(&self, kind: Kind, plan: &Plan, gpu: bool, signature: String) -> Result<Server, String> {
        let quality = plan.quality.as_str();
        let exe = self.exe(kind).ok_or(HELP)?;
        let model = match kind {
            Kind::Whisper => Some(self.stt_model(quality)),
            Kind::Llama => self.mt_model(),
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
                format!("http://127.0.0.1:{port}{path}")
            }
            Kind::Llama => {
                c.arg("-m").arg(self.mt_model().ok_or(HELP)?);
                c.args(["-c", &plan.context().to_string(), "-np", &plan.parallel.to_string(), "--api-key", &key]);
                // Без этого сервер складывает в память каждый прошлый запрос, до 8 ГБ. Наши запросы не повторяются.
                c.args(["--cache-ram", "0"]);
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
    pub fn install(&self, qualities: &[&str], gpu: bool, progress: impl Fn(&str, u64, u64)) -> Result<(), String> {
        if self.installing.swap(true, Ordering::SeqCst) {
            return Err("загрузка уже идёт".into());
        }
        self.cancel.store(false, Ordering::Relaxed);
        let r = self.install_inner(qualities, gpu, &progress);
        self.installing.store(false, Ordering::SeqCst);
        r
    }

    /// Чего нет или что испорчено, скачивается заново. Рабочее и положенное вручную не трогаем.
    fn install_inner(&self, qualities: &[&str], gpu: bool, p: &dyn Fn(&str, u64, u64)) -> Result<(), String> {
        let models = self.dir.join("models");
        fs::create_dir_all(&models).map_err(|e| disk("папка моделей", &e))?;
        let bad = |h| matches!(h, Health::Missing | Health::Broken);
        for (kind, pin) in [(Kind::Whisper, &pins::WHISPER), (Kind::Llama, if gpu { &pins::LLAMA_VULKAN } else { &pins::LLAMA_CPU })] {
            if bad(self.engine_health(kind, true)) {
                self.fetch_engine(kind, pin, p)?;
            }
        }
        for q in qualities {
            let stt = pins::speech(q);
            if bad(self.model_health(Some(models.join(stt.file)))) {
                self.fetch_model(stt, p)?;
            }
        }
        if bad(self.model_health(self.mt_model())) {
            self.fetch_model(&pins::TRANSLATOR, p)?;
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

    /// Скачивает во временный файл и сверяет размер и сумму. При любой неудаче файл удаляется.
    fn fetch(&self, pin: &Pin, part: &Path, p: &dyn Fn(&str, u64, u64)) -> Result<(), String> {
        let r = self.fetch_to(pin, part, p);
        if r.is_err() {
            let _ = fs::remove_file(part);
        }
        r
    }

    fn fetch_to(&self, pin: &Pin, part: &Path, p: &dyn Fn(&str, u64, u64)) -> Result<(), String> {
        let label = pin.label;
        // Модели ещё нужно место, чтобы встать рядом с прежней, а архиву, чтобы распаковаться.
        let need = pin.size + pin.size / 2;
        if let Some(have) = free_space(part.parent().unwrap_or(&self.dir)).filter(|h| *h < need) {
            return Err(format!("{label}: не хватает места на диске. Нужно {}, свободно {}. Освободите место и нажмите «Скачать модели» ещё раз", gb(need), gb(have)));
        }
        let mut res = http::agent().get(pin.url).call().map_err(|e| format!("{label}: нет связи с {}. Проверьте интернет и нажмите «Скачать модели» ещё раз: уже готовые части заново не скачиваются ({e})", site(pin.url)))?;
        if !res.status().is_success() {
            return Err(format!("{label}: {} ответил кодом {}. Попробуйте позже", site(pin.url), res.status().as_u16()));
        }
        let mut src = res.body_mut().as_reader();
        let mut dst = fs::File::create(part).map_err(|e| disk(label, &e))?;
        let (mut hash, mut buf, mut done) = (Sha256::new(), vec![0u8; 256 << 10], 0u64);
        let mut last = Instant::now();
        p(label, 0, pin.size);
        loop {
            if self.cancel.load(Ordering::Relaxed) {
                return Err("загрузка отменена".into());
            }
            let n = src.read(&mut buf).map_err(|e| format!("{label}: связь оборвалась, получено {} из {}. Нажмите «Скачать модели» ещё раз ({e})", gb(done), gb(pin.size)))?;
            if n == 0 {
                break;
            }
            done += n as u64;
            if done > pin.size {
                break; // лишнее на диск не пишем
            }
            hash.update(&buf[..n]);
            dst.write_all(&buf[..n]).map_err(|e| disk(label, &e))?;
            if last.elapsed() > Duration::from_millis(250) {
                p(label, done, pin.size);
                last = Instant::now();
            }
        }
        dst.sync_all().map_err(|e| disk(label, &e))?;
        if done < pin.size {
            return Err(format!("{label}: пришло {} из {}, неполный файл удалён. Прежняя установка не тронута, нажмите «Скачать модели» ещё раз", gb(done), gb(pin.size)));
        }
        if done != pin.size || hex(hash) != pin.sha256 {
            return Err(format!("{label}: файл пришёл повреждённым или подменённым и удалён. Прежняя установка не тронута, попробуйте ещё раз"));
        }
        p(label, done, pin.size);
        Ok(())
    }
}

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

/// Распаковывает архив строго внутрь `to`. Возвращает список файлов с их суммами.
fn unpack(zip: &Path, to: &Path) -> Result<Value, String> {
    let e = |e: std::io::Error| e.to_string();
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
            if e.path().extension().is_some_and(|x| x == "part") {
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
    fn cancelled_download_leaves_nothing_behind() {
        let (url, _) = crate::testserver::start(|_, _| "x".into());
        let e = Engines::new(&dir());
        fs::create_dir_all(&e.dir).unwrap();
        e.cancel_install();
        let pin = Pin { label: "Файл", file: "f", url: leak(url), size: 1, sha256: leak(sha(b"x")) };
        assert!(e.fetch(&pin, &e.dir.join("f.part"), &|_, _, _| ()).unwrap_err().contains("отменена"));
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
        assert!(runs[0].contains("-np 2") && runs[1].contains("-c 4096 -np 1") && runs[1].contains("-t 4"), "{runs:?}");
        assert!(runs.iter().all(|r| r.contains("--cache-ram 0") && r.contains("-ngl 0")));
    }

    #[test]
    fn unfinished_download_explains_itself_and_leaves_no_trace() {
        let d = dir();
        let e = Engines::new(&d);
        fs::create_dir_all(&e.dir).unwrap();
        let part = e.dir.join("m.part");
        let pin = |url: &str| Pin { label: "Модель перевода", file: "m", url: Box::leak(url.to_string().into_boxed_str()), size: 9, sha256: "00" };
        let (url, _) = crate::testserver::start(|_, _| "12345".into());
        let r = e.fetch(&pin(&url), &part, &|_, _, _| {}).unwrap_err();
        assert!(r.contains("неполный файл удалён") && r.contains("Скачать модели"), "{r}");
        let r = e.fetch(&pin("http://127.0.0.1:1/m"), &part, &|_, _, _| {}).unwrap_err();
        assert!(r.contains("нет связи с 127.0.0.1") && r.contains("Проверьте интернет"), "{r}");
        assert!(!part.exists());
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
        let s = e.status("balanced");
        assert_eq!((s["stt"].as_bool(), s["mt"].as_bool()), (Some(true), Some(false)));
        let health: Vec<&str> = s["parts"].as_array().unwrap().iter().map(|p| p["health"].as_str().unwrap()).collect();
        assert_eq!(health, ["manual", "manual", "missing", "manual"]);
    }
}
