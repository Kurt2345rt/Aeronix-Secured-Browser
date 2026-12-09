//! Thoren Browser for Linux: WebKitGTK, with the Windows browser's screens, safety rules and
//! gaming mode.

// The list of settings is one long `json!`.
#![recursion_limit = "256"]

mod blocking;
mod gaming;
mod groups;
mod limits;
mod menus;
mod pages;
mod panels;
mod previous;
mod rules;
mod selftest;
mod store;
mod suggest;
mod theme;
mod window;

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use webkit2gtk::{
    CookieAcceptPolicy, CookieManagerExt, CookiePersistentStorage, DownloadExt, SecurityManagerExt, TLSErrorsPolicy, URIRequestExt,
    WebContext, WebContextExt, WebsiteDataManager, WebsiteDataManagerExt, WebsiteDataManagerExtManual, WebsiteDataTypes,
};

use window::Window;

pub struct Download {
    pub path: PathBuf,
    /// "downloading", "done" or "failed", as the screens expect.
    pub state: &'static str,
    /// The site it came from.
    pub host: String,
}

/// What all windows share.
pub struct Browser {
    pub store: RefCell<store::Store>,
    https: Option<blocking::Filter>,
    ads: Option<blocking::Filter>,
    /// The normal tabs' cookies and files.
    pub normal: WebContext,
    /// Thoren's own bars: kept apart from the websites, and nothing of theirs is saved.
    pub ui: WebContext,
    pub windows: RefCell<Vec<Rc<Window>>>,
    pub downloads: RefCell<Vec<Download>>,
    /// The state the new tab page asks for.
    pub api: RefCell<String>,
    pub cap: RefCell<limits::Cap>,
    pub meter: RefCell<gaming::Meter>,
    pub cache: PathBuf,
    pub next_tab: Cell<u32>,
}

impl Browser {
    /// The user's own new tab picture, and a number that changes when the picture does.
    pub fn wallpaper(&self) -> Option<(PathBuf, u64)> {
        let folder = self.store.borrow().folder().to_path_buf();
        ["png", "jpg", "webp"].iter().find_map(|ending| {
            let path = folder.join(format!("wallpaper.{ending}"));
            let changed = std::fs::metadata(&path).ok()?.modified().ok()?;
            let number = changed.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
            Some((path, number))
        })
    }

    /// Turns on the rules that move http to https, and the ones that block ads and trackers.
    pub fn protect(&self, manager: &webkit2gtk::UserContentManager, https: bool, ads: bool) {
        for (wanted, filter) in [(https, &self.https), (ads, &self.ads)] {
            if let Some(filter) = filter.as_ref().filter(|_| wanted) {
                filter.apply(manager);
            }
        }
    }

    /// The last window closed.
    fn quit(&self) {
        if !self.store.borrow().b("clear_on_exit") {
            return gtk::main_quit();
        }
        {
            let mut store = self.store.borrow_mut();
            store.history.clear();
            store.session.clear();
            store.save();
        }
        match self.normal.website_data_manager() {
            Some(data) => {
                data.clear(WebsiteDataTypes::ALL, glib::TimeSpan(0), None::<&gio::Cancellable>, |_| gtk::main_quit());
                // Never stay running with no window, whatever happens.
                glib::timeout_add_seconds_local_once(5, gtk::main_quit);
            }
            None => gtk::main_quit(),
        }
    }

    /// Turns on Thoren's pages and the protections for a set of tabs.
    pub fn prepare(self: &Rc<Self>, context: &WebContext) {
        // Web pages run boxed in, away from your files.
        context.set_sandbox_enabled(true);
        if let Some(cookies) = context.cookie_manager() {
            cookies.set_accept_policy(CookieAcceptPolicy::NoThirdParty);
        }
        if let Some(security) = context.security_manager() {
            security.register_uri_scheme_as_secure("thoren");
            security.register_uri_scheme_as_cors_enabled("thoren");
        }
        let browser = Rc::downgrade(self);
        context.register_uri_scheme("thoren", move |request| {
            if let Some(browser) = browser.upgrade() {
                pages::serve(&browser, request);
            }
        });
        let browser = Rc::downgrade(self);
        context.connect_download_started(move |_, download| {
            let browser = browser.clone();
            download.connect_decide_destination(move |download, suggested| {
                let Some(browser) = browser.upgrade() else { return false };
                let chosen = PathBuf::from(browser.store.borrow().s("download_dir"));
                let folder = if chosen.is_dir() {
                    chosen
                } else {
                    glib::user_special_dir(glib::UserDirectory::Downloads).unwrap_or_else(glib::home_dir)
                };
                let path = free_name(&folder, suggested);
                let Ok(address) = glib::filename_to_uri(&path, None) else { return false };
                download.set_destination(&address);
                let host = rules::host_of(&download.request().and_then(|r| r.uri()).map(String::from).unwrap_or_default());
                browser.downloads.borrow_mut().insert(0, Download { path: path.clone(), state: "downloading", host });
                for (failed, state) in [(false, "done"), (true, "failed")] {
                    let (weak, path) = (Rc::downgrade(&browser), path.clone());
                    let mark = move || {
                        let Some(browser) = weak.upgrade() else { return };
                        for d in browser.downloads.borrow_mut().iter_mut().filter(|d| d.path == path && d.state == "downloading") {
                            d.state = state;
                        }
                    };
                    if failed {
                        download.connect_failed(move |_, _| mark());
                    } else {
                        download.connect_finished(move |_| mark());
                    }
                }
                true
            });
        });
    }
}

