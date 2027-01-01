//! Пароли в окне: подсказка у поля входа, вопрос «Сохранить?», страница «Пароли» и перенос из файла.
//!
//! Сайту верим только в том, что он просит. Какой это сайт, говорит движок, а пароль уходит на страницу
//! лишь после щелчка человека по нашей подсказке, которую сайт ни нарисовать, ни нажать не может.
use super::care::Card;
use super::*;
use crate::vault::{self, Login};

/// Вход, который человек ещё не решил, сохранять ли.
pub(super) struct Offer {
    pub n: u32,
    pub tab: u32,
    pub site: String,
    pub user: String,
    pass: String,
    /// К этому имени уже есть другой пароль.
    pub change: bool,
    at: Instant,
}

/// Чего ждёт подтверждение Windows Hello.
#[derive(Clone)]
pub enum Proof {
    Show(String),
    Export,
}

/// Сколько держится вопрос о сохранении и подтверждение личности.
const OFFER: Duration = Duration::from_secs(180);
const PROVEN: Duration = Duration::from_secs(180);

impl App {
    /// Сайт, с которого пришло сообщение. Адрес называет движок, страница подделать его не может.
    fn login_site(page: &str) -> Option<String> {
        if url::is_internal(page) || !page.contains("://") {
            return None;
        }
        vault::origin(page)
    }

    pub(super) fn login_message(&mut self, id: u32, page: &str, cmd: &str, m: &Value) {
        match cmd {
            "login.off" => self.login_off(),
            "login.at" => {
                let Some(site) = Self::login_site(page) else { return };
                let now = self.tab(id).and_then(|t| t.view.as_ref()).and_then(|v| v.url().ok()).and_then(|u| vault::origin(&u));
                if now.as_ref() != Some(&site) {
                    return;
                }
                let list: Vec<String> = self.vault.fits(&site).iter().take(8).map(|l| l.id.clone()).collect();
                let loose = self.is_loose(id);
                if list.is_empty() || !loose && id != self.active || self.pip == Some(id) {
                    return;
                }
                self.login_for = Some((id, site, list));
                let zoom = self.tab(id).map_or(1.0, |t| t.zoom);
                let at = |v: &str| m[v].as_f64().unwrap_or(0.0).clamp(0.0, 20000.0) * zoom;
                if loose {
                    if matches!(self.card_now, None | Some(Card::Login)) {
                        self.card_at = (at("x"), at("y"));
                        self.card_was = id;
                        self.show_card(Card::Login, Some(id));
                    }
                    return;
                }
                let k = self.scale();
                self.open_menu(From::Tab(id), "login", id, at("x") / k, at("y") / k);
            }
            "login.sent" => {
                let Some(site) = Self::login_site(page) else { return };
                let text = |k: &str, n: usize| m[k].as_str().unwrap_or_default().chars().take(n).collect::<String>();
                let (mut user, pass, old) = (text("user", 300).trim().to_string(), text("pass", 1000), text("old", 1000));
                // При смене пароля имени в форме нет. Чья это запись, подскажет прежний пароль.
                if user.is_empty() && !old.is_empty() {
                    user = self.vault.fits(&site).iter().find(|l| l.pass == old).map_or(String::new(), |l| l.user.clone());
                }
                if !self.settings.read().unwrap().general.passwords || self.tab(id).is_none_or(|t| t.private) {
                    return;
                }
                let Some(change) = self.vault.news(&site, &user, &pass) else { return };
                // Вторая попытка войти заменяет вопрос о первой: там могла быть опечатка.
                self.offers.retain(|o| o.tab != id);
                self.offer_n += 1;
                self.offers.push(Offer { n: self.offer_n, tab: id, site, user, pass, change, at: Instant::now() });
                self.card_check();
            }
            _ => {}
        }
    }

    pub(super) fn login_off(&mut self) {
        if self.menu_at.is_some() && self.menu_kind == "login" {
            self.hide_menu(false);
        }
        if self.card_now == Some(Card::Login) {
            self.hide_card();
            self.card_check();
        }
    }

    /// Кого можно подставить: имя и сайт записи, если она с соседнего адреса.
    pub(super) fn login_names(&self) -> Vec<Value> {
        let Some((_, site, ids)) = &self.login_for else { return vec![] };
        let here = host(site);
        ids.iter().filter_map(|i| self.vault.get(i)).map(|l| json!({"id": l.id, "user": l.user, "host": Some(host(&l.site)).filter(|h| *h != here)})).collect()
    }

