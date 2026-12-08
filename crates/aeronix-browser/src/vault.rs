//! Saved passwords.
//!
//! Safety rules, in order of importance:
//! * Nothing is ever filled by itself. You click the key in the toolbar, then pick the account.
//! * A password is only filled on the exact origin (https, host and port) it was saved on.
//! * Pages cannot ask for a password. They can only trigger the "Save password?" question, for
//!   their own origin, which is taken from the browser and never from the page's message.
//! * The file is encrypted by Windows for your account (DPAPI). Another account, or a copy of the
//!   file on another PC, cannot read it. A program already running as you could, as in any browser.
//! * The settings page is never sent a password; "Show" opens a Windows message box.
//! * Private tabs never offer to save.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;

use serde_json::{json, Value};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};

use crate::hello::Unlock;
use crate::{item, pages, sep, App, Mode};

/// Added to the top frame of every page. It speaks only when you yourself press Enter or click a
/// button in a form with a filled password box.
pub const SCRIPT: &str = r#"
(() => {
  if (window !== window.top) return;
  const shown = (e) => e.getClientRects().length > 0;
  const offer = (scope) => {
    const filled = [...(scope || document).querySelectorAll('input[type=password]')].filter((p) => p.value && shown(p));
    if (!filled.length) return;
    const pass = filled[filled.length - 1].value;
    const all = [...(filled[0].form || document).querySelectorAll('input')];
    let user = '';
    for (let i = all.indexOf(filled[0]) - 1; i >= 0; i--) {
      if (/^(text|email|tel)$/.test(all[i].type) && all[i].value) { user = all[i].value; break; }
    }
    if (pass.length > 200 || user.length > 200) return;
    try { window.ipc.postMessage(JSON.stringify({ cmd: 'pw-offer', user, pass })); } catch (error) {}
  };
  addEventListener('submit', (e) => { if (e.isTrusted) offer(e.target); }, true);
  addEventListener('keydown', (e) => { if (e.isTrusted && e.key === 'Enter' && e.target && e.target.type === 'password') offer(e.target.form); }, true);
  addEventListener('click', (e) => {
    const button = e.isTrusted && e.target.closest && e.target.closest('button, input[type=submit], input[type=button], [role=button]');
    if (button) offer(button.form);
  }, true);
})();
"#;

#[derive(Clone, PartialEq, Debug)]
pub struct Login {
    pub origin: String,
    pub user: String,
    pub pass: String,
}

#[derive(Default)]
struct Vault {
    logins: Vec<Login>,
    /// Origins you chose "Never" for.
    never: Vec<String>,
}

/// Where a password may be saved and filled: https, or a server on this PC.
pub fn origin_of(url: &str) -> Option<String> {
    if pages::is_internal(url) {
        return None;
    }
    let u = url::Url::parse(url).ok()?;
    let host = u.host_str()?;
    let safe = u.scheme() == "https" || (u.scheme() == "http" && matches!(host, "localhost" | "127.0.0.1" | "[::1]"));
    safe.then(|| u.origin().ascii_serialization())
}

fn blob(bytes: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: bytes.len() as u32, pbData: bytes.as_ptr() as *mut u8 }
}

/// Takes over a buffer Windows allocated.
unsafe fn taken(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
    std::ptr::write_bytes(out.pbData, 0, out.cbData as usize);
    LocalFree(Some(HLOCAL(out.pbData.cast())));
    bytes
}

const PURPOSE: &[u8] = b"Aeronix Browser passwords";

fn seal(plain: &[u8]) -> Option<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(&blob(plain), PCWSTR::null(), Some(&blob(PURPOSE)), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        Some(taken(out))
    }
}

fn open(sealed: &[u8]) -> Option<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(&blob(sealed), None, Some(&blob(PURPOSE)), None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        Some(taken(out))
    }
}

fn file() -> PathBuf {
    crate::store::browser_dir().join("passwords.dat")
}

fn parse(plain: &[u8]) -> Option<Vault> {
    let v: Value = serde_json::from_slice(plain).ok()?;
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    Some(Vault {
        logins: v.get("logins")?.as_array()?.iter().map(|l| Login { origin: text(l, "origin"), user: text(l, "user"), pass: text(l, "pass") }).collect(),
        never: v.get("never").and_then(Value::as_array).into_iter().flatten().filter_map(|n| n.as_str().map(str::to_string)).collect(),
    })
}

