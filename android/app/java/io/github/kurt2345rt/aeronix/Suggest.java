package io.github.kurt2345rt.aeronix;

import android.net.Uri;

import java.util.ArrayList;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;

/**
 * The list over the address box, the same as the Windows browser's. It comes only from this phone
 * and a short built-in list: nothing typed is sent anywhere before you open something.
 */
final class Suggest {
    static final class Row {
        /** "go", "search", "site", "bookmark" or "history". */
        final String kind;
        final String title;
        final String url;

        Row(String kind, String title, String url) {
            this.kind = kind;
            this.title = title;
            this.url = url;
        }
    }

    private static final int MOST = 6;
    /** What people type for it, host, name. */
    private static final String[][] KNOWN = {
        {"yt youtube", "youtube.com", "YouTube"}, {"fb facebook", "facebook.com", "Facebook"}, {"msg messenger", "messenger.com", "Messenger"},
        {"ig insta instagram", "instagram.com", "Instagram"}, {"wa whatsapp", "web.whatsapp.com", "WhatsApp"}, {"dc discord", "discord.com", "Discord"},
        {"tg telegram", "web.telegram.org", "Telegram"}, {"tt tiktok", "tiktok.com", "TikTok"}, {"twitter", "x.com", "X"}, {"reddit", "reddit.com", "Reddit"},
        {"ttv twitch", "twitch.tv", "Twitch"}, {"nf netflix", "netflix.com", "Netflix"}, {"spotify", "open.spotify.com", "Spotify"},
        {"google", "google.com", "Google"}, {"gm gmail", "mail.google.com", "Gmail"}, {"drive", "drive.google.com", "Google Drive"},
        {"docs", "docs.google.com", "Google Docs"}, {"maps", "maps.google.com", "Google Maps"}, {"translate", "translate.google.com", "Google Translate"},
        {"outlook hotmail", "outlook.live.com", "Outlook"}, {"yahoo", "yahoo.com", "Yahoo"}, {"gh github", "github.com", "GitHub"},
        {"wiki wikipedia", "wikipedia.org", "Wikipedia"}, {"amazon", "amazon.com", "Amazon"}, {"linkedin", "linkedin.com", "LinkedIn"},
        {"pinterest", "pinterest.com", "Pinterest"}, {"canva", "canva.com", "Canva"}, {"gpt chatgpt", "chatgpt.com", "ChatGPT"},
        {"claude", "claude.ai", "Claude"}, {"shopee", "shopee.ph", "Shopee"}, {"lazada", "lazada.com.ph", "Lazada"},
    };

    private final List<Store.Page> saved = new ArrayList<>();
    private final List<Store.Page> visited = new ArrayList<>();

    /** Gathered once each time the address box is used. Private tabs offer no history. */
    Suggest(Store store, boolean secret) {
        saved.addAll(store.pages("bookmarks"));
        saved.addAll(store.pages("shortcuts"));
        if (!secret) visited.addAll(store.pages("history"));
    }

    /** The address without what makes no difference to the reader. */
    static String plain(String url) {
        return url.replaceFirst("^https?://", "").replaceFirst("^www\\.", "").replaceFirst("/$", "");
    }

    private static boolean startsAWord(String text, String word) {
        for (int at = text.indexOf(word); at >= 0; at = text.indexOf(word, at + 1)) {
            if (at == 0 || !Character.isLetterOrDigit(text.charAt(at - 1))) return true;
        }
        return false;
    }

    private static String origin(String url) {
        Uri uri = Uri.parse(url);
        return uri.getScheme() + "://" + uri.getAuthority() + "/";
    }

    /** The best row first. With nothing typed, the pages visited last. */
    List<Row> rows(String typed, String[] engine) {
        List<Row> out = new ArrayList<>();
        String text = typed.trim();
        if (text.isEmpty()) {
            Set<String> hosts = new HashSet<>();
            for (Store.Page p : visited) {
                if (out.size() == MOST) break;
                if (hosts.add(Links.shortHost(p.url))) out.add(new Row("history", p.title, p.url));
            }
            return out;
        }
        String lower = text.toLowerCase(Locale.ROOT).replaceFirst("^https?://", "").replaceFirst("^www\\.", "");

        // Sites whose address or usual short name begins with what was typed: your own first.
        List<Row> sites = new ArrayList<>();
        boolean sure = false;
        if (!lower.isEmpty() && !lower.contains(" ") && !lower.contains("/")) {
            Map<String, Row> mine = new LinkedHashMap<>();
            for (List<Store.Page> list : List.of(visited, saved)) {
                for (Store.Page p : list) {
                    String host = Links.shortHost(p.url);
                    if (!host.startsWith(lower) || mine.containsKey(host)) continue;
                    mine.put(host, new Row("site", host, origin(p.url)));
                }
            }
            for (String[] known : KNOWN) {
                boolean exact = false;
                boolean begins = known[1].startsWith(lower);
                if (lower.length() >= 2) {
                    for (String word : known[0].split(" ")) {
                        exact |= word.equals(lower);
                        begins |= word.startsWith(lower);
                    }
                }
                if (!exact && !begins) continue;
                Row own = mine.remove(known[1]);
                Row row = new Row("site", known[2], own != null ? own.url : "https://" + known[1] + "/");
                if (exact) {
                    sites.add(0, row);
                    sure = true;
                } else {
                    sites.add(row);
                }
            }
            if (!mine.isEmpty()) {
                sites.addAll(sure ? 1 : 0, mine.values());
                if (lower.length() >= 2) sure = true;
            }
            if (!sure && !sites.isEmpty() && lower.length() >= 3) sure = true;
            while (sites.size() > 3) sites.remove(sites.size() - 1);
        }

        String address = Links.addressFor(text, engine);
        boolean search = address.startsWith(engine[2].split("%s")[0]) && !text.startsWith("http");
        if (!search) {
            out.add(new Row("go", text, address));
        } else {
            if (sure) out.add(sites.remove(0));
            out.add(new Row("search", text, address));
        }
        Set<String> seen = new HashSet<>();
        for (Row row : out) {
            if (!row.kind.equals("search")) seen.add(plain(row.url));
        }
        for (Row row : sites) {
            if (seen.add(plain(row.url))) out.add(row);
        }
        // Pages whose address or title has every word typed.
        String[] words = lower.split("\\s+");
        for (List<Store.Page> list : List.of(saved, visited)) {
            for (Store.Page p : list) {
                if (out.size() >= MOST) return out;
                String all = (plain(p.url) + " " + p.title).toLowerCase(Locale.ROOT);
                boolean every = true;
                for (String word : words) every &= startsAWord(all, word);
                if (every && seen.add(plain(p.url))) out.add(new Row(list == saved ? "bookmark" : "history", p.title, p.url));
            }
        }
        return out;
    }
}
