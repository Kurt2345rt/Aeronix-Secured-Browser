//! A window: the Windows browser's toolbar and tab strip, the tabs below it, the gaming sidebar on
//! the left, and what every button does.

use std::cell::{Cell, RefCell};
use std::collections::hash_map::RandomState;
use std::collections::HashSet;
use std::hash::BuildHasher;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gdk_pixbuf, gio, glib};
use javascriptcore::ValueExt;
use serde_json::{json, Value};
use webkit2gtk::{
    LoadEvent, NavigationPolicyDecision, NavigationPolicyDecisionExt, NavigationType, PermissionRequestExt, PolicyDecision,
    PolicyDecisionExt, PolicyDecisionType, ResponsePolicyDecision, ResponsePolicyDecisionExt, SettingsExt, URIRequestExt,
    URIResponseExt, UserContentInjectedFrames, UserContentManager, UserContentManagerExt, UserScript, UserScriptInjectionTime,
    WebContext, WebView, WebViewExt,
};

use crate::{gaming, pages, rules, store::Site, Browser};

/// The tab strip and toolbar, and the bookmarks bar under them.
const BARS: i32 = 84;
const BOOKMARKS: i32 = 32;
/// The border that resizes the window.
const EDGE: i32 = 4;
const MESSAGES: &str = "aeronix";

/// Which part of the window sent a message.
#[derive(Clone, Copy, PartialEq)]
pub enum From {
    Bar,
    Side,
    Splash,
    Page(u32),
}

pub struct Tab {
    pub id: u32,
    pub view: WebView,
    /// While a warning is shown: the address it is about.
    pub warned: RefCell<Option<String>>,
    /// The address of the page that is really showing.
    committed: RefCell<String>,
    /// We are about to open one of our own pages here.
    expect_ours: Cell<bool>,
    pub muted: Cell<bool>,
    pub pinned: Cell<bool>,
    /// Asleep to save memory: the title and address to show meanwhile.
    pub asleep: RefCell<Option<(String, String)>>,
    /// When it was last in front, for choosing which tab sleeps first.
    pub used: Cell<u64>,
    /// A pop-up and the page that opened it share a process, so neither can sleep.
    pub shares: Cell<bool>,
}

impl Tab {
    pub fn address(&self) -> String {
        match &*self.asleep.borrow() {
            Some((_, address)) => address.clone(),
            None => self.view.uri().map(String::from).filter(|u| u != "about:blank").unwrap_or_default(),
        }
    }

    pub fn is_ours(&self) -> bool {
        let address = self.address();
        address.is_empty() || address.starts_with("aeronix:")
    }

    pub fn title(&self) -> String {
        if let Some((title, _)) = &*self.asleep.borrow() {
            return title.clone();
        }
        let address = self.address();
        let title = self.view.title().map(String::from).unwrap_or_default();
        if !title.is_empty() && !title.starts_with("aeronix://") {
            title
        } else if address.starts_with("aeronix://arcade") {
            "Arcade".into()
        } else if self.is_ours() {
            "New tab".into()
        } else {
            rules::host_of(&address)
        }
    }

    /// Opens one of Aeronix's own pages.
    pub fn show_ours(&self, address: &str) {
        self.expect_ours.set(true);
        self.view.load_uri(address);
    }
}

pub struct Window {
    pub browser: Rc<Browser>,
    context: WebContext,
    pub private: bool,
    pub window: gtk::Window,
    edge: gtk::Box,
    pub chrome: WebView,
    pub stack: gtk::Stack,
    /// The sidebar and the apps in it lie on top of this, over `gap`; see `gaming::place`.
    pub middle: gtk::Overlay,
    pub gap: gtk::Box,
    pub side_width: Rc<Cell<i32>>,
    pub side: WebView,
    pub splash: WebView,
    pub tabs: RefCell<Vec<Rc<Tab>>>,
    pub active: Cell<u32>,
    turn: Cell<u64>,
    allowed: RefCell<HashSet<String>>,
    closed: RefCell<Vec<String>>,
    pub menu: RefCell<Option<gtk::Popover>>,
    pub gx: RefCell<gaming::State>,
    last_state: RefCell<String>,
    /// Full screen, from a video or F11.
    full: Cell<bool>,
    /// The toolbar has loaded and answered (for the self-test).
    pub bar_ready: Cell<bool>,
}

/// Passes messages from Aeronix's own pages to the browser. It lives in a part of the page that
/// websites cannot reach, and does nothing anywhere but on aeronix:// pages.
fn bridge() -> UserScript {
    UserScript::for_world(
        "if (location.protocol === 'aeronix:') addEventListener('aeronix-ipc', (event) => webkit.messageHandlers.aeronix.postMessage(String(event.detail)));",
        UserContentInjectedFrames::TopFrame,
        UserScriptInjectionTime::Start,
        MESSAGES,
        &[],
        &[],
    )
}

