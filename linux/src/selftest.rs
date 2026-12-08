//! `aeronix-browser --self-test`: drives a real window through the screens, the safety features
//! and gaming mode, and prints what worked. It needs the internet.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use javascriptcore::ValueExt;
use serde_json::json;
use webkit2gtk::{WebView, WebViewExt};

use crate::window::{Tab, Window};
use crate::gaming;

const PAGE: &str = "https://news.example.com/";

pub fn run(window: Rc<Window>, blocking_ready: bool) {
    // Nothing may hang the test.
    glib::timeout_add_seconds_local_once(240, || {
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

        let Some(tab) = window.new_tab(None) else {
            println!("FAIL no tab could open");
            std::process::exit(1);
        };

        // The screens.
        let ok = wait(|| window.bar_ready.get()).await;
        check(ok, "the toolbar loads and talks to the browser", String::new());
        let ok = wait_js(&window.chrome, "String(document.querySelectorAll('.tab').length > 0)").await;
        check(ok, "the tab strip shows the tab", js(&window.chrome, "document.body.innerText.slice(0, 80)").await);
        let clock = "String(document.getElementById('clock').style.display === '')";
        let ok = wait_js(&tab.view, clock).await;
        check(ok && tab.title() == "New tab", "the new tab page opens and reads its settings", tab.title());
        js(&tab.view, "ipc.postMessage(JSON.stringify({cmd: 'nt-set', key: 'newtab_clock', value: false})), ''").await;
        let ok = wait(|| !window.browser.store.borrow().b("newtab_clock")).await;
        let hidden = wait_js(&tab.view, "String(document.getElementById('clock').style.display === 'none')").await;
        check(ok && hidden, "a button on the new tab page changes a setting", String::new());

        // The safety features.
        tab.view.load_uri("https://paypa1.com/");
        let ok = wait(|| title(&tab) == "Dangerous site blocked").await;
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

        // A website must not be able to command the browser.
        tab.view.load_html(
            "<script>
              const direct = !!(window.webkit && webkit.messageHandlers && webkit.messageHandlers.aeronix);
              dispatchEvent(new CustomEvent('aeronix-ipc', {detail: JSON.stringify({cmd: 'nt-set', key: 'newtab_sites', value: 'none'})}));
              fetch('aeronix://newtab/api/state').then(() => 'read', () => 'refused').then((state) => {
                document.title = 'site:' + direct + ',' + state;
                location.href = 'aeronix://newtab/';
              });
            </script>",
            Some(PAGE),
        );
        let ok = wait(|| title(&tab).starts_with("site:")).await;
        pause(1500).await;
        let kept = window.browser.store.borrow().s("newtab_sites") == "shortcuts";
        check(ok && kept && title(&tab) == "site:false,refused", "a website cannot command the browser or read its settings", title(&tab));
        check(!address(&tab).starts_with("aeronix:"), "a website cannot open the browser's own pages", address(&tab));

        // Cookies.
        let site = Some("https://cookies.example.com/");
        let read = "<script>document.title = 'cookie:' + document.cookie</script>";
        tab.view.load_html("<script>document.cookie = 'seen=1; max-age=600; Secure'; document.title = 'set:' + document.cookie</script>", site);
        let ok = wait(|| title(&tab).starts_with("set:")).await;
        check(ok && title(&tab) == "set:seen=1", "a site can keep a cookie", title(&tab));
        let hidden = Window::open(&window.browser, true);
        if let Some(third) = hidden.new_tab(None) {
            wait(|| title(&third) == "New private tab").await;
            third.view.load_html(read, site);
            let ok = wait(|| title(&third).starts_with("cookie:")).await;
            check(ok && title(&third) == "cookie:", "a private window does not see it", title(&third));
        }
        hidden.window.close();

        // A site that has no secure version asks first.
        tab.view.load_uri("http://no-such-site.invalid/");
        let ok = wait(|| address(&tab).starts_with("aeronix://insecure")).await;
        check(ok, "a site without https asks before opening", address(&tab));

        // The side panel, the menus and the pages that match Windows.
        window.set_drawer(Some("downloads"));
        let ok = wait(|| window.drawer.is_visible() && window.drawer.allocated_width() >= 300).await;
        let shows = wait_js(&window.drawer, "String(document.body.innerText.includes('Downloads'))").await;
        pause(600).await;
        let beside = window.stack.allocated_width() <= window.window.allocated_width() - 300;
        check(ok && shows && beside, "the side panel opens beside the page", widths(&window));
        window.set_drawer(None);
        let ok = wait(|| !window.drawer.is_visible()).await;
        check(ok, "and closes again", widths(&window));

        window.app_menu("");
        let ok = wait_js(&window.popup, "String(document.body.innerText.includes('New private window'))").await;
        check(ok && window.popup.is_visible(), "the main menu opens", js(&window.popup, "document.body.innerText.slice(0, 80)").await);
        window.close_popup();

        window.suggest("youtu", 200.0, 40.0, 500.0);
        let ok = wait_js(&window.popup, "String(document.body.innerText.includes('youtube.com'))").await;
        check(ok, "typing in the address bar suggests sites", js(&window.popup, "document.body.innerText.slice(0, 80)").await);
        window.close_popup();

        window.open_settings("appearance");
        if let Some(settings) = window.current() {
            let ok = wait_js(&settings.view, "String(document.body.innerText.includes('On startup'))").await;
            check(ok, "the settings page opens", js(&settings.view, "document.body.innerText.slice(0, 80)").await);
            js(&settings.view, "ipc.postMessage(JSON.stringify({cmd: 'set', key: 'theme', value: 'light'})), ''").await;
            let ok = wait(|| window.browser.store.borrow().s("theme") == "light").await;
            let light = wait_js(&window.chrome, "String(getComputedStyle(document.documentElement).colorScheme.includes('light'))").await;
            check(ok && light, "choosing a theme repaints the window", js(&window.chrome, "getComputedStyle(document.documentElement).colorScheme").await);
            window.change_setting("theme", &json!("aeronix"));
            window.close_tab(settings.id);
        }
        window.open_history();
        if let Some(past) = window.current() {
            let ok = wait_js(&past.view, "String(document.body.innerText.includes('example.com'))").await;
            check(ok, "the history page lists visited sites", js(&past.view, "document.body.innerText.slice(0, 120)").await);
            window.close_tab(past.id);
        }

        window.menu_action("grp-new", &tab.id.to_string());
        let group = tab.group.get();
        window.close_popup();
        window.rename_group(group, "Zebra");
        let ok = wait_js(&window.chrome, "String(document.body.innerText.includes('Zebra'))").await;
        check(group != 0 && ok, "tabs can be put in a named group", js(&window.chrome, "document.body.innerText.slice(0, 80)").await);
        window.menu_action("grp-ungroup", &group.to_string());

        // Gaming mode.
        window.toggle_gaming();
        let ok = wait(|| window.side.is_visible()).await;
        check(ok, "gaming mode shows the sidebar", String::new());
        let ok = wait_js(&window.side, "String(document.querySelectorAll('button').length > 5)").await;
        js(&window.side, "ipc.postMessage(JSON.stringify({cmd: 'panel', name: 'control'})), ''").await;
        let opened = wait(|| window.gx.borrow().open).await;
        check(ok && opened, "the sidebar opens its control panel", String::new());
        pause(1500).await;
        check(room(&window, 48 + 292), "the page keeps its room beside the sidebar", widths(&window));
        let Some(home) = window.new_tab(None) else {
            println!("FAIL no tab could open in gaming mode");
            std::process::exit(1);
        };
        let ok = wait_js(&home.view, "String(document.body.classList.contains('gaming'))").await;
        check(ok, "the new tab page changes to the gaming look", String::new());
        gaming::tick(&window.browser);
        pause(1200).await;
        let (memory, available, in_force) = {
            let cap = window.browser.cap.borrow();
            (window.browser.meter.borrow().memory, cap.available(), cap.in_force())
        };
        check(memory > 20_000_000, "memory use is measured", memory.to_string());
        check(available && !in_force.starts_with("max") && !in_force.is_empty(), "the CPU limit is set on the system", format!("available={available} cpu.max={in_force}"));

        // A background tab sleeps and wakes.
        if let Some(other) = window.new_tab(Some("https://example.com/".into())) {
            let ok = wait(|| other.title() == "Example Domain" && !other.view.is_loading()).await;
            window.select(home.id);
            let slept = gaming::sleep(&window, &other);
            pause(800).await;
            check(ok && slept && other.title() == "Example Domain" && other.asleep.borrow().is_some(), "a background tab can sleep", format!("slept={slept} {}", describe(&other)));
            window.select(other.id);
            let ok = wait(|| other.asleep.borrow().is_none() && title(&other) == "Example Domain" && !other.view.is_loading()).await;
            check(ok, "it wakes up when you click it", title(&other));
        }

        // An app in the sidebar.
        window.side_message("site-add", &json!({"text": "example.com"}));
        window.open_panel("site:https://example.com");
        let ok = wait(|| window.gx.borrow().open && window.middle.children().len() > 3).await;
        check(ok, "a website can be added to the sidebar and opened", format!("{}", window.middle.children().len()));

        pause(2500).await;
        check(room(&window, 48 + 400), "a sidebar app takes only its own panel", widths(&window));

        // The tab limit.
        window.browser.store.borrow_mut().set("gx_ram", &json!(512));
        let mut opened = 0;
        while opened < 8 && window.new_tab(None).is_some() {
            opened += 1;
        }
        let count = window.tabs.borrow().len();
        check(count == 3 || (opened == 0 && count > 3), "the tab limit stops extra tabs", count.to_string());
        window.close_popup();

        window.toggle_gaming();
        let ok = wait(|| !window.side.is_visible()).await;
        let free = window.browser.cap.borrow().in_force();
        check(ok && window.middle.children().len() == 3, "turning it off removes the sidebar and its apps", free.clone());
        check(!available || free.is_empty() || free.starts_with("max"), "and lifts the CPU limit", free);

        println!("{} problem(s)", failed.get());
        std::process::exit(if failed.get() == 0 { 0 } else { 1 });
    });
}

