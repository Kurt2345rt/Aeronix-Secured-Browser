//! `aeronix-browser --self-test`: drives a real window through the safety features and prints
//! what worked. It needs the internet.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use webkit2gtk::WebViewExt;

use crate::{Tab, Window, WARNING_TITLE};

const PAGE: &str = "https://news.example.com/";

pub fn run(window: Rc<Window>, blocking_ready: bool) {
    // Nothing may hang the test.
    glib::timeout_add_seconds_local_once(180, || {
        println!("FAIL the test took too long");
        std::process::exit(1);
    });
    glib::MainContext::default().spawn_local(async move {
        let failed = Rc::new(Cell::new(0));
        let check = |ok: bool, what: &str, saw: String| {
            if ok {
                println!("PASS {what}");
            } else {
                println!("FAIL {what} (saw: {saw})");
                failed.set(failed.get() + 1);
            }
        };
        check(blocking_ready, "the blocking rules load", String::new());

        let tab = window.new_tab(None);
        let ok = wait(|| title(&tab) == "Home").await;
        check(ok, "the home page opens", title(&tab));

        tab.view.load_uri("https://paypa1.com/");
        let ok = wait(|| title(&tab) == WARNING_TITLE).await;
        check(ok && tab.warned.borrow().is_some(), "a fake PayPal address is stopped", title(&tab));

        tab.view.load_uri("http://example.com/");
        let ok = wait(|| address(&tab).starts_with("https://example.com")).await;
        check(ok, "an http address is changed to https", address(&tab));

        tab.view.load_html(
            "<title>wait</title><script>
              const one = (url) => fetch(url, {mode: 'no-cors', cache: 'no-store'}).then(() => 'loaded', () => 'blocked');
              Promise.all([one('https://www.google-analytics.com/analytics.js'), one('https://example.com/')])
                .then((both) => document.title = 'ads:' + both.join(','));
            </script>",
            Some(PAGE),
        );
        let ok = wait(|| title(&tab).starts_with("ads:")).await;
        check(ok && title(&tab) == "ads:blocked,loaded", "a tracker is blocked and a normal site is not", title(&tab));

        tab.view.load_html(
            "<a id=a href='https://example.com/?utm_source=test&amp;id=1'>x</a><script>onload = () => document.getElementById('a').click()</script>",
            Some(PAGE),
        );
        let ok = wait(|| address(&tab) == "https://example.com/?id=1").await;
        check(ok, "tracking parts are removed from a clicked link", address(&tab));

        let before = window.tabs.borrow().len();
        tab.view.load_html("<script>onload = () => document.title = 'popup:' + (window.open('https://example.com/') ? 'opened' : 'blocked')</script>", Some(PAGE));
        let ok = wait(|| title(&tab).starts_with("popup:")).await;
        check(ok && window.tabs.borrow().len() == before, "a popup nobody clicked is blocked", title(&tab));

        let site = Some("https://cookies.example.com/");
        let read = "<script>document.title = 'cookie:' + document.cookie</script>";
        tab.view.load_html("<script>document.cookie = 'seen=1; max-age=600; Secure'; document.title = 'set:' + document.cookie</script>", site);
        let ok = wait(|| title(&tab).starts_with("set:")).await;
        check(ok && title(&tab) == "set:seen=1", "a site can keep a cookie", title(&tab));
        let second = window.new_tab(None);
        second.view.load_html(read, site);
        let ok = wait(|| title(&second).starts_with("cookie:")).await;
        check(ok && title(&second) == "cookie:seen=1", "another normal tab sees that cookie", title(&second));
        let hidden = Window::open(&window.browser, true);
        let third = hidden.new_tab(None);
        third.view.load_html(read, site);
        let ok = wait(|| title(&third).starts_with("cookie:")).await;
        check(ok && title(&third) == "cookie:", "a private window does not see it", title(&third));

        println!("{} problem(s)", failed.get());
        std::process::exit(if failed.get() == 0 { 0 } else { 1 });
    });
}

fn title(tab: &Tab) -> String {
    tab.view.title().map(String::from).unwrap_or_default()
}

fn address(tab: &Tab) -> String {
    tab.view.uri().map(String::from).unwrap_or_default()
}

async fn wait(done: impl Fn() -> bool) -> bool {
    for _ in 0..100 {
        glib::timeout_future(Duration::from_millis(200)).await;
        if done() {
            return true;
        }
    }
    false
}
