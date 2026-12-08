//! Checks a link before you open it: when you point at it, highlight it, or ask from the
//! right-click menu. Everything is worked out on this PC; no address is sent anywhere.
//!
//! First Aeronix Antivirus's own site check (dangerous-site lists and look-alike names), then
//! signs a list cannot know about: the text naming one site while the link goes to another,
//! hidden addresses, look-alike letters and programs dressed up as documents.

use std::sync::atomic::Ordering;

use aeronix_core::web;
use serde_json::{json, Value};

use crate::{pages, App, Mode};

/// Added to the top frame of every page: which link is under the pointer, and a web address you
/// highlighted. Only real mouse and keyboard use counts.
pub const SCRIPT: &str = r#"
(() => {
  if (window !== window.top) return;
  let timer = 0, over = null, picked = '';
  const send = (m) => { try { window.ipc.postMessage(JSON.stringify(m)); } catch (error) {} };
  addEventListener('mouseover', (e) => {
    if (!e.isTrusted) return;
    const a = e.composedPath().find((n) => n.tagName === 'A' && typeof n.href === 'string' && n.href) || null;
    if (a === over) return;
    if (over) send({ cmd: 'link-leave' });
    over = a;
    clearTimeout(timer);
    if (a) timer = setTimeout(() => send({ cmd: 'link-check', url: a.href.slice(0, 2000), text: (a.textContent || '').trim().slice(0, 200) }), 250);
  }, true);
  const highlighted = () => {
    const t = String(getSelection()).trim();
    if (t === picked) return;
    picked = t;
    if (t.length < 4 || t.length > 2000 || !/^(https?:\/\/\S+|([a-z0-9-]+\.)+[a-z]{2,}(\/\S*)?)$/i.test(t)) return;
    send({ cmd: 'link-check', url: /^https?:/i.test(t) ? t : 'https://' + t, text: '', asked: true });
  };
  addEventListener('mouseup', (e) => { if (e.isTrusted) setTimeout(highlighted, 30); }, true);
  addEventListener('keyup', (e) => { if (e.isTrusted && e.shiftKey) highlighted(); }, true);
})();
"#;

#[derive(Debug, PartialEq)]
pub struct Verdict {
    /// 0: nothing found, 1: be careful, 2: dangerous.
    pub level: u8,
    pub reasons: Vec<String>,
    pub host: String,
}

const SHORTENERS: &[&str] = &["bit.ly", "tinyurl.com", "t.ly", "cutt.ly", "is.gd", "rb.gy", "shorturl.at", "rebrand.ly", "ow.ly", "buff.ly", "tiny.cc", "s.id"];
const PROGRAMS: &[&str] = &["exe", "scr", "bat", "cmd", "com", "msi", "ps1", "vbs", "js", "jar", "lnk", "apk", "hta", "reg", "iso"];
const DOCUMENTS: &[&str] = &["pdf", "jpg", "jpeg", "png", "gif", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "mp3", "mp4", "zip"];

/// The site a piece of link text claims to be, such as "paypal.com" or "https://paypal.com/x".
fn named_in(text: &str) -> Option<String> {
    let t = text.trim().to_lowercase();
    if t.contains(char::is_whitespace) {
        return None;
    }
    let t = t.strip_prefix("https://").or_else(|| t.strip_prefix("http://")).unwrap_or(&t);
    let host = t.split(['/', '?', '#']).next()?;
    let (_, end) = host.rsplit_once('.')?;
    // "report.pdf" and "v2.0" are not sites.
    if end.len() < 2 || !end.chars().all(|c| c.is_ascii_alphabetic()) || DOCUMENTS.contains(&end) || PROGRAMS.iter().any(|p| *p == end && *p != "com") {
        return None;
    }
    web::clean_host(host)
}

