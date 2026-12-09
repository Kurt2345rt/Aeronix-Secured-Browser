//! What the browser remembers: settings, bookmarks, the new tab sites, history and notes. The
//! setting names are the Windows browser's, because both use the same screens.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

const HISTORY_MAX: usize = 2000;
pub const NOTES_MAX: usize = 100_000;

fn defaults() -> Map<String, Value> {
    let Value::Object(map) = json!({
        "theme": "graphite", "accent": "#3d7bff", "tab_width": 232, "drawer_width": 372, "default_zoom": 100,
        "animations": true, "show_bookmarks_bar": true, "show_home": true, "show_shields_btn": true,
        "show_bookmarks_btn": true, "show_downloads_btn": true, "tab_style": "rounded", "close_button": "hover",
        "url_display": "full", "search": "google", "custom_search": "", "newtab_sites": "shortcuts", "newtab_clock": true,
        "newtab_stats": false, "newtab_widgets": false, "widgets": "", "newtab_background": "aurora", "newtab_dim": 20,
        "startup": "newtab", "home_page": "", "download_dir": "", "save_history": true, "clear_on_exit": false,
        "block_ads": true, "copy_guard": true, "https_only": true, "block_popups": false, "site_watch": true,
        "memory_saver": false, "hardware_accel": true, "smooth_scroll": true, "disable_webgl": false,
        "gaming_mode": false, "gx_apps": "messenger,whatsapp,discord", "gx_mode": "multitask", "gx_apps_place": "top",
        "gx_icon_size": "medium", "gx_panel": "", "gx_panel_width": 400, "gx_auto_tune": true, "gx_cpu_on": true,
        "gx_cpu": 50, "gx_ram_on": true, "gx_ram": 4096, "gx_net_on": false, "gx_net_down": 5120, "gx_net_up": 0,
        "gx_only_away": false, "gx_auto": false, "gx_mute": false, "gx_tab_cap": true, "gx_keys": false,
        "gx_keys_sound": "soft", "gx_keys_volume": 60, "gx_background": "gx-grid"
    }) else {
        return Map::new();
    };
    map
}

