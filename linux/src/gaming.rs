//! Gaming mode: the switch and its animation, the sidebar with its panels and apps, and the
//! limiters. The sidebar is the Windows browser's, so this answers the same messages.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use serde_json::{json, Value};
use webkit2gtk::{
    SnapshotOptions, SnapshotRegion, WebContextExt, WebViewExt, WebsiteDataManagerExtManual, WebsiteDataTypes,
};

use crate::menus::{item, item_x, sep};
use crate::panels::Popup;
use crate::window::{run_script, Tab, Window};
use crate::{limits, rules, store::Site, Browser};

/// id, name, address: the same apps as the Windows sidebar.
const APPS: &[(&str, &str, &str)] = &[
    ("messenger", "Messenger", "https://www.facebook.com/messages/"),
    ("whatsapp", "WhatsApp", "https://web.whatsapp.com/"),
    ("discord", "Discord", "https://discord.com/app"),
    ("telegram", "Telegram", "https://web.telegram.org/"),
    ("facebook", "Facebook", "https://www.facebook.com/"),
    ("instagram", "Instagram", "https://www.instagram.com/"),
    ("x", "X", "https://x.com/"),
    ("twitch", "Twitch", "https://www.twitch.tv/"),
    ("youtube", "YouTube", "https://www.youtube.com/"),
    ("spotify", "Spotify", "https://open.spotify.com/"),
    ("tiktok", "TikTok", "https://www.tiktok.com/"),
    ("reddit", "Reddit", "https://www.reddit.com/"),
    ("steam", "Steam", "https://store.steampowered.com/"),
];
const PANELS: &[&str] = &["control", "tabs", "cleaner", "themes", "notes", "setup"];
/// The settings the sidebar may change.
const KEYS: &[&str] = &[
    "gx_auto_tune", "gx_cpu_on", "gx_cpu", "gx_ram_on", "gx_ram", "gx_only_away", "gx_mute", "gx_background", "gx_apps",
    "gx_apps_place", "gx_icon_size", "gx_tab_cap",
];
/// A website the user added is named by this followed by its address.
const OWN: &str = "site:";
const RAIL: i32 = 48;
const HEADER: i32 = 44;
const PANEL: i32 = 292;
const APP_ZOOM: f64 = 0.8;
const SPLASH_ON: u64 = 1600;
const SPLASH_OFF: u64 = 900;
/// Memory Saver puts a tab to sleep after this long out of sight.
const SAVER_AFTER: Duration = Duration::from_secs(15 * 60);

#[derive(Default)]
pub struct State {
    /// A panel is open, and which one (kept after closing, to open it again).
    pub open: bool,
    panel: String,
    /// Apps opened so far. They keep running when their panel is closed.
    apps: Vec<(String, Rc<Tab>)>,
    mute_all: bool,
    was_on: bool,
    splash: u64,
    slept: Option<Instant>,
}

impl State {
    pub fn app(&self, id: u32) -> Option<Rc<Tab>> {
        self.apps.iter().find(|(_, t)| t.id == id).map(|(_, t)| t.clone())
    }

    fn app_named(&self, name: &str) -> Option<Rc<Tab>> {
        self.apps.iter().find(|(n, _)| n == name).map(|(_, t)| t.clone())
    }
}

/// What the browser is using, measured once a second.
#[derive(Default)]
pub struct Meter {
    last: Option<(Instant, u64)>,
    pub cpu: f64,
    pub memory: u64,
    /// The processor limit is lifted because something is playing.
    eased: bool,
}

/// Where the sidebar (or an app in it) goes, in a space `height` tall with a sidebar `width` wide.
pub fn place(is_sidebar: bool, width: i32, height: i32) -> gdk::Rectangle {
    if is_sidebar {
        gdk::Rectangle::new(0, 0, width.max(1), height.max(1))
    } else {
        // Under the sidebar's title row, and right of its icons.
        gdk::Rectangle::new(RAIL, HEADER, (width - RAIL - 5).max(1), (height - HEADER).max(1))
    }
}

pub fn on(window: &Window) -> bool {
    window.browser.store.borrow().b("gaming_mode")
}

