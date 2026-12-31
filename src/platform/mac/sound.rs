//! Звук браузера и распознавание речи средствами macOS.
//! Запись берётся только у процесса страниц: ни микрофон, ни другие программы сюда не попадают.
use crate::voice::segment::Downsampler;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{msg_send, AnyThread};
use objc2_foundation::{NSArray, NSBundle, NSData, NSError, NSLocale, NSNumber, NSOperationQueue, NSString, NSURL};
use std::collections::VecDeque;
use std::ffi::{c_char, c_void, CStr};
use std::ptr::null;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::Duration;

#[repr(C)]
struct Address(u32, u32, u32);
#[repr(C)]
struct Buffer {
    channels: u32,
    bytes: u32,
    data: *const f32,
}
#[repr(C)]
struct Buffers {
    n: u32,
    first: Buffer,
}
type Proc = extern "C" fn(u32, *const c_void, *const Buffers, *const c_void, *mut c_void, *const c_void, *mut c_void) -> i32;

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectGetPropertyData(id: u32, a: *const Address, qs: u32, q: *const c_void, size: *mut u32, out: *mut c_void) -> i32;
    fn AudioHardwareCreateAggregateDevice(d: *const AnyObject, id: *mut u32) -> i32;
    fn AudioHardwareDestroyAggregateDevice(id: u32) -> i32;
    fn AudioDeviceCreateIOProcID(d: u32, f: Proc, me: *mut c_void, id: *mut *mut c_void) -> i32;
    fn AudioDeviceDestroyIOProcID(d: u32, id: *mut c_void) -> i32;
    fn AudioDeviceStart(d: u32, id: *mut c_void) -> i32;
    fn AudioDeviceStop(d: u32, id: *mut c_void) -> i32;
}
extern "C" {
    fn dlsym(h: *mut c_void, name: *const c_char) -> *mut c_void;
}

const fn code(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}

/// Функции, которых нет в старых macOS: обычная ссылка на них не дала бы программе запуститься.
fn find(name: &CStr) -> Option<*mut c_void> {
    // SAFETY: -2 означает поиск во всех загруженных библиотеках.
    let p = unsafe { dlsym(-2isize as *mut c_void, name.as_ptr()) };
    (!p.is_null()).then_some(p)
}

fn check(what: &str, r: i32) -> Result<(), String> {
    if r == 0 { Ok(()) } else { Err(format!("захват звука, {what}: ошибка {r}. Проверьте «Системные настройки → Конфиденциальность → Запись экрана и системного аудио»")) }
}

/// Номер процесса в звуковой системе. Появляется, только когда процесс начал играть звук.
fn object(pid: u32) -> Option<u32> {
    let (a, pid, mut id, mut size) = (Address(code(b"id2p"), code(b"glob"), 0), pid as i32, 0u32, 4u32);
    // SAFETY: размеры буферов совпадают с объявленными.
    let r = unsafe { AudioObjectGetPropertyData(1, &a, 4, &pid as *const _ as *const _, &mut size, &mut id as *mut _ as *mut _) };
    (r == 0 && id != 0).then_some(id)
}

/// Всё, что создано для записи. Снимается в обратном порядке, даже если на полпути случилась ошибка.
#[derive(Default)]
struct Tap {
    tap: u32,
    device: u32,
    proc: Option<*mut c_void>,
}
impl Drop for Tap {
    fn drop(&mut self) {
        // SAFETY: номера получены от системы и ещё не освобождены.
        unsafe {
            if let Some(p) = self.proc {
                AudioDeviceStop(self.device, p);
                AudioDeviceDestroyIOProcID(self.device, p);
            }
            if self.device != 0 {
                AudioHardwareDestroyAggregateDevice(self.device);
            }
            if let Some(f) = find(c"AudioHardwareDestroyProcessTap").filter(|_| self.tap != 0) {
                std::mem::transmute::<*mut c_void, extern "C" fn(u32) -> i32>(f)(self.tap);
            }
        }
    }
}