    pub(super) fn login_menu(&self) -> Value {
        let mut v = vec![json!({"head": "Войти как"})];
        for l in self.login_names() {
            let name = l["user"].as_str().filter(|u| !u.is_empty());
            v.push(json!({"id": format!("login.{}", l["id"].as_str().unwrap_or_default()), "text": name.unwrap_or("Без имени"), "raw": name.is_some(), "icon": "user", "key": l["host"].as_str().unwrap_or("")}));
        }
        v.push(json!({"sep": true}));
        v.push(json!({"id": "page.passwords", "text": "Все пароли", "icon": "lock"}));
        json!(v)
    }

    /// Человек выбрал, кем войти.
    pub(super) fn login_pick(&mut self, id: &str) {
        let Some((tab, site, ids)) = self.login_for.take() else { return };
        let Some(l) = self.vault.get(id).filter(|_| ids.iter().any(|i| i == id)) else { return };
        // Пока человек выбирал, вкладка могла уйти на другой сайт: сверяем и здесь, и в самой странице.
        let now = self.tab(tab).and_then(|t| t.view.as_ref()).and_then(|v| v.url().ok()).and_then(|u| vault::origin(&u));
        if now.as_deref() != Some(&site) {
            return;
        }
        self.eval(tab, &format!("location.origin==={}&&window.__vgTab&&__vgTab.login({},{})", json!(site), json!(l.user), json!(l.pass)));
    }

    pub(super) fn offer(&self, n: u32) -> Option<&Offer> {
        self.offers.iter().find(|o| o.n == n)
    }

    pub(super) fn offer_done(&mut self, n: u32, what: &str) {
        let Some(i) = self.offers.iter().position(|o| o.n == n) else { return };
        let o = self.offers.remove(i);
        let r = match what {
            "yes" => self.vault.keep(&o.site, &o.user, &o.pass, news::now()),
            "no" => self.vault.hush(&o.site, true),
            _ => Ok(()),
        };
        match r {
            Ok(()) => self.logins_changed(),
            Err(e) => self.toast("Пароль не сохранён", &e),
        }
        self.card_check();
    }

    pub(super) fn offers_tick(&mut self) {
        let n = self.offers.len();
        self.offers.retain(|o| o.at.elapsed() < OFFER);
        if self.offers.len() < n {
            self.card_check();
        }
    }

    // ---------- страница «Пароли» ----------

    fn logins_state(&self) -> Value {
        json!({
            "trouble": self.vault.trouble, "never": self.vault.never(), "on": self.settings.read().unwrap().general.passwords,
            "list": self.vault.all().iter().map(|l| json!({"id": l.id, "site": l.site, "user": l.user, "note": l.note, "time": l.time})).collect::<Vec<_>>(),
        })
    }

    fn logins_changed(&self) {
        self.broadcast("logins", &self.logins_state());
    }

    pub(super) fn logins_command(&mut self, from: From, id: u64, cmd: &str, a: &Value) -> Option<Result<Value, String>> {
        let get = |k: &str| a[k].as_str().unwrap_or_default().to_string();
        let value = get("value");
        let r = match cmd {
            "logins" => return Some(Ok(self.logins_state())),
            "logins.put" => self.vault.put(&get("id"), &get("site"), &get("user"), &get("pass"), &get("note"), news::now()).map(|i| json!(i)),
            "logins.remove" => self.vault.remove(&value).map(|_| Value::Null),
            "logins.never" => self.vault.hush(&value, a["on"] == true).map(|_| Value::Null),
            "logins.restart" => self.vault.restart().map(|_| Value::Null),
            "logins.show" => return self.prove(from, id, Proof::Show(value)),
            "logins.export" => return self.prove(from, id, Proof::Export),
            "logins.fresh" => {
                let since = a["since"].as_f64().unwrap_or(0.0) as u64;
                self.task(from, id, move || Ok(fresh(&platform::usual_folders(), since)));
                return None;
            }
            "logins.pick" => {
                self.task(from, id, || Ok(json!(platform::pick_csv())));
                return None;
            }
            "logins.take" => self.take_csv(std::path::Path::new(&value)),
            "logins.wipe" => match self.csv.take() {
                // Пока человек читал итог, файл мог смениться: удаляем только то, что по-прежнему похоже на пароли.
                Some(p) if vault::looks_right(&p) => std::fs::remove_file(&p).map(|_| Value::Null).map_err(|e| format!("файл не удалился: {e}. Удалите его сами")),
                _ => Err("файла с паролями на прежнем месте уже нет".into()),
            },
            "browser.open" => {
                return Some(match platform::browsers().into_iter().find(|b| b.0 == value) {
                    Some((_, path)) => platform::run_browser(&path).map(|_| Value::Null),
                    None => Err("браузер не нашёлся. Откройте его сами".into()),
                })
            }
            _ => return Some(Err("нет такой команды".into())),
        };
        if r.is_ok() && cmd != "logins.wipe" {
            self.logins_changed();
        }
        Some(r)
    }