/// A name in `folder` that replaces nothing and cannot point outside it.
fn free_name(folder: &Path, suggested: &str) -> PathBuf {
    let name = Path::new(suggested).file_name().map(|n| n.to_string_lossy().trim_start_matches('.').to_string()).unwrap_or_default();
    let name = if name.is_empty() { "download".to_string() } else { name };
    let (stem, ending) = match name.rsplit_once('.') {
        Some((stem, ending)) => (stem.to_string(), format!(".{ending}")),
        None => (name.clone(), String::new()),
    };
    let mut path = folder.join(&name);
    let mut number = 1;
    while path.exists() {
        path = folder.join(format!("{stem} ({number}){ending}"));
        number += 1;
    }
    path
}

/// A folder only you can read.
fn private_folder(path: &Path) {
    let _ = std::fs::create_dir_all(path);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
    }
}

/// The Thoren colour for the window's edge, and dark system boxes, whatever the desktop's theme is.
fn dress() {
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(true);
    }
    let style = gtk::CssProvider::new();
    if let Err(why) = style.load_from_data(b"window { background-color: #070a13; }") {
        eprintln!("The colours could not load: {why}");
    }
    if let Some(screen) = gdk::Screen::default() {
        gtk::StyleContext::add_provider_for_screen(&screen, &style, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
}

fn main() {
    let argument = std::env::args().nth(1);
    let testing = argument.as_deref() == Some("--self-test");
    glib::set_prgname(Some("thoren-browser"));
    if gtk::init().is_err() {
        eprintln!("Thoren needs a desktop to run on.");
        std::process::exit(1);
    }
    // Before anything starts a page.
    let cap = limits::Cap::new();
    dress();

    // The self-test keeps its cookies and settings away from your own.
    let own = if testing { "thoren-browser-selftest" } else { "thoren-browser" };
    let data = glib::user_data_dir().join(own);
    let cache = glib::user_cache_dir().join(own);
    if testing {
        let _ = std::fs::remove_dir_all(&data);
    }
    if !testing {
        previous::move_data(&glib::user_data_dir());
    }
    private_folder(&data);
    private_folder(&cache);

    // The first page waits for the blocking rules, so nothing loads unprotected.
    let compiled_into = cache.join("rules");
    blocking::compile(&compiled_into.clone(), "https", rules::https_rules(), move |https| {
    blocking::compile(&compiled_into, "ads", rules::ad_rules(), move |ads| {
        let blocking_ready = https.is_ok() && ads.is_ok();
        let https = https.map_err(|why| eprintln!("The HTTPS rule could not start: {why}")).ok();
        let ads = ads.map_err(|why| eprintln!("Ad blocking could not start: {why}")).ok();

        let files = WebsiteDataManager::builder()
            .base_data_directory(data.to_string_lossy().as_ref())
            .base_cache_directory(cache.to_string_lossy().as_ref())
            .build();
        files.set_itp_enabled(true);
        files.set_tls_errors_policy(TLSErrorsPolicy::Fail);
        let normal = WebContext::with_website_data_manager(&files);
        if let Some(cookies) = normal.cookie_manager() {
            cookies.set_persistent_storage(&data.join("cookies.sqlite").to_string_lossy(), CookiePersistentStorage::Sqlite);
        }

        let browser = Rc::new(Browser {
            store: RefCell::new(store::Store::load(&data)),
            https,
            ads,
            normal: normal.clone(),
            ui: WebContext::new_ephemeral(),
            windows: RefCell::new(Vec::new()),
            downloads: RefCell::new(Vec::new()),
            api: RefCell::new("{}".into()),
            cap: RefCell::new(cap),
            meter: RefCell::new(Default::default()),
            cache: cache.clone(),
            next_tab: Cell::new(1),
        });
        browser.prepare(&normal);
        browser.prepare(&browser.ui.clone());

        let window = Window::open(&browser, false);
        let ticking = browser.clone();
        glib::timeout_add_local(Duration::from_secs(1), move || {
            gaming::tick(&ticking);
            glib::ControlFlow::Continue
        });
        if testing {
            selftest::run(window, blocking_ready);
        } else {
            start(&window, argument.as_deref());
        }
    });
    });
    gtk::main();
}

/// What the first window opens: the address given, or what "On startup" says.
fn start(window: &Rc<Window>, address: Option<&str>) {
    let (search, startup, home, session) = {
        let store = window.browser.store.borrow();
        (store.search(), store.s("startup"), store.s("home_page"), store.session.clone())
    };
    let mut open: Vec<String> = match startup.as_str() {
        "continue" => session,
        "page" if !home.is_empty() => vec![home],
        _ => Vec::new(),
    };
    open.extend(address.map(|a| rules::address_for(a, &search)));
    if open.is_empty() {
        window.new_tab(None);
    }
    for address in open {
        window.new_tab(Some(address));
    }
}