fn pack(v: &Vault) -> Vec<u8> {
    json!({"logins": v.logins.iter().map(|l| json!({"origin": l.origin, "user": l.user, "pass": l.pass})).collect::<Vec<_>>(), "never": v.never}).to_string().into_bytes()
}

/// Read fresh each time, so two windows never overwrite each other. None when the file is there
/// but cannot be read: then nothing is written over it.
fn load() -> Option<Vault> {
    match std::fs::read(file()) {
        Ok(sealed) => parse(&open(&sealed)?),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Vault::default()),
        Err(_) => None,
    }
}

fn save(v: &Vault) -> bool {
    let _ = std::fs::create_dir_all(crate::store::browser_dir());
    let Some(sealed) = seal(&pack(v)) else { return false };
    let tmp = file().with_extension("new");
    std::fs::write(&tmp, sealed).is_ok() && std::fs::rename(&tmp, file()).is_ok()
}

/// How many accounts are saved for each origin, without keeping any password in memory. Re-read
/// only when the file changes.
fn counts() -> Vec<(String, usize)> {
    type Cache = Option<(Option<SystemTime>, Vec<(String, usize)>)>;
    static CACHE: Mutex<Cache> = Mutex::new(None);
    let changed = std::fs::metadata(file()).and_then(|m| m.modified()).ok();
    let mut cache = CACHE.lock().unwrap();
    if let Some((when, list)) = &*cache {
        if *when == changed {
            return list.clone();
        }
    }
    let mut list: Vec<(String, usize)> = Vec::new();
    for l in load().unwrap_or_default().logins {
        match list.iter_mut().find(|(o, _)| *o == l.origin) {
            Some((_, n)) => *n += 1,
            None => list.push((l.origin, 1)),
        }
    }
    *cache = Some((changed, list.clone()));
    list
}

pub fn count_for(url: &str) -> usize {
    let Some(origin) = origin_of(url) else { return 0 };
    counts().into_iter().find(|(o, _)| *o == origin).map_or(0, |(_, n)| n)
}

/// Puts one account into the page. The origin is checked again inside the page, so a page that
/// moved on in the meantime gets nothing.
fn fill_script(l: &Login) -> String {
    format!(
        "(()=>{{if(location.origin!=={origin})return;const shown=(e)=>e.getClientRects().length>0&&!e.disabled&&!e.readOnly;\
         const set=(e,v)=>{{Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(e,v);e.dispatchEvent(new Event('input',{{bubbles:true}}));e.dispatchEvent(new Event('change',{{bubbles:true}}))}};\
         const pw=[...document.querySelectorAll('input[type=password]')].find(shown);const all=[...(pw&&pw.form||document).querySelectorAll('input')];\
         let name=null;for(let i=(pw?all.indexOf(pw):all.length)-1;i>=0;i--){{if(/^(text|email|tel)$/.test(all[i].type)&&shown(all[i])){{name=all[i];break}}}}\
         if(name&&{user})set(name,{user});if(pw){{set(pw,{pass});pw.focus()}}}})()",
        origin = json!(l.origin),
        user = json!(l.user),
        pass = json!(l.pass),
    )
}

/// Easy to guess: short, one kind of character without being long, or one everybody tries.
fn weak(password: &str) -> bool {
    const COMMON: &[&str] = &["password", "password1", "password123", "12345678", "123456789", "1234567890", "qwerty123", "iloveyou", "11111111", "abc12345", "admin123", "letmein1", "welcome1"];
    let length = password.chars().count();
    length < 8 || COMMON.contains(&password.to_lowercase().as_str()) || (length < 12 && (password.chars().all(|c| c.is_ascii_digit()) || password.chars().all(|c| c.is_ascii_lowercase())))
}

/// For the safety check: how many saved passwords are weak, and how many are also used on another
/// site. Only these two numbers leave this file.
fn health(logins: &[Login]) -> (usize, usize) {
    let reused = logins.iter().filter(|l| logins.iter().any(|o| o.pass == l.pass && o.origin != l.origin)).count();
    (logins.iter().filter(|l| weak(&l.pass)).count(), reused)
}