/// Сюда складывает звук системный поток. Дольше двух секунд не копим.
static HEARD: Mutex<VecDeque<f32>> = Mutex::new(VecDeque::new());

extern "C" fn take(_: u32, _: *const c_void, input: *const Buffers, _: *const c_void, _: *mut c_void, _: *const c_void, _: *mut c_void) -> i32 {
    // SAFETY: система передаёт живой список буферов с дробными числами.
    unsafe {
        let Some(b) = input.as_ref().filter(|b| b.n > 0 && !b.first.data.is_null()) else { return 0 };
        let pcm = std::slice::from_raw_parts(b.first.data, b.first.bytes as usize / 4);
        // Звуковой поток ждать нельзя: занято — пропускаем кусочек.
        if let Ok(mut q) = HEARD.try_lock() {
            if b.first.channels == 1 { q.extend(pcm.iter().flat_map(|x| [*x, *x])) } else { q.extend(pcm.chunks_exact(b.first.channels.max(2) as usize).flat_map(|c| [c[0], c[1]])) }
            let extra = q.len().saturating_sub(192_000);
            q.drain(..extra);
        }
    }
    0
}

/// Приводит частоту к 48 кГц: дальше звук прореживается втрое.
pub fn to_48k(x: &[f32], rate: f64) -> Vec<f32> {
    let frames = x.len() / 2;
    if (rate - 48_000.0).abs() < 1.0 || frames < 2 {
        return x.to_vec();
    }
    let step = rate / 48_000.0;
    (0..(frames as f64 / step) as usize)
        .flat_map(|i| {
            let at = i as f64 * step;
            let (a, k) = ((at as usize).min(frames - 1), at.fract() as f32);
            let b = (a + 1).min(frames - 1);
            [x[a * 2] * (1.0 - k) + x[b * 2] * k, x[a * 2 + 1] * (1.0 - k) + x[b * 2 + 1] * k]
        })
        .collect()
}

pub fn capture(pid: u32, stop: &AtomicBool, mut sink: impl FnMut(&[f32])) -> Result<(), String> {
    let (Some(make), Some(kind)) = (find(c"AudioHardwareCreateProcessTap"), AnyClass::get(c"CATapDescription")) else {
        return Err("перевод на слух требует macOS 14.2 или новее".into());
    };
    if pid == 0 {
        return Err("движок не назвал процесс, который играет звук".into());
    }
    let id = loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        if let Some(o) = object(pid) {
            break o;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let mut t = Tap::default();
    let mut rate = 0f64;
    // SAFETY: классы и методы проверены выше, все указатели живут до конца вызовов.
    unsafe {
        let list = NSArray::from_retained_slice(&[NSNumber::new_u32(id)]);
        let d: *mut AnyObject = msg_send![kind, alloc];
        let d: *mut AnyObject = msg_send![d, initStereoMixdownOfProcesses: &*list];
        let d = Retained::from_raw(d).ok_or("захват звука не создан")?;
        let _: () = msg_send![&*d, setPrivate: true];
        let uuid: Retained<AnyObject> = msg_send![&*d, UUID];
        let uid: Retained<NSString> = msg_send![&*uuid, UUIDString];
        let make: extern "C" fn(*const AnyObject, *mut u32) -> i32 = std::mem::transmute(make);
        check("разрешение", make(&*d, &mut t.tap))?;
        let plan = serde_json::json!({"uid": format!("vigil-{:016x}", crate::random_u64()), "name": "Vigil", "private": 1, "stacked": 0, "tapautostart": 1, "taps": [{"uid": uid.to_string(), "drift": 1}]});
        let data = NSData::with_bytes(plan.to_string().as_bytes());
        let json = AnyClass::get(c"NSJSONSerialization").ok_or("нет NSJSONSerialization")?;
        let plan: Option<Retained<AnyObject>> = msg_send![json, JSONObjectWithData: &*data, options: 0usize, error: std::ptr::null_mut::<*mut NSError>()];
        check("устройство", AudioHardwareCreateAggregateDevice(&*plan.ok_or("захват звука не описан")?, &mut t.device))?;
        let mut size = 8u32;
        AudioObjectGetPropertyData(t.device, &Address(code(b"nsrt"), code(b"glob"), 0), 0, null(), &mut size, &mut rate as *mut _ as *mut _);
        HEARD.lock().unwrap_or_else(|e| e.into_inner()).clear();
        let mut p = std::ptr::null_mut();
        check("поток", AudioDeviceCreateIOProcID(t.device, take, std::ptr::null_mut(), &mut p))?;
        t.proc = Some(p);
        check("запуск", AudioDeviceStart(t.device, p))?;
    }
    let rate = if rate > 1000.0 { rate } else { 48_000.0 };
    let (mut down, mut mono) = (Downsampler::default(), vec![]);
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(100));
        let raw: Vec<f32> = HEARD.lock().unwrap_or_else(|e| e.into_inner()).drain(..).collect();
        // Тишину передаём дальше: иначе последняя фраза ждала бы следующего звука.
        if raw.is_empty() {
            sink(&[0.0; 1600]);
            continue;
        }
        mono.clear();
        down.push(&to_48k(&raw, rate), &mut mono);
        sink(&mono);
    }
    Ok(())
}