/// How many tabs may be open, and how that was worked out. None: no limit.
pub fn tab_cap(window: &Window) -> Option<(usize, String)> {
    let s = window.browser.store.borrow();
    if !s.b("gaming_mode") || !s.b("gx_tab_cap") {
        return None;
    }
    let threads = limits::threads();
    let (ram, cpu) = limits::tab_shares(s.b("gx_ram_on").then(|| s.n("gx_ram")), s.b("gx_cpu_on").then(|| s.n("gx_cpu")), threads);
    let cap = [ram, cpu].into_iter().flatten().min()?;
    let mut why = Vec::new();
    if let Some(n) = ram {
        why.push(format!("RAM {:.1} GB allows {n}", s.n("gx_ram") as f64 / 1024.0));
    }
    if let Some(n) = cpu {
        why.push(format!("CPU {}% of {threads} threads allows {n}", s.n("gx_cpu")));
    }
    Some((cap as usize, why.join(", ")))
}

// ---------------------------------------------------------------- tabs asleep

/// Ends a background tab's process to give back its memory. Selecting it loads the page again.
pub fn sleep(window: &Window, tab: &Tab) -> bool {
    let address = tab.address();
    let busy = tab.id == window.active.get() || tab.view.is_loading() || tab.view.is_playing_audio();
    if tab.asleep.borrow().is_some() || tab.shares.get() || busy || !address.starts_with("http") {
        return false;
    }
    let title = tab.title();
    *tab.asleep.borrow_mut() = Some((title, address));
    tab.view.terminate_web_process();
    true
}

pub fn wake(tab: &Tab) {
    let asleep = tab.asleep.borrow_mut().take();
    if asleep.is_some() {
        tab.view.reload();
    }
}

fn sleep_all(window: &Window) {
    let tabs: Vec<Rc<Tab>> = window.tabs.borrow().clone();
    for tab in tabs {
        sleep(window, &tab);
    }
}

// ---------------------------------------------------------------- once a second

pub fn tick(browser: &Rc<Browser>) {
    let windows: Vec<Rc<Window>> = browser.windows.borrow().clone();
    let (gaming, cpu_on, cpu_limit, auto, only_away, ram_on, ram_limit) = {
        let s = browser.store.borrow();
        (s.b("gaming_mode"), s.b("gx_cpu_on"), s.n("gx_cpu") as u32, s.b("gx_auto_tune"), s.b("gx_only_away"), s.b("gx_ram_on"), s.n("gx_ram") as u64)
    };
    let playing = windows.iter().any(|w| w.tabs.borrow().iter().any(|t| t.view.is_playing_audio()) || w.gx.borrow().apps.iter().any(|(_, t)| t.view.is_playing_audio()));
    let away = !windows.iter().any(|w| w.window.is_active());
    let limiting = gaming && (!only_away || away);
    let eased = auto && playing;
    browser.cap.borrow_mut().set(Some(cpu_limit).filter(|p| limiting && cpu_on && !eased && *p < 100));

    if gaming {
        let (memory, ticks) = limits::usage();
        let mut meter = browser.meter.borrow_mut();
        let now = Instant::now();
        meter.cpu = meter.last.map_or(0.0, |(then, before)| limits::percent(ticks.saturating_sub(before), (now - then).as_secs_f64()));
        meter.last = Some((now, ticks));
        meter.memory = memory;
        meter.eased = eased && limiting && cpu_on;
    } else {
        browser.meter.borrow_mut().last = None;
    }
    let memory = browser.meter.borrow().memory;
    let saver = browser.store.borrow().b("memory_saver");

    for window in &windows {
        if saver {
            let tabs: Vec<Rc<Tab>> = window.tabs.borrow().clone();
            for tab in tabs.iter().filter(|t| t.seen.get().elapsed() > SAVER_AFTER && !t.pinned.get()) {
                sleep(window, tab);
            }
        }
        // Over the memory limit: one more tab goes to sleep, longest unused first.
        let rested = window.gx.borrow().slept.is_none_or(|t| t.elapsed() > Duration::from_secs(2));
        if limiting && ram_on && memory > ram_limit * 1024 * 1024 && rested {
            let mut tabs: Vec<Rc<Tab>> = window.tabs.borrow().clone();
            tabs.sort_by_key(|t| t.used.get());
            if tabs.iter().any(|t| sleep(window, t)) {
                window.gx.borrow_mut().slept = Some(Instant::now());
            }
        }
        window.push_state();
        window.push_side();
    }
}

