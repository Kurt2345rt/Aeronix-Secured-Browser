//! A window: the Windows browser's toolbar and tab strip, the tabs below it, the gaming sidebar on
//! the left, the side panel on the right, and what every button does.

use std::cell::{Cell, RefCell};
use std::collections::hash_map::RandomState;
use std::collections::HashSet;
use std::hash::BuildHasher;
use std::rc::Rc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use gtk::prelude::*;
use gtk::{gdk, gdk_pixbuf, gio, glib};
use javascriptcore::ValueExt;
use serde_json::{json, Value};
use webkit2gtk::{
    FindControllerExt, HardwareAccelerationPolicy, LoadEvent, NavigationPolicyDecision, NavigationPolicyDecisionExt, NavigationType,
    PermissionRequestExt, PolicyDecision, PolicyDecisionExt, PolicyDecisionType, ResponsePolicyDecision, ResponsePolicyDecisionExt,
    SettingsExt, URIRequestExt, URIResponseExt, UserContentInjectedFrames, UserContentManager, UserContentManagerExt, UserScript,
    UserScriptInjectionTime, WebContext, WebContextExt, WebView, WebViewExt, WebsiteDataManagerExtManual, WebsiteDataTypes,
};

use crate::panels::Popup;
use crate::{gaming, groups, pages, rules, store::Site, suggest, theme, Browser};

/// The tab strip and toolbar, and the bookmarks bar under them.
const BARS: i32 = 84;
const BOOKMARKS: i32 = 32;
/// The border that resizes the window.
const EDGE: i32 = 4;
const MESSAGES: &str = "thoren";

/// Which part of the window sent a message.
#[derive(Clone, Copy, PartialEq)]
pub enum From {
    Bar,
    Side,
    Drawer,
    Popup,
    Page(u32),
}

pub struct Tab {
    pub id: u32,
    pub view: WebView,
    manager: UserContentManager,
    /// While a warning is shown: the address it is about.
    pub warned: RefCell<Option<String>>,
    /// The address of the page that is really showing.
    committed: RefCell<String>,
    /// We are about to open one of our own pages here.
    expect_ours: Cell<bool>,
    /// An http address that was asked for, in case its secure version fails.
    wanted_http: RefCell<Option<String>>,
    /// The zoom chosen for websites in this tab (our own pages are always 100%).
    pub zoom: Cell<f64>,
    pub muted: Cell<bool>,
    pub pinned: Cell<bool>,
    /// Which tab group it is in; 0 for none.
    pub group: Cell<u32>,
    /// Asleep to save memory: the title and address to show meanwhile.
    pub asleep: RefCell<Option<(String, String)>>,
    /// When it was last in front, for choosing which tab sleeps first.
    pub used: Cell<u64>,
    pub seen: Cell<Instant>,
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
        address.is_empty() || address.starts_with("thoren:")
    }

    pub fn title(&self) -> String {
        if let Some((title, _)) = &*self.asleep.borrow() {
            return title.clone();
        }
        let address = self.address();
        let title = self.view.title().map(String::from).unwrap_or_default();
        if !title.is_empty() && !title.starts_with("thoren://") {
            title
        } else if address.starts_with("thoren://arcade") {
            "Arcade".into()
        } else if address.starts_with("thoren://settings") {
            "Settings".into()
        } else if address.starts_with("thoren://history") {
            "History".into()
        } else if self.is_ours() {
            "New tab".into()
        } else {
            rules::host_of(&address)
        }
    }

    /// Opens one of Thoren's own pages.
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
    /// The sidebar, its apps and the side panel lie on top of this, over the gaps beside the page.
    pub middle: gtk::Overlay,
    pub gap: gtk::Box,
    pub side_width: Rc<Cell<i32>>,
    pub side: WebView,

    pub drawer: WebView,
    pub drawer_gap: gtk::Box,
    /// How much of the side panel is out, and how wide it is.
    pub drawer_place: Rc<Cell<(i32, i32)>>,
    pub drawer_open: RefCell<Option<String>>,
    /// From 0 (hidden) to 1 (out), while it slides.
    pub drawer_shown: Cell<f64>,
    pub slide: Cell<u64>,

    /// The whole window, with the overlay on top.
    pub layers: gtk::Overlay,
    pub popup: WebView,
    pub popup_kind: Cell<Popup>,
    pub popup_place: Rc<Cell<(i32, i32, i32, i32)>>,
    pub popup_ready: Cell<bool>,
    pub popup_waiting: RefCell<Option<String>>,
    pub suggestions: RefCell<Vec<suggest::Row>>,
    pub picked: Cell<i32>,
    app_menu_open: Cell<bool>,
    app_menu_closed: Cell<Option<Instant>>,

    pub tabs: RefCell<Vec<Rc<Tab>>>,
    pub groups: RefCell<Vec<groups::Group>>,
    pub active: Cell<u32>,
    turn: Cell<u64>,
    allowed: RefCell<HashSet<String>>,
    /// Sites the user chose to open without HTTPS.
    allowed_http: RefCell<HashSet<String>>,
    closed: RefCell<Vec<String>>,
    pub gx: RefCell<gaming::State>,
    last_state: RefCell<String>,
    last_theme: RefCell<String>,
    /// Full screen, from a video or F11.
    full: Cell<bool>,
    /// The toolbar has loaded and answered (for the self-test).
    pub bar_ready: Cell<bool>,
}

