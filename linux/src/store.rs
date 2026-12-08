//! What the browser remembers: settings, bookmarks, the new tab sites, history and notes. The
//! setting names are the Windows browser's, because both use the same screens.

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

const HISTORY_MAX: usize = 300;
pub const NOTES_MAX: usize = 100_000;

fn defaults() -> Map<String, Value> {
    let Value::Object(map) = json!({
        "animations": true, "show_bookmarks_bar": true, "show_home": true, "show_shields_btn": true,
        "show_bookmarks_btn": true, "show_downloads_btn": true, "tab_style": "rounded", "close_button": "hover",
        "url_display": "full", "search": "google", "newtab_sites": "shortcuts", "newtab_clock": true,
        "newtab_stats": false, "newtab_widgets": false, "widgets": "", "newtab_background": "aurora", "newtab_dim": 20,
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

#[derive(Clone, PartialEq, Debug)]
pub struct Site {
    pub title: String,
    pub url: String,
}

fn read_sites(value: Option<&Value>) -> Vec<Site> {
    let Some(list) = value.and_then(Value::as_array) else { return Vec::new() };
    list.iter()
        .filter_map(|v| {
            let url = v.get("url")?.as_str()?;
            let web = url.starts_with("https://") || url.starts_with("http://");
            web.then(|| Site { title: v.get("title").and_then(Value::as_str).unwrap_or(url).to_string(), url: url.to_string() })
        })
        .collect()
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
    pub history: Vec<Site>,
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
            history: read_sites(saved.get("history")),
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
        all.insert("history".into(), sites_json(&self.history));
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
                    "newtab_dim" => (0, 80),
                    _ => (0, 1 << 20),
                };
                json!(n.as_f64().map(|f| f as i64).unwrap_or(low).clamp(low, high))
            }
            (Value::String(_), Value::String(s)) if s.len() <= 300 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_,".contains(c)) => value.clone(),
            _ => return false,
        };
        self.map.insert(key.to_string(), new);
        true
    }

    /// Everything the screens read.
    pub fn json(&self) -> Value {
        let mut all = self.map.clone();
        all.insert("bookmarks".into(), sites_json(&self.bookmarks));
        all.insert("shortcuts".into(), sites_json(&self.shortcuts));
        Value::Object(all)
    }

    pub fn visit(&mut self, title: &str, url: &str) {
        self.history.retain(|s| s.url != url);
        self.history.insert(0, Site { title: title.to_string(), url: url.to_string() });
        self.history.truncate(HISTORY_MAX);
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
    }
}