fn folder_size(dir: &std::path::Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => folder_size(&e.path()),
            Ok(m) if m.is_file() => m.len(),
            _ => 0,
        })
        .sum()
}

impl Window {
    // ------------------------------------------------------------------ the switch

    pub fn toggle_gaming(self: &Rc<Self>) {
        let now_on = !on(self);
        self.browser.store.borrow_mut().set("gaming_mode", &json!(now_on));
        self.browser.store.borrow().save();
        if !now_on {
            self.browser.cap.borrow_mut().set(None);
            let windows: Vec<Rc<Window>> = self.browser.windows.borrow().clone();
            for window in windows {
                let tabs: Vec<Rc<Tab>> = window.tabs.borrow().clone();
                if let Some(tab) = tabs.iter().find(|t| t.id == window.active.get()) {
                    wake(tab);
                }
            }
        }
        self.show_splash(now_on);
        self.settings_changed();
        tick(&self.browser);
    }

    /// The animation over the whole window.
    fn show_splash(self: &Rc<Self>, turned_on: bool) {
        let chips = {
            let s = self.browser.store.borrow();
            if !s.b("animations") {
                return;
            }
            let mut chips = Vec::new();
            if s.b("gx_cpu_on") && s.n("gx_cpu") < 100 && self.browser.cap.borrow().available() {
                chips.push(format!("CPU {}%", s.n("gx_cpu")));
            }
            if s.b("gx_ram_on") {
                chips.push(format!("RAM {:.1} GB", s.n("gx_ram") as f64 / 1024.0));
            }
            chips
        };
        let ms = if turned_on { SPLASH_ON } else { SPLASH_OFF };
        let number = {
            let mut gx = self.gx.borrow_mut();
            gx.splash += 1;
            gx.splash
        };
        let data = json!({"on": turned_on, "chips": chips, "ms": ms, "id": number});
        let (wide, high) = (self.layers.allocated_width(), self.layers.allocated_height());
        self.show_popup(Popup::Splash, 0, 0, wide, high, format!("showSplash({data})"));
        // Hides itself even if the page never answers.
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(Duration::from_millis(ms + 150), move || {
            if let Some(window) = weak.upgrade() {
                if window.gx.borrow().splash == number && window.popup_kind.get() == Popup::Splash {
                    window.close_popup();
                }
            }
        });
    }

    // ------------------------------------------------------------------ the sidebar

    /// Brings the sidebar, the apps and muting in line with the settings. Safe to call any time.
    pub fn apply_gaming(&self) {
        let gaming = on(self);
        let (mute_back, last_panel) = {
            let s = self.browser.store.borrow();
            (s.b("gx_mute"), s.s("gx_panel"))
        };
        let switched = self.gx.borrow().was_on != gaming;
        if switched {
            let mut gx = self.gx.borrow_mut();
            gx.was_on = gaming;
            if gaming && !last_panel.is_empty() {
                // The panel comes back where it was left.
                gx.panel = last_panel;
                gx.open = true;
            }
            if !gaming {
                let apps = std::mem::take(&mut gx.apps);
                gx.open = false;
                gx.mute_all = false;
                drop(gx);
                for (_, app) in apps {
                    self.middle.remove(&app.view);
                    // SAFETY: the app is out of the list and the window.
                    unsafe { app.view.destroy() };
                }
            }
        }

        let (open, panel, apps, mute_all) = {
            let gx = self.gx.borrow();
            (gx.open, gx.panel.clone(), gx.apps.clone(), gx.mute_all)
        };
        let shown = gaming && !self.is_full();
        let width = if !shown { 0 } else if open { RAIL + self.panel_width(&panel) } else { RAIL };
        self.side_width.set(width);
        self.gap.set_size_request(width, -1);
        self.side.set_visible(shown);
        self.middle.queue_resize();
        for (name, app) in &apps {
            app.view.set_visible(shown && open && *name == panel);
            app.view.set_is_muted(app.muted.get() || mute_all);
        }
        let active = self.active.get();
        let tabs: Vec<Rc<Tab>> = self.tabs.borrow().clone();
        for tab in tabs {
            tab.view.set_is_muted(tab.muted.get() || (gaming && (mute_all || (mute_back && tab.id != active))));
        }
        self.push_side();
    }