fn is_web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// The text a setting may hold. Free text goes into addresses and paths, never into a screen
/// without being escaped there.
fn allowed_text(key: &str, text: &str) -> bool {
    if text.len() > 600 || text.chars().any(char::is_control) {
        return false;
    }
    match key {
        // It is written into the style sheet, so nothing but a colour will do.
        "accent" => text.len() == 7 && text.starts_with('#') && text[1..].chars().all(|c| c.is_ascii_hexdigit()),
        "home_page" | "custom_search" => text.is_empty() || is_web(text),
        "download_dir" => text.is_empty() || text.starts_with('/'),
        _ => text.chars().all(|c| c.is_ascii_alphanumeric() || "-_,".contains(c)),
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Site {
    pub title: String,
    pub url: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Visit {
    pub title: String,
    pub url: String,
    /// Milliseconds since 1970.
    pub time: u64,
}

fn read_sites(value: Option<&Value>) -> Vec<Site> {
    let Some(list) = value.and_then(Value::as_array) else { return Vec::new() };
    list.iter()
        .filter_map(|v| {
            let url = v.get("url")?.as_str()?;
            is_web(url).then(|| Site { title: v.get("title").and_then(Value::as_str).unwrap_or(url).to_string(), url: url.to_string() })
        })
        .collect()
}

fn read_visits(value: Option<&Value>) -> Vec<Visit> {
    let Some(list) = value.and_then(Value::as_array) else { return Vec::new() };
    list.iter()
        .filter_map(|v| {
            let url = v.get("url")?.as_str()?;
            is_web(url).then(|| Visit {
                title: v.get("title").and_then(Value::as_str).unwrap_or(url).to_string(),
                url: url.to_string(),
                time: v.get("time").and_then(Value::as_u64).unwrap_or(0),
            })
        })
        .collect()
}

fn read_words(value: Option<&Value>) -> Vec<String> {
    value.and_then(Value::as_array).map(|l| l.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

pub fn sites_json(list: &[Site]) -> Value {
    Value::Array(list.iter().map(|s| json!({"title": s.title, "url": s.url})).collect())
}

pub struct Store {
    folder: PathBuf,
    map: Map<String, Value>,
    pub bookmarks: Vec<Site>,
    pub shortcuts: Vec<Site>,
    /// Websites the user added to the gaming sidebar.
    pub sites: Vec<Site>,
    /// Newest first.
    pub history: Vec<Visit>,
    /// Sites where the user turned Shields off.
    pub shields_off: Vec<String>,
    /// The tabs to bring back, for "continue where I left off".
    pub session: Vec<String>,
}

impl Store {
    pub fn load(folder: &Path) -> Store {
        let saved: Value = std::fs::read_to_string(folder.join("settings.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        let mut store = Store {
            folder: folder.to_path_buf(),
            map: defaults(),
            bookmarks: read_sites(saved.get("bookmarks")),
            shortcuts: read_sites(saved.get("shortcuts")),
            sites: read_sites(saved.get("side_sites")),
            history: read_visits(saved.get("history")),
            shields_off: read_words(saved.get("shields_off")),
            session: read_words(saved.get("session")).into_iter().filter(|u| is_web(u)).collect(),
        };
        for key in defaults().keys() {
            if let Some(value) = saved.get(key) {
                store.set(key, value);
            }
        }
        store
    }

    pub fn save(&self) {
        let mut all = self.map.clone();
        all.insert("bookmarks".into(), sites_json(&self.bookmarks));
        all.insert("shortcuts".into(), sites_json(&self.shortcuts));
        all.insert("side_sites".into(), sites_json(&self.sites));
        all.insert("history".into(), self.history.iter().map(|v| json!({"title": v.title, "url": v.url, "time": v.time})).collect());
        all.insert("shields_off".into(), json!(self.shields_off));
        all.insert("session".into(), json!(self.session));
        self.write("settings.json", &Value::Object(all).to_string());
    }

    /// Whole or not at all.
    fn write(&self, name: &str, text: &str) {
        let fresh = self.folder.join(format!("{name}.new"));
        if std::fs::write(&fresh, text).is_ok() {
            let _ = std::fs::rename(&fresh, self.folder.join(name));
        }
    }

    pub fn b(&self, key: &str) -> bool {
        self.map.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    pub fn n(&self, key: &str) -> i64 {
        self.map.get(key).and_then(Value::as_i64).unwrap_or(0)
    }

    pub fn s(&self, key: &str) -> String {
        self.map.get(key).and_then(Value::as_str).unwrap_or("").to_string()
    }

    /// Changes a setting, if there is one of that name and the value is the same kind.
    pub fn set(&mut self, key: &str, value: &Value) -> bool {
        let Some(old) = self.map.get(key) else { return false };
        let new = match (old, value) {
            (Value::Bool(_), Value::Bool(_)) => value.clone(),
            (Value::Number(_), Value::Number(n)) => {
                let (low, high) = match key {
                    "gx_cpu" => (5, 100),
                    "gx_ram" => (512, 1 << 20),
                    "gx_panel_width" => (300, 700),
                    "drawer_width" => (300, 640),
                    "tab_width" => (120, 320),
                    "default_zoom" => (50, 250),
                    "newtab_dim" => (0, 80),
                    _ => (0, 1 << 20),
                };
                json!(n.as_f64().map(|f| f as i64).unwrap_or(low).clamp(low, high))
            }
            (Value::String(_), Value::String(s)) if allowed_text(key, s) => value.clone(),
            _ => return false,
        };
        self.map.insert(key.to_string(), new);
        true
    }

    /// What `rules::address_for` searches with: an engine's name, or your own address.
    pub fn search(&self) -> String {
        let custom = self.s("custom_search");
        if self.s("search") == "custom" && !custom.is_empty() {
            custom
        } else {
            self.s("search")
        }
    }

    /// Every setting back to how it started. Bookmarks, sites and history stay.
    pub fn reset(&mut self) {
        self.map = defaults();
        self.shields_off.clear();
    }

    /// Everything the screens read.
    pub fn json(&self) -> Value {
        let mut all = self.map.clone();
        all.insert("bookmarks".into(), sites_json(&self.bookmarks));
        all.insert("shortcuts".into(), sites_json(&self.shortcuts));
        all.insert("shields_off".into(), json!(self.shields_off));
        all.insert("redirect_block".into(), json!([]));
        all.insert("redirect_allow".into(), json!([]));
        Value::Object(all)
    }

    pub fn shields_on(&self, host: &str) -> bool {
        !self.shields_off.iter().any(|h| h == host)
    }

    pub fn visit(&mut self, title: &str, url: &str, time: u64) {
        if !self.b("save_history") {
            return;
        }
        // Reloading a page is one visit, not many.
        if self.history.first().is_some_and(|v| v.url == url) {
            self.history.remove(0);
        }
        self.history.insert(0, Visit { title: title.to_string(), url: url.to_string(), time });
        self.history.truncate(HISTORY_MAX);
    }

    /// The pages visited last, each once.
    pub fn recent(&self, how_many: usize) -> Vec<Site> {
        let mut seen = std::collections::HashSet::new();
        self.history.iter().filter(|v| seen.insert(v.url.clone())).take(how_many).map(|v| Site { title: v.title.clone(), url: v.url.clone() }).collect()
    }

    /// The history, as the history page reads it.
    pub fn history_json(&self) -> String {
        Value::Array(self.history.iter().map(|v| json!({"u": v.url, "n": v.title, "t": v.time})).collect()).to_string()
    }

    pub fn notes(&self) -> String {
        std::fs::read_to_string(self.folder.join("notes.txt")).unwrap_or_default()
    }

    pub fn set_notes(&self, text: &str) {
        if text.len() <= NOTES_MAX {
            self.write("notes.txt", text);
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }
}

/// The bookmarks in a Chrome, Brave or Edge bookmarks file, folders and all.
pub fn read_chromium_bookmarks(text: &str) -> Vec<Site> {
    fn walk(node: &Value, out: &mut Vec<Site>) {
        if let Some(url) = node.get("url").and_then(Value::as_str).filter(|u| is_web(u)) {
            let title = node.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()).unwrap_or(url);
            out.push(Site { title: title.chars().take(120).collect(), url: url.to_string() });
        }
        for child in node.get("children").and_then(Value::as_array).into_iter().flatten() {
            walk(child, out);
        }
    }
    let mut out = Vec::new();
    let file: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    for root in file.get("roots").and_then(Value::as_object).into_iter().flat_map(|r| r.values()) {
        walk(root, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_settings_of_the_right_kind_change() {
        let mut s = Store::load(Path::new("/nowhere/at/all"));
        assert!(s.set("gx_cpu", &json!(900)));
        assert_eq!(s.n("gx_cpu"), 100);
        assert!(s.set("gx_cpu_on", &json!(false)));
        assert!(!s.set("gx_cpu_on", &json!("yes")));
        assert!(!s.set("made_up", &json!(true)));
        assert!(!s.set("search", &json!("<script>")));
        assert!(s.set("accent", &json!("#ff00aa")));
        assert!(!s.set("accent", &json!("red;}body{")));
        assert!(s.set("home_page", &json!("https://example.com/")));
        assert!(!s.set("home_page", &json!("javascript:alert(1)")));
        assert!(!s.set("download_dir", &json!("relative/folder")));
    }

    #[test]
    fn history_counts_a_reload_once_and_can_be_turned_off() {
        let mut s = Store::load(Path::new("/nowhere/at/all"));
        s.visit("A", "https://a.com/", 1);
        s.visit("A", "https://a.com/", 2);
        s.visit("B", "https://b.com/", 3);
        s.visit("A", "https://a.com/", 4);
        assert_eq!(s.history.len(), 3);
        assert_eq!(s.recent(5).len(), 2);
        s.set("save_history", &json!(false));
        s.visit("C", "https://c.com/", 5);
        assert_eq!(s.history.len(), 3);
    }

    #[test]
    fn reads_bookmarks_from_another_browser() {
        let file = r#"{"roots":{"bar":{"children":[{"name":"A","url":"https://a.com/"},{"children":[{"name":"","url":"http://b.com/"},{"name":"x","url":"javascript:1"}]}]}}}"#;
        let found = read_chromium_bookmarks(file);
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].title, "http://b.com/");
    }
}