/// Passes messages from Thoren's own pages to the browser. It lives in a part of the page that
/// websites cannot reach, and does nothing anywhere but on thoren:// pages.
fn bridge() -> UserScript {
    UserScript::for_world(
        "if (location.protocol === 'thoren:') addEventListener('thoren-ipc', (event) => webkit.messageHandlers.thoren.postMessage(String(event.detail)));",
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
    UserScript::for_world(&source, UserContentInjectedFrames::AllFrames, UserScriptInjectionTime::Start, "thoren-links", &[], &[])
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

/// One of the window's own screens: it shows an Thoren page and never anything else.
fn bar(browser: &Rc<Browser>, manager: &UserContentManager, address: &str) -> WebView {
    let view = WebView::builder().web_context(&browser.ui).user_content_manager(manager).build();
    view.connect_context_menu(|_, _, _, _| true);
    view.connect_decide_policy(|_, decision, kind| {
        let outside = kind != PolicyDecisionType::Response
            && decision
                .downcast_ref::<NavigationPolicyDecision>()
                .and_then(|d| d.navigation_action())
                .and_then(|a| a.request())
                .and_then(|r| r.uri())
                .is_some_and(|u| !u.starts_with("thoren://"));
        if outside {
            decision.ignore();
        }
        outside
    });
    view.load_uri(address);
    view
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

fn encode(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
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

        // The screens send their messages here once the window exists.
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
        let chrome = bar(browser, &to(From::Bar), "thoren://chrome/");
        let side = bar(browser, &to(From::Side), "thoren://gaming/");
        let drawer = bar(browser, &to(From::Drawer), "thoren://drawer/");
        let popup = bar(browser, &to(From::Popup), "thoren://overlay/");
        popup.set_background_color(&gdk::RGBA::new(0.0, 0.0, 0.0, 0.0));

        chrome.set_size_request(-1, BARS);
        let stack = gtk::Stack::new();
        stack.set_hexpand(true);
        stack.set_vexpand(true);

        // The page leaves gaps, and the sidebar, its apps and the side panel are placed over them
        // by hand. Left to GTK they take the width the page inside them would like, which can be
        // the whole window.
        let gap = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let drawer_gap = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        row.pack_start(&gap, false, false, 0);
        row.pack_start(&stack, true, true, 0);
        row.pack_start(&drawer_gap, false, false, 0);
        let middle = gtk::Overlay::new();
        middle.add(&row);
        side.set_no_show_all(true);
        middle.add_overlay(&side);
        drawer.set_no_show_all(true);
        middle.add_overlay(&drawer);
        let side_width: Rc<Cell<i32>> = Rc::default();
        let drawer_place: Rc<Cell<(i32, i32)>> = Rc::default();
        let (wide, panel, rail, right) = (side_width.clone(), drawer_place.clone(), side.clone(), drawer.clone());
        middle.connect_get_child_position(move |middle, child| {
            if child == right.upcast_ref::<gtk::Widget>() {
                let (part, full) = panel.get();
                return Some(gdk::Rectangle::new(middle.allocated_width() - part, 0, full.max(1), middle.allocated_height().max(1)));
            }
            Some(gaming::place(child == rail.upcast_ref::<gtk::Widget>(), wide.get(), middle.allocated_height()))
        });
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.pack_start(&chrome, false, false, 0);
        column.pack_start(&middle, true, true, 0);

        let layers = gtk::Overlay::new();
        layers.add(&column);
        popup.set_no_show_all(true);
        layers.add_overlay(&popup);
        let popup_place: Rc<Cell<(i32, i32, i32, i32)>> = Rc::default();
        let at = popup_place.clone();
        layers.connect_get_child_position(move |_, _| {
            let (x, y, width, height) = at.get();
            Some(gdk::Rectangle::new(x, y, width.max(1), height.max(1)))
        });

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
            drawer,
            drawer_gap,
            drawer_place,
            drawer_open: RefCell::new(None),
            drawer_shown: Cell::new(0.0),
            slide: Cell::new(0),
            layers,
            popup,
            popup_kind: Cell::new(Popup::None),
            popup_place,
            popup_ready: Cell::new(false),
            popup_waiting: RefCell::new(None),
            suggestions: RefCell::new(Vec::new()),
            picked: Cell::new(0),
            app_menu_open: Cell::new(false),
            app_menu_closed: Cell::new(None),
            tabs: RefCell::new(Vec::new()),
            groups: RefCell::new(Vec::new()),
            active: Cell::new(0),
            turn: Cell::new(0),
            allowed: RefCell::new(HashSet::new()),
            allowed_http: RefCell::new(HashSet::new()),
            closed: RefCell::new(Vec::new()),
            gx: RefCell::new(Default::default()),
            last_state: RefCell::new(String::new()),
            last_theme: RefCell::new(String::new()),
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
        window.connect_configure_event(move |_, _| {
            if let Some(window) = weak.upgrade() {
                window.dismiss_menu();
                if window.drawer_name().is_some() {
                    window.layout_drawer();
                }
            }
            false
        });
        // Kept while the tabs still exist, for "continue where I left off".
        let weak = Rc::downgrade(&this);
        window.connect_delete_event(move |_, _| {
            if let Some(window) = weak.upgrade() {
                window.keep_session();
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
                window.browser.quit();
            }
        });

        browser.windows.borrow_mut().push(this.clone());
        this.apply_colours();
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

    pub fn set_full(self: &Rc<Self>, full: bool) {
        if full && self.drawer_name().is_some() {
            self.set_drawer(None);
        }
        self.close_popup();
        self.full.set(full);
        self.chrome.set_visible(!full);
        self.fit_edge();
        self.apply_gaming();
        self.layout_drawer();
    }

    pub fn toggle_fullscreen(self: &Rc<Self>) {
        let full = !self.full.get();
        if full {
            self.window.fullscreen();
        } else {
            self.window.unfullscreen();
        }
        self.set_full(full);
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
            "thoren://newtab/?private=1"
        } else {
            "thoren://newtab/"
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
            Some(address) if address.starts_with("thoren:") => tab.show_ours(&address),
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
        if self.browser.store.borrow().b("copy_guard") {
            let guard = include_str!("../../crates/thoren-browser/ui/copyguard.js");
            manager.add_script(&UserScript::new(guard, UserContentInjectedFrames::AllFrames, UserScriptInjectionTime::Start, &[], &[]));
        }
        self.browser.protect(&manager, true, true);
        let builder = WebView::builder().user_content_manager(&manager);
        let view = match opener {
            Some(opener) => builder.related_view(opener).build(),
            None => builder.web_context(&self.context).build(),
        };
        let zoom = {
            let store = self.browser.store.borrow();
            if let Some(settings) = WebViewExt::settings(&view) {
                settings.set_javascript_can_open_windows_automatically(false);
                settings.set_enable_developer_extras(false);
                settings.set_enable_webgl(!store.b("disable_webgl"));
                settings.set_enable_smooth_scrolling(store.b("smooth_scroll"));
                if !store.b("hardware_accel") {
                    settings.set_hardware_acceleration_policy(HardwareAccelerationPolicy::Never);
                }
            }
            store.n("default_zoom") as f64 / 100.0
        };

        let tab = Rc::new(Tab {
            id,
            view,
            manager,
            warned: RefCell::new(None),
            committed: RefCell::new(String::new()),
            expect_ours: Cell::new(false),
            wanted_http: RefCell::new(None),
            zoom: Cell::new(zoom),
            muted: Cell::new(false),
            pinned: Cell::new(false),
            group: Cell::new(0),
            asleep: RefCell::new(None),
            used: Cell::new(0),
            seen: Cell::new(Instant::now()),
            shares: Cell::new(opener.is_some()),
        });
        self.watch(&tab);
        tab
    }

    fn add_tab(self: &Rc<Self>, tab: Rc<Tab>) {
        tab.view.show();
        self.stack.add(&tab.view);
        self.tabs.borrow_mut().push(tab.clone());
        self.select(tab.id);
    }

    pub fn select(self: &Rc<Self>, id: u32) {
        let Some(tab) = self.tab(id) else { return };
        self.close_popup();
        if let Some(left) = self.current() {
            left.seen.set(Instant::now());
        }
        self.active.set(id);
        self.turn.set(self.turn.get() + 1);
        tab.used.set(self.turn.get());
        // A tab inside a collapsed group opens the group.
        if let Some(group) = self.groups.borrow_mut().iter_mut().find(|g| g.id == tab.group.get()) {
            group.folded = false;
        }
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
        if self.tabs.borrow().len() == 1 {
            self.window.close();
            return;
        }
        self.tabs.borrow_mut().retain(|t| t.id != id);
        self.stack.remove(&tab.view);
        // SAFETY: the tab is out of the list and the window, so nothing uses the view again.
        unsafe { tab.view.destroy() };
        self.tidy_groups();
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

    /// Closes the other tabs, or only those to the right. Pinned tabs stay.
    pub fn close_many(self: &Rc<Self>, keep: u32, right_only: bool) {
        let others: Vec<u32> = {
            let tabs = self.tabs.borrow();
            let from = if right_only { tabs.iter().position(|t| t.id == keep).map_or(tabs.len(), |i| i + 1) } else { 0 };
            tabs[from..].iter().filter(|t| t.id != keep && !t.pinned.get()).map(|t| t.id).collect()
        };
        self.select(keep);
        for other in others {
            self.close_tab(other);
        }
    }

    pub fn move_to_window(self: &Rc<Self>, id: u32) {
        let address = self.tab(id).map(|t| t.address()).filter(|a| a.starts_with("http"));
        if let Some(address) = address.filter(|_| self.tabs.borrow().len() > 1) {
            self.close_tab(id);
            Window::open(&self.browser, self.private).new_tab(Some(address));
        }
    }

    pub fn closed_tabs(&self) -> Vec<String> {
        self.closed.borrow().clone()
    }

    pub fn reopen_tab(self: &Rc<Self>) {
        let address = self.closed.borrow_mut().pop();
        if let Some(address) = address {
            self.new_tab(Some(address));
        }
    }

    pub fn pin(&self, id: u32) {
        let Some(tab) = self.tab(id) else { return };
        tab.pinned.set(!tab.pinned.get());
        // Pinned tabs sit together at the start.
        self.tabs.borrow_mut().sort_by_key(|t| !t.pinned.get());
        self.tidy_groups();
        self.push_state();
    }

    pub fn toggle_mute(&self, id: u32) {
        if let Some(tab) = self.tab(id) {
            tab.muted.set(!tab.muted.get());
            self.apply_gaming();
            self.push_state();
        }
    }

    pub fn go_home(&self) {
        let home = {
            let store = self.browser.store.borrow();
            Some(store.s("home_page")).filter(|h| store.s("startup") == "page" && !h.is_empty())
        };
        if let Some(tab) = self.current() {
            gaming::wake(&tab);
            match home {
                Some(home) => tab.view.load_uri(&home),
                None => tab.show_ours(self.new_page_address()),
            }
        }
    }

    pub fn open_text(&self, text: &str) {
        let Some(tab) = self.current() else { return };
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        gaming::wake(&tab);
        let own = ["arcade", "settings", "history"].iter().find(|name| text.trim_end_matches('/') == format!("thoren://{name}"));
        match own {
            Some(name) => tab.show_ours(&format!("thoren://{name}/")),
            None => {
                let address = rules::address_for(text, &self.browser.store.borrow().search());
                tab.view.load_uri(&address);
            }
        }
        tab.view.grab_focus();
    }

    /// Goes to the tab already showing one of our pages, or opens it.
    fn open_page(self: &Rc<Self>, name: &str, section: &str) {
        let prefix = format!("thoren://{name}");
        let found = self.tabs.borrow().iter().find(|t| t.address().starts_with(&prefix)).cloned();
        match found {
            Some(tab) => {
                self.select(tab.id);
                if !section.is_empty() {
                    run_script(&tab.view, &format!("location.hash = {}", json!(section)));
                }
            }
            None => {
                let hash = if section.is_empty() { String::new() } else { format!("#{section}") };
                self.new_tab(Some(format!("{prefix}/{hash}")));
            }
        }
    }

    pub fn open_settings(self: &Rc<Self>, section: &str) {
        let section = if section.chars().all(|c| c.is_ascii_lowercase()) { section } else { "" };
        self.open_page("settings", section);
    }

    pub fn open_history(self: &Rc<Self>) {
        self.open_page("history", "");
    }

    pub fn focus_address(&self) {
        self.chrome.grab_focus();
        run_script(&self.chrome, "window.focusAddress && focusAddress()");
    }

    pub fn zoom(&self, delta: i32) {
        let Some(tab) = self.current() else { return };
        let level = if delta == 0 { 1.0 } else { (tab.view.zoom_level() + 0.1 * f64::from(delta)).clamp(0.5, 3.0) };
        tab.view.set_zoom_level(level);
        if !tab.is_ours() {
            tab.zoom.set(level);
        }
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

    pub fn remove_bookmark(&self, url: &str) {
        {
            let mut store = self.browser.store.borrow_mut();
            store.bookmarks.retain(|b| b.url != url);
            store.save();
        }
        self.settings_changed();
    }

    /// Adds a page to the sites on the new tab page, or takes it off.
    pub fn toggle_shortcut(&self, url: &str, title: &str) {
        if !url.starts_with("http") {
            return;
        }
        {
            let mut store = self.browser.store.borrow_mut();
            if store.shortcuts.iter().any(|s| s.url == url) {
                store.shortcuts.retain(|s| s.url != url);
            } else if store.shortcuts.len() < 48 {
                let title = if title.is_empty() { rules::host_of(url) } else { title.chars().take(80).collect() };
                store.shortcuts.push(Site { title, url: url.to_string() });
            }
            store.save();
        }
        self.settings_changed();
    }

    pub fn change_setting(&self, key: &str, value: &Value) {
        let changed = self.browser.store.borrow_mut().set(key, value);
        if !changed {
            return;
        }
        self.browser.store.borrow().save();
        if key == "default_zoom" {
            let zoom = self.browser.store.borrow().n("default_zoom") as f64 / 100.0;
            for window in self.browser.windows.borrow().iter() {
                for tab in window.tabs.borrow().iter() {
                    tab.zoom.set(zoom);
                    if !tab.is_ours() {
                        tab.view.set_zoom_level(zoom);
                    }
                }
            }
        }
        self.settings_changed();
    }

    /// Turns blocking off or on for the site in front, and loads it again.
    pub fn set_site_shields(&self, on: bool) {
        let Some(tab) = self.current() else { return };
        let host = rules::host_of(&tab.address());
        if host.is_empty() {
            return;
        }
        {
            let mut store = self.browser.store.borrow_mut();
            store.shields_off.retain(|h| h != &host);
            if !on {
                store.shields_off.push(host);
            }
            store.save();
        }
        self.settings_changed();
        self.protect_tab(&tab);
        tab.view.reload();
    }

    /// The blocking and HTTPS rules that fit the site this tab is on.
    fn protect_tab(&self, tab: &Tab) {
        let host = rules::host_of(&tab.address());
        let (https, ads) = {
            let store = self.browser.store.borrow();
            (store.b("https_only") && !self.allowed_http.borrow().contains(&host), store.b("block_ads") && store.shields_on(&host))
        };
        tab.manager.remove_all_filters();
        self.browser.protect(&tab.manager, https, ads);
    }

    pub fn clear_data(&self) {
        {
            let mut store = self.browser.store.borrow_mut();
            store.history.clear();
            store.session.clear();
            store.save();
        }
        self.closed.borrow_mut().clear();
        if let Some(data) = self.context.website_data_manager() {
            data.clear(WebsiteDataTypes::ALL, glib::TimeSpan(0), None::<&gio::Cancellable>, |_| {});
        }
        self.settings_changed();
    }

    fn keep_session(&self) {
        if self.private {
            return;
        }
        let open: Vec<String> = self.tabs.borrow().iter().map(|t| t.address()).filter(|a| a.starts_with("http")).collect();
        self.browser.store.borrow_mut().session = open;
    }

    /// Bookmarks from Chrome, Brave or Edge on this computer.
    fn import_bookmarks(&self, from: &str) -> String {
        let folder = match from {
            "brave" => "BraveSoftware/Brave-Browser",
            "chrome" => "google-chrome",
            "edge" => "microsoft-edge",
            _ => return String::new(),
        };
        let file = glib::user_config_dir().join(folder).join("Default/Bookmarks");
        let Ok(text) = std::fs::read_to_string(file) else { return "No bookmarks file was found for that browser.".into() };
        let mut added = 0;
        {
            let mut store = self.browser.store.borrow_mut();
            for site in crate::store::read_chromium_bookmarks(&text) {
                if store.bookmarks.len() < 2000 && !store.bookmarks.iter().any(|b| b.url == site.url) {
                    store.bookmarks.push(site);
                    added += 1;
                }
            }
            store.save();
        }
        self.settings_changed();
        format!("{added} bookmarks added")
    }

    /// After a setting or a list changed: every window and own page hears about it.
    pub fn settings_changed(&self) {
        let windows: Vec<Rc<Window>> = self.browser.windows.borrow().clone();
        for window in windows {
            window.apply_colours();
            window.apply_gaming();
            window.push_state();
            let tabs: Vec<Rc<Tab>> = window.tabs.borrow().clone();
            for tab in tabs.iter().filter(|t| t.address().starts_with("thoren://")) {
                run_script(&tab.view, "window.__refresh && __refresh()");
            }
        }
    }

    /// A new theme or accent colour reaches every screen without reloading it.
    fn apply_colours(&self) {
        let (key, back) = {
            let s = self.browser.store.borrow();
            (format!("{} {} {} {}", s.s("theme"), s.s("accent"), s.b("animations"), s.n("tab_width")), theme::background(&s.s("theme")))
        };
        let before = self.last_theme.replace(key.clone());
        if before == key {
            return;
        }
        let colour = gdk::RGBA::new(back.0, back.1, back.2, 1.0);
        for view in [&self.chrome, &self.side, &self.drawer] {
            view.set_background_color(&colour);
        }
        if before.is_empty() {
            return;
        }
        for view in [&self.chrome, &self.side, &self.drawer, &self.popup] {
            run_script(view, "window.__theme && __theme()");
        }
        for tab in self.tabs.borrow().iter().filter(|t| t.is_ours()) {
            run_script(&tab.view, "window.__theme && __theme()");
        }
    }

    // ------------------------------------------------------------------ what the toolbar shows

    fn set_title(&self, page: Option<&str>) {
        let own = if self.private { "Thoren Private" } else { "Thoren Browser" };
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
                let warning = address.starts_with("thoren://warning");
                let secure = if internal { "thoren" } else if address.starts_with("https://") { "https" } else { "http" };
                let named = ["arcade", "settings", "history"].iter().find(|n| address.starts_with(&format!("thoren://{n}")));
                let display = if warning || address.starts_with("thoren://insecure") {
                    t.warned.borrow().clone().unwrap_or_default()
                } else if let Some(name) = named {
                    format!("thoren://{name}")
                } else if internal {
                    String::new()
                } else {
                    address.clone()
                };
                json!({
                    "id": t.id, "title": t.title(), "url": address, "host": rules::host_of(&address), "display": display,
                    "private": self.private, "loading": t.view.is_loading(), "secure": secure, "pinned": t.pinned.get(),
                    "group": t.group.get(), "muted": t.muted.get(), "internal": internal, "asleep": t.asleep.borrow().is_some(), "warning": warning,
                })
            })
            .collect();
        let current = self.current();
        let address = current.as_ref().map(|t| t.address()).unwrap_or_default();
        let host = rules::host_of(&address);
        let cap = gaming::tab_cap(self).map(|(cap, _)| cap);
        let wallpaper = self.browser.wallpaper().map_or(0, |(_, number)| number);
        let groups = self.groups_json();
        let store = self.browser.store.borrow();
        let downloads: Vec<Value> = self
            .browser
            .downloads
            .borrow()
            .iter()
            .map(|d| {
                let name = d.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                json!({"name": name, "path": d.path.to_string_lossy(), "state": d.state, "note": "", "host": d.host})
            })
            .collect();
        let engines: Vec<Value> = rules::ENGINES.iter().map(|(id, name, _)| json!({"id": id, "name": name})).chain([json!({"id": "custom", "name": "Custom"})]).collect();
        let engine = if store.s("search") == "custom" { "Custom" } else { rules::engine(&store.s("search")).1 };
        json!({
            "tabs": tabs, "groups": groups, "active": self.active.get(),
            "canBack": current.as_ref().is_some_and(|t| t.view.can_go_back()),
            "canFwd": current.as_ref().is_some_and(|t| t.view.can_go_forward()),
            "bookmarked": store.bookmarks.iter().any(|b| b.url == address),
            "zoom": current.as_ref().map_or(100.0, |t| (t.view.zoom_level() * 100.0).round()),
            "drawer": self.drawer_name(), "maximized": self.window.is_maximized(), "settings": store.json(),
            "recent": crate::store::sites_json(&store.recent(16)),
            "engineName": engine, "engines": engines, "wallpaper": wallpaper, "awake": true,
            "downloads": downloads, "restartNeeded": false, "version": env!("CARGO_PKG_VERSION"),
            "shields": {
                "host": host, "webPage": address.starts_with("http"), "on": store.b("block_ads") && store.shields_on(&host),
                "blocked": 0, "hosts": [], "total": 0, "listSize": rules::ad_rule_count(),
            },
            "threats": 0, "privateTab": self.private, "redirects": 0, "traps": 0, "redirectGuard": false,
            "gaming": store.b("gaming_mode"), "gxPanel": self.gx.borrow().open, "tabCap": cap,
            "tabFull": cap.is_some_and(|c| self.tabs.borrow().len() >= c),
        })
    }

    /// Sends the state again even if nothing changed.
    pub fn forget_state(&self) {
        self.last_state.borrow_mut().clear();
    }

    /// Brings the toolbar and side panel up to date. Only changes are sent.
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
        // Our own pages have no use for the list of tabs, so they are not given one.
        value["tabs"] = json!([]);
        *self.browser.api.borrow_mut() = value.to_string();
        run_script(&self.chrome, &format!("window.__state && __state({state})"));
        if self.drawer_name().is_some() {
            run_script(&self.drawer, &format!("window.__state && __state({state})"));
        }
        *self.last_state.borrow_mut() = state;
    }

    // ------------------------------------------------------------------ messages from our pages

    fn message(self: &Rc<Self>, from: From, message: &Value) {
        let command = message.get("cmd").and_then(Value::as_str).unwrap_or("");
        match from {
            From::Bar => self.bar_message(command, message),
            From::Side => self.side_message(command, message),
            From::Drawer => self.drawer_message(command, message),
            From::Popup => {
                // The gaming animation closes itself with the same word as a menu, and may do so
                // after something else has taken its place.
                if command == "close" && message.get("splash").is_some() {
                    if self.popup_kind.get() == Popup::Splash {
                        self.close_popup();
                    }
                } else {
                    self.popup_message(command, message);
                }
            }
            From::Page(page) => self.page_message(page, command, message),
        }
    }

    fn bar_message(self: &Rc<Self>, command: &str, message: &Value) {
        let text = |key: &str| message.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        let number = |key: &str| message.get(key).and_then(Value::as_f64).unwrap_or(0.0);
        let id = number("id") as u32;
        match command {
            "ready" => {
                self.bar_ready.set(true);
                self.forget_state();
                self.push_state();
            }
            "press" => {
                // Pressing the menu button again should close the menu, not reopen it.
                if self.app_menu_open.replace(false) && self.popup_kind.get() == Popup::Menu {
                    self.app_menu_closed.set(Some(Instant::now()));
                }
                if self.popup_kind.get() == Popup::Menu {
                    self.close_popup();
                }
            }
            "select" => self.select(id),
            "close" => self.close_tab(id),
            "newtab" => {
                self.new_tab(None);
            }
            "move" => self.drop_tab(id, number("before") as u32, number("group") as u32),
            "group-fold" => self.fold_group(id),
            "tear" => {
                self.move_to_window(id);
                run_script(&self.chrome, &format!("window.__tabBack && __tabBack({id})"));
            }
            "back" => self.with_current(|t| t.view.go_back()),
            "forward" => self.with_current(|t| t.view.go_forward()),
            "reload" => self.reload(),
            "stop" => self.with_current(|t| t.view.stop_loading()),
            "home" => self.go_home(),
            "navigate" => {
                self.close_popup();
                self.open_text(&text("text"));
            }
            "suggest" => self.suggest(&text("text"), number("x"), number("y"), number("w")),
            "suggest-move" => self.suggest_move(if number("by") < 0.0 { -1 } else { 1 }),
            "suggest-close" | "suggest-blur" => {
                if self.popup_kind.get() == Popup::Suggest {
                    self.close_popup();
                }
            }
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
            "bookmark" => self.toggle_bookmark(),
            "zoom" => self.zoom(0),
            "drawer" => self.set_drawer(Some(&text("name"))),
            "settings" => self.open_settings(&text("section")),
            "key" => self.handle_key(&text("key")),
            "ctx" => {
                let (x, y) = (number("x"), number("y"));
                match text("kind").as_str() {
                    "appmenu" => {
                        let just_closed = self.app_menu_closed.take().is_some_and(|t| t.elapsed().as_millis() < 500);
                        if !just_closed {
                            self.app_menu("");
                            self.app_menu_open.set(true);
                        }
                    }
                    "tab" => self.tab_menu(id, x, y),
                    "group" => self.group_menu(id, x, y),
                    "strip" => self.strip_menu(x, y),
                    "bookmark" => self.bookmark_menu(&text("url"), x, y),
                    "bookmarkbar" => self.bar_menu(x, y),
                    "star" => self.star_menu(x, y),
                    _ => {}
                }
            }
            "gaming" => self.toggle_gaming(),
            "gaming-side" => self.toggle_side_panel(),
            "minimize" => self.window.iconify(),
            "maximize" => self.toggle_maximize(),
            "winclose" => self.window.close(),
            "drag" => self.drag_window(),
            _ => {}
        }
    }

    /// Messages from our pages shown in a tab. A website can never get here: the channel only works
    /// on thoren:// pages, and the page showing is checked again.
    fn page_message(self: &Rc<Self>, page: u32, command: &str, message: &Value) {
        let Some(tab) = self.page(page) else { return };
        let showing = tab.committed.borrow().clone();
        let on = |name: &str| showing.starts_with(&format!("thoren://{name}/"));
        if on("warning") || on("insecure") {
            self.warning_message(&tab, command, on("insecure"));
        } else if on("settings") {
            self.settings_message(&tab, command, message);
        } else if on("history") {
            self.history_message(command, message);
        } else if on("newtab") {
            self.newtab_message(&tab, command, message);
        }
    }

    fn warning_message(&self, tab: &Rc<Tab>, command: &str, insecure: bool) {
        let wanted = tab.warned.borrow().clone();
        match command {
            "proceed" => {
                let Some(address) = wanted else { return };
                if insecure {
                    self.allowed_http.borrow_mut().insert(rules::host_of(&address));
                    tab.wanted_http.borrow_mut().take();
                    let ads = self.browser.store.borrow().b("block_ads");
                    tab.manager.remove_all_filters();
                    self.browser.protect(&tab.manager, false, ads);
                } else if let Some(danger) = rules::danger(&address) {
                    self.allowed.borrow_mut().insert(danger.host);
                }
                tab.view.load_uri(&address);
            }
            "goback" => {
                if !insecure && tab.view.can_go_back() {
                    tab.view.go_back();
                } else {
                    tab.show_ours(self.new_page_address());
                }
            }
            _ => {}
        }
    }

    fn settings_message(self: &Rc<Self>, tab: &Rc<Tab>, command: &str, message: &Value) {
        let text = |key: &str| message.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        let toast = |words: &str| run_script(&tab.view, &format!("window.toast && toast({})", json!(words)));
        match command {
            "set" => self.change_setting(&text("key"), message.get("value").unwrap_or(&Value::Null)),
            "settings-saved" => self.browser.store.borrow().save(),
            "gx-app" => self.toggle_side_app(&text("id")),
            "gaming-on" => {
                if !gaming::on(self) {
                    self.toggle_gaming();
                }
            }
            "reset" => {
                {
                    let mut store = self.browser.store.borrow_mut();
                    store.reset();
                    store.save();
                }
                self.settings_changed();
                toast("Settings are back to how they started");
            }
            "clear-data" => {
                self.clear_data();
                toast("Browsing data cleared");
            }
            "open-history" => self.open_history(),
            "clear-history" | "clear-recent" => {
                {
                    let mut store = self.browser.store.borrow_mut();
                    store.history.clear();
                    store.save();
                }
                self.settings_changed();
                toast("History cleared");
            }
            "import-bookmarks" => toast(&self.import_bookmarks(&text("browser"))),
            "bg-choose" => self.choose_picture("newtab_background"),
            "remove-shield-site" => {
                {
                    let mut store = self.browser.store.borrow_mut();
                    let host = text("host");
                    store.shields_off.retain(|h| h != &host);
                    store.save();
                }
                self.settings_changed();
            }
            "remove-bookmark" => self.remove_bookmark(&text("url")),
            "open" => {
                if text("url").starts_with("http") {
                    self.new_tab(Some(text("url")));
                }
            }
            _ => {}
        }
    }

    fn history_message(self: &Rc<Self>, command: &str, message: &Value) {
        let url = message.get("url").and_then(Value::as_str).unwrap_or("").to_string();
        match command {
            "history-open" => {
                if !url.starts_with("http") {
                } else if message.get("newtab") == Some(&json!(true)) {
                    self.new_tab(Some(url));
                } else {
                    self.with_current(|t| t.view.load_uri(&url));
                }
            }
            "history-remove" => {
                let time = message.get("time").and_then(Value::as_u64).unwrap_or(0);
                {
                    let mut store = self.browser.store.borrow_mut();
                    store.history.retain(|v| !(v.url == url && v.time == time));
                    store.save();
                }
                self.push_state();
            }
            "history-clear" => {
                {
                    let mut store = self.browser.store.borrow_mut();
                    store.history.clear();
                    store.save();
                }
                self.settings_changed();
            }
            _ => {}
        }
    }

    fn newtab_message(self: &Rc<Self>, tab: &Rc<Tab>, command: &str, message: &Value) {
        let text = |key: &str| message.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        let web = |address: String| rules::address_for(&address, "google");
        match command {
            "navigate" => {
                let address = rules::address_for(&text("text"), &self.browser.store.borrow().search());
                tab.view.load_uri(&address);
            }
            "open" => {
                if text("url").starts_with("http") {
                    self.new_tab(Some(text("url")));
                }
            }
            "drawer" => match text("name").as_str() {
                "arcade" => {
                    self.new_tab(Some("thoren://arcade/".into()));
                }
                "settings" => self.open_settings(""),
                "history" => self.open_history(),
                name => self.show_drawer(name),
            },
            "bg-choose" => self.choose_picture("newtab_background"),
            "nt-set" => {
                let key = text("key");
                if ["newtab_sites", "newtab_clock", "newtab_background", "newtab_dim", "gx_background"].contains(&key.as_str()) {
                    self.change_setting(&key, message.get("value").unwrap_or(&Value::Null));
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

    /// A keyboard shortcut, by the name the screens use for it.
    pub fn handle_key(self: &Rc<Self>, key: &str) {
        match key {
            "newtab" => {
                self.new_tab(None);
            }
            "newwindow" => {
                Window::open(&self.browser, self.private).new_tab(None);
            }
            "newprivate" => {
                Window::open(&self.browser, true).new_tab(None);
            }
            "closetab" => self.close_tab(self.active.get()),
            "reopen" => self.reopen_tab(),
            "focusaddress" => self.focus_address(),
            "nexttab" => self.step_tab(1),
            "prevtab" => self.step_tab(-1),
            "bookmark" => self.toggle_bookmark(),
            "downloads" => self.set_drawer(Some("downloads")),
            "history" => self.open_history(),
            "settings" => self.open_settings(""),
            "find" => self.open_find(),
            "print" => self.print(),
            "cleardata" => {
                self.app_menu("clear");
            }
            "zoomin" => self.zoom(1),
            "zoomout" => self.zoom(-1),
            "zoomreset" => self.zoom(0),
            "fullscreen" => self.toggle_fullscreen(),
            "gaming" => self.toggle_gaming(),
            _ => {}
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
        let name = if ctrl && shift && key == k::g {
            "gaming"
        } else if ctrl && shift && key == k::n {
            "newprivate"
        } else if ctrl && shift && key == k::t {
            "reopen"
        } else if ctrl && shift && key == k::Delete {
            "cleardata"
        } else if ctrl && key == k::n {
            "newwindow"
        } else if ctrl && key == k::t {
            "newtab"
        } else if ctrl && key == k::w {
            "closetab"
        } else if (ctrl && key == k::l) || (alt && key == k::d) || key == k::F6 {
            "focusaddress"
        } else if ctrl && key == k::d {
            "bookmark"
        } else if ctrl && key == k::h {
            "history"
        } else if ctrl && key == k::j {
            "downloads"
        } else if ctrl && key == k::f {
            "find"
        } else if ctrl && key == k::p {
            "print"
        } else if ctrl && key == k::comma {
            "settings"
        } else if ctrl && (key == k::plus || key == k::equal) {
            "zoomin"
        } else if ctrl && key == k::minus {
            "zoomout"
        } else if ctrl && key == k::_0 {
            "zoomreset"
        } else if ctrl && (key == k::Tab || key == k::ISO_Left_Tab) {
            if shift { "prevtab" } else { "nexttab" }
        } else if key == k::F11 {
            "fullscreen"
        } else {
            ""
        };
        if !name.is_empty() {
            self.handle_key(name);
        } else if (ctrl && key == k::r) || key == k::F5 {
            self.reload();
        } else if let Some(n) = number.filter(|_| ctrl) {
            let id = self.tabs.borrow().get(n).map(|t| t.id);
            if let Some(id) = id {
                self.select(id);
            }
        } else if alt && key == k::Left {
            self.with_current(|t| t.view.go_back());
        } else if alt && key == k::Right {
            self.with_current(|t| t.view.go_forward());
        } else if key == k::Escape && self.popup_kind.get() != Popup::None && self.popup_kind.get() != Popup::Suggest {
            self.close_popup();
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
        // A different number every time, so each warning is a page of its own.
        let once = RandomState::new().hash_one(&address);
        let page = format!("thoren://warning/?u={}&r={}&l={}&n={once:x}", encode(&address), encode(&danger.reason), danger.level);
        *tab.warned.borrow_mut() = Some(address);
        let tab = tab.clone();
        // After the current decision has been handled, or it would cancel this page too.
        glib::idle_add_local_once(move || tab.show_ours(&page));
    }

    /// Why this address should be stopped, unless you chose to open it.
    fn risk(&self, address: &str) -> Option<rules::Danger> {
        if !self.browser.store.borrow().b("site_watch") {
            return None;
        }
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
        if address.starts_with("thoren:") {
            // Websites cannot open Thoren's own pages.
            let ours = tab.expect_ours.replace(false)
                || tab.committed.borrow().starts_with("thoren:")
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
        let host = rules::host_of(&address);
        if address.starts_with("http://") && !rules::is_local(&host) && !self.allowed_http.borrow().contains(&host) && self.browser.store.borrow().b("https_only") {
            *tab.wanted_http.borrow_mut() = Some(address.to_string());
            // A tab that had been let through for another site gets the HTTPS rule back.
            tab.manager.remove_all_filters();
            let ads = self.browser.store.borrow().b("block_ads");
            self.browser.protect(&tab.manager, true, ads);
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

        // The secure version did not answer: say so, and let the user choose.
        let (window, of) = links();
        view.connect_load_failed(move |_, _, failed, error| {
            let (Some(window), Some(tab)) = (window.upgrade(), of.upgrade()) else { return false };
            let wanted = tab.wanted_http.borrow().clone();
            let Some(http) = wanted else { return false };
            let host = rules::host_of(&http);
            if !failed.starts_with("https://") || rules::host_of(failed) != host || error.matches(webkit2gtk::NetworkError::Cancelled) {
                return false;
            }
            tab.wanted_http.borrow_mut().take();
            *tab.warned.borrow_mut() = Some(http.clone());
            let page = format!("thoren://insecure/?u={}", encode(&http));
            let (tab, _window) = (tab.clone(), window);
            glib::idle_add_local_once(move || tab.show_ours(&page));
            true
        });

        // A click on a page closes an open menu.
        let (window, _) = links();
        view.connect_button_press_event(move |_, _| {
            if let Some(window) = window.upgrade() {
                window.dismiss_menu();
            }
            glib::Propagation::Proceed
        });

        if let Some(finder) = view.find_controller() {
            let (window, _) = links();
            finder.connect_counted_matches(move |_, count| {
                if let Some(window) = window.upgrade() {
                    run_script(&window.popup, &format!("window.setCount && setCount({count})"));
                }
            });
        }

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
            if !action.is_user_gesture() || window.browser.store.borrow().b("block_popups") {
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
                    if !address.starts_with("thoren:") {
                        tab.warned.borrow_mut().take();
                        // The secure version answered, so a later failure is just a failure.
                        tab.wanted_http.borrow_mut().take();
                        window.protect_tab(&tab);
                        view.set_zoom_level(tab.zoom.get());
                    } else {
                        view.set_zoom_level(1.0);
                    }
                    tab.expect_ours.set(false);
                    *tab.committed.borrow_mut() = address.clone();
                }
                if event == LoadEvent::Finished && !window.private && address.starts_with("http") {
                    window.browser.store.borrow_mut().visit(&tab.title(), &address, now_ms());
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
            self.change_setting(setting, &json!("image"));
            self.settings_changed();
        }
    }
}
