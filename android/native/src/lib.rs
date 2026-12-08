//! The phone browser's safety rules: the same ad blocking and dangerous-site checks the Windows
//! browser uses, called from Java (see Rules.java).

use std::collections::HashSet;
use std::path::Path;
use std::sync::RwLock;

use adblock::lists::{FilterSet, ParseOptions};
use adblock::request::Request;
use adblock::Engine;
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jstring};
use jni::JNIEnv;

#[allow(dead_code)]
#[path = "../../../crates/aeronix-core/src/webcheck.rs"]
mod webcheck;

/// Weather, news and holidays for the new tab page.
#[allow(dead_code)]
#[path = "../../../crates/aeronix-browser/src/widgets.rs"]
mod widgets;

/// The one thing widgets.rs wants from the browser around it.
mod store {
    pub fn is_web_url(url: &str) -> bool {
        url.starts_with("https://") || url.starts_with("http://")
    }
}

/// Downloads are made by Android, with the phone's own list of trusted certificates.
mod java {
    use jni::objects::{GlobalRef, JClass, JString, JValue};
    use jni::JavaVM;
    use std::sync::OnceLock;

    pub static HOME: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();

    pub fn get(url: &str) -> Option<String> {
        let (vm, class) = HOME.get()?;
        let mut env = vm.attach_current_thread().ok()?;
        let url = env.new_string(url).ok()?;
        let class = <&JClass>::from(class.as_obj());
        let body = env.call_static_method(class, "get", "(Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&url)]).ok()?.l().ok()?;
        if body.is_null() {
            return None;
        }
        env.get_string(&JString::from(body)).ok().map(Into::into)
    }
}

static ADS: RwLock<Option<Engine>> = RwLock::new(None);
static PHISHING: RwLock<Option<HashSet<String>>> = RwLock::new(None);

/// Reads whichever lists the app has downloaded into `dir`.
fn load(dir: &Path) {
    let texts: Vec<String> = ["easylist.txt", "easyprivacy.txt"].iter().filter_map(|n| std::fs::read_to_string(dir.join(n)).ok()).collect();
    if !texts.is_empty() {
        let mut set = FilterSet::new(false);
        for text in texts {
            set.add_filter_list(text, ParseOptions::default());
        }
        let engine = Engine::new_with_filter_set(set);
        *ADS.write().unwrap_or_else(|e| e.into_inner()) = Some(engine);
    }
    if let Ok(text) = std::fs::read_to_string(dir.join("phishing.txt")) {
        let sites = text
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(webcheck::clean_host)
            .map(|h| h.strip_prefix("www.").map(str::to_string).unwrap_or(h))
            .filter(|h| webcheck::listable(h))
            .collect();
        *PHISHING.write().unwrap_or_else(|e| e.into_inner()) = Some(sites);
    }
}

fn host_of(address: &str) -> String {
    url::Url::parse(address).ok().and_then(|u| u.host_str().map(str::to_lowercase)).unwrap_or_default()
}

/// `host` or one of its parent domains passes `test`.
fn any_domain(host: &str, test: impl Fn(&str) -> bool) -> bool {
    let mut d = host;
    loop {
        if test(d) {
            return true;
        }
        match d.split_once('.') {
            Some((_, rest)) if rest.contains('.') => d = rest,
            _ => return false,
        }
    }
}

/// Should something the page at `page` loads be blocked? `kind` is "script", "image" and so on.
fn blocks(address: &str, page: &str, kind: &str) -> bool {
    let (host, on) = (host_of(address), host_of(page));
    if host.is_empty() || on.is_empty() {
        return false;
    }
    // Only another company's requests, so an ad company's own site still works.
    let third_party = webcheck::registrable(&host) != webcheck::registrable(&on);
    let known = |d: &str| webcheck::AD_NETWORKS.contains(&d) || webcheck::TRACKERS.contains(&d) || webcheck::TRACKER_ROOTS.contains(&d);
    if third_party && any_domain(&host, known) {
        return true;
    }
    let ads = ADS.read().unwrap_or_else(|e| e.into_inner());
    ads.as_ref().is_some_and(|engine| Request::new(address, page, kind, "get").is_ok_and(|r| engine.check_network_request(&r).should_block()))
}

/// Why visiting `host` is dangerous, as "level|reason", or None.
fn warning(host: &str) -> Option<String> {
    let host = webcheck::clean_host(host)?;
    let listed = PHISHING.read().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|sites| any_domain(&host, |d| sites.contains(d)));
    if listed {
        return Some(format!("2|{host} is on the Phishing.Database list of phishing sites."));
    }
    webcheck::patterns(&host).map(|t| format!("{}|{}", t.level, t.reason))
}