/// Takes the tracking parts off a link at the moment you click it, and stops it reporting the click.
fn link_cleaner() -> UserScript {
    let names = rules::TRACKING.iter().map(|n| format!("'{n}'")).collect::<Vec<_>>().join(",");
    let source = format!(
        "(() => {{
          const gone = new Set([{names}]);
          const clean = (event) => {{
            const link = event.target.closest && event.target.closest('a[href], area[href]');
            if (!link) return;
            link.removeAttribute('ping');
            if (!/^https?:$/.test(link.protocol) || !link.search) return;
            const address = new URL(link.href);
            const parts = address.search.slice(1).split('&');
            const kept = parts.filter((part) => {{
              const name = part.split('=')[0].toLowerCase();
              return !name.startsWith('utm_') && !gone.has(name);
            }});
            if (kept.length === parts.length) return;
            address.search = kept.join('&');
            link.href = address.href;
          }};
          addEventListener('click', clean, true);
          addEventListener('auxclick', clean, true);
        }})();"
    );
    UserScript::for_world(&source, UserContentInjectedFrames::AllFrames, UserScriptInjectionTime::Start, "aeronix-links", &[], &[])
}

/// A message channel for one view, sending what arrives to `receive`.
fn channel(receive: impl Fn(Value) + 'static) -> UserContentManager {
    let manager = UserContentManager::new();
    manager.register_script_message_handler_in_world(MESSAGES, MESSAGES);
    manager.add_script(&bridge());
    manager.connect_script_message_received(Some(MESSAGES), move |_, result| {
        let text = result.js_value().map(|v| v.to_str().to_string()).unwrap_or_default();
        if let Ok(message) = serde_json::from_str::<Value>(&text) {
            let receive = &receive;
            receive(message);
        }
    });
    manager
}

pub fn run_script(view: &WebView, script: &str) {
    view.evaluate_javascript(script, None, None, None::<&gio::Cancellable>, |_| {});
}

/// One of the window's own bars: it shows an Aeronix page and never anything else.
fn bar(browser: &Rc<Browser>, manager: &UserContentManager, address: &str) -> WebView {
    let view = WebView::builder().web_context(&browser.ui).user_content_manager(manager).build();
    view.set_background_color(&gdk::RGBA::new(0.027, 0.039, 0.075, 1.0));
    view.connect_context_menu(|_, _, _, _| true);
    view.connect_decide_policy(|_, decision, kind| {
        let outside = kind != PolicyDecisionType::Response
            && decision
                .downcast_ref::<NavigationPolicyDecision>()
                .and_then(|d| d.navigation_action())
                .and_then(|a| a.request())
                .and_then(|r| r.uri())
                .is_some_and(|u| !u.starts_with("aeronix://"));
        if outside {
            decision.ignore();
        }
        outside
    });
    view.load_uri(address);
    view
}

impl Window {
    pub fn open(browser: &Rc<Browser>, private: bool) -> Rc<Window> {
        let context = if private {
            // Kept in memory only, and gone when the window closes.
            let context = WebContext::new_ephemeral();
            browser.prepare(&context);
            context
        } else {
            browser.normal.clone()
        };

        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_decorated(false);
        window.set_default_size(1200, 780);
        window.set_size_request(560, 420);
        if let Ok(icon) = gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(pages::LOGO)) {
            window.set_icon(Some(&icon));
        }

        // The bars send their messages here once the window exists.
        let later: Rc<RefCell<std::rc::Weak<Window>>> = Rc::default();
        let to = |source: From| {
            let later = later.clone();
            channel(move |message| {
                let window = later.borrow().upgrade();
                if let Some(window) = window {
                    window.message(source, &message);
                }
            })
        };
        let chrome = bar(browser, &to(From::Bar), "aeronix://chrome/");
        let side = bar(browser, &to(From::Side), "aeronix://gaming/");
        let splash = bar(browser, &to(From::Splash), "aeronix://overlay/");
        splash.set_background_color(&gdk::RGBA::new(0.0, 0.0, 0.0, 0.0));

        chrome.set_size_request(-1, BARS);
        let stack = gtk::Stack::new();
        stack.set_hexpand(true);
        stack.set_vexpand(true);

        // The page leaves a gap, and the sidebar and its apps are placed over it by hand. Left to
        // GTK they take the width the page inside them would like, which can be the whole window.
        let gap = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.pack_start(&gap, false, false, 0);
        row.pack_start(&stack, true, true, 0);
        let middle = gtk::Overlay::new();
        middle.add(&row);
        side.set_no_show_all(true);
        middle.add_overlay(&side);
        let side_width: Rc<Cell<i32>> = Rc::default();
        let (wide, rail) = (side_width.clone(), side.clone());
        middle.connect_get_child_position(move |middle, child| {
            Some(gaming::place(child == rail.upcast_ref::<gtk::Widget>(), wide.get(), middle.allocated_height()))
        });
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.pack_start(&chrome, false, false, 0);
        column.pack_start(&middle, true, true, 0);

        let layers = gtk::Overlay::new();
        layers.add(&column);
        splash.set_no_show_all(true);
        layers.add_overlay(&splash);

        let edge = gtk::Box::new(gtk::Orientation::Vertical, 0);
        edge.set_border_width(EDGE as u32);
        edge.pack_start(&layers, true, true, 0);
        let frame = gtk::EventBox::new();
        frame.add(&edge);
        window.add(&frame);