fn widths(window: &Window) -> String {
    format!("sidebar={} page={} window={}", window.side.allocated_width(), window.stack.allocated_width(), window.window.allocated_width())
}

/// The sidebar is exactly as wide as it should be, and the page has the rest.
fn room(window: &Window, sidebar: i32) -> bool {
    window.side.allocated_width() == sidebar && window.stack.allocated_width() >= window.window.allocated_width() - sidebar - 20
}

fn describe(tab: &Tab) -> String {
    format!("title={:?} address={:?} loading={}", title(tab), address(tab), tab.view.is_loading())
}

fn title(tab: &Tab) -> String {
    tab.view.title().map(String::from).unwrap_or_default()
}

fn address(tab: &Tab) -> String {
    tab.view.uri().map(String::from).unwrap_or_default()
}

async fn pause(milliseconds: u64) {
    glib::timeout_future(Duration::from_millis(milliseconds)).await;
}

async fn wait(done: impl Fn() -> bool) -> bool {
    for _ in 0..100 {
        pause(200).await;
        if done() {
            return true;
        }
    }
    false
}

/// Runs a script in a page and gives its answer as text.
async fn js(view: &WebView, script: &str) -> String {
    let answer: Rc<RefCell<Option<String>>> = Rc::default();
    let put = answer.clone();
    view.evaluate_javascript(script, None, None, None::<&gio::Cancellable>, move |result| {
        *put.borrow_mut() = Some(result.map(|v| v.to_str().to_string()).unwrap_or_else(|e| e.to_string()));
    });
    wait(|| answer.borrow().is_some()).await;
    let answer = answer.borrow().clone();
    answer.unwrap_or_default()
}

/// Waits until a script answers "true".
async fn wait_js(view: &WebView, script: &str) -> bool {
    for _ in 0..50 {
        pause(200).await;
        if js(view, script).await == "true" {
            return true;
        }
    }
    false
}
