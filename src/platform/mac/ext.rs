//! Расширения через WebKit (macOS 15.4 и новее). Движок не помнит их между запусками, поэтому Vigil загружает их сам.
use crate::platform::{ExtAsk, ExtDone};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyClass;
use objc2::MainThreadMarker;
use objc2_foundation::{NSError, NSString, NSURL};
use objc2_web_kit::{WKWebExtension, WKWebExtensionContext, WKWebExtensionContextPermissionStatus, WKWebExtensionController, WKWebViewConfiguration};
use std::cell::{Cell, OnceCell, RefCell};

struct One {
    id: String,
    name: String,
    on: bool,
    it: Retained<WKWebExtensionContext>,
}

thread_local! {
    static HOST: OnceCell<Option<Retained<WKWebExtensionController>>> = const { OnceCell::new() };
    static ALL: RefCell<Vec<One>> = const { RefCell::new(vec![]) };
}

fn host() -> Option<Retained<WKWebExtensionController>> {
    let mtm = MainThreadMarker::new()?;
    // SAFETY: класс проверен, поток тот самый.
    HOST.with(|h| h.get_or_init(|| AnyClass::get(c"WKWebExtensionController").map(|_| unsafe { WKWebExtensionController::new(mtm) })).clone())
}

/// Настройки страницы сайта, в которой работают расширения. Приватным вкладкам и своим страницам её не даём.
pub fn page() -> Option<Retained<WKWebViewConfiguration>> {
    let (h, mtm) = (host()?, MainThreadMarker::new()?);
    // SAFETY: как выше.
    unsafe {
        let c = WKWebViewConfiguration::new(mtm);
        c.setWebExtensionController(Some(&h));
        Some(c)
    }
}

fn why(e: &NSError) -> String {
    e.localizedDescription().to_string()
}

pub fn extension(ask: ExtAsk, done: ExtDone) {
    let (Some(h), Some(mtm)) = (host(), MainThreadMarker::new()) else { return done(Err("расширения требуют macOS 15.4 или новее".into())) };
    let lost = || Err("движок не нашёл это расширение".to_string());
    match ask {
        ExtAsk::List => done(Ok(ALL.with(|a| a.borrow().iter().map(|x| (x.id.clone(), x.name.clone(), x.on)).collect()))),
        ExtAsk::Set(id, on) => done(ALL.with(|a| {
            let mut a = a.borrow_mut();
            let Some(x) = a.iter_mut().find(|x| x.id == id) else { return lost() };
            if x.on != on {
                // SAFETY: контекст жив и принадлежит этому потоку.
                unsafe { if on { h.loadExtensionContext_error(&x.it) } else { h.unloadExtensionContext_error(&x.it) } }.map_err(|e| why(&e))?;
                x.on = on;
            }
            Ok(vec![])
        })),
        ExtAsk::Remove(id) => done(ALL.with(|a| {
            let mut a = a.borrow_mut();
            if let Some(i) = a.iter().position(|x| x.id == id) {
                let x = a.remove(i);
                if x.on {
                    // SAFETY: как выше.
                    unsafe { h.unloadExtensionContext_error(&x.it) }.map_err(|e| why(&e))?;
                }
            }
            Ok(vec![])
        })),
        ExtAsk::Add(path) => {
            let id = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let done = Cell::new(Some(done));
            let ready = RcBlock::new(move |e: *mut WKWebExtension, err: *mut NSError| {
                let Some(done) = done.take() else { return };
                // SAFETY: ответ приходит в поток окна с живыми объектами.
                let r = unsafe {
                    match (e.as_ref(), err.as_ref()) {
                        (Some(e), _) => add(&h, e, id.clone()),
                        (None, Some(x)) => Err(why(x)),
                        _ => Err("движок отказался установить расширение".into()),
                    }
                };
                done(r);
            });
            // SAFETY: путь к папке, вызов из потока окна.
            unsafe { WKWebExtension::extensionWithResourceBaseURL_completionHandler(&NSURL::fileURLWithPath_isDirectory(&NSString::from_str(&path.to_string_lossy()), true), &ready, mtm) };
        }
    }
}

/// Человек уже согласился на всё, что просит расширение: об этом была карточка перед установкой.
unsafe fn add(h: &WKWebExtensionController, e: &WKWebExtension, id: String) -> Result<Vec<(String, String, bool)>, String> {
    let c = WKWebExtensionContext::contextForExtension(e);
    c.setUniqueIdentifier(&NSString::from_str(&id));
    let yes = WKWebExtensionContextPermissionStatus::GrantedExplicitly;
    e.requestedPermissions().iter().for_each(|p| c.setPermissionStatus_forPermission(yes, &p));
    e.allRequestedMatchPatterns().iter().for_each(|p| c.setPermissionStatus_forMatchPattern(yes, &p));
    ALL.with(|a| {
        let mut a = a.borrow_mut();
        // Обновление: прежняя версия уходит до новой.
        if let Some(i) = a.iter().position(|x| x.id == id) {
            let old = a.remove(i);
            let _ = h.unloadExtensionContext_error(&old.it);
        }
        h.loadExtensionContext_error(&c).map_err(|e| why(&e))?;
        let name = e.displayName().map(|n| n.to_string()).unwrap_or_else(|| id.clone());
        a.push(One { id: id.clone(), name: name.clone(), on: true, it: c });
        Ok(vec![(id, name, true)])
    })
}