    fn panel_width(&self, panel: &str) -> i32 {
        if self.find_app(panel).is_none() {
            return PANEL;
        }
        let wanted = self.browser.store.borrow().n("gx_panel_width") as i32;
        wanted.min(self.window.allocated_width() - RAIL - 200).max(300)
    }

    /// (name, address) of a website on the strip: one of ours or one the user added.
    fn find_app(&self, id: &str) -> Option<(String, String)> {
        let s = self.browser.store.borrow();
        match id.strip_prefix(OWN) {
            Some(url) => s.sites.iter().find(|x| x.url == url).map(|x| (x.title.clone(), x.url.clone())),
            None => APPS.iter().find(|a| a.0 == id && s.s("gx_apps").split(',').any(|x| x == id)).map(|a| (a.1.to_string(), a.2.to_string())),
        }
    }

    /// Opens a panel, or closes it when it is the one already open.
    pub fn open_panel(self: &Rc<Self>, name: &str) {
        let app = self.find_app(name);
        if !on(self) || (app.is_none() && !PANELS.contains(&name)) {
            return;
        }
        let same = self.gx.borrow().open && self.gx.borrow().panel == name;
        {
            let mut gx = self.gx.borrow_mut();
            gx.panel = name.to_string();
            gx.open = !same;
        }
        let keep = if !same && PANELS.contains(&name) && name != "setup" { name } else { "" };
        self.browser.store.borrow_mut().set("gx_panel", &json!(keep));
        if let Some((_, address)) = app.filter(|_| !same) {
            let running = self.gx.borrow().app_named(name);
            if running.is_none() {
                let tab = self.new_view(None);
                tab.view.set_zoom_level(APP_ZOOM);
                self.middle.add_overlay(&tab.view);
                tab.view.load_uri(&address);
                self.gx.borrow_mut().apps.push((name.to_string(), tab));
            }
        }
        self.apply_gaming();
        self.push_state();
        if name == "cleaner" {
            let size = folder_size(&self.browser.cache).saturating_sub(folder_size(&self.browser.cache.join("rules")));
            run_script(&self.side, &format!("window.__cache && __cache({size})"));
        }
        if name == "notes" {
            let notes = json!(self.browser.store.borrow().notes());
            run_script(&self.side, &format!("window.__notes && __notes({notes})"));
        }
    }

    fn close_panel(&self) {
        self.gx.borrow_mut().open = false;
        self.browser.store.borrow_mut().set("gx_panel", &json!(""));
        self.apply_gaming();
        self.push_state();
    }

    pub fn toggle_side_panel(self: &Rc<Self>) {
        let (open, last) = {
            let gx = self.gx.borrow();
            (gx.open, gx.panel.clone())
        };
        if open {
            self.close_panel();
        } else {
            let gone = !PANELS.contains(&last.as_str()) && self.find_app(&last).is_none();
            self.open_panel(if gone { "control" } else { &last });
        }
    }

    fn current_app(&self) -> Option<(String, Rc<Tab>)> {
        let gx = self.gx.borrow();
        gx.app_named(&gx.panel).map(|tab| (gx.panel.clone(), tab))
    }

    fn unload_app(&self, name: &str) {
        let app = {
            let mut gx = self.gx.borrow_mut();
            let at = gx.apps.iter().position(|(n, _)| n == name);
            at.map(|i| gx.apps.remove(i).1)
        };
        if let Some(app) = app {
            self.middle.remove(&app.view);
            // SAFETY: the app is out of the list and the window.
            unsafe { app.view.destroy() };
        }
    }

