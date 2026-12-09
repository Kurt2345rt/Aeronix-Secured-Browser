//! Moves what was saved under the browser's earlier name, so an upgrade keeps your bookmarks and
//! sign-ins. Delete this file once nobody upgrades from that name.

use std::path::Path;

pub fn move_data(share: &Path) {
    let (from, to) = (share.join("aeronix-browser"), share.join("thoren-browser"));
    if to.exists() || !from.is_dir() || std::fs::rename(&from, &to).is_err() {
        return;
    }
    // Open tabs on the browser's own pages, and the theme that carried the name.
    for file in std::fs::read_dir(&to).into_iter().flatten().flatten().map(|e| e.path()) {
        if file.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&file) else { continue };
        let new = text.replace("aeronix://", "thoren://").replace("\"theme\":\"aeronix\"", "\"theme\":\"thoren\"");
        if new != text {
            let _ = std::fs::write(&file, new);
        }
    }
}