/// The signs that need no list.
fn signs(address: &str, text: &str) -> Verdict {
    let mut out = Verdict { level: 0, reasons: Vec::new(), host: String::new() };
    let mut add = |level: u8, reason: String, top: &mut u8| {
        *top = (*top).max(level);
        out.reasons.push(reason);
    };
    let mut level = 0;
    let Ok(u) = url::Url::parse(address) else { return out };
    if matches!(u.scheme(), "javascript" | "data" | "vbscript") {
        add(1, "It runs code or carries its own page instead of going to a website.".into(), &mut level);
        return Verdict { level, ..out };
    }
    let Some(host) = u.host_str().map(str::to_lowercase) else { return out };
    let site = web::registrable(&host);
    if let Some(named) = named_in(text) {
        if web::registrable(&named) != site {
            add(2, format!("The text says {named}, but the link goes to {host}."), &mut level);
        }
    }
    if !u.username().is_empty() || u.password().is_some() {
        add(2, "It puts a name before an @ to hide where it really goes.".into(), &mut level);
    }
    let local = aeronix_core::webcheck::is_local_host(&host);
    if !local && host.trim_matches(['[', ']']).parse::<std::net::IpAddr>().is_ok() {
        add(1, "It goes to a bare number address, not a named website.".into(), &mut level);
    }
    if host.split('.').any(|part| part.starts_with("xn--")) {
        add(1, "Its name uses special letters that can imitate another site.".into(), &mut level);
    }
    if SHORTENERS.iter().any(|s| web::is_within(&host, s)) {
        add(1, "A short link: you cannot see where it ends up.".into(), &mut level);
    }
    let file = u.path_segments().and_then(|mut s| s.next_back()).unwrap_or("").to_lowercase();
    let file = file.replace("%20", " ");
    if let Some((stem, ext)) = file.rsplit_once('.') {
        if PROGRAMS.contains(&ext) && ext != "js" {
            if stem.trim_end_matches([' ', '.', '_', '-']).rsplit_once('.').is_some_and(|(_, e)| DOCUMENTS.contains(&e)) {
                add(2, format!("It is a program (.{ext}) pretending to be a document."), &mut level);
            } else {
                add(1, format!("It downloads a program (.{ext}). Only run ones you trust."), &mut level);
            }
        }
    }
    if u.scheme() == "http" && !local {
        add(0, "Not encrypted (http).".into(), &mut level);
    }
    Verdict { level, host, ..out }
}

/// The whole check: Aeronix's site lists first, then the signs above.
pub fn judge(address: &str, text: &str, blocked_in_antivirus: &[String]) -> Verdict {
    let mut v = signs(address, text);
    if !v.host.is_empty() {
        if blocked_in_antivirus.iter().any(|b| web::is_within(&v.host, b)) {
            v.level = 2;
            v.reasons.insert(0, "You blocked this site in Aeronix Antivirus.".into());
        } else if let Some(threat) = web::classify(&v.host) {
            v.level = v.level.max(threat.level);
            v.reasons.insert(0, threat.reason);
        }
    }
    v
}

impl App {
    /// `asked`: you highlighted the address or chose "Check link", so show the answer even when
    /// nothing is wrong. Pointing at a link only speaks up when something is.
    pub(crate) fn check_link(&mut self, tab: u32, v: &Value) {
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("");
        let asked = v.get("asked").and_then(Value::as_bool).unwrap_or(false);
        let address: String = text("url").chars().take(2000).collect();
        if tab != self.active || (!asked && !self.settings.b("link_check")) || !matches!(self.mode, Mode::None | Mode::LinkTip) || pages::is_internal(&address) {
            return;
        }
        let verdict = judge(&address, text("text"), &self.nav.blocked);
        if verdict.level == 0 && !asked {
            return;
        }
        if !self.nav.site_watch.load(Ordering::Relaxed) && !asked {
            return;
        }
        let o = json!({"level": verdict.level, "host": verdict.host, "reasons": verdict.reasons, "asked": asked});
        let (_, h) = self.size();
        let height = 52.0 + 36.0 * verdict.reasons.len().max(1) as f64;
        let x = self.edge() + self.left_w() + 8.0;
        self.show_overlay(Mode::LinkTip, x, h - self.edge() - height - 8.0, 380.0, height, format!("showLink({o})"));
    }

    pub(crate) fn end_link_tip(&mut self) {
        if self.mode == Mode::LinkTip {
            self.hide_overlay(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::signs;

    fn level(url: &str, text: &str) -> u8 {
        signs(url, text).level
    }

    #[test]
    fn honest_links_are_left_alone() {
        for (url, text) in [
            ("https://www.paypal.com/signin", "paypal.com"),
            ("https://example.com/report.pdf", "report.pdf"),
            ("https://docs.example.com/v2.0/guide", "Read the guide"),
            ("https://github.com/a/b/blob/main/app.js", "app.js"),
            ("http://localhost:8080/", ""),
            ("https://en.wikipedia.org/wiki/Rust", "https://wikipedia.org"),
        ] {
            assert_eq!(level(url, text), 0, "{url}");
        }
    }

    #[test]
    fn tricks_are_caught() {
        assert_eq!(level("https://evil.example.net/login", "paypal.com"), 2);
        assert_eq!(level("https://paypal.com@evil.example.net/", ""), 2);
        assert_eq!(level("https://files.example.com/invoice.pdf.exe", ""), 2);
        assert_eq!(level("https://files.example.com/setup.exe", ""), 1);
        assert_eq!(level("http://93.184.216.34/login", ""), 1);
        assert_eq!(level("https://xn--pypal-4ve.com/", ""), 1);
        assert_eq!(level("https://bit.ly/3abc", ""), 1);
        assert_eq!(level("javascript:alert(1)", "Click"), 1);
    }
}
