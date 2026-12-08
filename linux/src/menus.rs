//! The menus. They are drawn by the Windows browser's overlay screen, so they look the same; this
//! builds their lines and does what you pick.

use std::rc::Rc;

use gtk::prelude::*;
use serde_json::{json, Value};
use webkit2gtk::{PrintOperation, PrintOperationExt, WebViewExt};

use crate::gaming;
use crate::window::Window;

const APP_MENU_WIDTH: i32 = 292;

pub fn item(act: &str, arg: &str, label: &str, kbd: &str) -> Value {
    json!({"act": act, "arg": arg, "label": label, "kbd": kbd})
}

pub fn item_x(act: &str, arg: &str, label: &str, kbd: &str, danger: bool, disabled: bool) -> Value {
    json!({"act": act, "arg": arg, "label": label, "kbd": kbd, "danger": danger, "disabled": disabled})
}

pub fn sep() -> Value {
    json!({"sep": true})
}

fn row(icon: &str, mut line: Value) -> Value {
    line["icon"] = json!(icon);
    line
}

fn sub(icon: &str, id: &str, label: &str, items: Vec<Value>) -> Value {
    json!({"icon": icon, "id": id, "label": label, "sub": items})
}

fn short(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        text.to_string()
    } else {
        format!("{}…", text.chars().take(max).collect::<String>())
    }
}

impl Window {
    /// The menu behind the three lines; `open` jumps straight to one of its sub menus.
    pub fn app_menu(self: &Rc<Self>, open: &str) {
        let tab = self.current();
        let url = tab.as_ref().map(|t| t.address()).unwrap_or_default();
        let zoom = tab.as_ref().map_or(100.0, |t| (t.view.zoom_level() * 100.0).round());
        let page = url.starts_with("http");
        let closed = self.closed_tabs();

        let mut past = vec![item("history", "", "Show all history", "Ctrl+H"), sep()];
        if closed.is_empty() {
            past.push(json!({"note": "No recently closed tabs."}));
        } else {
            past.push(item("tab-reopen", "", "Reopen last closed tab", "Ctrl+Shift+T"));
            past.extend(closed.iter().rev().take(8).map(|u| item("closed-open", u, &short(u.trim_start_matches("https://").trim_end_matches('/'), 36), "")));
        }
        let (marks, quick) = {
            let store = self.browser.store.borrow();
            let marked = store.bookmarks.iter().any(|b| b.url == url);
            let mut marks = vec![
                item_x("bar-bookmark", "", if marked { "Remove this page" } else { "Bookmark this page" }, "Ctrl+D", false, !page),
                item("bar-toggle", "", if store.b("show_bookmarks_bar") { "Hide bookmarks bar" } else { "Show bookmarks bar" }, ""),
                item("bar-manage", "", "Manage bookmarks", ""),
                item("settings", "bookmarks", "Import bookmarks…", ""),
            ];
            if !store.bookmarks.is_empty() {
                marks.push(sep());
                marks.extend(store.bookmarks.iter().take(10).map(|b| item("bm-open", &b.url, &short(&b.title, 34), "")));
            }
            (marks, store.shortcuts.iter().any(|s| s.url == url))
        };
        let share = vec![
            item_x("copy-link", &url, "Copy link", "", false, !page),
            item_x("print", "", "Save page as PDF…", "", false, !page),
            item_x("screenshot", "", "Save a screenshot", "", false, tab.is_none()),
            item_x("star-quick", "", if quick { "Remove from new tab page" } else { "Add to new tab page" }, "", false, !page),
        ];
        let help = vec![item("settings", "shortcuts", "Keyboard shortcuts", ""), item("settings", "about", "About Aeronix Browser", "")];
        let clear = vec![
            json!({"note": "Deletes history, cookies, cache and site storage. You will be signed out of websites. Bookmarks stay."}),
            item_x("clear-data", "", "Delete now", "", true, false),
        ];

        let items = vec![
            row("tab", item("tab-new", "", "New tab", "Ctrl+T")),
            row("window", item("win-new", "", "New window", "Ctrl+N")),
            row("maskwin", item("win-private", "", "New private window", "Ctrl+Shift+N")),
            sep(),
            row("shield", item("shields", "", "Aeronix Shields", "")),
            row("game", item("gaming", "", if gaming::on(self) { "Turn off gaming mode" } else { "Turn on gaming mode" }, "Ctrl+Shift+G")),
            sep(),
            row("key", item("settings", "privacy", "Privacy and security", "")),
            sub("history", "history", "History", past),
            sub("bookmark", "bookmarks", "Bookmarks", marks),
            row("download", item("downloads", "", "Downloads", "Ctrl+J")),
            sub("trash", "clear", "Delete browsing data…", clear),
            sep(),
            json!({"zoom": zoom}),
            sep(),
            row("print", item_x("print", "", "Print…", "Ctrl+P", false, tab.is_none())),
            row("find", item("find", "", "Find on page", "Ctrl+F")),
            row("game", item("arcade", "", "Mini games", "")),
            sub("share", "share", "Save and share", share),
            sep(),
            sub("help", "help", "Help", help),
            row("gear", item("settings", "", "Settings", "Ctrl+,")),
            row("exit", item("win-close", "", "Close window", "")),
        ];

        let height: i32 = items.iter().map(|i| if i.get("sep").is_some() { 9 } else if i.get("zoom").is_some() { 36 } else { 30 }).sum();
        let (wide, high) = (self.layers.allocated_width(), self.layers.allocated_height());
        let y = if self.is_full() { 8 } else { self.chrome.allocated_height() - 4 };
        let script = format!("showMenu({}, {})", Value::Array(items), json!(open));
        self.show_popup(crate::panels::Popup::Menu, wide - APP_MENU_WIDTH - 6, y, APP_MENU_WIDTH, (height + 14).min(high - y - 4), script);
    }