    pub fn push_side(&self) {
        if !on(self) {
            return;
        }
        let tabs: Vec<Value> = {
            let tabs = self.tabs.borrow();
            tabs.iter()
                .filter(|t| !t.is_ours())
                .map(|t| {
                    json!({"id": t.id, "title": t.title(), "cpu": 0, "memory": 0, "active": t.id == self.active.get(),
                           "asleep": t.asleep.borrow().is_some(), "audio": t.view.is_playing_audio()})
                })
                .collect()
        };
        let cap = tab_cap(self).map(|(cap, why)| json!({"open": self.tabs.borrow().len(), "cap": cap, "why": why}));
        let page = self.current().map(|t| t.address()).unwrap_or_default();
        let wallpaper = self.browser.wallpaper().map_or(0, |(_, n)| n);
        let (open, panel, loaded, mute_all) = {
            let gx = self.gx.borrow();
            (gx.open, gx.panel.clone(), gx.apps.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>(), gx.mute_all)
        };
        let app = self.find_app(&panel).filter(|_| open).map(|(name, _)| {
            let back = self.gx.borrow().app_named(&panel).is_some_and(|t| t.view.can_go_back());
            json!({"name": name, "canBack": back})
        });
        let width = self.panel_width(&panel);
        let cap_now = self.browser.cap.borrow();
        let meter = self.browser.meter.borrow();
        let s = self.browser.store.borrow();
        let sites: Vec<Value> = s.sites.iter().map(|x| json!({"id": format!("{OWN}{}", x.url), "title": x.title, "url": x.url, "icon": ""})).collect();
        let limiting = !s.b("gx_only_away") || !self.window.is_active();
        let data = json!({
            "settings": s.json(), "panel": panel, "open": open, "app": app, "width": width, "sites": sites, "unread": {},
            "loaded": loaded, "muted": [], "canAddPage": page.starts_with("http"), "muteAll": mute_all, "wallpaper": wallpaper,
            "cpu": meter.cpu, "memory": meter.memory, "speed": 0, "cap": cap_now.now.unwrap_or(0), "limiting": limiting,
            "auto": false, "eased": if meter.eased { "playing" } else { "" }, "canCap": cap_now.available(), "outsiders": [],
            "tabs": tabs, "tabCap": cap, "totalMemory": limits::total_memory(),
        });
        run_script(&self.side, &format!("window.__gx && __gx({data})"));
    }

    pub fn side_message(self: &Rc<Self>, command: &str, message: &Value) {
        let text = |key: &str| message.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        let flag = |key: &str| message.get(key) == Some(&json!(true));
        let id = message.get("id").and_then(Value::as_u64).unwrap_or(0) as u32;
        match command {
            "ready" => self.push_side(),
            "press" => self.dismiss_menu(),
            "menu" => {
                let number = |key: &str| message.get(key).and_then(Value::as_f64).unwrap_or(0.0);
                self.side_menu(&text("app"), number("x"), number("y"));
            }
            "panel" => self.open_panel(&text("name")),
            "toggle-panel" => self.toggle_side_panel(),
            "close-panel" => self.close_panel(),
            "off" | "toggle" => self.toggle_gaming(),
            "app-back" => {
                if let Some((_, app)) = self.current_app() {
                    app.view.go_back();
                }
            }
            "app-reload" => {
                if let Some((_, app)) = self.current_app() {
                    app.view.reload();
                }
            }
            "app-tab" => {
                if let Some((_, app)) = self.current_app() {
                    self.new_tab(Some(app.address()).filter(|a| a.starts_with("http")));
                }
            }
            "app-unload" => {
                if let Some((name, _)) = self.current_app() {
                    self.unload_app(&name);
                    self.close_panel();
                }
            }
            "set" => {
                let key = text("key");
                if KEYS.contains(&key.as_str()) && self.browser.store.borrow_mut().set(&key, message.get("value").unwrap_or(&Value::Null)) {
                    self.browser.store.borrow().save();
                    self.settings_changed();
                    tick(&self.browser);
                }
            }
            "boost" => {
                sleep_all(self);
                self.push_state();
                self.push_side();
            }
            "sleep" => {
                if let Some(tab) = self.tab(id) {
                    sleep(self, &tab);
                    self.push_state();
                    self.push_side();
                }
            }
            "close" => self.close_tab(id),
            "select" => self.select(id),
            "mute-all" => {
                let muted = !self.gx.borrow().mute_all;
                self.gx.borrow_mut().mute_all = muted;
                self.apply_gaming();
            }
            "clean" => self.clean(flag("cache"), flag("cookies"), flag("history"), flag("downloads")),
            "notes" => self.browser.store.borrow().set_notes(&text("text")),
            "preview" => {
                self.new_tab(None);
            }
            "picture" => self.choose_picture("gx_background"),
            "snapshot" => self.screenshot(),
            "arcade" | "history" | "downloads" | "settings" => self.menu_action(command, ""),
            "site-add" => {
                let typed = text("text");
                let address = rules::address_for(&typed, "google");
                let address = if typed.contains(char::is_whitespace) || !typed.contains('.') { String::new() } else { address };
                self.add_site(address);
            }
            "site-add-page" => self.add_site(self.current().map(|t| t.address()).unwrap_or_default()),
            "site-remove" => self.remove_site(&text("url")),
            "width" => {
                let wide = message.get("w").and_then(Value::as_i64).unwrap_or(400);
                self.browser.store.borrow_mut().set("gx_panel_width", &json!(wide));
                self.apply_gaming();
            }
            "width-done" => self.browser.store.borrow().save(),
            _ => {}
        }
    }

