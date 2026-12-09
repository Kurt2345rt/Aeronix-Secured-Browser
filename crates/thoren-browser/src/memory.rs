//! Memory Saver. A tab left alone for a while is first put to sleep, and later unloaded: its page is
//! dropped altogether and loaded again when you go to it. Reopened tabs are not loaded until then
//! either, so many tabs cost little more than the few you are using.
//!
//! Only a tab where nothing is going on is touched. Freezing or reloading a quiz, an exam or a
//! meeting can lose it for good, so those, and anything you typed into, are left alone.

use std::time::{Duration, Instant};

use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use wry::{Rect, WebView, WebViewExtWindows};

use thoren_core::web;

use crate::{pages, shields, store, App, Ev, Tab};

const SLEEP_AFTER: Duration = Duration::from_secs(10 * 60);
const UNLOAD_AFTER: Duration = Duration::from_secs(30 * 60);
/// This many tabs behind the one in front may stay loaded until they have been idle that long.
const KEEP_LOADED: usize = 10;
const EVERY: Duration = Duration::from_secs(10);
/// Watches each page for what must not be interrupted (see the file).
pub const BUSY_SCRIPT: &str = include_str!("busy.js");
/// A page that cannot answer counts as busy.
const ASK: &str = "window.__thorenBusy ? __thorenBusy() : true";

/// Meetings, quizzes and exams, by their address: some can only be joined or attempted once.
pub fn must_stay(url: &str) -> bool {
    const SITES: &[&str] = &[
        "zoom.us", "zoom.com", "meet.google.com", "teams.microsoft.com", "teams.live.com", "teams.cloud.microsoft", "webex.com",
        "gotomeeting.com", "whereby.com", "meet.jit.si", "classroom.google.com", "instructure.com", "blackboard.com", "schoology.com",
        "kahoot.it", "quizizz.com", "wayground.com", "socrative.com", "nearpod.com", "forms.gle", "forms.office.com", "forms.cloud.microsoft",
        "proctorio.com", "examity.com", "testportal.net", "hackerrank.com", "codility.com",
    ];
    // Whole words in the address after the site, as in Moodle's /mod/quiz/attempt.php.
    const WORDS: &[&str] = &["quiz", "quizzes", "exam", "exams", "assessment", "assessments", "attempt", "meeting", "forms"];
    let host = shields::host_of(url);
    if SITES.iter().any(|site| web::is_within(&host, site)) {
        return true;
    }
    let after = url.split_once("://").and_then(|(_, rest)| rest.split_once('/')).map_or("", |(_, path)| path);
    // Not what follows a "?", where search words end up; a "#" route in a web app does count.
    let (before, route) = after.split_once('#').unwrap_or((after, ""));
    let path = before.split('?').next().unwrap_or("");
    [path, route].iter().any(|part| part.to_ascii_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).any(|word| WORDS.contains(&word)))
}

/// A tab's web page, or nothing while the tab is unloaded. Calls that mean nothing without a page do
/// nothing.
pub struct Page(Option<WebView>);

impl Page {
    pub fn new(view: WebView) -> Self {
        Page(Some(view))
    }
    pub fn unloaded() -> Self {
        Page(None)
    }
    pub fn get(&self) -> Option<&WebView> {
        self.0.as_ref()
    }
    pub fn loaded(&self) -> bool {
        self.0.is_some()
    }
    pub fn webview(&self) -> Option<ICoreWebView2> {
        self.get().map(|v| v.webview())
    }
    pub fn url(&self) -> Option<String> {
        self.get().and_then(|v| v.url().ok())
    }
    fn with(&self, act: impl FnOnce(&WebView) -> wry::Result<()>) -> wry::Result<()> {
        self.get().map_or(Ok(()), act)
    }
    pub fn set_bounds(&self, bounds: Rect) -> wry::Result<()> {
        self.with(|v| v.set_bounds(bounds))
    }
    pub fn set_visible(&self, visible: bool) -> wry::Result<()> {
        self.with(|v| v.set_visible(visible))
    }
    pub fn focus(&self) -> wry::Result<()> {
        self.with(|v| v.focus())
    }
    pub fn load_url(&self, url: &str) -> wry::Result<()> {
        self.with(|v| v.load_url(url))
    }
    pub fn zoom(&self, factor: f64) -> wry::Result<()> {
        self.with(|v| v.zoom(factor))
    }
    pub fn reload(&self) -> wry::Result<()> {
        self.with(|v| v.reload())
    }
    pub fn print(&self) -> wry::Result<()> {
        self.with(|v| v.print())
    }
    pub fn clear_all_browsing_data(&self) -> wry::Result<()> {
        self.with(|v| v.clear_all_browsing_data())
    }
    pub fn evaluate_script(&self, js: &str) -> wry::Result<()> {
        self.with(|v| v.evaluate_script(js))
    }
    /// Fails without a page, as the answer would never come.
    pub fn evaluate_script_with_callback(&self, js: &str, answer: impl Fn(String) + Send + 'static) -> wry::Result<()> {
        match self.get() {
            Some(v) => v.evaluate_script_with_callback(js, answer),
            None => Err(std::io::Error::other("the tab is unloaded").into()),
        }
    }
    pub fn go_back(&self) -> wry::Result<()> {
        self.with(|v| v.go_back())
    }
    pub fn go_forward(&self) -> wry::Result<()> {
        self.with(|v| v.go_forward())
    }
    pub fn can_go_back(&self) -> wry::Result<bool> {
        self.get().map_or(Ok(false), |v| v.can_go_back())
    }
    pub fn can_go_forward(&self) -> wry::Result<bool> {
        self.get().map_or(Ok(false), |v| v.can_go_forward())
    }
    pub fn open_devtools(&self) {
        if let Some(v) = self.get() {
            v.open_devtools();
        }
    }
}

