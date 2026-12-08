//! The list under the address bar. It comes only from this computer (history, bookmarks and a short
//! list of well-known sites): nothing typed is sent anywhere before you open something.

use crate::rules;
use crate::store::{Site, Visit};

const MAX_ROWS: usize = 8;

/// (host, name)
const KNOWN: &[(&str, &str)] = &[
    ("youtube.com", "YouTube"), ("facebook.com", "Facebook"), ("messenger.com", "Messenger"), ("instagram.com", "Instagram"),
    ("web.whatsapp.com", "WhatsApp"), ("discord.com", "Discord"), ("web.telegram.org", "Telegram"), ("tiktok.com", "TikTok"),
    ("x.com", "X"), ("reddit.com", "Reddit"), ("twitch.tv", "Twitch"), ("netflix.com", "Netflix"), ("open.spotify.com", "Spotify"),
    ("store.steampowered.com", "Steam"), ("google.com", "Google"), ("mail.google.com", "Gmail"), ("drive.google.com", "Google Drive"),
    ("github.com", "GitHub"), ("wikipedia.org", "Wikipedia"), ("amazon.com", "Amazon"), ("linkedin.com", "LinkedIn"), ("claude.ai", "Claude"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// "go", "search", "site", "bookmark" or "history".
    pub kind: &'static str,
    pub title: String,
    /// What opening the row loads.
    pub url: String,
    /// The text shown for it, and put in the box when the row is arrowed to.
    pub show: String,
}

/// The address without what makes no difference to the reader.
fn plain(url: &str) -> &str {
    let u = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).unwrap_or(url);
    u.strip_prefix("www.").unwrap_or(u).trim_end_matches('/')
}

fn page(kind: &'static str, title: &str, url: &str) -> Row {
    Row { kind, title: title.to_string(), url: url.to_string(), show: plain(url).to_string() }
}

/// The rows for what has been typed. The first is what Enter opens.
pub fn rows(typed: &str, search: &str, engine: &str, history: &[Visit], bookmarks: &[Site]) -> Vec<Row> {
    let typed = typed.trim();
    let lower = typed.to_lowercase();
    let mut out: Vec<Row> = Vec::new();
    if typed.is_empty() {
        for v in history {
            if out.len() < MAX_ROWS && !out.iter().any(|r| rules::host_of(&r.url) == rules::host_of(&v.url)) {
                out.push(page("history", &v.title, &v.url));
            }
        }
        return out;
    }

    let opens = rules::address_for(typed, search);
    // Words would go to a search engine: ask with a made-up one and see whether it was used.
    let is_search = rules::address_for(typed, "https://aeronix.invalid/?q=%s").starts_with("https://aeronix.invalid/");
    out.push(if is_search {
        Row { kind: "search", title: format!("Search with {engine}"), url: opens, show: typed.to_string() }
    } else {
        Row { kind: "go", title: "Open this address".into(), url: opens, show: typed.to_string() }
    });

    // Bookmarks first, then pages visited, then well-known sites.
    let matches = |title: &str, url: &str| {
        let both = format!("{} {}", title.to_lowercase(), url.to_lowercase());
        lower.split_whitespace().all(|word| both.contains(word))
    };
    let mut add = |row: Row| {
        if out.len() < MAX_ROWS && !out.iter().any(|r| plain(&r.url) == plain(&row.url)) {
            out.push(row);
        }
    };
    for site in bookmarks.iter().filter(|s| matches(&s.title, &s.url)) {
        add(page("bookmark", &site.title, &site.url));
    }
    for v in history.iter().filter(|v| matches(&v.title, &v.url)) {
        add(page("history", &v.title, &v.url));
    }
    for (host, name) in KNOWN.iter().filter(|(host, name)| host.starts_with(&lower) || name.to_lowercase().starts_with(&lower)) {
        add(Row { kind: "site", title: name.to_string(), url: format!("https://{host}/"), show: host.to_string() });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visit(url: &str) -> Visit {
        Visit { title: "Title".into(), url: url.into(), time: 1 }
    }

    #[test]
    fn words_are_searched_and_addresses_opened() {
        let rows_for = |typed| rows(typed, "google", "Google", &[], &[]);
        assert_eq!(rows_for("what is rust")[0].kind, "search");
        assert_eq!(rows_for("example.com")[0].kind, "go");
        assert_eq!(rows_for("example.com")[0].url, "https://example.com");
    }

    #[test]
    fn your_own_pages_come_before_well_known_sites() {
        let history = [visit("https://you.example/page"), visit("https://you.example/page")];
        let marks = [Site { title: "Yours".into(), url: "https://yours.example/".into() }];
        let found = rows("you", "google", "Google", &history, &marks);
        let kinds: Vec<&str> = found.iter().map(|r| r.kind).collect();
        assert_eq!(kinds, ["search", "bookmark", "history", "site"]);
    }
}
