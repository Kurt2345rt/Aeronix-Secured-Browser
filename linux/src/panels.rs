//! What floats over the window, as on Windows: the slide-out side panel, and the one overlay that
//! draws menus, the address list, "find on page", the edit boxes and the gaming animation.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use serde_json::{json, Value};
use webkit2gtk::{FindControllerExt, FindOptions, WebViewExt};

use crate::window::{run_script, Window};
use crate::{rules, store::Site, suggest};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Popup {
    #[default]
    None,
    Menu,
    Suggest,
    Find,
    Prompt,
    Splash,
}

const MENU_WIDTH: i32 = 244;
const DRAWERS: &[&str] = &["shields", "downloads", "bookmarks", "settings"];

impl Window {
    // ------------------------------------------------------------------ the overlay

    fn window_size(&self) -> (i32, i32) {
        (self.layers.allocated_width().max(1), self.layers.allocated_height().max(1))
    }

    /// Shows the overlay over one part of the window and tells it what to draw.
    pub fn show_popup(&self, kind: Popup, x: i32, y: i32, width: i32, height: i32, script: String) {
        let (wide, high) = self.window_size();
        let (width, height) = (width.min(wide), height.min(high));
        let x = x.min(wide - width - 4).max(0);
        let y = y.min(high - height - 4).max(0);
        self.popup_kind.set(kind);
        self.popup_place.set((x, y, width, height));
        // The address list must leave the keyboard in the address bar.
        self.popup.set_can_focus(!matches!(kind, Popup::Suggest | Popup::Splash));
        self.popup.show();
        self.layers.queue_resize();
        if self.popup_ready.get() {
            run_script(&self.popup, &script);
        } else {
            *self.popup_waiting.borrow_mut() = Some(script);
        }
        if matches!(kind, Popup::Menu | Popup::Find | Popup::Prompt) {
            self.popup.grab_focus();
        }
    }

    pub fn close_popup(&self) {
        let was = self.popup_kind.replace(Popup::None);
        if was == Popup::None {
            return;
        }
        self.suggestions.borrow_mut().clear();
        self.popup.hide();
        run_script(&self.popup, "window.reset && reset()");
        if was == Popup::Suggest {
            run_script(&self.chrome, "window.suggestOpen && suggestOpen(false)");
        }
        if was == Popup::Find {
            if let Some(finder) = self.current().and_then(|t| t.view.find_controller()) {
                finder.search_finish();
            }
        }
    }

    /// A click somewhere else closes a menu, but leaves "find on page" and an edit box.
    pub fn dismiss_menu(&self) {
        if matches!(self.popup_kind.get(), Popup::Menu | Popup::Suggest) {
            self.close_popup();
        }
    }

    pub fn show_menu(&self, items: Vec<Value>, x: f64, y: f64) {
        let rows: usize = items
            .iter()
            .map(|i| {
                // A long note wraps onto more lines.
                let note = i.get("note").and_then(Value::as_str).map(|n| (10 + 17 * n.len().div_ceil(34)).max(32));
                if i.get("sep").is_some() {
                    9
                } else if i.get("head").is_some() {
                    26
                } else {
                    note.unwrap_or(32)
                }
            })
            .sum();
        let script = format!("showMenu({})", Value::Array(items));
        self.show_popup(Popup::Menu, x as i32, y as i32, MENU_WIDTH, rows as i32 + 14, script);
    }

    /// A sub menu opened, so the menu grows or shrinks to fit.
    fn resize_menu(&self, wanted: i32) {
        if self.popup_kind.get() != Popup::Menu || wanted <= 0 {
            return;
        }
        let (x, y, width, _) = self.popup_place.get();
        let (_, high) = self.window_size();
        let y = y.min(high - wanted - 4).max(0);
        self.popup_place.set((x, y, width, wanted.min(high - y - 4)));
        self.layers.queue_resize();
    }

    /// The box that edits a bookmark or names a tab group.
    pub fn show_prompt(&self, data: Value, height: i32) {
        let (wide, _) = self.window_size();
        let top = self.chrome.allocated_height() + 12;
        self.show_popup(Popup::Prompt, wide / 2 - 190, top, 380, height, format!("showPrompt({data})"));
    }

    pub fn open_find(&self) {
        let (wide, _) = self.window_size();
        let top = self.chrome.allocated_height() + 8;
        let drawer = self.drawer_gap.allocated_width().max(0);
        self.show_popup(Popup::Find, wide - drawer - 414, top, 392, 52, "showFind()".into());
    }

    fn find(&self, text: &str, back: bool, fresh: bool, case: bool) {
        let Some(finder) = self.current().and_then(|t| t.view.find_controller()) else { return };
        if text.is_empty() {
            finder.search_finish();
            return;
        }
        let mut options = FindOptions::WRAP_AROUND;
        if !case {
            options |= FindOptions::CASE_INSENSITIVE;
        }
        if fresh {
            finder.count_matches(text, options.bits(), 1000);
            finder.search(text, options.bits(), 1000);
        } else if back {
            finder.search_previous();
        } else {
            finder.search_next();
        }
    }