    fn add_site(&self, address: String) {
        let host = rules::host_of(&address);
        let problem = if host.is_empty() {
            "Enter a web address, like youtube.com."
        } else if self.browser.store.borrow().sites.len() >= 20 {
            "The sidebar is full. Remove a website first."
        } else {
            let title = host.trim_start_matches("www.").to_string();
            let mut store = self.browser.store.borrow_mut();
            store.sites.retain(|s| s.url != address);
            store.sites.push(Site { title, url: address });
            store.save();
            ""
        };
        run_script(&self.side, &format!("window.__siteAdded && __siteAdded({})", json!(problem)));
        self.push_side();
    }

    fn remove_site(&self, url: &str) {
        self.unload_app(&format!("{OWN}{url}"));
        self.browser.store.borrow_mut().sites.retain(|s| s.url != url);
        self.browser.store.borrow().save();
        self.push_side();
    }

    /// Puts one of our apps on the sidebar, or takes it off.
    pub fn toggle_side_app(&self, id: &str) {
        if !on(self) || !APPS.iter().any(|a| a.0 == id) {
            return;
        }
        let chosen = self.browser.store.borrow().s("gx_apps");
        let listed = |name: &str| chosen.split(',').any(|x| x == name);
        let list: Vec<&str> = APPS.iter().map(|a| a.0).filter(|a| listed(a) != (*a == id)).collect();
        // An app taken off the strip stops too: nothing would be left to close it with.
        if listed(id) {
            self.unload_app(id);
            if self.gx.borrow().panel == id {
                self.close_panel();
            }
        }
        self.change_setting("gx_apps", &json!(list.join(",")));
    }

    /// Right-click on the sidebar: on an app, what to do with it; anywhere else, which apps to show.
    fn side_menu(&self, app: &str, x: f64, y: f64) {
        if !on(self) {
            return;
        }
        let (chosen, position, size) = {
            let s = self.browser.store.borrow();
            (s.s("gx_apps"), s.s("gx_apps_place"), s.s("gx_icon_size"))
        };
        let choices: Vec<Value> = APPS
            .iter()
            .map(|(id, name, _)| json!({"act": "gx-show", "arg": id, "label": name, "check": chosen.split(',').any(|x| x == *id)}))
            .collect();
        let mut items = match self.find_app(app) {
            Some((name, _)) => {
                let running = self.gx.borrow().app_named(app);
                let mute = if running.as_ref().is_some_and(|t| t.muted.get()) { "Unmute" } else { "Mute" };
                vec![
                    json!({"head": name}),
                    item("gx-totab", app, "Open in a tab", ""),
                    item_x("gx-mute", app, mute, "", false, running.is_none()),
                    item_x("gx-unload", app, "Close app", "", false, running.is_none()),
                    item("gx-show", app, "Remove from sidebar", ""),
                    sep(),
                    json!({"label": "Choose apps", "sub": choices}),
                ]
            }
            None => {
                let web = self.current().is_some_and(|t| t.address().starts_with("http"));
                let mut items = vec![item_x("gx-addpage", "", "Add this page to the sidebar", "", false, !web), sep(), json!({"head": "Show in sidebar"})];
                items.extend(choices);
                items.push(sep());
                items
            }
        };
        let radio = |act: &str, now: &str, choices: &[(&str, &str)]| -> Vec<Value> {
            choices.iter().map(|(value, label)| json!({"act": act, "arg": value, "label": label, "check": now == *value})).collect()
        };
        items.push(json!({"label": "Icon position", "sub": radio("gx-place", &position, &[("top", "Top"), ("middle", "Middle"), ("bottom", "Bottom")])}));
        items.push(json!({"label": "Icon size", "sub": radio("gx-size", &size, &[("small", "Small"), ("medium", "Medium"), ("large", "Large")])}));
        items.push(item("settings", "gaming", "Gaming settings", ""));
        let top = if self.is_full() { 0 } else { self.chrome.allocated_height() };
        self.show_menu(items, x, f64::from(top) + y);
    }

