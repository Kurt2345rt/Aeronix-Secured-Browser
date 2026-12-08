//! Aeronix Browser for Linux: WebKitGTK with the same website safety rules as the other versions.

mod blocking;
mod rules;
mod selftest;

use std::cell::{Cell, RefCell};
use std::collections::hash_map::RandomState;
use std::collections::HashSet;
use std::hash::BuildHasher;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gdk_pixbuf, glib};
use webkit2gtk::{
    CookieAcceptPolicy, CookieManagerExt, CookiePersistentStorage, DownloadExt, LoadEvent, NavigationPolicyDecision,
    NavigationPolicyDecisionExt, PermissionRequestExt, PolicyDecisionExt, PolicyDecisionType, ResponsePolicyDecision,
    ResponsePolicyDecisionExt, SettingsExt, TLSErrorsPolicy, URIRequestExt, URIResponseExt, UserContentInjectedFrames,
    UserContentManager, UserContentManagerExt, UserScript, UserScriptInjectionTime, WebContext, WebContextExt, WebView, WebViewExt,
    WebsiteDataManager, WebsiteDataManagerExt,
};

const LOGO: &[u8] = include_bytes!("../../assets/logo.png");
const HOME: &str = include_str!("../home.html");
const WARNING_TITLE: &str = "Warning - Aeronix";
const STYLE: &str = "
window { background-color: #0b1020; color: #e9eef9; }
button { background-image: none; background-color: #18213a; color: #e9eef9; border: 1px solid #27345a; border-radius: 8px; box-shadow: none; text-shadow: none; -gtk-icon-shadow: none; }
button:hover { background-color: #222e52; }
button:disabled { background-color: #11182c; color: #566184; }
entry { background-image: none; background-color: #121a32; color: #e9eef9; border: 1px solid #27345a; border-radius: 16px; box-shadow: none; padding: 2px 12px; caret-color: #22c5eb; }
entry:focus { border-color: #3d7bff; }
notebook, notebook > header, notebook > stack { background-color: #0b1020; border-color: #233056; }
notebook > header tab { color: #8d9abb; }
notebook > header tab:checked { color: #ffffff; background-color: #18213a; box-shadow: inset 0 -3px #3d7bff; }
notebook > header tab button { background-color: transparent; border-color: transparent; }
";

/// What all windows share.
struct Browser {
    content: UserContentManager,
    normal: WebContext,
    windows: Cell<usize>,
}

struct Window {
    browser: Rc<Browser>,
    context: WebContext,
    private: bool,
    window: gtk::Window,
    tabs: RefCell<Vec<Rc<Tab>>>,
    notebook: gtk::Notebook,
    address: gtk::Entry,
    back: gtk::Button,
    forward: gtk::Button,
    /// Sites you chose to open despite a warning, until this window closes.
    allowed: RefCell<HashSet<String>>,
}

struct Tab {
    view: WebView,
    title: gtk::Label,
    /// While a warning is shown: the secret in its "open anyway" link, and the address.
    warned: RefCell<Option<(String, String)>>,
}

fn main() {
    let argument = std::env::args().nth(1);
    let testing = argument.as_deref() == Some("--self-test");
    glib::set_prgname(Some("aeronix-browser"));
    if gtk::init().is_err() {
        eprintln!("Aeronix needs a desktop to run on.");
        std::process::exit(1);
    }
    dress();

    // The self-test keeps its cookies and files away from your own.
    let own = if testing { "aeronix-browser-selftest" } else { "aeronix-browser" };
    let data = glib::user_data_dir().join(own);
    let cache = glib::user_cache_dir().join(own);
    if testing {
        let _ = std::fs::remove_dir_all(&data);
    }
    private_folder(&data);
    private_folder(&cache);

    let files = WebsiteDataManager::builder()
        .base_data_directory(data.to_string_lossy().as_ref())
        .base_cache_directory(cache.to_string_lossy().as_ref())
        .build();
    files.set_itp_enabled(true);
    files.set_tls_errors_policy(TLSErrorsPolicy::Fail);
    let normal = WebContext::with_website_data_manager(&files);
    harden(&normal);
    if let Some(cookies) = normal.cookie_manager() {
        cookies.set_persistent_storage(&data.join("cookies.sqlite").to_string_lossy(), CookiePersistentStorage::Sqlite);
    }

    let content = UserContentManager::new();
    content.add_script(&link_cleaner());
    let browser = Rc::new(Browser { content: content.clone(), normal, windows: Cell::new(0) });

    // The first page waits for the blocking rules, so nothing loads unprotected.
    blocking::install(&content, &cache.join("rules"), rules::filter_rules(), move |outcome| {
        if let Err(why) = &outcome {
            eprintln!("Ad blocking could not start: {why}");
        }
        let window = Window::open(&browser, false);
        if testing {
            selftest::run(window, outcome.is_ok());
        } else {
            window.new_tab(argument.as_deref().map(rules::address_for));
        }
    });
    gtk::main();
}

/// The Aeronix colours, whatever the desktop's own theme is.
fn dress() {
    if let Some(settings) = gtk::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(true);
    }
    let style = gtk::CssProvider::new();
    if let Err(why) = style.load_from_data(STYLE.as_bytes()) {
        eprintln!("The colours could not load: {why}");
    }
    if let Some(screen) = gdk::Screen::default() {
        gtk::StyleContext::add_provider_for_screen(&screen, &style, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    }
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

/// Settings every set of tabs gets, private or not.
fn harden(context: &WebContext) {
    // Web pages run boxed in, away from your files.
    context.set_sandbox_enabled(true);
    if let Some(cookies) = context.cookie_manager() {
        cookies.set_accept_policy(CookieAcceptPolicy::NoThirdParty);
    }
    context.connect_download_started(|_, download| {
        download.connect_decide_destination(|download, suggested| {
            let folder = glib::user_special_dir(glib::UserDirectory::Downloads).unwrap_or_else(glib::home_dir);
            let path = free_name(&folder, suggested);
            let Ok(address) = glib::filename_to_uri(&path, None) else {
                return false;
            };
            download.set_destination(&address);
            download.connect_finished(move |_| tell(&format!("Downloaded to {}", path.display())));
            true
        });
    });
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

fn tell(message: &str) {
    let dialog = gtk::MessageDialog::new(None::<&gtk::Window>, gtk::DialogFlags::empty(), gtk::MessageType::Info, gtk::ButtonsType::Ok, message);
    dialog.connect_response(|dialog, _| dialog.close());
    dialog.show();
}

/// Takes the tracking parts off a link at the moment you click it.
fn link_cleaner() -> UserScript {
    let names = rules::TRACKING.iter().map(|n| format!("'{n}'")).collect::<Vec<_>>().join(",");
    let source = format!(
        "(() => {{
          const gone = new Set([{names}]);
          const clean = (event) => {{
            const link = event.target.closest && event.target.closest('a[href], area[href]');
            if (!link || !/^https?:$/.test(link.protocol) || !link.search) return;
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
    UserScript::for_world(&source, UserContentInjectedFrames::AllFrames, UserScriptInjectionTime::Start, "aeronix", &[], &[])
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn warning_page(danger: &rules::Danger, secret: &str) -> String {
    let heading = if danger.level >= 2 { "Dangerous site blocked" } else { "This site looks suspicious" };
    format!(
        "<!doctype html><meta charset=utf-8><title>{WARNING_TITLE}</title>
        <style>body{{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;background:#1a0b12;color:#f5e9ec;font:16px/1.5 sans-serif;text-align:center}}
        main{{max-width:520px;padding:32px}}h1{{color:#f0475a;margin:0 0 12px}}b{{word-break:break-all}}
        a{{display:inline-block;margin:10px 6px 0;padding:11px 22px;border-radius:22px;text-decoration:none}}
        .back{{background:#3d7bff;color:#fff}}.go{{color:#b59aa2}}</style>
        <main><h1>{heading}</h1><p><b>{host}</b></p><p>{reason}</p>
        <a class=back href='aeronix:back'>Go back</a><br><a class=go href='aeronix:open-{secret}'>Open it anyway</a></main>",
        host = escape(&danger.host),
        reason = escape(&danger.reason),
    )
}

impl Window {
    fn open(browser: &Rc<Browser>, private: bool) -> Rc<Window> {
        let context = if private {
            // Kept in memory only, and gone when the window closes.
            let context = WebContext::new_ephemeral();
            harden(&context);
            context
        } else {
            browser.normal.clone()
        };

        let window = gtk::Window::new(gtk::WindowType::Toplevel);
        window.set_default_size(1100, 760);
        if let Ok(icon) = gdk_pixbuf::Pixbuf::from_read(std::io::Cursor::new(LOGO)) {
            window.set_icon(Some(&icon));
        }

        let button = |icon: &str, tip: &str| {
            let button = gtk::Button::from_icon_name(Some(icon), gtk::IconSize::Button);
            button.set_tooltip_text(Some(tip));
            button
        };
        let back = button("go-previous-symbolic", "Back (Alt+Left)");
        let forward = button("go-next-symbolic", "Forward (Alt+Right)");
        let reload = button("view-refresh-symbolic", "Reload (Ctrl+R)");
        let home = button("go-home-symbolic", "Home");
        // Words, because many desktops have no icon for these two.
        let tab = gtk::Button::with_label("+");
        tab.set_tooltip_text(Some("New tab (Ctrl+T)"));
        let secret = gtk::Button::with_label("Private");
        secret.set_tooltip_text(Some("New private window (Ctrl+Shift+N)"));
        let address = gtk::Entry::new();
        address.set_placeholder_text(Some(if private { "Private: search or type an address" } else { "Search or type an address" }));
        address.set_hexpand(true);

        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        bar.set_border_width(6);
        for widget in [&back, &forward, &reload, &home] {
            bar.pack_start(widget, false, false, 0);
        }
        bar.pack_start(&address, true, true, 4);
        bar.pack_start(&tab, false, false, 0);
        bar.pack_start(&secret, false, false, 0);

        let notebook = gtk::Notebook::new();
        notebook.set_scrollable(true);

        let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        page.pack_start(&bar, false, false, 0);
        page.pack_start(&notebook, true, true, 0);
        window.add(&page);

        let this = Rc::new(Window {
            browser: browser.clone(),
            context,
            private,
            window: window.clone(),
            tabs: RefCell::new(Vec::new()),
            notebook: notebook.clone(),
            address: address.clone(),
            back: back.clone(),
            forward: forward.clone(),
            allowed: RefCell::new(HashSet::new()),
        });
        this.name(None);

        // The widgets hold weak links back, so closing the window frees its pages.
        let weak = Rc::downgrade(&this);
        let on = move |action: fn(&Rc<Window>)| {
            let weak = weak.clone();
            move || {
                if let Some(window) = weak.upgrade() {
                    action(&window);
                }
            }
        };
        let run = on(|w| w.with_current(|t| t.view.go_back()));
        back.connect_clicked(move |_| run());
        let run = on(|w| w.with_current(|t| t.view.go_forward()));
        forward.connect_clicked(move |_| run());
        let run = on(|w| w.with_current(|t| t.view.reload()));
        reload.connect_clicked(move |_| run());
        let run = on(|w| w.with_current(|t| t.view.load_html(&home_page(w.private), None)));
        home.connect_clicked(move |_| run());
        let run = on(|w| {
            w.new_tab(None);
        });
        tab.connect_clicked(move |_| run());
        let run = on(|w| {
            Window::open(&w.browser, true).new_tab(None);
        });
        secret.connect_clicked(move |_| run());

        let weak = Rc::downgrade(&this);
        address.connect_activate(move |entry| {
            let text = entry.text();
            if let Some(window) = weak.upgrade() {
                if !text.trim().is_empty() {
                    window.with_current(|t| {
                        t.view.load_uri(&rules::address_for(&text));
                        t.view.grab_focus();
                    });
                }
            }
        });

        let weak = Rc::downgrade(&this);
        notebook.connect_switch_page(move |_, page, _| {
            if let Some(window) = weak.upgrade() {
                if let Some(tab) = window.tab_of(page) {
                    window.show_state(&tab);
                }
            }
        });

        let weak = Rc::downgrade(&this);
        window.connect_key_press_event(move |_, key| {
            let used = weak.upgrade().is_some_and(|w| w.shortcut(key));
            if used {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });

        // This closure owns the window's state until the window is destroyed.
        let owner = RefCell::new(Some(this.clone()));
        window.connect_destroy(move |_| {
            if let Some(window) = owner.borrow_mut().take() {
                let left = window.browser.windows.get().saturating_sub(1);
                window.browser.windows.set(left);
                if left == 0 {
                    gtk::main_quit();
                }
            }
        });

        browser.windows.set(browser.windows.get() + 1);
        window.show_all();
        this
    }

    fn shortcut(self: &Rc<Self>, key: &gdk::EventKey) -> bool {
        use gdk::keys::constants as k;
        let held = key.state();
        let ctrl = held.contains(gdk::ModifierType::CONTROL_MASK);
        let alt = held.contains(gdk::ModifierType::MOD1_MASK);
        let key = key.keyval().to_lower();
        if ctrl && key == k::l {
            self.address.grab_focus();
        } else if ctrl && key == k::t {
            self.new_tab(None);
        } else if ctrl && key == k::w {
            if let Some(tab) = self.current() {
                self.close_tab(&tab);
            }
        } else if (ctrl && key == k::r) || key == k::F5 {
            self.with_current(|t| t.view.reload());
        } else if ctrl && held.contains(gdk::ModifierType::SHIFT_MASK) && key == k::n {
            Window::open(&self.browser, true).new_tab(None);
        } else if alt && key == k::Left {
            self.with_current(|t| t.view.go_back());
        } else if alt && key == k::Right {
            self.with_current(|t| t.view.go_forward());
        } else {
            return false;
        }
        true
    }

    fn tab_of(&self, page: &gtk::Widget) -> Option<Rc<Tab>> {
        self.tabs.borrow().iter().find(|t| t.view.upcast_ref::<gtk::Widget>() == page).cloned()
    }

    fn current(&self) -> Option<Rc<Tab>> {
        let page = self.notebook.nth_page(self.notebook.current_page())?;
        self.tab_of(&page)
    }

    fn with_current(&self, action: impl FnOnce(&Tab)) {
        if let Some(tab) = self.current() {
            action(&tab);
        }
    }

    fn name(&self, page: Option<&str>) {
        let own = if self.private { "Aeronix Private" } else { "Aeronix Browser" };
        match page.filter(|p| !p.is_empty()) {
            Some(page) => self.window.set_title(&format!("{page} - {own}")),
            None => self.window.set_title(own),
        }
    }

    /// Puts the current tab's address, lock and buttons in the bar.
    fn show_state(&self, tab: &Tab) {
        let address = match &*tab.warned.borrow() {
            Some((_, address)) => address.clone(),
            None => tab.view.uri().map(String::from).filter(|u| u != "about:blank").unwrap_or_default(),
        };
        self.address.set_text(&address);
        let secure = address.starts_with("https://") && tab.warned.borrow().is_none() && tab.view.tls_info().is_some_and(|(_, wrong)| wrong.is_empty());
        let icon = if secure {
            Some("channel-secure-symbolic")
        } else if address.starts_with("http://") || tab.warned.borrow().is_some() {
            Some("dialog-warning-symbolic")
        } else {
            None
        };
        self.address.set_icon_from_icon_name(gtk::EntryIconPosition::Primary, icon);
        self.back.set_sensitive(tab.view.can_go_back());
        self.forward.set_sensitive(tab.view.can_go_forward());
        self.name(tab.view.title().as_deref());
    }

    fn is_current(&self, tab: &Rc<Tab>) -> bool {
        self.current().is_some_and(|c| Rc::ptr_eq(&c, tab))
    }

    /// Opens a tab on `address`, or on the home page.
    fn new_tab(self: &Rc<Self>, address: Option<String>) -> Rc<Tab> {
        let view = WebView::builder().web_context(&self.context).user_content_manager(&self.browser.content).build();
        let tab = self.add_tab(view);
        match address {
            Some(address) => tab.view.load_uri(&address),
            None => {
                tab.view.load_html(&home_page(self.private), None);
                self.address.grab_focus();
            }
        }
        tab
    }

    fn add_tab(self: &Rc<Self>, view: WebView) -> Rc<Tab> {
        if let Some(settings) = WebViewExt::settings(&view) {
            settings.set_javascript_can_open_windows_automatically(false);
            settings.set_enable_hyperlink_auditing(false);
            settings.set_enable_developer_extras(false);
        }
        let title = gtk::Label::new(Some("New tab"));
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.set_width_chars(18);
        title.set_max_width_chars(18);
        let close = gtk::Button::from_icon_name(Some("window-close-symbolic"), gtk::IconSize::Menu);
        close.set_relief(gtk::ReliefStyle::None);
        let label = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        label.pack_start(&title, true, true, 0);
        label.pack_start(&close, false, false, 0);
        label.show_all();

        let tab = Rc::new(Tab { view: view.clone(), title, warned: RefCell::new(None) });
        self.tabs.borrow_mut().push(tab.clone());
        self.watch(&tab);

        let (window, closing) = (Rc::downgrade(self), Rc::downgrade(&tab));
        close.connect_clicked(move |_| {
            if let (Some(window), Some(tab)) = (window.upgrade(), closing.upgrade()) {
                window.close_tab(&tab);
            }
        });

        view.show();
        let number = self.notebook.append_page(&view, Some(&label));
        self.notebook.set_tab_reorderable(&view, true);
        self.notebook.set_current_page(Some(number));
        tab
    }

    fn close_tab(self: &Rc<Self>, tab: &Rc<Tab>) {
        let number = self.notebook.page_num(&tab.view);
        self.tabs.borrow_mut().retain(|t| !Rc::ptr_eq(t, tab));
        self.notebook.remove_page(number);
        // SAFETY: the tab is out of the list and the notebook, so nothing uses the view again.
        unsafe { tab.view.destroy() };
        if self.tabs.borrow().is_empty() {
            self.window.close();
        }
    }

    /// Replaces the page with a warning.
    fn warn(&self, tab: &Rc<Tab>, danger: rules::Danger, address: String) {
        let secret = format!("{:x}{:x}", RandomState::new().hash_one(&address), RandomState::new().hash_one(&address));
        let page = warning_page(&danger, &secret);
        *tab.warned.borrow_mut() = Some((secret, address));
        let view = tab.view.clone();
        // After the current decision has been handled, or it would cancel this page too.
        glib::idle_add_local_once(move || view.load_html(&page, None));
    }

    /// Should this address be stopped? Some(..) when it is risky and not allowed.
    fn risk(&self, address: &str) -> Option<rules::Danger> {
        rules::danger(address).filter(|d| !self.allowed.borrow().contains(&d.host))
    }

    fn decide(self: &Rc<Self>, tab: &Rc<Tab>, decision: &webkit2gtk::PolicyDecision, kind: PolicyDecisionType) -> bool {
        if kind == PolicyDecisionType::Response {
            let Some(response) = decision.downcast_ref::<ResponsePolicyDecision>() else {
                return false;
            };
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

        let Some(address) = decision
            .downcast_ref::<NavigationPolicyDecision>()
            .and_then(|d| d.navigation_action())
            .and_then(|a| a.request())
            .and_then(|r| r.uri())
        else {
            return false;
        };
        if let Some(answer) = address.strip_prefix("aeronix:") {
            decision.ignore();
            let Some((secret, wanted)) = tab.warned.borrow().clone() else {
                return true;
            };
            let view = tab.view.clone();
            if answer == format!("open-{secret}") {
                if let Some(danger) = rules::danger(&wanted) {
                    self.allowed.borrow_mut().insert(danger.host);
                }
                tab.warned.borrow_mut().take();
                glib::idle_add_local_once(move || view.load_uri(&wanted));
            } else if answer == "back" {
                tab.warned.borrow_mut().take();
                let home = home_page(self.private);
                glib::idle_add_local_once(move || if view.can_go_back() { view.go_back() } else { view.load_html(&home, None) });
            }
            return true;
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
        let (window, _) = links();
        view.connect_create(move |opener, action| {
            let window = window.upgrade().filter(|_| action.is_user_gesture())?;
            let view = WebView::builder().related_view(opener).user_content_manager(&window.browser.content).build();
            window.add_tab(view.clone());
            Some(view.upcast())
        });

        let (window, of) = links();
        view.connect_close(move |_| {
            if let (Some(window), Some(tab)) = (window.upgrade(), of.upgrade()) {
                window.close_tab(&tab);
            }
        });

        let (window, of) = links();
        let changed = Rc::new(move || {
            if let (Some(window), Some(tab)) = (window.upgrade(), of.upgrade()) {
                let title = tab.view.title().map(String::from).filter(|t| !t.is_empty());
                tab.title.set_text(title.as_deref().unwrap_or("New tab"));
                if window.is_current(&tab) {
                    window.show_state(&tab);
                }
            }
        });
        let run = changed.clone();
        view.connect_title_notify(move |_| run());
        let run = changed.clone();
        view.connect_uri_notify(move |_| run());
        let (_, of) = links();
        view.connect_load_changed(move |view, event| {
            // A real page has arrived, so any warning is over.
            if event == LoadEvent::Committed && view.uri().is_some_and(|u| u != "about:blank") {
                if let Some(tab) = of.upgrade() {
                    tab.warned.borrow_mut().take();
                }
            }
            changed();
        });

        let (window, of) = links();
        view.connect_estimated_load_progress_notify(move |view| {
            if let (Some(window), Some(tab)) = (window.upgrade(), of.upgrade()) {
                if window.is_current(&tab) {
                    let done = view.estimated_load_progress();
                    window.address.set_progress_fraction(if done < 1.0 { done } else { 0.0 });
                }
            }
        });
    }
}

fn home_page(private: bool) -> String {
    let logo = glib::base64_encode(LOGO);
    HOME.replace("{logo}", &format!("data:image/png;base64,{logo}"))
        .replace("{class}", if private { "private" } else { "" })
        .replace("{name}", if private { "PRIVATE" } else { "AERONIX" })
}