// ---------- распознавание ----------

const LOCALES: [(&str, &str); 14] = [
    ("en", "en-US"), ("ru", "ru-RU"), ("de", "de-DE"), ("fr", "fr-FR"), ("es", "es-ES"), ("it", "it-IT"), ("pt", "pt-BR"), ("ja", "ja-JP"),
    ("ko", "ko-KR"), ("zh", "zh-CN"), ("uk", "uk-UA"), ("pl", "pl-PL"), ("tr", "tr-TR"), ("ar", "ar-SA"),
];

fn speech() -> Option<&'static AnyClass> {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    // Библиотека подключается при первом обращении и запуск браузера не замедляет.
    ON.get_or_init(|| {
        let b = NSBundle::bundleWithPath(&NSString::from_str("/System/Library/Frameworks/Speech.framework"));
        // Без описания в Info.plist просьба о разрешении завершила бы программу.
        let told = NSBundle::mainBundle().objectForInfoDictionaryKey(&NSString::from_str("NSSpeechRecognitionUsageDescription")).is_some();
        // SAFETY: системная библиотека.
        told && b.is_some_and(|b| unsafe { b.load() })
    });
    AnyClass::get(c"SFSpeechRecognizer").filter(|_| ON.get() == Some(&true))
}

/// Есть ли в этой macOS распознавание речи, которое работает на самом компьютере.
pub fn hears() -> bool {
    speech().is_some()
}

fn allowed(c: &AnyClass) -> Result<(), String> {
    // SAFETY: методы есть во всех версиях библиотеки.
    let state: isize = unsafe { msg_send![c, authorizationStatus] };
    let state = if state == 0 {
        let (tx, rx) = mpsc::channel();
        let b = RcBlock::new(move |s: isize| {
            let _ = tx.send(s);
        });
        // SAFETY: как выше, блок копирует система.
        unsafe {
            let _: () = msg_send![c, requestAuthorization: &*b];
        }
        rx.recv_timeout(Duration::from_secs(120)).unwrap_or(0)
    } else {
        state
    };
    if state == 3 { Ok(()) } else { Err("macOS не разрешила распознавание речи: «Системные настройки → Конфиденциальность и безопасность → Распознавание речи»".into()) }
}

/// Речь в текст на самом компьютере. В Apple звук не отправляется: без языка на этом Mac будет ошибка.
pub fn recognize(wav: &[u8], lang: &str) -> Result<String, String> {
    let c = speech().ok_or("распознавание речи macOS недоступно")?;
    allowed(c)?;
    let at = std::env::temp_dir().join(format!("vigil-hear-{:016x}.wav", crate::random_u64()));
    crate::config::write_atomic(&at, wav).map_err(|e| e.to_string())?;
    let r = listen(c, &at.to_string_lossy(), lang);
    let _ = std::fs::remove_file(&at);
    r
}

