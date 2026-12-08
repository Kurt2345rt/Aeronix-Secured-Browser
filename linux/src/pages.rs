//! Aeronix's own screens, served from aeronix://. They are the Windows browser's files, so both
//! versions look the same; what Linux cannot do yet is hidden here, and words about Windows are
//! changed. Nothing comes from the internet.

use gtk::{gio, glib};
use webkit2gtk::{URISchemeRequest, URISchemeRequestExt, WebViewExt};

use crate::{theme, Browser};

const CHROME: &str = include_str!("../../crates/aeronix-browser/ui/chrome.html");
const DRAWER: &str = include_str!("../../crates/aeronix-browser/ui/drawer.html");
const GAMING: &str = include_str!("../../crates/aeronix-browser/ui/gaming.html");
const NEWTAB: &str = include_str!("../../crates/aeronix-browser/ui/newtab.html");
const OVERLAY: &str = include_str!("../../crates/aeronix-browser/ui/overlay.html");
const SETTINGS: &str = include_str!("../../crates/aeronix-browser/ui/settings.html");
const HISTORY: &str = include_str!("../../crates/aeronix-browser/ui/history.html");
const WARNING: &str = include_str!("../../crates/aeronix-browser/ui/warning.html");
const INSECURE: &str = include_str!("../../crates/aeronix-browser/ui/insecure.html");
const ARCADE: &str = include_str!("../../crates/aeronix-browser/ui/arcade.html");
const COMMON_CSS: &str = include_str!("../../crates/aeronix-browser/ui/common.css");
const WIDGETS_JS: &str = include_str!("../../crates/aeronix-browser/ui/widgets.js");
const WIDGETS_CSS: &str = include_str!("../../crates/aeronix-browser/ui/widgets.css");
pub const LOGO: &[u8] = include_bytes!("../../assets/logo.png");

const CHARSET: &str = "<meta charset=\"utf-8\">";
const CSP: &str = "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' https: data:; connect-src 'self'";
/// The screens post messages as they do on Windows; a script of ours in a separate, private part
/// of the page passes them on (see `window::bridge`), and only on aeronix:// pages.
const BRIDGE: &str = "<script>window.ipc={postMessage:(m)=>dispatchEvent(new CustomEvent('aeronix-ipc',{detail:m}))}</script>";