impl App {
    /// A tab with an address and a title but no page yet, for a reopened session.
    pub(crate) fn add_unloaded_tab(&mut self, url: &str, title: &str) {
        let id = self.next_id;
        self.next_id += 1;
        let zoom = self.page_zoom(url);
        self.tabs.push(Tab {
            id,
            view: Page::unloaded(),
            title: title.into(),
            url: url.into(),
            private: false,
            loading: false,
            pinned: false,
            group: 0,
            muted: false,
            asleep: true,
            clean: false,
            used: Instant::now(),
            net: Default::default(),
            stats: Default::default(),
            redirects: 0,
            redirect: String::new(),
            traps: 0,
            trap_script: Default::default(),
            calm_script: Default::default(),
            zoom,
            can_back: false,
            can_fwd: false,
            noted: (String::new(), String::new(), Instant::now()),
        });
    }

    /// Gives an unloaded tab its page again.
    pub(crate) fn load_tab(&mut self, i: usize) {
        let (id, url, private, zoom) = {
            let t = &self.tabs[i];
            (t.id, t.url.clone(), t.private, t.zoom)
        };
        let bounds = self.content_rect();
        let Some(fresh) = self.build_page(id, &url, private, bounds, zoom, None) else { return };
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) else { return };
        t.view = fresh.view;
        t.net = fresh.net;
        t.stats = fresh.stats;
        t.trap_script = fresh.trap_script;
        t.calm_script = fresh.calm_script;
        t.loading = true;
    }

    fn unload_tab(&mut self, id: u32) {
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) else { return };
        t.view = Page::unloaded();
        t.net = Default::default();
        t.loading = false;
        t.can_back = false;
        t.can_fwd = false;
        t.asleep = true;
    }

    fn can_unload(&self, t: &Tab) -> bool {
        // Never a tab you pinned, a private one (its sign-ins would go) or one in use.
        t.view.loaded() && t.asleep && t.clean && !t.pinned && !t.private && !must_stay(&t.url) && store::is_web_url(&t.url) && !pages::is_internal(&t.url)
            && !self.page_visible(t.id) && t.id != self.popped && !self.gx.downloads.busy(t.id)
    }

    /// Whatever is on screen has to have its page.
    pub(crate) fn wake_visible(&mut self) {
        let waiting: Vec<u32> = self.tabs.iter().filter(|t| t.asleep && self.page_visible(t.id)).map(|t| t.id).collect();
        if waiting.is_empty() {
            return;
        }
        for id in waiting {
            if let Some(i) = self.tab_index(id) {
                self.wake_tab(i);
            }
        }
        self.layout();
        self.apply_memory();
        self.apply_gaming();
    }

    /// Called from the timer.
    pub(crate) fn save_memory(&mut self) {
        self.wake_visible();
        if self.memory_checked.elapsed() < EVERY {
            return;
        }
        self.memory_checked = Instant::now();
        // Tabs behind get the low memory mode with or without Memory Saver; it pauses nothing.
        self.apply_memory();
        if !self.settings.b("memory_saver") {
            return;
        }
        // Idle tabs are first asked whether anything is going on in them.
        for t in self.tabs.iter().filter(|t| self.can_sleep(t) && t.used.elapsed() > SLEEP_AFTER) {
            let (id, proxy) = (t.id, self.proxy.clone());
            let _ = t.view.evaluate_script_with_callback(ASK, move |answer| {
                let _ = proxy.send_event(Ev::Idle(id, answer != "false"));
            });
        }
        let mut loaded = self.tabs.iter().filter(|t| t.view.loaded() && !self.page_visible(t.id)).count();
        let mut oldest: Vec<(Instant, u32)> = self.tabs.iter().filter(|t| self.can_unload(t)).map(|t| (t.used, t.id)).collect();
        oldest.sort();
        let mut unloaded = false;
        for (used, id) in oldest {
            if loaded <= KEEP_LOADED && used.elapsed() < UNLOAD_AFTER {
                break;
            }
            self.unload_tab(id);
            loaded -= 1;
            unloaded = true;
        }
        if unloaded {
            self.push_state();
        }
    }

    /// An idle tab's answer. One in use is left running, and asked again much later.
    pub(crate) fn tab_idle(&mut self, id: u32, busy: bool) {
        let Some(i) = self.tab_index(id) else { return };
        // An answer that arrives after Memory Saver was switched off changes nothing.
        if !self.settings.b("memory_saver") || self.tabs[i].used.elapsed() <= SLEEP_AFTER {
            return;
        }
        if busy {
            self.tabs[i].used = Instant::now();
        } else if self.sleep_tab(id) {
            self.tabs[i].clean = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meetings_and_quizzes_are_never_touched() {
        for url in [
            "https://us05web.zoom.us/j/123456", "https://app.zoom.us/wc/join/123", "https://meet.google.com/abc-defg-hij",
            "https://school.instructure.com/courses/1/quizzes/2/take", "https://moodle.example.edu/mod/quiz/attempt.php?attempt=7",
            "https://docs.google.com/forms/d/e/abc/viewform", "https://kahoot.it/", "https://lms.example.edu/course/final-exam", "https://school.example.org/app#/quiz/12",
        ] {
            assert!(must_stay(url), "{url}");
        }
        for url in ["https://example.com/", "https://www.youtube.com/watch?v=exam", "https://news.example.com/examples-of-art", "https://github.com/a/b", "https://notzoom.usa.example/"] {
            assert!(!must_stay(url), "{url}");
        }
    }
}
