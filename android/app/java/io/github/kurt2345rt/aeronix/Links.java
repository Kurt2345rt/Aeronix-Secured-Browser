package io.github.kurt2345rt.aeronix;

import android.net.Uri;

import java.util.Arrays;
import java.util.HashSet;
import java.util.Locale;
import java.util.Set;

/** Reading and tidying web addresses. */
final class Links {
    /** Search engines: key, name, address the words are added to. */
    static final String[][] ENGINES = {
        {"google", "Google", "https://www.google.com/search?q="},
        {"duckduckgo", "DuckDuckGo", "https://duckduckgo.com/?q="},
        {"brave", "Brave Search", "https://search.brave.com/search?q="},
        {"bing", "Bing", "https://www.bing.com/search?q="},
        {"startpage", "Startpage", "https://www.startpage.com/sp/search?query="},
    };

    /** Parts of a link that only tell advertisers where you clicked. */
    private static final Set<String> TRACKING = new HashSet<>(Arrays.asList(
            "fbclid", "gclid", "dclid", "gbraid", "wbraid", "msclkid", "yclid", "twclid", "ttclid", "igshid", "li_fat_id",
            "mc_eid", "_hsenc", "_hsmi", "vero_id", "oly_enc_id", "oly_anon_id", "s_cid"));

    static String[] engine(String key) {
        for (String[] one : ENGINES) {
            if (one[0].equals(key)) return one;
        }
        return ENGINES[0];
    }

    /** The engine chosen in Settings, which may be one you typed in yourself. */
    static String[] engine(Store store) {
        String key = store.text("engine", "google");
        String own = store.text("customEngine", "");
        if (key.equals("custom") && !own.isEmpty()) return new String[] {"custom", "my search engine", own};
        return engine(key);
    }

    static String clean(String url) {
        int query = url.indexOf('?');
        int mark = url.indexOf('#');
        if (query < 0 || (mark >= 0 && mark < query)) return url;
        int end = mark < 0 ? url.length() : mark;
        StringBuilder kept = new StringBuilder();
        boolean removed = false;
        for (String part : url.substring(query + 1, end).split("&")) {
            int equals = part.indexOf('=');
            String name = (equals < 0 ? part : part.substring(0, equals)).toLowerCase(Locale.ROOT);
            if (name.startsWith("utm_") || TRACKING.contains(name)) {
                removed = true;
            } else {
                kept.append(kept.length() == 0 ? '?' : '&').append(part);
            }
        }
        return removed ? url.substring(0, query) + kept + url.substring(end) : url;
    }

    /** For a link about to be shared: also tags that are harmless to keep while browsing. */
    static String forCopy(String url) {
        String out = clean(url);
        String host = hostOf(out);
        boolean youtube = host.equals("youtu.be") || host.equals("youtube.com") || host.endsWith(".youtube.com");
        String names = "gclsrc|mc_cid|mkt_tok|_ga|_gl|ref_src|ref_url" + (youtube ? "|si" : "");
        int hash = out.indexOf('#');
        String end = hash < 0 ? "" : out.substring(hash);
        String head = hash < 0 ? out : out.substring(0, hash);
        head = head.replaceAll("(?i)(?<=[?&])(" + names + ")=[^&]*(&|$)", "").replaceAll("[?&]$", "");
        return head + end;
    }

    static String hostOf(String url) {
        String host = url == null ? null : Uri.parse(url).getHost();
        return host == null ? "" : host.toLowerCase(Locale.ROOT);
    }

    /** The host as people say it, without "www." or "m.". */
    static String shortHost(String url) {
        return hostOf(url).replaceFirst("^(www|m)\\.", "");
    }

    /** What was typed: an address, or words to search for. */
    static String addressFor(String typed, String[] engine) {
        String text = typed.trim();
        String lower = text.toLowerCase(Locale.ROOT);
        if (lower.startsWith("http://") || lower.startsWith("https://")) return text;
        if (!text.contains(" ") && text.matches("(?i)(localhost|[^/?#]+\\.[a-z0-9-]{2,})(:\\d+)?([/?#].*)?")) return "https://" + text;
        return engine[2].contains("%s") ? engine[2].replace("%s", Uri.encode(text)) : engine[2] + Uri.encode(text);
    }
}