fn text(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(Into::into).unwrap_or_default()
}

#[no_mangle]
pub extern "system" fn Java_io_github_kurt2345rt_aeronix_Rules_load(mut env: JNIEnv, _: JClass, dir: JString) {
    let dir = text(&mut env, &dir);
    load(Path::new(&dir));
}

#[no_mangle]
pub extern "system" fn Java_io_github_kurt2345rt_aeronix_Rules_blocks(mut env: JNIEnv, _: JClass, address: JString, page: JString, kind: JString) -> jboolean {
    let (address, page, kind) = (text(&mut env, &address), text(&mut env, &page), text(&mut env, &kind));
    blocks(&address, &page, &kind).into()
}

#[no_mangle]
pub extern "system" fn Java_io_github_kurt2345rt_aeronix_Rules_warning(mut env: JNIEnv, _: JClass, host: JString) -> jstring {
    let host = text(&mut env, &host);
    warning(&host).and_then(|w| env.new_string(w).ok()).map_or(std::ptr::null_mut(), JString::into_raw)
}

#[no_mangle]
pub extern "system" fn Java_io_github_kurt2345rt_aeronix_Rules_isLocal(mut env: JNIEnv, _: JClass, host: JString) -> jboolean {
    let host = text(&mut env, &host);
    webcheck::is_local_host(&host).into()
}

#[no_mangle]
pub extern "system" fn Java_io_github_kurt2345rt_aeronix_Rules_ask(mut env: JNIEnv, class: JClass, kind: JString, a: JString, b: JString) -> jstring {
    if java::HOME.get().is_none() {
        if let (Ok(vm), Ok(class)) = (env.get_java_vm(), env.new_global_ref(&class)) {
            let _ = java::HOME.set((vm, class));
        }
    }
    let (kind, a, b) = (text(&mut env, &kind), text(&mut env, &a), text(&mut env, &b));
    env.new_string(widgets::ask(&kind, &a, &b).to_string()).map_or(std::ptr::null_mut(), JString::into_raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_other_companies_ads_and_warns_about_copies() {
        assert!(blocks("https://securepubads.doubleclick.net/a.js", "https://news.example.com/", "script"));
        assert!(!blocks("https://doubleclick.net/", "https://doubleclick.net/", "script"));
        assert!(!blocks("https://cdn.example.com/a.js", "https://example.com/", "script"));
        assert!(warning("paypa1.com").is_some_and(|w| w.starts_with("2|")));
        assert!(warning("www.google.com").is_none());
    }

    #[test]
    fn downloaded_lists_are_used() {
        let dir = std::env::temp_dir().join(format!("aeronix-android-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("easylist.txt"), "[Adblock Plus 2.0]\n||tracker.test^\n").unwrap();
        std::fs::write(dir.join("phishing.txt"), "www.evil-bank.test\ngithub.io\n").unwrap();
        load(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(blocks("https://tracker.test/t.js", "https://news.test/", "script"));
        assert!(warning("login.evil-bank.test").is_some());
        assert!(warning("someone.github.io").is_none());
    }
}