impl App {
    /// A page says a sign-in form was sent. Ask before keeping anything.
    pub(crate) fn password_typed(&mut self, tab: u32, page: &str, v: &Value) {
        if !self.settings.b("save_passwords") {
            return;
        }
        let Some(private) = self.tab_index(tab).map(|i| self.tabs[i].private) else { return };
        let Some(origin) = origin_of(page) else { return };
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let login = Login { origin, user: text("user"), pass: text("pass") };
        if private || login.pass.is_empty() || self.pw_offer.as_ref() == Some(&login) {
            return;
        }
        let Some(vault) = load() else { return };
        if vault.never.contains(&login.origin) || vault.logins.contains(&login) {
            return;
        }
        let update = vault.logins.iter().any(|l| l.origin == login.origin && l.user == login.user);
        let host = login.origin.split("://").nth(1).unwrap_or("").to_string();
        let who = if login.user.is_empty() { String::new() } else { format!(" for {}", login.user) };
        self.pw_offer = Some(login);
        self.ask_bar(
            if update { "Update password?" } else { "Save password?" },
            &format!("{host}{who}. It is encrypted on this PC and only filled when you click the key."),
            &[("pw-save", if update { "Update" } else { "Save" }), ("pw-never", "Never here"), ("close", "Not now")],
        );
    }

    /// The answer to "Save password?".
    pub(crate) fn password_answer(&mut self, answer: &str) {
        let Some(login) = self.pw_offer.take() else { return };
        self.hide_overlay(true);
        let Some(mut vault) = load() else { return };
        if answer == "pw-never" {
            vault.never.push(login.origin);
        } else {
            vault.logins.retain(|l| !(l.origin == login.origin && l.user == login.user));
            vault.logins.push(login);
        }
        if !save(&vault) {
            crate::message_box("The password could not be saved.");
        }
        self.last_state.clear();
        self.push_state();
    }

    /// The accounts saved for the page in front.
    pub(crate) fn password_menu(&mut self, x: f64, y: f64) {
        let Some(origin) = self.active_tab().and_then(|t| origin_of(&t.url)) else { return };
        let mut items = vec![json!({"head": "Fill sign-in"})];
        for l in load().unwrap_or_default().logins.iter().filter(|l| l.origin == origin) {
            let name = if l.user.is_empty() { "Password only" } else { &l.user };
            items.push(item("pw-fill", &l.user, name, ""));
        }
        items.push(sep());
        items.push(item("pw-manage", "", "Manage passwords", ""));
        self.show_menu(items, x, y);
    }

    pub(crate) fn password_fill(&mut self, user: &str) {
        let Some((tab, origin)) = self.active_tab().and_then(|t| Some((t.id, origin_of(&t.url)?))) else { return };
        self.unlock_then(Unlock::Fill { tab, origin, user: user.to_string() });
    }

    /// Fills one account, if the tab is still on the site it was chosen for.
    pub(crate) fn password_put(&mut self, tab: u32, origin: &str, user: &str) {
        let still = self.tab_index(tab).and_then(|i| origin_of(&self.tabs[i].url));
        if still.as_deref() != Some(origin) {
            return;
        }
        if let Some(l) = load().unwrap_or_default().logins.iter().find(|l| l.origin == origin && l.user == user) {
            self.tab_script(tab, &fill_script(l));
        }
    }

    /// Shows one password, in a Windows box, outside every web view.
    pub(crate) fn password_reveal(&mut self, origin: &str, user: &str) {
        if let Some(l) = load().unwrap_or_default().logins.iter().find(|l| l.origin == origin && l.user == user) {
            if crate::ask(&format!("Show the password for {}?\n\nMake sure nobody is looking at your screen.", l.origin)) {
                crate::message_box(&format!("{}\n{}\n\nPassword: {}", l.origin, l.user, l.pass));
            }
        }
    }