fn listen(c: &AnyClass, path: &str, lang: &str) -> Result<String, String> {
    let code = LOCALES.iter().find(|l| l.0 == lang).map_or(lang, |l| l.1);
    // SAFETY: объекты живут до конца ожидания, ответ приходит в отдельную очередь.
    unsafe {
        let l = NSLocale::initWithLocaleIdentifier(NSLocale::alloc(), &NSString::from_str(code));
        let r: *mut AnyObject = msg_send![c, alloc];
        let r: *mut AnyObject = msg_send![r, initWithLocale: &*l];
        let no = || format!("на этом Mac нет распознавания языка «{lang}» без интернета. Добавьте его: «Системные настройки → Клавиатура → Диктовка → Языки»");
        let r = Retained::from_raw(r).ok_or_else(no)?;
        let local: bool = msg_send![&*r, supportsOnDeviceRecognition];
        if !local {
            return Err(no());
        }
        let _: () = msg_send![&*r, setQueue: &*NSOperationQueue::new()];
        let q: *mut AnyObject = msg_send![AnyClass::get(c"SFSpeechURLRecognitionRequest").ok_or_else(no)?, alloc];
        let q: *mut AnyObject = msg_send![q, initWithURL: &*NSURL::fileURLWithPath(&NSString::from_str(path))];
        let q = Retained::from_raw(q).ok_or_else(no)?;
        let _: () = msg_send![&*q, setRequiresOnDeviceRecognition: true];
        let _: () = msg_send![&*q, setShouldReportPartialResults: false];
        let punct: bool = msg_send![&*q, respondsToSelector: objc2::sel!(setAddsPunctuation:)];
        if punct {
            let _: () = msg_send![&*q, setAddsPunctuation: true];
        }
        let (tx, rx) = mpsc::channel();
        let b = RcBlock::new(move |res: *mut AnyObject, e: *mut NSError| {
            if let Some(e) = e.as_ref() {
                // 1110: речи в записи нет. Это не сбой.
                let _ = tx.send(if e.code() == 1110 { Ok(String::new()) } else { Err(format!("распознавание macOS: {}", e.localizedDescription())) });
            } else if let Some(res) = res.as_ref() {
                let last: bool = msg_send![res, isFinal];
                if last {
                    let best: Retained<AnyObject> = msg_send![res, bestTranscription];
                    let s: Retained<NSString> = msg_send![&*best, formattedString];
                    let _ = tx.send(Ok(s.to_string()));
                }
            }
        });
        let task: Option<Retained<AnyObject>> = msg_send![&*r, recognitionTaskWithRequest: &*q, resultHandler: &*b];
        rx.recv_timeout(Duration::from_secs(20)).unwrap_or_else(|_| {
            if let Some(t) = &task {
                let _: () = msg_send![&**t, cancel];
            }
            Err("распознавание macOS не ответило вовремя".into())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_sample_rates_keep_pitch_and_length() {
        let x: Vec<f32> = (0..44_100).flat_map(|i| { let s = (i as f32 * 440.0 * std::f32::consts::TAU / 44_100.0).sin(); [s, -s] }).collect();
        let y = to_48k(&x, 44_100.0);
        assert!((y.len() as i32 / 2 - 48_000).abs() < 3);
        let ups = |v: &[f32]| v.chunks(2).collect::<Vec<_>>().windows(2).filter(|w| w[0][0] < 0.0 && w[1][0] >= 0.0).count() as i32;
        assert!((ups(&x) - ups(&y)).abs() <= 1);
        assert!(y.chunks(2).all(|c| (c[0] + c[1]).abs() < 1e-5), "каналы не перепутаны");
        assert_eq!(to_48k(&x, 48_000.0), x);
    }

    #[test]
    fn the_tap_api_is_found_and_silent_processes_are_not() {
        assert!(find(c"AudioHardwareCreateProcessTap").is_some() && find(c"VigilNoSuchThing").is_none());
        assert_eq!(object(1), None);
    }
}