        let this = Rc::new(Window {
            browser: browser.clone(),
            context,
            private,
            window: window.clone(),
            edge,
            chrome,
            stack,
            middle,
            gap,
            side_width,
            side,
            splash,
            tabs: RefCell::new(Vec::new()),
            active: Cell::new(0),
            turn: Cell::new(0),
            allowed: RefCell::new(HashSet::new()),
            closed: RefCell::new(Vec::new()),
            menu: RefCell::new(None),
            gx: RefCell::new(Default::default()),
            last_state: RefCell::new(String::new()),
            full: Cell::new(false),
            bar_ready: Cell::new(false),
        });
        *later.borrow_mut() = Rc::downgrade(&this);
        this.resizable_edge(&frame);

        let weak = Rc::downgrade(&this);
        window.connect_key_press_event(move |_, key| {
            let used = weak.upgrade().is_some_and(|w| w.shortcut(key));
            if used {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        let weak = Rc::downgrade(&this);
        window.connect_window_state_event(move |_, _| {
            if let Some(window) = weak.upgrade() {
                window.fit_edge();
                window.push_state();
            }
            glib::Propagation::Proceed
        });
        let weak = Rc::downgrade(&this);
        window.connect_destroy(move |_| {
            let Some(window) = weak.upgrade() else { return };
            window.browser.store.borrow().save();
            window.browser.windows.borrow_mut().retain(|w| !Rc::ptr_eq(w, &window));
            if window.browser.windows.borrow().is_empty() {
                window.browser.cap.borrow_mut().set(None);
                gtk::main_quit();
            }
        });

        browser.windows.borrow_mut().push(this.clone());
        window.show_all();
        this.set_title(None);
        this.apply_gaming();
        this
    }

    /// An undecorated window has no border to pull, so the thin frame around it does that.
    fn resizable_edge(self: &Rc<Self>, frame: &gtk::EventBox) {
        fn side_of(frame: &gtk::EventBox, x: f64, y: f64) -> Option<gdk::WindowEdge> {
            use gdk::WindowEdge::*;
            let (w, h) = (f64::from(frame.allocated_width()), f64::from(frame.allocated_height()));
            let near = f64::from(EDGE) + 1.0;
            let corner = 14.0;
            let (left, right, top, bottom) = (x <= near, x >= w - near, y <= near, y >= h - near);
            if !(left || right || top || bottom) {
                return None;
            }
            let (west, east, north, south) = (x <= corner, x >= w - corner, y <= corner, y >= h - corner);
            Some(match (west, east, north, south) {
                (true, _, true, _) => NorthWest,
                (_, true, true, _) => NorthEast,
                (true, _, _, true) => SouthWest,
                (_, true, _, true) => SouthEast,
                _ if left => West,
                _ if right => East,
                _ if top => North,
                _ => South,
            })
        }
        frame.add_events(gdk::EventMask::BUTTON_PRESS_MASK);
        let window = self.window.clone();
        frame.connect_button_press_event(move |frame, event| {
            let (x, y) = event.position();
            if let Some(side) = side_of(frame, x, y).filter(|_| event.button() == 1 && !window.is_maximized()) {
                let (root_x, root_y) = event.root();
                window.begin_resize_drag(side, 1, root_x as i32, root_y as i32, event.time());
            }
            glib::Propagation::Proceed
        });
    }

    fn fit_edge(&self) {
        let none = self.full.get() || self.window.is_maximized();
        self.edge.set_border_width(if none { 0 } else { EDGE as u32 });
    }

    pub fn set_full(&self, full: bool) {
        self.full.set(full);
        self.chrome.set_visible(!full);
        self.fit_edge();
        self.apply_gaming();
    }

    pub fn is_full(&self) -> bool {
        self.full.get()
    }

    // ------------------------------------------------------------------ tabs

    pub fn tab(&self, id: u32) -> Option<Rc<Tab>> {
        self.tabs.borrow().iter().find(|t| t.id == id).cloned()
    }

    pub fn current(&self) -> Option<Rc<Tab>> {
        self.tab(self.active.get())
    }

    /// A tab, or an app in the gaming sidebar.
    fn page(&self, id: u32) -> Option<Rc<Tab>> {
        self.tab(id).or_else(|| self.gx.borrow().app(id))
    }

    pub fn new_page_address(&self) -> &'static str {
        if self.private {
            "aeronix://newtab/?private=1"
        } else {
            "aeronix://newtab/"
        }
    }

    /// Opens a tab on `address`, or on the new tab page. None when gaming mode's tab limit is full.
    pub fn new_tab(self: &Rc<Self>, address: Option<String>) -> Option<Rc<Tab>> {
        if let Some((cap, why)) = gaming::tab_cap(self) {
            if self.tabs.borrow().len() >= cap {
                self.tab_limit_menu(cap, &why);
                return None;
            }
        }
        let tab = self.new_view(None);
        self.add_tab(tab.clone());
        match address {
            Some(address) if address.starts_with("aeronix:") => tab.show_ours(&address),
            Some(address) => tab.view.load_uri(&address),
            None => {
                tab.show_ours(self.new_page_address());
                self.focus_address();
            }
        }
        Some(tab)
    }

    /// A web view with every protection on. `opener`: the page that opened it as a pop-up.
    pub fn new_view(self: &Rc<Self>, opener: Option<&WebView>) -> Rc<Tab> {
        let id = self.browser.next_tab.get();
        self.browser.next_tab.set(id + 1);

        let weak = Rc::downgrade(self);
        let manager = channel(move |message| {
            if let Some(window) = weak.upgrade() {
                window.message(From::Page(id), &message);
            }
        });
        manager.add_script(&link_cleaner());
        self.browser.protect(&manager);
        let builder = WebView::builder().user_content_manager(&manager);
        let view = match opener {
            Some(opener) => builder.related_view(opener).build(),
            None => builder.web_context(&self.context).build(),
        };
        if let Some(settings) = WebViewExt::settings(&view) {
            settings.set_javascript_can_open_windows_automatically(false);
            settings.set_enable_developer_extras(false);
        }

        let tab = Rc::new(Tab {
            id,
            view,
            warned: RefCell::new(None),
            committed: RefCell::new(String::new()),
            expect_ours: Cell::new(false),
            muted: Cell::new(false),
            pinned: Cell::new(false),
            asleep: RefCell::new(None),
            used: Cell::new(0),
            shares: Cell::new(opener.is_some()),
        });
        self.watch(&tab);
        tab
    }

    fn add_tab(self: &Rc<Self>, tab: Rc<Tab>) {
        tab.view.show();
        self.stack.add(&tab.view);
        let after = self.tabs.borrow().len();
        self.tabs.borrow_mut().insert(after, tab.clone());
        self.select(tab.id);
    }

    pub fn select(self: &Rc<Self>, id: u32) {
        let Some(tab) = self.tab(id) else { return };
        self.close_menu();
        self.active.set(id);
        self.turn.set(self.turn.get() + 1);
        tab.used.set(self.turn.get());
        gaming::wake(&tab);
        self.stack.set_visible_child(&tab.view);
        self.apply_gaming();
        self.push_state();
    }

    pub fn close_tab(self: &Rc<Self>, id: u32) {
        let Some(tab) = self.tab(id) else { return };
        let at = self.tabs.borrow().iter().position(|t| t.id == id).unwrap_or(0);
        let address = tab.address();
        if !self.private && address.starts_with("http") {
            self.closed.borrow_mut().push(address);
        }
        self.tabs.borrow_mut().retain(|t| t.id != id);
        self.stack.remove(&tab.view);
        // SAFETY: the tab is out of the list and the window, so nothing uses the view again.
        unsafe { tab.view.destroy() };
        if self.tabs.borrow().is_empty() {
            self.window.close();
            return;
        }
        if self.active.get() == id {
            let next = {
                let tabs = self.tabs.borrow();
                tabs.get(at).or_else(|| tabs.last()).map(|t| t.id)
            };
            if let Some(next) = next {
                self.select(next);
            }
        } else {
            self.push_state();
        }
    }

    pub fn reopen_tab(self: &Rc<Self>) {
        let address = self.closed.borrow_mut().pop();
        if let Some(address) = address {
            self.new_tab(Some(address));
        }
    }

    /// Moves a tab before another one (0: to the end), as when it is dragged along the strip.
    fn move_tab(&self, id: u32, before: u32) {
        let mut tabs = self.tabs.borrow_mut();
        let Some(from) = tabs.iter().position(|t| t.id == id) else { return };
        let tab = tabs.remove(from);
        let to = tabs.iter().position(|t| t.id == before).unwrap_or(tabs.len());
        tabs.insert(to, tab);
    }

    pub fn pin(&self, id: u32) {
        let Some(tab) = self.tab(id) else { return };
        tab.pinned.set(!tab.pinned.get());
        // Pinned tabs sit together at the start.
        self.tabs.borrow_mut().sort_by_key(|t| !t.pinned.get());
        self.push_state();
    }

    pub fn go_home(&self) {
        if let Some(tab) = self.current() {
            gaming::wake(&tab);
            tab.show_ours(self.new_page_address());
        }
    }

    pub fn open_text(&self, text: &str) {
        let Some(tab) = self.current() else { return };
        if text.trim().is_empty() {
            return;
        }
        gaming::wake(&tab);
        if text.trim().starts_with("aeronix://arcade") {
            tab.show_ours("aeronix://arcade/");
        } else {
            let address = rules::address_for(text, &self.browser.store.borrow().s("search"));
            tab.view.load_uri(&address);
        }
        tab.view.grab_focus();
    }

    pub fn focus_address(&self) {
        self.chrome.grab_focus();
        run_script(&self.chrome, "window.focusAddress && focusAddress()");
    }

    pub fn zoom(&self, delta: i32) {
        let Some(tab) = self.current() else { return };
        let level = if delta == 0 { 1.0 } else { (tab.view.zoom_level() + 0.1 * f64::from(delta)).clamp(0.5, 3.0) };
        tab.view.set_zoom_level(level);
        self.push_state();
    }

    pub fn toggle_bookmark(&self) {
        let Some(tab) = self.current() else { return };
        let address = tab.address();
        if !address.starts_with("http") {
            return;
        }
        let title = tab.title();
        {
            let mut store = self.browser.store.borrow_mut();
            if store.bookmarks.iter().any(|b| b.url == address) {
                store.bookmarks.retain(|b| b.url != address);
            } else {
                store.bookmarks.push(Site { title, url: address });
            }
            store.save();
        }
        self.settings_changed();
    }

    /// After a setting or a list changed: every window and new tab page hears about it.
    pub fn settings_changed(&self) {
        let windows: Vec<Rc<Window>> = self.browser.windows.borrow().clone();
        for window in windows {
            window.apply_gaming();
            window.push_state();
            let tabs: Vec<Rc<Tab>> = window.tabs.borrow().clone();
            for tab in tabs.iter().filter(|t| t.address().starts_with("aeronix://newtab")) {
                run_script(&tab.view, "window.__refresh && __refresh()");
            }
        }
    }

    // ------------------------------------------------------------------ what the toolbar shows

    fn set_title(&self, page: Option<&str>) {
        let own = if self.private { "Aeronix Private" } else { "Aeronix Browser" };
        match page.filter(|p| !p.is_empty()) {
            Some(page) => self.window.set_title(&format!("{page} - {own}")),
            None => self.window.set_title(own),
        }
    }

    pub fn state(&self) -> Value {
        let tabs: Vec<Value> = self
            .tabs
            .borrow()
            .iter()
            .map(|t| {
                let address = t.address();
                let internal = t.is_ours();
                let warning = address.starts_with("aeronix://warning");
                let secure = if internal { "aeronix" } else if address.starts_with("https://") { "https" } else { "http" };
                let display = if warning {
                    t.warned.borrow().clone().unwrap_or_default()
                } else if address.starts_with("aeronix://arcade") {
                    "aeronix://arcade".into()
                } else if internal {
                    String::new()
                } else {
                    address.clone()
                };
                json!({
                    "id": t.id, "title": t.title(), "url": address, "host": rules::host_of(&address), "display": display,
                    "private": self.private, "loading": t.view.is_loading(), "secure": secure, "pinned": t.pinned.get(),
                    "group": 0, "muted": t.muted.get(), "internal": internal, "asleep": t.asleep.borrow().is_some(), "warning": warning,
                })
            })
            .collect();
        let current = self.current();
        let address = current.as_ref().map(|t| t.address()).unwrap_or_default();
        let cap = gaming::tab_cap(self).map(|(cap, _)| cap);
        let wallpaper = self.browser.wallpaper().map_or(0, |(_, number)| number);
        let store = self.browser.store.borrow();
        let downloads: Vec<Value> = self.browser.downloads.borrow().iter().map(|d| json!({"state": d.state})).collect();
        json!({
            "tabs": tabs, "groups": [], "active": self.active.get(),
            "canBack": current.as_ref().is_some_and(|t| t.view.can_go_back()),
            "canFwd": current.as_ref().is_some_and(|t| t.view.can_go_forward()),
            "bookmarked": store.bookmarks.iter().any(|b| b.url == address),
            "zoom": current.as_ref().map_or(100.0, |t| (t.view.zoom_level() * 100.0).round()),
            "drawer": null, "maximized": self.window.is_maximized(), "settings": store.json(),
            "recent": crate::store::sites_json(&store.history[..store.history.len().min(16)]),
            "engineName": rules::engine(&store.s("search")).1, "wallpaper": wallpaper, "awake": true,
            "downloads": downloads,
            "shields": {"on": true, "blocked": 0, "total": 0, "listSize": 0},
            "threats": 0, "privateTab": self.private, "redirects": 0,
            "gaming": store.b("gaming_mode"), "gxPanel": self.gx.borrow().open, "tabCap": cap,
            "tabFull": cap.is_some_and(|c| self.tabs.borrow().len() >= c),
        })
    }

    /// Brings the toolbar up to date. Only changes are sent.
    pub fn push_state(&self) {
        let bookmarks = {
            let store = self.browser.store.borrow();
            store.b("show_bookmarks_bar") && !store.bookmarks.is_empty()
        };
        self.chrome.set_size_request(-1, if bookmarks { BARS + BOOKMARKS } else { BARS });
        let mut value = self.state();
        let state = value.to_string();
        if let Some(tab) = self.current() {
            self.set_title(Some(&tab.title()).filter(|_| !tab.is_ours()).map(String::as_str));
        }
        if *self.last_state.borrow() == state {
            return;
        }
        // The new tab page has no use for the list of tabs, so it is not given one.
        value["tabs"] = json!([]);
        *self.browser.api.borrow_mut() = value.to_string();
        run_script(&self.chrome, &format!("window.__state && __state({state})"));
        *self.last_state.borrow_mut() = state;
    }

    // ------------------------------------------------------------------ messages from our pages

    fn message(self: &Rc<Self>, from: From, message: &Value) {
        let command = message.get("cmd").and_then(Value::as_str).unwrap_or("");
        let text = |key: &str| message.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        let number = |key: &str| message.get(key).and_then(Value::as_f64).unwrap_or(0.0);
        let id = number("id") as u32;
        match from {
            From::Bar => match command {
                "ready" => {
                    self.bar_ready.set(true);
                    self.last_state.borrow_mut().clear();
                    self.push_state();
                }
                "press" => self.close_menu(),
                "select" => self.select(id),
                "close" => self.close_tab(id),
                "newtab" => {
                    self.new_tab(None);
                }
                "move" => {
                    self.move_tab(id, number("before") as u32);
                    self.push_state();
                }
                "tear" => run_script(&self.chrome, &format!("window.__tabBack && __tabBack({id})")),
                "back" => self.with_current(|t| t.view.go_back()),
                "forward" => self.with_current(|t| t.view.go_forward()),
                "reload" => self.reload(),
                "stop" => self.with_current(|t| t.view.stop_loading()),
                "home" => self.go_home(),
                "navigate" => self.open_text(&text("text")),
                "openurl" => {
                    let address = text("url");
                    if !address.starts_with("http") {
                    } else if message.get("newtab") == Some(&json!(true)) {
                        self.new_tab(Some(address));
                    } else {
                        self.with_current(|t| t.view.load_uri(&address));
                    }
                }
                "bm-move" => {
                    let (from, to) = (number("from") as usize, number("to") as usize);
                    {
                        let mut store = self.browser.store.borrow_mut();
                        if from < store.bookmarks.len() && to < store.bookmarks.len() {
                            let moved = store.bookmarks.remove(from);
                            store.bookmarks.insert(to, moved);
                            store.save();
                        }
                    }
                    self.push_state();
                }
                "zoom" => self.zoom(0),
                "drawer" => self.panel_menu(&text("name")),
                "ctx" => self.context_menu(&text("kind"), id, &text("url"), number("x"), number("y")),
                "gaming" => self.toggle_gaming(),
                "gaming-side" => self.toggle_side_panel(),
                "minimize" => self.window.iconify(),
                "maximize" => self.toggle_maximize(),
                "winclose" => self.window.close(),
                "drag" => self.drag_window(),
                _ => {}
            },
            From::Side => self.side_message(command, message),
            From::Splash => {
                if command == "close" {
                    self.splash.hide();
                }
            }
            From::Page(page) => self.page_message(page, command, message),
        }
    }

    /// Messages from the new tab and warning pages. A website can never get here: the channel only
    /// works on aeronix:// pages, and the page showing is checked again.
    fn page_message(self: &Rc<Self>, page: u32, command: &str, message: &Value) {
        let Some(tab) = self.page(page) else { return };
        let showing = tab.committed.borrow().clone();
        let text = |key: &str| message.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        if showing.starts_with("aeronix://warning") {
            let wanted = tab.warned.borrow().clone();
            match command {
                "proceed" => {
                    if let Some(address) = wanted {
                        if let Some(danger) = rules::danger(&address) {
                            self.allowed.borrow_mut().insert(danger.host);
                        }
                        tab.view.load_uri(&address);
                    }
                }
                "goback" => {
                    if tab.view.can_go_back() {
                        tab.view.go_back();
                    } else {
                        tab.show_ours(self.new_page_address());
                    }
                }
                _ => {}
            }
            return;
        }
        if !showing.starts_with("aeronix://newtab") {
            return;
        }
        let web = |address: String| rules::address_for(&address, "google");
        match command {
            "navigate" => {
                let address = rules::address_for(&text("text"), &self.browser.store.borrow().s("search"));
                tab.view.load_uri(&address);
            }
            "open" => {
                if text("url").starts_with("http") {
                    self.new_tab(Some(text("url")));
                }
            }
            "drawer" => self.panel_menu(&text("name")),
            "bg-choose" => self.choose_picture("newtab_background"),
            "nt-set" => {
                let key = text("key");
                if ["newtab_sites", "newtab_clock", "newtab_background", "newtab_dim", "gx_background"].contains(&key.as_str()) {
                    let changed = self.browser.store.borrow_mut().set(&key, message.get("value").unwrap_or(&Value::Null));
                    if changed {
                        self.browser.store.borrow().save();
                        self.settings_changed();
                    }
                }
            }
            "sc-save" | "sc-remove" | "sc-move" | "recent-remove" => {
                {
                    let mut store = self.browser.store.borrow_mut();
                    match command {
                        "sc-save" => {
                            let (old, address) = (text("orig"), web(text("url")));
                            let title = text("title").trim().chars().take(80).collect::<String>();
                            let title = if title.is_empty() { rules::host_of(&address).trim_start_matches("www.").to_string() } else { title };
                            let site = Site { title, url: address };
                            match store.shortcuts.iter().position(|s| s.url == old) {
                                Some(at) => store.shortcuts[at] = site,
                                None if store.shortcuts.len() < 48 => store.shortcuts.push(site),
                                None => {}
                            }
                        }
                        "sc-remove" => store.shortcuts.retain(|s| s.url != text("url")),
                        "recent-remove" => store.history.retain(|s| s.url != text("url")),
                        _ => {
                            let from = message.get("from").and_then(Value::as_u64).unwrap_or(0) as usize;
                            let to = message.get("to").and_then(Value::as_u64).unwrap_or(0) as usize;
                            if from < store.shortcuts.len() && to < store.shortcuts.len() {
                                let moved = store.shortcuts.remove(from);
                                store.shortcuts.insert(to, moved);
                            }
                        }
                    }
                    store.save();
                }
                self.settings_changed();
            }
            _ => {}
        }
    }

    pub fn with_current(&self, action: impl FnOnce(&Tab)) {
        if let Some(tab) = self.current() {
            action(&tab);
        }
    }

    pub fn reload(&self) {
        let Some(tab) = self.current() else { return };
        if tab.asleep.borrow().is_some() {
            gaming::wake(&tab);
        } else {
            tab.view.reload();
        }
    }

    pub fn toggle_maximize(&self) {
        if self.window.is_maximized() {
            self.window.unmaximize();
        } else {
            self.window.maximize();
        }
    }

    fn drag_window(&self) {
        let pointer = gdk::Display::default().and_then(|d| d.default_seat()).and_then(|s| s.pointer());
        if let Some(pointer) = pointer {
            let (_, x, y) = pointer.position();
            self.window.begin_move_drag(1, x, y, gtk::current_event_time());
        }
    }

    fn shortcut(self: &Rc<Self>, key: &gdk::EventKey) -> bool {
        use gdk::keys::constants as k;
        let held = key.state();
        let ctrl = held.contains(gdk::ModifierType::CONTROL_MASK);
        let alt = held.contains(gdk::ModifierType::MOD1_MASK);
        let shift = held.contains(gdk::ModifierType::SHIFT_MASK);
        let key = key.keyval().to_lower();
        let number = [k::_1, k::_2, k::_3, k::_4, k::_5, k::_6, k::_7, k::_8, k::_9].iter().position(|n| *n == key);
        if ctrl && shift && key == k::g {
            self.toggle_gaming();
        } else if ctrl && shift && key == k::n {
            Window::open(&self.browser, true).new_tab(None);
        } else if ctrl && shift && key == k::t {
            self.reopen_tab();
        } else if ctrl && key == k::n {
            Window::open(&self.browser, self.private).new_tab(None);
        } else if ctrl && key == k::t {
            self.new_tab(None);
        } else if ctrl && key == k::w {
            self.close_tab(self.active.get());
        } else if (ctrl && key == k::l) || (alt && key == k::d) || key == k::F6 {
            self.focus_address();
        } else if (ctrl && key == k::r) || key == k::F5 {
            self.reload();
        } else if ctrl && key == k::d {
            self.toggle_bookmark();
        } else if ctrl && key == k::h {
            self.panel_menu("history");
        } else if ctrl && key == k::j {
            self.panel_menu("downloads");
        } else if ctrl && (key == k::plus || key == k::equal) {
            self.zoom(1);
        } else if ctrl && key == k::minus {
            self.zoom(-1);
        } else if ctrl && key == k::_0 {
            self.zoom(0);
        } else if ctrl && (key == k::Tab || key == k::ISO_Left_Tab) {
            self.step_tab(if shift { -1 } else { 1 });
        } else if let Some(n) = number.filter(|_| ctrl) {
            let id = self.tabs.borrow().get(n).map(|t| t.id);
            if let Some(id) = id {
                self.select(id);
            }
        } else if alt && key == k::Left {
            self.with_current(|t| t.view.go_back());
        } else if alt && key == k::Right {
            self.with_current(|t| t.view.go_forward());
        } else if key == k::F11 {
            if self.full.get() {
                self.window.unfullscreen();
                self.set_full(false);
            } else {
                self.window.fullscreen();
                self.set_full(true);
            }
        } else {
            return false;
        }
        true
    }

    fn step_tab(self: &Rc<Self>, by: i32) {
        let next = {
            let tabs = self.tabs.borrow();
            let at = tabs.iter().position(|t| t.id == self.active.get()).unwrap_or(0) as i32;
            tabs.get((at + by).rem_euclid(tabs.len().max(1) as i32) as usize).map(|t| t.id)
        };
        if let Some(id) = next {
            self.select(id);
        }
    }

    // ------------------------------------------------------------------ what pages may do

    /// Replaces the page with a warning.
    fn warn(&self, tab: &Rc<Tab>, danger: rules::Danger, address: String) {
        let encode = |s: &str| url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>();
        // A different number every time, so each warning is a page of its own.
        let once = RandomState::new().hash_one(&address);
        let page = format!("aeronix://warning/?u={}&r={}&l={}&n={once:x}", encode(&address), encode(&danger.reason), danger.level);
        *tab.warned.borrow_mut() = Some(address);
        let tab = tab.clone();
        // After the current decision has been handled, or it would cancel this page too.
        glib::idle_add_local_once(move || tab.show_ours(&page));
    }

    /// Why this address should be stopped, unless you chose to open it.
    fn risk(&self, address: &str) -> Option<rules::Danger> {
        rules::danger(address).filter(|d| !self.allowed.borrow().contains(&d.host))
    }

    fn decide(&self, tab: &Rc<Tab>, decision: &PolicyDecision, kind: PolicyDecisionType) -> bool {
        if kind == PolicyDecisionType::Response {
            let Some(response) = decision.downcast_ref::<ResponsePolicyDecision>() else { return false };
            let address = response.response().and_then(|r| r.uri()).map(String::from).unwrap_or_default();
            if response.is_main_frame_main_resource() {
                if let Some(danger) = self.risk(&address) {
                    decision.ignore();
                    self.warn(tab, danger, address);
                    return true;
                }
            }
            if !response.is_mime_type_supported() {
                decision.download();
                return true;
            }
            return false;
        }

        let Some(action) = decision.downcast_ref::<NavigationPolicyDecision>().and_then(|d| d.navigation_action()) else {
            return false;
        };
        let how = action.navigation_type();
        let Some(address) = action.request().and_then(|r| r.uri()) else { return false };
        if address.starts_with("aeronix:") {
            // Websites cannot open Aeronix's own pages.
            let ours = tab.expect_ours.replace(false)
                || tab.committed.borrow().starts_with("aeronix:")
                || matches!(how, NavigationType::BackForward | NavigationType::Reload);
            if !ours {
                decision.ignore();
            }
            return !ours;
        }
        // Dangerous sites are stopped before anything is sent to them. Merely suspicious ones are
        // stopped when they answer, because only then is it certain they are not a small frame.
        if let Some(danger) = self.risk(&address).filter(|d| d.level >= 2) {
            decision.ignore();
            self.warn(tab, danger, address.to_string());
            return true;
        }
        false
    }

    fn watch(self: &Rc<Self>, tab: &Rc<Tab>) {
        let view = &tab.view;
        let links = || (Rc::downgrade(self), Rc::downgrade(tab));

        let (window, of) = links();
        view.connect_decide_policy(move |_, decision, kind| match (window.upgrade(), of.upgrade()) {
            (Some(window), Some(tab)) => window.decide(&tab, decision, kind),
            _ => false,
        });

        // Camera, microphone, location and notifications are not given to websites.
        view.connect_permission_request(|_, request| {
            request.deny();
            true
        });

        // A new window only when you clicked something, and then it becomes a tab.
        let (window, of) = links();
        view.connect_create(move |opener, action| {
            let window = window.upgrade()?;
            let action = action.clone();
            if !action.is_user_gesture() {
                return None;
            }
            let _ = action.request();
            if let Some(tab) = of.upgrade() {
                tab.shares.set(true);
            }
            let popup = window.new_view(Some(opener));
            window.add_tab(popup.clone());
            Some(popup.view.clone().upcast())
        });

        let (window, of) = links();
        view.connect_close(move |_| {
            if let (Some(window), Some(tab)) = (window.upgrade(), of.upgrade()) {
                window.close_tab(tab.id);
            }
        });

        let (window, _) = links();
        view.connect_enter_fullscreen(move |_| {
            if let Some(window) = window.upgrade() {
                window.set_full(true);
            }
            false
        });
        let (window, _) = links();
        view.connect_leave_fullscreen(move |_| {
            if let Some(window) = window.upgrade() {
                window.set_full(false);
            }
            false
        });

        let (window, _) = links();
        let changed = Rc::new(move || {
            if let Some(window) = window.upgrade() {
                window.push_state();
            }
        });
        let run = changed.clone();
        view.connect_title_notify(move |_| run());
        let run = changed.clone();
        view.connect_uri_notify(move |_| run());
        let (window, of) = links();
        view.connect_load_changed(move |view, event| {
            if let (Some(window), Some(tab)) = (window.upgrade(), of.upgrade()) {
                let address = view.uri().map(String::from).unwrap_or_default();
                if event == LoadEvent::Committed {
                    if !address.starts_with("aeronix:") {
                        tab.warned.borrow_mut().take();
                    }
                    tab.expect_ours.set(false);
                    *tab.committed.borrow_mut() = address.clone();
                }
                if event == LoadEvent::Finished && !window.private && address.starts_with("http") {
                    window.browser.store.borrow_mut().visit(&tab.title(), &address);
                }
            }
            changed();
        });
    }

    /// Asks for a picture and uses it as the background named by `setting`.
    pub fn choose_picture(self: &Rc<Self>, setting: &str) {
        let chooser = gtk::FileChooserNative::new(Some("Choose a picture"), Some(&self.window), gtk::FileChooserAction::Open, Some("Use it"), Some("Cancel"));
        let filter = gtk::FileFilter::new();
        for kind in ["image/png", "image/jpeg", "image/webp"] {
            filter.add_mime_type(kind);
        }
        chooser.add_filter(filter);
        if chooser.run() != gtk::ResponseType::Accept {
            return;
        }
        let Some(from) = chooser.filename() else { return };
        let ending = match pages::image_type(&from.to_string_lossy()) {
            "image/png" => "png",
            "image/webp" => "webp",
            _ => "jpg",
        };
        if std::fs::metadata(&from).map_or(true, |m| m.len() > 20 * 1024 * 1024) {
            return;
        }
        let folder = self.browser.store.borrow().folder().to_path_buf();
        for old in ["png", "jpg", "webp"] {
            let _ = std::fs::remove_file(folder.join(format!("wallpaper.{old}")));
        }
        if std::fs::copy(&from, folder.join(format!("wallpaper.{ending}"))).is_ok() {
            self.browser.store.borrow_mut().set(setting, &json!("image"));
            self.browser.store.borrow().save();
            self.settings_changed();
        }
    }
}