    pub fn side_menu_action(self: &Rc<Self>, act: &str, arg: &str) {
        if !on(self) {
            return;
        }
        match act {
            "gx-place" => self.change_setting("gx_apps_place", &json!(arg)),
            "gx-size" => self.change_setting("gx_icon_size", &json!(arg)),
            "gx-nocap" => self.change_setting("gx_tab_cap", &json!(false)),
            "gx-addpage" => self.add_site(self.current().map(|t| t.address()).unwrap_or_default()),
            "gx-limits" => {
                if !(self.gx.borrow().open && self.gx.borrow().panel == "control") {
                    self.open_panel("control");
                }
            }
            "gx-show" => match arg.strip_prefix(OWN) {
                Some(url) => self.remove_site(url),
                None => self.toggle_side_app(arg),
            },
            "gx-mute" => {
                let app = self.gx.borrow().app_named(arg);
                if let Some(app) = app {
                    app.muted.set(!app.muted.get());
                    self.apply_gaming();
                }
            }
            "gx-unload" => {
                self.unload_app(arg);
                if self.gx.borrow().panel == arg {
                    self.close_panel();
                }
            }
            "gx-totab" => {
                if let Some((_, home)) = self.find_app(arg) {
                    let running = self.gx.borrow().app_named(arg).map(|t| t.address()).filter(|a| a.starts_with("http"));
                    self.close_panel();
                    self.new_tab(Some(running.unwrap_or(home)));
                }
            }
            _ => {}
        }
    }

    fn clean(self: &Rc<Self>, cache: bool, cookies: bool, history: bool, downloads: bool) {
        if history {
            self.browser.store.borrow_mut().history.clear();
            self.browser.store.borrow().save();
        }
        if downloads {
            self.browser.downloads.borrow_mut().retain(|d| d.state == "downloading");
        }
        let mut types = WebsiteDataTypes::empty();
        if cache {
            types |= WebsiteDataTypes::MEMORY_CACHE | WebsiteDataTypes::DISK_CACHE | WebsiteDataTypes::DOM_CACHE;
        }
        if cookies {
            types |= WebsiteDataTypes::COOKIES
                | WebsiteDataTypes::LOCAL_STORAGE
                | WebsiteDataTypes::SESSION_STORAGE
                | WebsiteDataTypes::INDEXEDDB_DATABASES
                | WebsiteDataTypes::SERVICE_WORKER_REGISTRATIONS;
        }
        let side = self.side.clone();
        let done = glib::thread_guard::ThreadGuard::new(move |ok: bool| run_script(&side, &format!("window.__cleaned && __cleaned({ok})")));
        match self.browser.normal.website_data_manager().filter(|_| !types.is_empty()) {
            Some(data) => data.clear(types, glib::TimeSpan(0), None::<&gio::Cancellable>, move |result| (done.into_inner())(result.is_ok())),
            None => (done.into_inner())(true),
        }
        self.settings_changed();
    }

    /// Saves a picture of the page in your Pictures folder.
    pub fn screenshot(self: &Rc<Self>) {
        let Some(tab) = self.current() else { return };
        let folder = glib::user_special_dir(glib::UserDirectory::Pictures).unwrap_or_else(glib::home_dir);
        let when = glib::DateTime::now_local().and_then(|d| d.format("%Y%m%d-%H%M%S")).map(String::from).unwrap_or_default();
        let path = folder.join(format!("Aeronix-{when}.png"));
        let weak = Rc::downgrade(self);
        tab.view.snapshot(SnapshotRegion::Visible, SnapshotOptions::empty(), None::<&gio::Cancellable>, move |result| {
            let saved = result.ok().is_some_and(|surface| std::fs::File::create(&path).is_ok_and(|mut file| surface.write_to_png(&mut file).is_ok()));
            if let Some(window) = weak.upgrade() {
                if saved {
                    window.browser.downloads.borrow_mut().insert(0, crate::Download { path: path.clone(), state: "done", host: "this page".into() });
                    window.show_drawer("downloads");
                }
            }
        });
    }
}