const NEWTAB_LINUX: &str = "<style>#widgets,[data-tg=newtab_widgets],.tg.sub,[data-tg=newtab_stats]{display:none!important}</style>";
const OVERLAY_LINUX: &str = "<style>html,body{background:transparent}</style>";
const GAMING_LINUX: &str = "<style>
#c-net,#keys,[data-cmd=popout],#mode,.opt:has(input[data-k=gx_auto]),#control h3~h3,#control h3~h3+.list,#keysounds,#keysounds+.set,#trysound{display:none!important}
</style><script>
const shared = window.__gx;
window.__gx = (d) => {
  shared(d);
  for (const line of document.querySelectorAll('#tablist small')) if (line.textContent.startsWith('Measuring')) line.textContent = 'Awake';
  if (!d.canCap) { document.getElementById('warn').textContent = 'This Linux setup does not allow a CPU limit. The other limiters work.'; }
};
</script>";
/// Counting what was blocked, and the redirect and pop-up guards, are not on Linux yet.
const DRAWER_LINUX: &str = "<style>
.big,.big+.sub,.stat,.card:has(#redirSw),
.row:has([data-set=popup_guard]),.row:has([data-set=redirect_guard]),.row:has([data-set=overlay_guard]),
.row:has([data-set=fingerprint]),.row:has([data-set=save_passwords]){display:none!important}
</style>";
const SETTINGS_LINUX: &str = "<style>
.stat:nth-child(1),.stat:nth-child(3),
.row:has([data-sw=popup_guard]),.row:has([data-sw=redirect_guard]),.row:has([data-sw=overlay_guard]),
.row:has([data-sw=fingerprint]),.row:has([data-sw=update_lists]),.row:has([data-sw=send_gpc]),.row:has([data-sw=send_dnt]),
.row:has([data-sw=webrtc_protect]),.row:has([data-sw=save_passwords]),.row:has([data-sw=block_camera]),
.row:has([data-sw=block_location]),.row:has([data-sw=block_notifications]),.row:has([data-sw=force_dark_sites]),
.row:has([data-sw=autoplay_block]),.row:has([data-sw=gx_keys]),.row:has([data-seg=gx_keys_sound]),.row:has([data-seg=gx_mode]),
h2:has(+.card [data-rmredir]),h2:has(+.card [data-kw*=redirect]),.card:has([data-kw*=redirect]),
h2:has(+.card [data-sw=gx_keys]),.card:has([data-sw=gx_keys]){display:none!important}
</style>";

/// (screen, words on Windows, words on Linux). The test below fails if a screen no longer has them.
const WORDS: &[(&str, &str, &str)] = &[
    ("drawer", "link-tracking pings are off and Microsoft SmartScreen checks downloads.", "and link tracking is removed."),
    ("drawer", "Every file you download is checked by Aeronix and Microsoft SmartScreen.", "Files are saved to your Downloads folder."),
    ("drawer", "'Checked and ready'", "'Saved'"),
    ("drawer", "A blocked file is renamed so it cannot be run by accident.", "Be careful with programs from sites you do not know."),
    ("drawer", "Pages are drawn by the Microsoft Edge WebView2 engine (Chromium), which Windows keeps updated with the latest security fixes.", "Pages are drawn by WebKitGTK, which your Linux updates keep current."),
    ("drawer", "Cookies, cache, site storage and saved logins for all sites", "Cookies, cache and site storage for all sites"),
    ("settings", "Your private browser, built into Aeronix Antivirus.", "Your private browser."),
    ("settings", "Part of Aeronix Antivirus.", "The Linux version is open source (GPL 3.0)."),
    ("settings", "Files are checked by Microsoft SmartScreen and Aeronix real-time protection.", "Where downloaded files are saved."),
    ("settings", "'Your Windows Downloads folder'", "'Your Downloads folder'"),
    ("settings", "C:\\\\Users\\\\you\\\\Downloads", "/home/you/Downloads"),
    ("settings", "A JPG, PNG, WebP, GIF or BMP from this PC", "A JPG, PNG or WebP from this computer"),
    ("settings", " rules (EasyList, EasyPrivacy and our own), hidden ad boxes and skipped YouTube ads", " ad and tracker networks"),
    ("settings", "History, cookies, cache, site storage and saved logins for all sites", "History, cookies, cache and site storage for all sites"),
    ("settings", "<p>Chromium engine ' + esc(c ? c[1] : 'unknown') + (m ? ' (Microsoft Edge WebView2 ' + esc(m[1]) + ')' : '') + '</p>", "<p>WebKitGTK engine</p>"),
    ("settings", "Pages are drawn by the Microsoft Edge WebView2 engine, which Windows keeps updated with the latest security fixes.", "Pages are drawn by WebKitGTK, which your Linux updates keep current."),
    ("settings", "Chromium and WebView2, the EasyList and EasyPrivacy block lists and the open source libraries", "WebKitGTK, GTK and the open source libraries"),
    ("settings", "&copy; 2026 Aeronix. All rights reserved.", "&copy; 2026 Kurt Eronn Martin. GNU GPL version 3."),
    ("settings", "['Developer tools', 'F12']", "['Mini games', 'Main menu']"),
    ("settings", "['Focus mode', 'Ctrl+Shift+F'], ", ""),
    ("history", "Saved only on this PC. Private tabs are never recorded.", "Saved only on this computer. Private windows are never recorded."),
];

fn worded(name: &str, html: &str) -> String {
    WORDS.iter().filter(|w| w.0 == name).fold(html.to_string(), |page, (_, from, to)| page.replace(from, to))
}

/// A screen with the message channel, the content rules and the Linux changes added.
fn screen(name: &str, html: &str, extra: &str) -> Vec<u8> {
    let head = format!("{CHARSET}<meta http-equiv=\"Content-Security-Policy\" content=\"{CSP}\">{BRIDGE}");
    let mut page = worded(name, html).replacen(CHARSET, &head, 1);
    if let Some(end) = page.rfind("</body>") {
        page.insert_str(end, extra);
    }
    page.into_bytes()
}

pub fn serve(browser: &Browser, request: &URISchemeRequest) {
    let address = request.uri().map(String::from).unwrap_or_default();
    let rest = address.strip_prefix("aeronix://").unwrap_or("");
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let (page, path) = rest.split_once('/').unwrap_or((rest, ""));
    // Each screen may read only what it shows, and your picture is not for websites.
    let asking = request.web_view().and_then(|v| v.uri()).map(String::from).unwrap_or_default();
    let from = |name: &str| asking.starts_with(&format!("aeronix://{name}"));

    let html = "text/html; charset=utf-8";
    let css = "text/css; charset=utf-8";
    let json = "application/json";
    let shown = |name: &str, text: &str, extra: &str| Some((screen(name, text, extra), html));
    let found: Option<(Vec<u8>, &str)> = match (page, path) {
        (_, "logo.png") => Some((LOGO.to_vec(), "image/png")),
        (_, "common.css") => Some((COMMON_CSS.as_bytes().to_vec(), css)),
        (_, "theme.css") => {
            let s = browser.store.borrow();
            Some((theme::css(&s.s("theme"), &s.s("accent"), s.b("animations"), s.n("tab_width")).into_bytes(), css))
        }
        ("newtab", "widgets.css") => Some((WIDGETS_CSS.as_bytes().to_vec(), css)),
        ("newtab", "widgets.js") => Some((WIDGETS_JS.as_bytes().to_vec(), "text/javascript; charset=utf-8")),
        ("newtab" | "settings" | "history", "api/state") if from(page) => Some((browser.api.borrow().clone().into_bytes(), json)),
        ("history", "api/history") if from("history") => Some((browser.store.borrow().history_json().into_bytes(), json)),
        ("newtab", "api/widgets") => Some((b"{}".to_vec(), json)),
        (_, "wallpaper") if asking.starts_with("aeronix://") => browser.wallpaper().map(|(path, _)| (std::fs::read(&path).unwrap_or_default(), image_type(&path.to_string_lossy()))),
        ("chrome", "") => shown("chrome", CHROME, ""),
        ("drawer", "") => shown("drawer", DRAWER, DRAWER_LINUX),
        ("gaming", "") => shown("gaming", GAMING, GAMING_LINUX),
        ("newtab", "") => shown("newtab", NEWTAB, NEWTAB_LINUX),
        ("overlay", "") => shown("overlay", OVERLAY, OVERLAY_LINUX),
        ("settings", "") => shown("settings", SETTINGS, SETTINGS_LINUX),
        ("history", "") => shown("history", HISTORY, ""),
        ("warning", "") => shown("warning", WARNING, ""),
        ("insecure", "") => shown("insecure", INSECURE, ""),
        ("arcade", "") => shown("arcade", ARCADE, ""),
        _ => None,
    };
    match found {
        Some((bytes, kind)) => {
            let length = bytes.len() as i64;
            let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(bytes));
            request.finish(&stream, length, Some(kind));
        }
        None => request.finish_error(&mut glib::Error::new(gio::IOErrorEnum::NotFound, "Not found")),
    }
}

pub fn image_type(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "webp" => "image/webp",
        _ => "image/jpeg",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_screen_gets_the_message_channel() {
        for page in [CHROME, DRAWER, GAMING, NEWTAB, OVERLAY, SETTINGS, HISTORY, WARNING, INSECURE, ARCADE] {
            let out = String::from_utf8(screen("any", page, "<!--linux-->")).unwrap();
            assert!(out.contains("aeronix-ipc") && out.contains("Content-Security-Policy") && out.contains("<!--linux-->"));
        }
    }

    #[test]
    fn the_words_to_change_are_still_on_the_screens() {
        for (name, from, _) in WORDS {
            let page = match *name {
                "drawer" => DRAWER,
                "settings" => SETTINGS,
                "history" => HISTORY,
                other => panic!("no screen called {other}"),
            };
            assert!(page.contains(from), "{name} no longer says: {from}");
        }
    }
}