    pub fn tab_menu(self: &Rc<Self>, id: u32, x: f64, y: f64) {
        let Some(tab) = self.tab(id) else { return };
        let ids = id.to_string();
        let address = tab.address();
        let web = address.starts_with("http");
        let quick = self.browser.store.borrow().shortcuts.iter().any(|s| s.url == address);
        let mut items = vec![
            item("tab-new", "", "New tab", "Ctrl+T"),
            item("tab-reload", &ids, "Reload", "F5"),
            item("tab-dup", &ids, "Duplicate tab", ""),
            item_x("tab-window", &ids, "Move to new window", "", false, self.tabs.borrow().len() < 2 || !web),
            item_x("tab-private", &ids, "Open in private window", "", false, !web || self.private),
            item_x("tab-quick", &ids, if quick { "Remove from new tab page" } else { "Add to new tab page" }, "", false, !web),
            sep(),
            item("tab-pin", &ids, if tab.pinned.get() { "Unpin tab" } else { "Pin tab" }, ""),
            item("tab-mute", &ids, if tab.muted.get() { "Unmute site" } else { "Mute site" }, ""),
            sep(),
        ];
        items.extend(self.group_items(&tab));
        items.extend([
            sep(),
            item("tab-close", &ids, "Close tab", "Ctrl+W"),
            item("tab-closeothers", &ids, "Close other tabs", ""),
            item("tab-closeright", &ids, "Close tabs to the right", ""),
            sep(),
            item_x("tab-reopen", "", "Reopen closed tab", "Ctrl+Shift+T", false, self.closed_tabs().is_empty()),
        ]);
        self.show_menu(items, x, y);
    }

    pub fn bookmark_menu(self: &Rc<Self>, url: &str, x: f64, y: f64) {
        let (quick, bar) = {
            let store = self.browser.store.borrow();
            (store.shortcuts.iter().any(|s| s.url == url), store.b("show_bookmarks_bar"))
        };
        let items = vec![
            item("bm-open", url, "Open", ""),
            item("bm-newtab", url, "Open in new tab", ""),
            item("bm-private", url, "Open in new private window", ""),
            sep(),
            item("bm-edit", url, "Edit bookmark...", ""),
            item("copy-link", url, "Copy link address", ""),
            item("bm-quick", url, if quick { "Remove from new tab page" } else { "Add to new tab page" }, ""),
            sep(),
            item_x("bm-remove", url, "Remove bookmark", "", true, false),
            sep(),
            item("bar-toggle", "", if bar { "Hide bookmarks bar" } else { "Show bookmarks bar" }, ""),
        ];
        self.show_menu(items, x, y);
    }

    pub fn bar_menu(self: &Rc<Self>, x: f64, y: f64) {
        let url = self.current().map(|t| t.address()).unwrap_or_default();
        let (marked, bar) = {
            let store = self.browser.store.borrow();
            (store.bookmarks.iter().any(|b| b.url == url), store.b("show_bookmarks_bar"))
        };
        let items = vec![
            item_x("bar-bookmark", "", if marked { "Remove this page from bookmarks" } else { "Bookmark this page" }, "Ctrl+D", false, !url.starts_with("http")),
            item("bar-manage", "", "Manage bookmarks", ""),
            sep(),
            item("bar-toggle", "", if bar { "Hide bookmarks bar" } else { "Show bookmarks bar" }, ""),
        ];
        self.show_menu(items, x, y);
    }

    pub fn strip_menu(self: &Rc<Self>, x: f64, y: f64) {
        let items = vec![
            item("tab-new", "", "New tab", "Ctrl+T"),
            item("win-private", "", "New private window", "Ctrl+Shift+N"),
            sep(),
            item_x("tab-reopen", "", "Reopen closed tab", "Ctrl+Shift+T", false, self.closed_tabs().is_empty()),
        ];
        self.show_menu(items, x, y);
    }

    pub fn tab_limit_menu(self: &Rc<Self>, cap: usize, why: &str) {
        let items = vec![
            json!({"head": format!("Tab limit: {cap} tabs")}),
            json!({"note": format!("{why}.")}),
            json!({"note": "Close a tab to open another one."}),
            sep(),
            item("gx-nocap", "", "Turn the tab limit off", ""),
        ];
        let x = f64::from(self.layers.allocated_width()) / 2.0 - 122.0;
        self.show_menu(items, x, f64::from(self.chrome.allocated_height()));
    }