    fn take_csv(&mut self, p: &std::path::Path) -> Result<Value, String> {
        if std::fs::metadata(p).map_or(0, |m| m.len()) > 20 << 20 {
            return Err("файл больше 20 МБ, это не похоже на пароли".into());
        }
        let raw = std::fs::read(p).map_err(|_| "файл не читается. Возможно, его держит другая программа")?;
        let (rows, odd) = vault::read_csv(&String::from_utf8_lossy(&raw))?;
        let s = self.vault.import(rows, odd, news::now())?;
        self.csv = Some(p.into());
        Ok(json!({"added": s.added, "had": s.had, "other": s.other, "odd": s.odd, "file": p.file_name().map(|n| n.to_string_lossy()), "total": self.vault.all().len()}))
    }

    /// Прежде чем показать пароль, система убеждается, что за компьютером его владелец.
    fn prove(&mut self, from: From, id: u64, what: Proof) -> Option<Result<Value, String>> {
        if self.proven.is_some_and(|t| t.elapsed() < PROVEN) {
            return Some(self.proof(&what));
        }
        let p = self.proxy.clone();
        let why = match what {
            Proof::Show(_) => tongue::t("Vigil покажет сохранённый пароль"),
            Proof::Export => tongue::t("Vigil сохранит все пароли в файл"),
        };
        platform::prove(&self.window, &why, move |r| {
            let _ = p.send_event(UserEvent::Proven(from, id, what, r));
        });
        None
    }

    pub(super) fn proven(&mut self, from: From, id: u64, what: Proof, r: Result<bool, String>) {
        let r = r.and_then(|sure| {
            self.proven = Some(Instant::now());
            self.proof(&what).map(|mut v| {
                v["unguarded"] = json!(!sure);
                v
            })
        });
        self.reply(from, id, r);
    }

    fn proof(&mut self, what: &Proof) -> Result<Value, String> {
        match what {
            Proof::Show(id) => self.vault.get(id).map(|l: &Login| json!({"pass": l.pass})).ok_or("этой записи уже нет".into()),
            Proof::Export => {
                let dir = platform::usual_folders().into_iter().next().ok_or("папка «Загрузки» не нашлась")?;
                let p = (1..1000).map(|n| dir.join(if n == 1 { "Vigil passwords.csv".into() } else { format!("Vigil passwords {n}.csv") })).find(|p| !p.exists()).ok_or("в папке слишком много таких файлов")?;
                write_atomic(&p, self.vault.csv().as_bytes()).map_err(|e| format!("файл не записался: {e}"))?;
                Ok(json!({"path": p.display().to_string(), "count": self.vault.all().len()}))
            }
        }
    }
}

/// Самый свежий файл с паролями, который появился не раньше `since` (секунды).
fn fresh(dirs: &[std::path::PathBuf], since: u64) -> Value {
    let mut best: Option<(u64, std::path::PathBuf)> = None;
    for e in dirs.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten() {
        let p = e.path();
        if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("csv")) {
            continue;
        }
        let Ok(m) = e.metadata() else { continue };
        let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        if t >= since && m.is_file() && m.len() < 20 << 20 && best.as_ref().is_none_or(|b| t > b.0) && vault::looks_right(&p) {
            best = Some((t, p));
        }
    }
    let Some((_, p)) = best else { return Value::Null };
    let n = std::fs::read(&p).ok().and_then(|b| vault::read_csv(&String::from_utf8_lossy(&b)).ok()).map_or(0, |r| r.0.len());
    json!({"path": p.display().to_string(), "name": p.file_name().map(|n| n.to_string_lossy()), "count": n})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_only_a_new_password_file() {
        let d = std::env::temp_dir().join(format!("vigil-csv-{}", crate::random_u64()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("отчёт.csv"), "дата,сумма\n1,2\n").unwrap();
        assert!(fresh(&[d.clone()], 0).is_null());
        std::fs::write(d.join("Opera Passwords.csv"), "name,url,username,password\na,https://a.com/,u,p\n").unwrap();
        let v = fresh(&[d.join("нет такой"), d.clone()], 0);
        assert_eq!((v["name"].as_str(), v["count"].as_u64()), (Some("Opera Passwords.csv"), Some(1)));
        assert!(fresh(&[d], news::now() as u64 + 100).is_null(), "старый файл не предлагается");
    }
}