    /// Messages from the overlay.
    pub fn popup_message(self: &Rc<Self>, command: &str, message: &Value) {
        let text = |key: &str| message.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        let flag = |key: &str| message.get(key) == Some(&json!(true));
        match command {
            "ready" => {
                self.popup_ready.set(true);
                let waiting = self.popup_waiting.borrow_mut().take();
                if let Some(script) = waiting {
                    run_script(&self.popup, &script);
                }
            }
            "close" => {
                self.close_popup();
                self.with_current(|t| t.view.grab_focus());
            }
            "menu" => {
                self.close_popup();
                self.menu_action(&text("act"), &text("arg"));
            }
            "menu-size" => self.resize_menu(message.get("h").and_then(Value::as_i64).unwrap_or(0) as i32),
            "menu-zoom" => {
                let delta = message.get("delta").and_then(Value::as_f64).unwrap_or(0.0);
                self.zoom(if delta > 0.0 { 1 } else if delta < 0.0 { -1 } else { 0 });
                let zoom = self.current().map_or(100.0, |t| (t.view.zoom_level() * 100.0).round());
                run_script(&self.popup, &format!("window.setZoom && setZoom({zoom})"));
            }
            "find" => self.find(&text("text"), flag("back"), flag("fresh"), flag("case")),
            "suggest-pick" => {
                let at = message.get("i").and_then(Value::as_u64).unwrap_or(u64::MAX) as usize;
                let url = self.suggestions.borrow().get(at).map(|r| r.url.clone());
                self.close_popup();
                if let Some(url) = url {
                    if flag("newtab") {
                        self.new_tab(Some(url));
                    } else {
                        self.with_current(|t| {
                            t.view.load_uri(&url);
                            t.view.grab_focus();
                        });
                    }
                }
            }
            "prompt-ok" => {
                let (old, title, url) = (text("orig"), text("title"), text("url"));
                self.close_popup();
                if let Some(group) = old.strip_prefix("group:") {
                    self.rename_group(group.parse().unwrap_or(0), &title);
                } else {
                    let address = rules::address_for(&url, "google");
                    {
                        let mut store = self.browser.store.borrow_mut();
                        if let Some(site) = store.bookmarks.iter_mut().find(|b| b.url == old) {
                            let title: String = title.trim().chars().take(120).collect();
                            *site = Site { title: if title.is_empty() { rules::host_of(&address) } else { title }, url: address };
                        }
                        store.save();
                    }
                    self.settings_changed();
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------------ the address list

    /// `text` has been typed in the address bar, whose box is at (x, y) and `width` wide.
    pub fn suggest(&self, typed: &str, x: f64, y: f64, width: f64) {
        let rows = {
            let store = self.browser.store.borrow();
            let engine = if store.s("search") == "custom" { "your search" } else { rules::engine(&store.s("search")).1 };
            suggest::rows(typed, &store.search(), engine, &store.history, &store.bookmarks)
        };
        if rows.is_empty() {
            if self.popup_kind.get() == Popup::Suggest {
                self.close_popup();
            }
            return;
        }
        let head = if typed.trim().is_empty() { "Recently visited" } else { "" };
        let height = rows.len() as i32 * 34 + if head.is_empty() { 0 } else { 26 } + 10;
        let data: Vec<Value> = rows.iter().map(|r| json!({"kind": r.kind, "title": r.title, "show": r.show})).collect();
        let picked = if typed.trim().is_empty() { -1 } else { 0 };
        self.picked.set(picked);
        let script = format!("showSuggest({})", json!({"head": head, "rows": data, "picked": picked}));
        self.show_popup(Popup::Suggest, x as i32, y as i32, width.max(320.0) as i32, height, script);
        *self.suggestions.borrow_mut() = rows;
        run_script(&self.chrome, "window.suggestOpen && suggestOpen(true)");
    }

    /// The arrow keys move through the list; the box shows what Enter would open.
    pub fn suggest_move(&self, by: i32) {
        let (next, fill) = {
            let rows = self.suggestions.borrow();
            if rows.is_empty() {
                return;
            }
            let next = (self.picked.get() + by).rem_euclid(rows.len() as i32);
            (next, rows[next as usize].show.clone())
        };
        self.picked.set(next);
        run_script(&self.popup, &format!("window.suggestPick && suggestPick({next})"));
        run_script(&self.chrome, &format!("window.suggestFill && suggestFill({})", json!(fill)));
    }

    // ------------------------------------------------------------------ the side panel

    pub fn drawer_name(&self) -> Option<String> {
        self.drawer_open.borrow().clone()
    }

    /// Opens a panel on the right, or closes it when it is the one already open.
    pub fn set_drawer(self: &Rc<Self>, name: Option<&str>) {
        self.close_popup();
        let was = self.drawer_name();
        let now = name.filter(|n| DRAWERS.contains(n) && was.as_deref() != Some(n)).map(str::to_string);
        *self.drawer_open.borrow_mut() = now.clone();
        if was.is_some() != now.is_some() {
            self.slide_drawer(if now.is_some() { 1.0 } else { 0.0 });
        }
        self.forget_state();
        self.push_state();
    }

    /// Opens a panel and leaves it open if it already was.
    pub fn show_drawer(self: &Rc<Self>, name: &str) {
        if self.drawer_name().as_deref() != Some(name) {
            self.set_drawer(Some(name));
        }
    }

    fn slide_drawer(self: &Rc<Self>, to: f64) {
        let from = self.drawer_shown.get();
        let turn = self.slide.get() + 1;
        self.slide.set(turn);
        if !self.browser.store.borrow().b("animations") {
            self.drawer_shown.set(to);
            self.layout_drawer();
            return;
        }
        let (weak, start) = (Rc::downgrade(self), Instant::now());
        glib::timeout_add_local(Duration::from_millis(16), move || {
            let Some(window) = weak.upgrade().filter(|w| w.slide.get() == turn) else { return glib::ControlFlow::Break };
            let part = (start.elapsed().as_secs_f64() / if to > from { 0.30 } else { 0.22 }).min(1.0);
            let eased = 1.0 - (1.0 - part).powi(4);
            window.drawer_shown.set(from + (to - from) * eased);
            window.layout_drawer();
            if part >= 1.0 {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    /// How wide the panel is when it is fully out.
    fn drawer_width(&self) -> i32 {
        let wanted = self.browser.store.borrow().n("drawer_width") as i32;
        let (wide, _) = self.window_size();
        wanted.min(wide * 4 / 5).max(260)
    }

    pub fn layout_drawer(&self) {
        let shown = if self.is_full() { 0.0 } else { self.drawer_shown.get() };
        let full = self.drawer_width();
        let part = (f64::from(full) * shown).round() as i32;
        self.drawer_place.set((part, full));
        self.drawer_gap.set_size_request(part, -1);
        self.drawer.set_visible(part > 0);
        self.middle.queue_resize();
    }

    /// Messages from the side panel.
    pub fn drawer_message(self: &Rc<Self>, command: &str, message: &Value) {
        let text = |key: &str| message.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        let flag = || message.get("value") == Some(&json!(true));
        match command {
            "ready" => {
                self.forget_state();
                self.push_state();
            }
            "press" => self.dismiss_menu(),
            "close" => self.set_drawer(None),
            "set" => self.change_setting(&text("key"), message.get("value").unwrap_or(&Value::Null)),
            "engine" => self.change_setting("search", &json!(text("engine"))),
            "site-shields" => self.set_site_shields(flag()),
            "openurl" => {
                let url = text("url");
                if url.starts_with("http") {
                    self.with_current(|t| t.view.load_uri(&url));
                }
            }
            "remove-bookmark" => self.remove_bookmark(&text("url")),
            "ctx" => {
                let (x, y) = (message.get("x").and_then(Value::as_f64).unwrap_or(0.0), message.get("y").and_then(Value::as_f64).unwrap_or(0.0));
                let left = f64::from(self.window_size().0 - self.drawer_width());
                self.bookmark_menu(&text("url"), left + x, f64::from(self.chrome.allocated_height()) + y);
            }
            "drawer-width" => {
                let wide = message.get("w").and_then(Value::as_i64).unwrap_or(372);
                self.browser.store.borrow_mut().set("drawer_width", &json!(wide));
                self.layout_drawer();
            }
            "drawer-width-done" => self.browser.store.borrow().save(),
            // Only files on the download list can be opened or removed from here.
            "open-file" | "show-file" | "delete-file" => self.file_action(command, &text("path")),
            "clear-downloads" => {
                self.browser.downloads.borrow_mut().retain(|d| d.state == "downloading");
                self.push_state();
            }
            "clear-data" => {
                self.clear_data();
                run_script(&self.drawer, "window.toast && toast('Browsing data cleared')");
            }
            _ => {}
        }
    }

    fn file_action(self: &Rc<Self>, command: &str, path: &str) {
        let found = self.browser.downloads.borrow().iter().find(|d| d.path.to_string_lossy() == path).map(|d| d.path.clone());
        let Some(file) = found else { return };
        if command == "delete-file" {
            let _ = std::fs::remove_file(&file);
            self.browser.downloads.borrow_mut().retain(|d| d.path != file);
            self.push_state();
            return;
        }
        let target = if command == "show-file" { file.parent().map(|p| p.to_path_buf()).unwrap_or(file) } else { file };
        if let Ok(address) = glib::filename_to_uri(&target, None) {
            let _ = gio::AppInfo::launch_default_for_uri(&address, None::<&gio::AppLaunchContext>);
        }
    }

}

pub fn copy_text(text: &str) {
    gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD).set_text(text);
}
