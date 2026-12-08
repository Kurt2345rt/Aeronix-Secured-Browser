//! What the browser decides about addresses. Nothing here needs a window.

use std::collections::BTreeSet;

#[allow(dead_code)]
#[path = "../../crates/aeronix-core/src/webcheck.rs"]
mod webcheck;

/// Search engines: key, name, address the words are added to.
pub const ENGINES: &[(&str, &str, &str)] = &[
    ("google", "Google", "https://www.google.com/search?q="),
    ("duckduckgo", "DuckDuckGo", "https://duckduckgo.com/?q="),
    ("brave", "Brave Search", "https://search.brave.com/search?q="),
    ("bing", "Bing", "https://www.bing.com/search?q="),
    ("startpage", "Startpage", "https://www.startpage.com/sp/search?query="),
];

pub fn engine(key: &str) -> (&'static str, &'static str, &'static str) {
    ENGINES.iter().copied().find(|e| e.0 == key).unwrap_or(ENGINES[0])
}

/// The host of a web address, or an empty string.
pub fn host_of(address: &str) -> String {
    url::Url::parse(address).ok().filter(|u| matches!(u.scheme(), "http" | "https")).and_then(|u| u.host_str().map(str::to_lowercase)).unwrap_or_default()
}

/// Parts of a link that only tell advertisers where you clicked (and anything starting "utm_").
pub const TRACKING: &[&str] = &[
    "fbclid", "gclid", "dclid", "gbraid", "wbraid", "msclkid", "yclid", "twclid", "ttclid", "igshid", "li_fat_id", "mc_eid", "_hsenc",
    "_hsmi", "vero_id", "oly_enc_id", "oly_anon_id", "s_cid",
];

pub struct Danger {
    pub host: String,
    /// 2: dangerous, 1: suspicious.
    pub level: u8,
    pub reason: String,
}

/// Why visiting `address` is a bad idea, or None.
pub fn danger(address: &str) -> Option<Danger> {
    let url = url::Url::parse(address).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = webcheck::clean_host(url.host_str()?)?;
    webcheck::patterns(&host).map(|t| Danger { host, level: t.level, reason: t.reason })
}

/// The address without its tracking parts; everything else is left exactly as written.
pub fn clean(address: &str) -> String {
    let (before, fragment) = match address.find('#') {
        Some(i) => address.split_at(i),
        None => (address, ""),
    };
    let Some((base, query)) = before.split_once('?') else {
        return address.to_string();
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|part| {
            let name = part.split('=').next().unwrap_or("").to_ascii_lowercase();
            !(name.starts_with("utm_") || TRACKING.contains(&name.as_str()))
        })
        .collect();
    if kept.len() == query.split('&').count() {
        address.to_string()
    } else if kept.is_empty() {
        format!("{base}{fragment}")
    } else {
        format!("{base}?{}{fragment}", kept.join("&"))
    }
}

/// What was typed: an address, or words to search for with the chosen engine.
pub fn address_for(typed: &str, search: &str) -> String {
    let text = typed.trim();
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return clean(text);
    }
    let front = text.split(['/', '?', '#']).next().unwrap_or("");
    let (host, port) = front.split_once(':').unwrap_or((front, ""));
    let looks_like_host = !text.contains(char::is_whitespace)
        && port.chars().all(|c| c.is_ascii_digit())
        && (host.eq_ignore_ascii_case("localhost") || host.rsplit_once('.').is_some_and(|(name, end)| !name.is_empty() && end.len() >= 2));
    if looks_like_host {
        // Pages on this PC rarely have HTTPS; everything else starts secure.
        let scheme = if webcheck::is_local_host(&host.to_ascii_lowercase()) { "http" } else { "https" };
        return clean(&format!("{scheme}://{text}"));
    }
    let words: String = url::form_urlencoded::byte_serialize(text.as_bytes()).collect();
    // Your own search address, with %s where the words go.
    if search.starts_with("http") {
        return if search.contains("%s") { search.replace("%s", &words) } else { format!("{search}{words}") };
    }
    format!("{}{words}", engine(search).2)
}

/// A device on this PC or the home network: these rarely have HTTPS.
pub fn is_local(host: &str) -> bool {
    webcheck::is_local_host(host)
}