    /// Does what was picked in one of the menus.
    pub fn menu_action(self: &Rc<Self>, act: &str, arg: &str) {
        if act.starts_with("grp-") {
            self.group_action(act, arg);
            return;
        }
        if act.starts_with("gx-") {
            self.side_menu_action(act, arg);
            return;
        }
        let id = arg.parse::<u32>().unwrap_or(0);
        let address_of = |id: u32| self.tab(id).map(|t| t.address()).filter(|a| a.starts_with("http"));
        match act {
            "tab-new" => {
                self.new_tab(None);
            }
            "win-new" => {
                Window::open(&self.browser, false).new_tab(None);
            }
            "win-private" => {
                Window::open(&self.browser, true).new_tab(None);
            }
            "win-close" => self.window.close(),
            "tab-reload" => {
                if let Some(tab) = self.tab(id) {
                    tab.view.reload();
                }
            }
            "tab-dup" => {
                self.new_tab(address_of(id));
            }
            "tab-window" => self.move_to_window(id),
            "tab-private" => {
                if let Some(url) = address_of(id) {
                    Window::open(&self.browser, true).new_tab(Some(url));
                }
            }
            "tab-pin" => self.pin(id),
            "tab-mute" => self.toggle_mute(id),
            "tab-close" => self.close_tab(id),
            "tab-closeothers" => self.close_many(id, false),
            "tab-closeright" => self.close_many(id, true),
            "tab-reopen" => self.reopen_tab(),
            "bm-open" => self.with_current(|t| t.view.load_uri(arg)),
            "closed-open" | "bm-newtab" => {
                self.new_tab(Some(arg.to_string()));
            }
            "bm-private" => {
                Window::open(&self.browser, true).new_tab(Some(arg.to_string()));
            }
            "bm-remove" => self.remove_bookmark(arg),
            "bm-edit" => {
                let found = self.browser.store.borrow().bookmarks.iter().find(|b| b.url == arg).map(|b| json!({"title": b.title, "url": b.url}));
                if let Some(data) = found {
                    self.show_prompt(data, 210);
                }
            }
            "copy-link" => crate::panels::copy_text(arg),
            "bm-quick" => {
                let title = self.browser.store.borrow().bookmarks.iter().find(|b| b.url == arg).map(|b| b.title.clone()).unwrap_or_default();
                self.toggle_shortcut(arg, &title);
            }
            "tab-quick" | "star-quick" | "star-both" => {
                let wanted = if act == "tab-quick" { id } else { self.active.get() };
                if let Some(tab) = self.tab(wanted) {
                    let (url, title) = (tab.address(), tab.title());
                    if act == "star-both" && !self.browser.store.borrow().bookmarks.iter().any(|b| b.url == url) {
                        self.toggle_bookmark();
                    }
                    self.toggle_shortcut(&url, &title);
                }
            }
            "bar-toggle" => {
                let on = !self.browser.store.borrow().b("show_bookmarks_bar");
                self.change_setting("show_bookmarks_bar", &json!(on));
            }
            "bar-bookmark" => self.toggle_bookmark(),
            "bar-manage" => self.show_drawer("bookmarks"),
            "shields" => self.show_drawer("shields"),
            "downloads" => self.show_drawer("downloads"),
            "settings" => self.open_settings(arg),
            "history" => self.open_history(),
            "arcade" => {
                self.new_tab(Some("aeronix://arcade/".into()));
            }
            "gaming" => self.toggle_gaming(),
            "clear-data" => self.clear_data(),
            "print" => self.print(),
            "find" => self.open_find(),
            "screenshot" => self.screenshot(),
            "fullscreen" => self.toggle_fullscreen(),
            _ => {}
        }
    }

    pub fn print(&self) {
        if let Some(tab) = self.current() {
            PrintOperation::new(&tab.view).run_dialog(Some(&self.window));
        }
    }

    /// The right-click menu of the address bar's star.
    pub fn star_menu(self: &Rc<Self>, x: f64, y: f64) {
        let url = self.current().map(|t| t.address()).unwrap_or_default();
        if !url.starts_with("http") {
            return;
        }
        let (marked, quick) = {
            let store = self.browser.store.borrow();
            (store.bookmarks.iter().any(|b| b.url == url), store.shortcuts.iter().any(|s| s.url == url))
        };
        let mut items = vec![
            item("bar-bookmark", "", if marked { "Remove from bookmarks" } else { "Add to bookmarks" }, "Ctrl+D"),
            item("star-quick", "", if quick { "Remove from new tab page" } else { "Add to new tab page" }, ""),
        ];
        if !marked && !quick {
            items.push(item("star-both", "", "Add to both", ""));
        }
        items.extend([sep(), item("bar-manage", "", "Manage bookmarks", "")]);
        self.show_menu(items, x, y);
    }
}
