//! Блокировка рекламы в macOS: списки один раз переводятся в правила WebKit, и запросы отменяет сам движок.
use crate::app::UserEvent;
use crate::shield::Shield;
use block2::RcBlock;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject, Sel};
use objc2::{ffi, msg_send, sel, MainThreadMarker};
use objc2_foundation::{NSError, NSString, NSURL};
use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore, WKWebView};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tao::event_loop::EventLoopProxy;

struct Page {
    view: Weak<WKWebView>,
    tab: u32,
    on: bool,
    shield: Arc<Shield>,
    proxy: EventLoopProxy<UserEvent>,
}

thread_local! {
    static RULES: RefCell<Vec<Retained<WKContentRuleList>>> = const { RefCell::new(vec![]) };
    static PAGES: RefCell<Vec<Page>> = const { RefCell::new(vec![]) };
}

fn apply(v: &WKWebView, on: bool) {
    // SAFETY: вызов из потока окна, списки живы.
    unsafe {
        let c = v.configuration().userContentController();
        c.removeAllContentRuleLists();
        if on {
            RULES.with(|r| r.borrow().iter().for_each(|l| c.addContentRuleList(l)));
        }
    }
}

/// Новая вкладка с сайтом. До первого перехода блокировка включена.
pub fn watch(v: &WKWebView, tab: u32, shield: &Arc<Shield>, proxy: &EventLoopProxy<UserEvent>) {
    count_hits(v);
    apply(v, true);
    PAGES.with(|p| {
        let mut p = p.borrow_mut();
        p.retain(|x| x.view.load().is_some());
        p.push(Page { view: Weak::new(v), tab, on: true, shield: shield.clone(), proxy: proxy.clone() });
    });
}

/// Включает или выключает блокировку на странице, если это ещё не так.
pub fn guard(v: &WKWebView, on: bool) {
    let change = PAGES.with(|p| {
        let mut p = p.borrow_mut();
        let x = p.iter_mut().find(|x| x.view.load().is_some_and(|w| std::ptr::eq(&*w, v)));
        x.is_some_and(|x| std::mem::replace(&mut x.on, on) != on)
    });
    if change {
        apply(v, on);
    }
}

/// Почему страница не открылась. None: человек сам остановил загрузку или она превратилась в скачивание.
fn reason(domain: &str, code: isize) -> Option<&'static str> {
    if domain != "NSURLErrorDomain" {
        return None;
    }
    Some(match code {
        -999 | -1012 | -1013 => return None,
        -1009 | -1018 | -1020 => "offline",
        -1003 | -1006 => "dns",
        -1001 => "timeout",
        -1004 => "refused",
        -1005 => "lost",
        -1206..=-1200 | -1022 => "cert",
        _ => "bad",
    })
}

extern "C-unwind" fn failed(_: *mut AnyObject, _: Sel, w: *mut WKWebView, _: *mut AnyObject, e: *mut NSError) {
    // SAFETY: WebKit передаёт живую ошибку.
    let Some(e) = (unsafe { e.as_ref() }) else { return };
    let Some(why) = reason(&e.domain().to_string(), e.code()) else { return };
    let url = e.userInfo().objectForKey(&NSString::from_str("NSErrorFailingURLStringKey")).and_then(|u| u.downcast::<NSString>().ok()).map(|u| u.to_string());
    // Новые версии системы кладут адрес только объектом NSURL.
    let url = url.or_else(|| e.userInfo().objectForKey(&NSString::from_str("NSErrorFailingURLKey")).and_then(|u| u.downcast::<NSURL>().ok()).and_then(|u| u.absoluteString()).map(|u| u.to_string())).unwrap_or_default();
    PAGES.with(|p| {
        if let Some(x) = p.borrow().iter().find(|x| x.view.load().is_some_and(|o| Retained::as_ptr(&o) == w as *const _)) {
            let _ = x.proxy.send_event(UserEvent::Failed(x.tab, url, why));
        }
    });
}

