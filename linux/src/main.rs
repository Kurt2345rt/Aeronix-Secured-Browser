//! Aeronix Browser for Linux: WebKitGTK, with the Windows browser's screens, safety rules and
//! gaming mode.

mod blocking;
mod gaming;
mod limits;
mod menus;
mod pages;
mod rules;
mod selftest;
mod store;
mod window;

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gdk, glib};
use webkit2gtk::{
    CookieAcceptPolicy, CookieManagerExt, CookiePersistentStorage, DownloadExt, SecurityManagerExt, TLSErrorsPolicy, WebContext,
    WebContextExt, WebsiteDataManager, WebsiteDataManagerExt,
};

use window::Window;

pub struct Download {
    pub path: PathBuf,
    /// "downloading", "done" or "failed", as the screens expect.
    pub state: &'static str,
}

/// What all windows share.
pub struct Browser {
    pub store: RefCell<store::Store>,
    filter: Option<blocking::Filter>,
    /// The normal tabs' cookies and files.
    pub normal: WebContext,
    /// Aeronix's own bars: kept apart from the websites, and nothing of theirs is saved.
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

    pub fn protect(&self, manager: &webkit2gtk::UserContentManager) {
        if let Some(filter) = &self.filter {
            filter.apply(manager);
        }
    }

    /// Turns on Aeronix's pages and the protections for a set of tabs.
    pub fn prepare(self: &Rc<Self>, context: &WebContext) {
        // Web pages run boxed in, away from your files.
        context.set_sandbox_enabled(true);
        if let Some(cookies) = context.cookie_manager() {
            cookies.set_accept_policy(CookieAcceptPolicy::NoThirdParty);
        }
        if let Some(security) = context.security_manager() {
            security.register_uri_scheme_as_secure("aeronix");
            security.register_uri_scheme_as_cors_enabled("aeronix");
        }
        let browser = Rc::downgrade(self);
        context.register_uri_scheme("aeronix", move |request| {
            if let Some(browser) = browser.upgrade() {
                pages::serve(&browser, request);
            }
        });
        let browser = Rc::downgrade(self);
        context.connect_download_started(move |_, download| {
            let browser = browser.clone();
            download.connect_decide_destination(move |download, suggested| {
                let Some(browser) = browser.upgrade() else { return false };
                let folder = glib::user_special_dir(glib::UserDirectory::Downloads).unwrap_or_else(glib::home_dir);
                let path = free_name(&folder, suggested);
                let Ok(address) = glib::filename_to_uri(&path, None) else { return false };
                download.set_destination(&address);
                browser.downloads.borrow_mut().insert(0, Download { path: path.clone(), state: "downloading" });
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

/// The Aeronix colours for the window's edge and menus, whatever the desktop's theme is.
fn dress() {
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(true);
    }
    let style = gtk::CssProvider::new();
    if let Err(why) = style.load_from_data(menus::STYLE.as_bytes()) {
        eprintln!("The colours could not load: {why}");
    }
    if let Some(screen) = gdk::Screen::default() {
        gtk::StyleContext::add_provider_for_screen(&screen, &style, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
}

fn main() {
    let argument = std::env::args().nth(1);
    let testing = argument.as_deref() == Some("--self-test");
    glib::set_prgname(Some("aeronix-browser"));
    if gtk::init().is_err() {
        eprintln!("Aeronix needs a desktop to run on.");
        std::process::exit(1);
    }
    // Before anything starts a page.
    let cap = limits::Cap::new();
    dress();

    // The self-test keeps its cookies and settings away from your own.
    let own = if testing { "aeronix-browser-selftest" } else { "aeronix-browser" };
    let data = glib::user_data_dir().join(own);
    let cache = glib::user_cache_dir().join(own);
    if testing {
        let _ = std::fs::remove_dir_all(&data);
    }
    private_folder(&data);
    private_folder(&cache);

    // The first page waits for the blocking rules, so nothing loads unprotected.
    blocking::compile(&cache.join("rules"), rules::filter_rules(), move |compiled| {
        let blocking_ready = compiled.is_ok();
        let filter = compiled.map_err(|why| eprintln!("Ad blocking could not start: {why}")).ok();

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
            filter,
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
            let address = argument.as_deref().map(|a| rules::address_for(a, &browser.store.borrow().s("search")));
            window.new_tab(address);
        }
    });
    gtk::main();
}
