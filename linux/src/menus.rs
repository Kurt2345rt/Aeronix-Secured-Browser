//! The menus, drawn inside the window in the Aeronix colours.

use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio};
use serde_json::json;
use webkit2gtk::WebViewExt;

use crate::{gaming, rules, window::Window};

pub const STYLE: &str = "
window { background-color: #070a13; }
popover.background { background-color: #18213a; border: 1px solid #222d4a; border-radius: 12px; padding: 6px; color: #e9eef9; }
popover.background button { background-image: none; background-color: transparent; border-color: transparent; box-shadow: none; text-shadow: none; color: #e9eef9; border-radius: 7px; padding: 3px 12px; min-height: 24px; }
popover.background button:hover { background-color: #1f2a48; }
popover.background label.head { color: #22c5eb; font-weight: bold; padding: 4px 12px; }
popover.background label.note { color: #7d89a8; padding: 2px 12px; }
popover.background separator { background-color: #222d4a; margin: 4px 6px; }
";

type Action = Box<dyn Fn(&Rc<Window>)>;

enum Item {
    Head(String),
    Note(String),
    Line,
    Do(String, Action),
}

fn act(label: impl Into<String>, action: impl Fn(&Rc<Window>) + 'static) -> Item {
    Item::Do(label.into(), Box::new(action))
}

fn short(text: &str) -> String {
    if text.chars().count() > 46 {
        format!("{}…", text.chars().take(45).collect::<String>())
    } else {
        text.to_string()
    }
}

impl Window {
    pub fn close_menu(&self) {
        let menu = self.menu.borrow_mut().take();
        if let Some(menu) = menu {
            menu.popdown();
        }
    }

    /// Shows a menu pointing at (x, y) in the toolbar.
    fn show_menu(self: &Rc<Self>, items: Vec<Item>, x: f64, y: f64) {
        self.close_menu();
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let menu = gtk::Popover::new(Some(&self.chrome));
        for item in items {
            match item {
                Item::Head(text) | Item::Note(text) if text.is_empty() => {}
                Item::Head(text) => {
                    let label = gtk::Label::new(Some(&text));
                    label.set_xalign(0.0);
                    label.style_context().add_class("head");
                    column.pack_start(&label, false, false, 0);
                }
                Item::Note(text) => {
                    let label = gtk::Label::new(Some(&text));
                    label.set_xalign(0.0);
                    label.set_line_wrap(true);
                    label.set_max_width_chars(34);
                    label.style_context().add_class("note");
                    column.pack_start(&label, false, false, 0);
                }
                Item::Line => column.pack_start(&gtk::Separator::new(gtk::Orientation::Horizontal), false, false, 0),
                Item::Do(text, action) => {
                    let label = gtk::Label::new(Some(&text));
                    label.set_xalign(0.0);
                    let button = gtk::Button::new();
                    button.add(&label);
                    let (window, closing) = (Rc::downgrade(self), menu.clone());
                    button.connect_clicked(move |_| {
                        closing.popdown();
                        if let Some(window) = window.upgrade() {
                            action(&window);
                        }
                    });
                    column.pack_start(&button, false, false, 0);
                }
            }
        }
        column.set_size_request(240, -1);
        menu.add(&column);
        menu.set_pointing_to(&gdk::Rectangle::new(x as i32, y as i32, 1, 1));
        menu.set_position(gtk::PositionType::Bottom);
        column.show_all();
        menu.popup();
        *self.menu.borrow_mut() = Some(menu);
    }

    /// Where menus from the buttons on the right appear.
    fn right_side(&self) -> (f64, f64) {
        (f64::from(self.chrome.allocated_width()) - 60.0, 80.0)
    }

    pub fn tab_limit_menu(self: &Rc<Self>, cap: usize, why: &str) {
        let items = vec![
            Item::Head(format!("Tab limit: {cap} tabs")),
            Item::Note(format!("{why}.")),
            Item::Note("Close a tab to open another one.".into()),
            Item::Line,
            act("Turn the tab limit off", |w| {
                w.browser.store.borrow_mut().set("gx_tab_cap", &json!(false));
                w.browser.store.borrow().save();
                w.settings_changed();
            }),
        ];
        let x = f64::from(self.chrome.allocated_width()) / 2.0;
        self.show_menu(items, x, 80.0);
    }

    /// The menus behind the toolbar's buttons: shields, bookmarks, downloads, history, settings.
    pub fn panel_menu(self: &Rc<Self>, name: &str) {
        let mut items = Vec::new();
        match name {
            "arcade" => {
                self.new_tab(Some("aeronix://arcade/".into()));
                return;
            }
            "shields" => {
                items.push(Item::Head("Aeronix Shields are on".into()));
                for line in [
                    "Ad and tracker networks are blocked.",
                    "Dangerous and look-alike addresses are stopped.",
                    "Connections are upgraded to HTTPS.",
                    "Other companies' cookies are blocked.",
                    "Web pages run in a sandbox.",
                ] {
                    items.push(Item::Note(line.into()));
                }
            }
            "bookmarks" => {
                items.push(Item::Head("Bookmarks".into()));
                items.push(act("Bookmark this page  (Ctrl+D)", |w| w.toggle_bookmark()));
                items.push(Item::Line);
                for site in self.browser.store.borrow().bookmarks.iter().take(20) {
                    let address = site.url.clone();
                    items.push(act(short(&site.title), move |w| w.with_current(|t| t.view.load_uri(&address))));
                }
            }
            "downloads" => {
                items.push(Item::Head("Downloads".into()));
                let downloads = self.browser.downloads.borrow();
                if downloads.is_empty() {
                    items.push(Item::Note("Nothing downloaded yet.".into()));
                }
                for d in downloads.iter().take(10) {
                    let name = d.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    let folder = d.path.parent().map(|p| p.to_path_buf()).unwrap_or_default();
                    items.push(act(short(&format!("{name}  ({})", d.state)), move |_| {
                        if let Ok(address) = gtk::glib::filename_to_uri(&folder, None) {
                            let _ = gio::AppInfo::launch_default_for_uri(&address, None::<&gio::AppLaunchContext>);
                        }
                    }));
                }
            }
            "history" => {
                items.push(Item::Head("History".into()));
                let store = self.browser.store.borrow();
                if store.history.is_empty() {
                    items.push(Item::Note("Pages you visit will show up here.".into()));
                }
                for site in store.history.iter().take(15) {
                    let address = site.url.clone();
                    items.push(act(short(&site.title), move |w| w.with_current(|t| t.view.load_uri(&address))));
                }
                items.push(Item::Line);
                items.push(act("Clear history", |w| {
                    w.browser.store.borrow_mut().history.clear();
                    w.browser.store.borrow().save();
                    w.settings_changed();
                }));
            }
            "settings" => {
                let store = self.browser.store.borrow();
                items.push(Item::Head("Search with".into()));
                for (key, title, _) in rules::ENGINES {
                    let mark = if store.s("search") == *key { "●  " } else { "○  " };
                    items.push(act(format!("{mark}{title}"), move |w| {
                        w.browser.store.borrow_mut().set("search", &json!(key));
                        w.browser.store.borrow().save();
                        w.settings_changed();
                    }));
                }
                items.push(Item::Line);
                for (key, title) in [("show_bookmarks_bar", "Bookmarks bar"), ("show_home", "Home button"), ("animations", "Animations")] {
                    let on = store.b(key);
                    items.push(act(format!("{}  {title}", if on { "✓" } else { "✗" }), move |w| {
                        w.browser.store.borrow_mut().set(key, &json!(!on));
                        w.browser.store.borrow().save();
                        w.settings_changed();
                    }));
                }
            }
            _ => return,
        }
        let (x, y) = self.right_side();
        self.show_menu(items, x, y);
    }

    /// Right-click menus and the main menu.
    pub fn context_menu(self: &Rc<Self>, kind: &str, id: u32, url: &str, x: f64, y: f64) {
        let gaming_on = gaming::on(self);
        let items = match kind {
            "appmenu" => vec![
                act("New tab  (Ctrl+T)", |w| {
                    w.new_tab(None);
                }),
                act("New window  (Ctrl+N)", |w| {
                    Window::open(&w.browser, false).new_tab(None);
                }),
                act("New private window  (Ctrl+Shift+N)", |w| {
                    Window::open(&w.browser, true).new_tab(None);
                }),
                Item::Line,
                act(if gaming_on { "Turn off gaming mode  (Ctrl+Shift+G)" } else { "Turn on gaming mode  (Ctrl+Shift+G)" }, |w| w.toggle_gaming()),
                act("Mini games", |w| w.panel_menu("arcade")),
                Item::Line,
                act("History  (Ctrl+H)", |w| w.panel_menu("history")),
                act("Downloads  (Ctrl+J)", |w| w.panel_menu("downloads")),
                act("Bookmarks", |w| w.panel_menu("bookmarks")),
                act("Settings", |w| w.panel_menu("settings")),
                Item::Line,
                act("Zoom in  (Ctrl +)", |w| w.zoom(1)),
                act("Zoom out  (Ctrl -)", |w| w.zoom(-1)),
                Item::Line,
                act("Close window", |w| w.window.close()),
            ],
            "tab" => {
                let Some(tab) = self.tab(id) else { return };
                let address = tab.address();
                vec![
                    act("New tab", |w| {
                        w.new_tab(None);
                    }),
                    act("Duplicate", move |w| {
                        w.new_tab(Some(address.clone()).filter(|a| a.starts_with("http")));
                    }),
                    act(if tab.pinned.get() { "Unpin" } else { "Pin" }, move |w| w.pin(id)),
                    act(if tab.muted.get() { "Unmute" } else { "Mute" }, move |w| {
                        if let Some(t) = w.tab(id) {
                            t.muted.set(!t.muted.get());
                            w.apply_gaming();
                            w.push_state();
                        }
                    }),
                    Item::Line,
                    act("Close", move |w| w.close_tab(id)),
                    act("Close other tabs", move |w| {
                        let others: Vec<u32> = w.tabs.borrow().iter().filter(|t| t.id != id && !t.pinned.get()).map(|t| t.id).collect();
                        for other in others {
                            w.close_tab(other);
                        }
                    }),
                    act("Reopen closed tab", |w| w.reopen_tab()),
                ]
            }
            "bookmark" => {
                let (open, remove) = (url.to_string(), url.to_string());
                vec![
                    act("Open in new tab", move |w| {
                        w.new_tab(Some(open.clone()));
                    }),
                    act("Remove bookmark", move |w| {
                        w.browser.store.borrow_mut().bookmarks.retain(|b| b.url != remove);
                        w.browser.store.borrow().save();
                        w.settings_changed();
                    }),
                ]
            }
            "star" => {
                self.toggle_bookmark();
                return;
            }
            "strip" | "bookmarkbar" => vec![
                act("New tab", |w| {
                    w.new_tab(None);
                }),
                act("Reopen closed tab", |w| w.reopen_tab()),
            ],
            _ => return,
        };
        let (x, y) = if kind == "appmenu" { self.right_side() } else { (x, y) };
        self.show_menu(items, x, y);
    }
}