/// Движок сообщает об отменённых запросах закрытым методом делегата. Нет его — просто не будет счётчика.
fn count_hits(v: &WKWebView) {
    extern "C-unwind" fn hit(_: *mut AnyObject, _: Sel, w: *mut WKWebView, _: *mut NSString, action: *mut AnyObject, _: *mut NSURL) {
        // SAFETY: WebKit передаёт живые объекты; наличие метода проверено.
        let blocked = unsafe { action.as_ref() }.is_some_and(|a| unsafe {
            let has: bool = msg_send![a, respondsToSelector: sel!(blockedLoad)];
            has && msg_send![a, blockedLoad]
        });
        if !blocked {
            return;
        }
        PAGES.with(|p| {
            if let Some(x) = p.borrow().iter().find(|x| x.view.load().is_some_and(|o| Retained::as_ptr(&o) == w as *const _)) {
                x.shield.hit(x.tab);
                if x.shield.announce() {
                    let _ = x.proxy.send_event(UserEvent::Blocked(x.tab));
                }
            }
        });
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: метод добавляется к уже созданному классу, его вид совпадает с объявленным в WebKit.
    // Возможности делегата движок запоминает при назначении, поэтому после добавления назначаем его ещё раз.
    unsafe {
        let Some(d) = v.navigationDelegate() else { return };
        let o: &AnyObject = (*d).as_ref();
        ONCE.call_once(|| {
            let f: extern "C-unwind" fn(*mut AnyObject, Sel, *mut WKWebView, *mut NSString, *mut AnyObject, *mut NSURL) = hit;
            let f: objc2::runtime::Imp = std::mem::transmute(f);
            let g: extern "C-unwind" fn(*mut AnyObject, Sel, *mut WKWebView, *mut AnyObject, *mut NSError) = failed;
            let g: objc2::runtime::Imp = std::mem::transmute(g);
            ffi::class_addMethod(o.class() as *const AnyClass as *mut AnyClass, sel!(webView:didFailProvisionalNavigation:withError:), g, c"v@:@@@".as_ptr());
            ffi::class_addMethod(o.class() as *const AnyClass as *mut AnyClass, sel!(_webView:contentRuleListWithIdentifier:performedAction:forURL:), f, c"v@:@@@@".as_ptr());
        });
        v.setNavigationDelegate(None);
        v.setNavigationDelegate(Some(&d));
    }
}

/// Готовит правила из списков и включает их на открытых страницах. Готовое берётся с диска без пересборки.
pub fn prepare(dir: &Path, id: String, make: impl FnOnce() -> Vec<String> + Send + 'static) {
    let dir = dir.join("webkit");
    let _ = std::fs::create_dir_all(&dir);
    let mark = dir.join(format!("{id}.count"));
    let known = std::fs::read_to_string(&mark).ok().and_then(|n| n.trim().parse::<usize>().ok());
    // Второй раз переводить списки не нужно: WebKit хранит их уже разобранными.
    let parts = if known.is_some() { vec![] } else { make() };
    let n = known.unwrap_or(parts.len());
    dispatch2::DispatchQueue::main().exec_async(move || load(dir, mark, id, n, parts));
}

fn load(dir: PathBuf, mark: PathBuf, id: String, n: usize, parts: Vec<String>) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let got: std::rc::Rc<RefCell<Vec<Option<Retained<WKContentRuleList>>>>> = std::rc::Rc::new(RefCell::new(vec![]));
    // SAFETY: вызовы из потока окна, ответы приходят в него же.
    unsafe {
        let Some(store) = WKContentRuleListStore::storeWithURL(Some(&NSURL::fileURLWithPath(&NSString::from_str(&dir.to_string_lossy()))), mtm) else { return };
        for i in 0..n {
            let (got, mark, keep) = (got.clone(), mark.clone(), id.clone());
            let done = RcBlock::new(move |l: *mut WKContentRuleList, e: *mut NSError| {
                if let Some(e) = e.as_ref() {
                    crate::log::note("реклама", &e.localizedDescription().to_string().chars().take(300).collect::<String>());
                }
                got.borrow_mut().push(Retained::retain(l));
                if got.borrow().len() < n {
                    return;
                }
                let all: Vec<_> = got.borrow_mut().drain(..).flatten().collect();
                if all.len() == n {
                    let _ = std::fs::write(&mark, n.to_string());
                    tidy(&mark, &keep);
                } else {
                    let _ = std::fs::remove_file(&mark); // в следующий раз соберём заново
                }
                if !all.is_empty() {
                    RULES.with(|r| *r.borrow_mut() = all);
                    PAGES.with(|p| p.borrow().iter().filter_map(|x| Some((x.view.load()?, x.on))).for_each(|(v, on)| apply(&v, on)));
                }
            });
            let name = NSString::from_str(&format!("{id}-{i}"));
            match parts.get(i) {
                Some(j) => store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(Some(&name), Some(&NSString::from_str(j)), Some(&done)),
                None => store.lookUpContentRuleListForIdentifier_completionHandler(Some(&name), Some(&done)),
            }
        }
    }
}

/// Убирает правила из прежних списков.
fn tidy(mark: &Path, keep: &str) {
    let Some(d) = mark.parent() else { return };
    for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
        if !f.file_name().to_string_lossy().contains(keep) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}