fn rule(filter: &str, extra: &str, action: &str) -> String {
    format!(r#"{{"trigger":{{"url-filter":"{filter}"{extra}}},"action":{{"type":"{action}"}}}}"#)
}

/// WebKit's own rules for using HTTPS.
pub fn https_rules() -> String {
    let mut rules = vec![rule("^http://", "", "make-https")];
    // Except on this PC and the home network. Written as JSON text, so "\\." is one escaped dot.
    for local in [
        r"^http://([^/:]*\\.)?localhost[:/]",
        r"^http://[^/:.]+[:/]",
        r"^http://[^/:]*\\.local[:/]",
        r"^http://[^/:]*\\.lan[:/]",
        r"^http://[^/:]*\\.home[:/]",
        r"^http://[^/:]*\\.internal[:/]",
        r"^http://127\\.[0-9]+\\.[0-9]+\\.[0-9]+[:/]",
        r"^http://10\\.[0-9]+\\.[0-9]+\\.[0-9]+[:/]",
        r"^http://192\\.168\\.[0-9]+\\.[0-9]+[:/]",
        r"^http://169\\.254\\.[0-9]+\\.[0-9]+[:/]",
        r"^http://172\\.1[6-9]\\.[0-9]+\\.[0-9]+[:/]",
        r"^http://172\\.2[0-9]\\.[0-9]+\\.[0-9]+[:/]",
        r"^http://172\\.3[01]\\.[0-9]+\\.[0-9]+[:/]",
        r"^http://\\[",
    ] {
        rules.push(rule(local, "", "ignore-previous-rules"));
    }
    format!("[{}]", rules.join(","))
}

/// The domains that are blocked when another site loads something from them.
fn ad_domains() -> BTreeSet<&'static str> {
    [webcheck::AD_NETWORKS, webcheck::TRACKERS, webcheck::TRACKER_ROOTS].concat().into_iter().collect()
}

pub fn ad_rule_count() -> usize {
    ad_domains().len()
}

/// WebKit's own rules for stopping other companies' ads and trackers.
pub fn ad_rules() -> String {
    let rules: Vec<String> = ad_domains()
        .into_iter()
        .map(|domain| {
            let filter = format!(r"^[a-z]+://([^/:]*\\.)?{}[:/]", domain.replace('.', r"\\."));
            rule(&filter, r#","load-type":["third-party"]"#, "block")
        })
        .collect();
    format!("[{}]", rules.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_only_the_tracking_parts() {
        assert_eq!(clean("https://a.com/p?utm_source=x&id=1&fbclid=2#top"), "https://a.com/p?id=1#top");
        assert_eq!(clean("https://a.com/p?gclid=1"), "https://a.com/p");
        assert_eq!(clean("https://a.com/p?q=a+b&x"), "https://a.com/p?q=a+b&x");
        assert_eq!(clean("https://a.com/#/p?utm_source=x"), "https://a.com/#/p?utm_source=x");
    }

    #[test]
    fn typed_text_becomes_an_address_or_a_search() {
        assert_eq!(address_for("example.com/a", "google"), "https://example.com/a");
        assert_eq!(address_for("localhost:8080", "google"), "http://localhost:8080");
        assert_eq!(address_for("what is rust", "google"), "https://www.google.com/search?q=what+is+rust");
        assert_eq!(address_for("javascript:alert(1)", "duckduckgo"), "https://duckduckgo.com/?q=javascript%3Aalert%281%29");
    }

    #[test]
    fn warns_about_copies_of_real_sites() {
        assert_eq!(danger("https://paypa1.com/login").map(|d| d.level), Some(2));
        assert!(danger("https://www.paypal.com/").is_none());
        assert!(danger("https://paypal.com@paypa1.com/").is_some());
        assert!(danger("about:blank").is_none());
    }

    #[test]
    fn the_rules_name_the_ad_networks() {
        let ads = ad_rules();
        assert!(ads.starts_with('[') && ads.ends_with(']'));
        assert!(ads.contains(r"doubleclick\\.net[:/]"));
        assert!(https_rules().contains("make-https"));
        assert_eq!(address_for("a b", "https://s.test/?q=%s"), "https://s.test/?q=a+b");
    }
}
