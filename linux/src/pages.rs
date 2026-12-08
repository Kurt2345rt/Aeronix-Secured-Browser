//! Aeronix's own screens, served from aeronix://. They are the Windows browser's files, so both
//! versions look the same; what Linux cannot do yet is hidden here. Nothing comes from the internet.

use gtk::{gio, glib};
use webkit2gtk::{URISchemeRequest, URISchemeRequestExt, WebViewExt};

use crate::Browser;

const CHROME: &str = include_str!("../../crates/aeronix-browser/ui/chrome.html");
const GAMING: &str = include_str!("../../crates/aeronix-browser/ui/gaming.html");
const NEWTAB: &str = include_str!("../../crates/aeronix-browser/ui/newtab.html");
const OVERLAY: &str = include_str!("../../crates/aeronix-browser/ui/overlay.html");
const WARNING: &str = include_str!("../../crates/aeronix-browser/ui/warning.html");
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

/// A screen with the message channel, the content rules and the Linux changes added.
fn screen(html: &str, extra: &str) -> Vec<u8> {
    let head = format!("{CHARSET}<meta http-equiv=\"Content-Security-Policy\" content=\"{CSP}\">{BRIDGE}");
    let mut page = html.replacen(CHARSET, &head, 1);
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
    // The browser's state is for the new tab page alone, and your picture is not for websites.
    let asking = request.web_view().and_then(|v| v.uri()).map(String::from).unwrap_or_default();
    let from_newtab = asking.starts_with("aeronix://newtab");

    let html = "text/html; charset=utf-8";
    let css = "text/css; charset=utf-8";
    let found: Option<(Vec<u8>, &str)> = match (page, path) {
        (_, "logo.png") => Some((LOGO.to_vec(), "image/png")),
        (_, "common.css") => Some((COMMON_CSS.as_bytes().to_vec(), css)),
        (_, "theme.css") => Some((Vec::new(), css)),
        ("newtab", "widgets.css") => Some((WIDGETS_CSS.as_bytes().to_vec(), css)),
        ("newtab", "widgets.js") => Some((WIDGETS_JS.as_bytes().to_vec(), "text/javascript; charset=utf-8")),
        ("newtab", "api/state") if from_newtab => Some((browser.api.borrow().clone().into_bytes(), "application/json")),
        ("newtab", "api/widgets") => Some((b"{}".to_vec(), "application/json")),
        (_, "wallpaper") if asking.starts_with("aeronix://") => browser.wallpaper().map(|(path, _)| (std::fs::read(&path).unwrap_or_default(), image_type(&path.to_string_lossy()))),
        ("chrome", "") => Some((screen(CHROME, ""), html)),
        ("gaming", "") => Some((screen(GAMING, GAMING_LINUX), html)),
        ("newtab", "") => Some((screen(NEWTAB, NEWTAB_LINUX), html)),
        ("overlay", "") => Some((screen(OVERLAY, OVERLAY_LINUX), html)),
        ("warning", "") => Some((screen(WARNING, ""), html)),
        ("arcade", "") => Some((screen(ARCADE, ""), html)),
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
        for page in [CHROME, GAMING, NEWTAB, OVERLAY, WARNING, ARCADE] {
            let out = String::from_utf8(screen(page, "<!--linux-->")).unwrap();
            assert!(out.contains("aeronix-ipc") && out.contains("Content-Security-Policy") && out.contains("<!--linux-->"));
        }
    }
}