    /// Commands from the settings page. It gets sites and names, never a password.
    pub(crate) fn password_settings(&mut self, tab: u32, cmd: &str, v: &Value) {
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let (origin, user) = (text("origin"), text("user"));
        if cmd == "pw-show" {
            self.unlock_then(Unlock::Show { origin, user });
            return;
        }
        let Some(mut vault) = load() else { return };
        if cmd == "pw-health" {
            let (weak, reused) = health(&vault.logins);
            let found = json!({"saved": vault.logins.len(), "weak": weak, "reused": reused});
            self.tab_script(tab, &format!("window.safety && safety({found})"));
            return;
        }
        match cmd {
            "pw-delete" => vault.logins.retain(|l| !(l.origin == origin && l.user == user)),
            "pw-allow" => vault.never.retain(|n| *n != origin),
            _ => {}
        }
        if cmd != "pw-list" {
            save(&vault);
            self.last_state.clear();
            self.push_state();
        }
        let list = json!({
            "logins": vault.logins.iter().map(|l| json!({"origin": l.origin, "user": l.user})).collect::<Vec<_>>(),
            "never": vault.never,
        });
        self.tab_script(tab, &format!("window.pwList && pwList({list})"));
    }

    /// A small question in the corner. It never takes the keyboard from the page.
    pub(crate) fn ask_bar(&mut self, title: &str, text: &str, buttons: &[(&str, &str)]) {
        let (w, _) = self.size();
        let (e, top) = (self.edge(), self.top_h());
        let o = json!({"title": title, "text": text, "buttons": buttons.iter().map(|(cmd, label)| json!({"cmd": cmd, "label": label})).collect::<Vec<_>>()});
        self.show_overlay(Mode::Notice, w - e - 376.0, e + top + 8.0, 360.0, 150.0, format!("showAsk({o})"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_safe_origins_keep_passwords() {
        assert_eq!(origin_of("https://Example.com/login?x=1").as_deref(), Some("https://example.com"));
        assert_eq!(origin_of("https://example.com:8443/").as_deref(), Some("https://example.com:8443"));
        assert_eq!(origin_of("http://localhost:3000/").as_deref(), Some("http://localhost:3000"));
        for bad in ["http://example.com/", "file:///c:/a.html", "https://aeronix.settings/", "data:text/html,x", "nonsense"] {
            assert_eq!(origin_of(bad), None, "{bad}");
        }
        // A look-alike or a sub domain is a different origin.
        assert_ne!(origin_of("https://login.example.com/"), origin_of("https://example.com/"));
        assert_ne!(origin_of("https://example.com.evil.test/"), origin_of("https://example.com/"));
    }

    #[test]
    fn windows_seals_and_opens_the_file() {
        let v = Vault { logins: vec![Login { origin: "https://a.test".into(), user: "me".into(), pass: "s3cret \"quoted\"".into() }], never: vec!["https://b.test".into()] };
        let sealed = seal(&pack(&v)).expect("sealed");
        assert!(!sealed.windows(6).any(|w| w == b"s3cret"), "the password is readable in the file");
        let back = parse(&open(&sealed).expect("opened")).expect("parsed");
        assert_eq!(back.logins, v.logins);
        assert_eq!(back.never, v.never);
        let mut broken = sealed;
        let end = broken.len() - 1;
        broken[end] ^= 1;
        assert!(open(&broken).is_none(), "a changed file must not open");
    }

    #[test]
    fn the_safety_check_counts_weak_and_reused() {
        for p in ["abc", "1234567890", "Password123", "sunshine", "98765432101"] {
            assert!(weak(p), "{p}");
        }
        for p in ["correct horse battery", "Tr0ub4dor&3x", "123456789012x"] {
            assert!(!weak(p), "{p}");
        }
        let l = |origin: &str, pass: &str| Login { origin: origin.into(), user: "me".into(), pass: pass.into() };
        assert_eq!(health(&[l("https://a.test", "Same-long-one-1"), l("https://b.test", "Same-long-one-1"), l("https://c.test", "abc")]), (1, 2));
        assert_eq!(health(&[l("https://a.test", "Same-long-one-1"), l("https://a.test", "Same-long-one-1")]), (0, 0), "twice on one site is not reuse");
    }

    #[test]
    fn filling_checks_the_origin_and_quotes_the_password() {
        let js = fill_script(&Login { origin: "https://a.test".into(), user: "</script>".into(), pass: "x');alert(1);//".into() });
        assert!(js.starts_with("(()=>{if(location.origin!==\"https://a.test\")return;"));
        assert!(js.contains(r#""x');alert(1);//""#));
    }
}
