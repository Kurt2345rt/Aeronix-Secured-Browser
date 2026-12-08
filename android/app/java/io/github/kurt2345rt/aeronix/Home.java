package io.github.kurt2345rt.aeronix;

import android.content.Context;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayInputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.Calendar;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;

/**
 * The new tab page. It is the Windows browser's own page, served from inside the app at an address
 * that never reaches the internet, with this class standing in for the Windows side of it.
 */
final class Home {
    static final String URL = "https://aeronix.newtab/";
    private static final String HOST = "aeronix.newtab";
    private static final String POLICY = "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' https: data:; connect-src 'self'; frame-ancestors 'none'";
    /** The same choices, with the same names, as the Windows browser's settings. */
    private static final String DEFAULTS = "{\"newtab_sites\":\"shortcuts\",\"newtab_stats\":true,\"newtab_clock\":true,\"newtab_widgets\":true,"
            + "\"widgets\":\"weather,calendar,news\",\"newtab_background\":\"aurora\",\"newtab_dim\":20,\"weather_place\":\"\",\"weather_unit\":\"c\","
            + "\"news_sources\":\"\",\"holiday_country\":\"\",\"weather_country\":\"\",\"weather_region\":\"\",\"my_days\":\"\",\"animations\":true}";
    /** The sites a new phone starts with. */
    private static final String[][] SUGGESTED = {
        {"https://www.google.com/", "Google"}, {"https://m.youtube.com/", "YouTube"}, {"https://m.facebook.com/", "Facebook"},
        {"https://www.wikipedia.org/", "Wikipedia"}, {"https://mail.google.com/", "Gmail"}, {"https://maps.google.com/", "Maps"},
        {"https://shopee.ph/", "Shopee"},
    };

    /** One kind of widget answer: what was asked, when, and what came back. */
    private static final class Cached {
        String key = "";
        String busy = "";
        long at;
        Object value;
    }

    private final Context context;
    private final Store store;
    private final Icons icons;
    private final boolean secret;
    private final SharedPreferences prefs;
    private final Handler screen = new Handler(Looper.getMainLooper());
    private final Map<String, Cached> widgets = new HashMap<>();
    private volatile String sources = "[]";
    /** Numbers for the page: ads blocked, links made secure, dangerous sites stopped. */
    volatile long blocked;

    Home(Context context, Store store, Icons icons, boolean secret) {
        this.context = context;
        this.store = store;
        this.icons = icons;
        this.secret = secret;
        prefs = context.getSharedPreferences("newtab", Context.MODE_PRIVATE);
    }

    String address() {
        return secret ? URL + "?private=1" : URL;
    }

    static boolean is(String url) {
        return url != null && url.startsWith(URL);
    }

    static File wallpaper(Context context) {
        return new File(context.getFilesDir(), "wallpaper.jpg");
    }

    // ---------------------------------------------------------------- settings

    JSONObject settings() {
        try {
            JSONObject all = new JSONObject(DEFAULTS);
            JSONObject saved = new JSONObject(prefs.getString("settings", "{}"));
            for (java.util.Iterator<String> keys = saved.keys(); keys.hasNext(); ) {
                String key = keys.next();
                all.put(key, saved.get(key));
            }
            return all;
        } catch (JSONException e) {
            return new JSONObject();
        }
    }

    /** Only the names the page knows, with values of the right kind. */
    void set(String key, Object value) {
        if (secret) return;
        try {
            JSONObject known = new JSONObject(DEFAULTS);
            if (!known.has(key) || known.get(key).getClass() != value.getClass() || value.toString().length() > 1300) return;
            JSONObject saved = new JSONObject(prefs.getString("settings", "{}")).put(key, value);
            prefs.edit().putString("settings", saved.toString()).apply();
        } catch (JSONException e) {
            // the old settings stay
        }
    }

    List<Store.Page> shortcuts() {
        if (!prefs.getBoolean("started", false) && !secret) {
            java.util.ArrayList<Store.Page> first = new java.util.ArrayList<>();
            for (String[] s : SUGGESTED) first.add(new Store.Page(s[0], s[1]));
            store.save("shortcuts", first);
            prefs.edit().putBoolean("started", true).apply();
            return first;
        }
        return store.pages("shortcuts");
    }

    void saveShortcut(String old, String title, String url) {
        String address = url.contains("://") ? url : "https://" + url;
        if (!address.startsWith("http")) return;
        String name = title.trim().isEmpty() ? Links.shortHost(address) : title.trim();
        List<Store.Page> all = shortcuts();
        int at = all.size();
        for (int i = 0; i < all.size(); i++) {
            if (all.get(i).url.equals(old)) at = i;
        }
        if (at < all.size()) all.remove(at);
        all.removeIf(p -> p.url.equals(address));
        if (all.size() >= 48) return;
        all.add(Math.min(at, all.size()), new Store.Page(address, name));
        store.save("shortcuts", all);
    }

    void moveShortcut(int from, int to) {
        List<Store.Page> all = shortcuts();
        if (from < 0 || to < 0 || from >= all.size() || to >= all.size()) return;
        all.add(to, all.remove(from));
        store.save("shortcuts", all);
    }

    // ---------------------------------------------------------------- serving the page

    /** The answer for anything on the page's own address, or null for other addresses. */
    WebResourceResponse serve(WebResourceRequest request, String page) {
        Uri uri = request.getUrl();
        String path = String.valueOf(uri.getPath());
        if (!HOST.equals(uri.getHost())) {
            // A saved icon is used instead of asking the site again.
            if (is(page) && path.equals("/favicon.ico")) {
                String saved = icons.inline(Links.hostOf(uri.toString()));
                if (saved != null && saved.startsWith("data:image/png;base64,")) {
                    return reply("image/png", new ByteArrayInputStream(android.util.Base64.decode(saved.substring(22), android.util.Base64.DEFAULT)));
                }
            }
            return null;
        }
        // Another site cannot read any of it, by framing the page or by fetching from it.
        if (!request.isForMainFrame() && !is(page)) return missing();
        try {
            switch (path) {
                case "/":
                    String html = asset("newtab.html").replace("this PC", "this phone")
                            .replace("<link rel=\"stylesheet\" href=\"/widgets.css\">", "<link rel=\"stylesheet\" href=\"/widgets.css\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><script src=\"/phone.js\"></script>")
                            .replace("</style></head>", "</style><link rel=\"stylesheet\" href=\"/phone.css\"></head>");
                    return text("text/html", html);
                case "/common.css":
                case "/widgets.css":
                    return text("text/css", asset(path.substring(1)));
                case "/widgets.js":
                    return text("text/javascript", asset("widgets.js").replace("this PC", "this phone").replace("Windows is set to", "your phone is set to"));
                case "/phone.js":
                    return text("text/javascript", asset("phone.js"));
                case "/phone.css":
                    return text("text/css", asset("phone.css"));
                case "/theme.css":
                    return text("text/css", Look.css());
                case "/logo.png":
                    return reply("image/png", context.getAssets().open("logo.png"));
                case "/wallpaper":
                    return reply("image/jpeg", new FileInputStream(wallpaper(context)));
                case "/api/state":
                    return text("application/json", state().toString());
                case "/api/widgets":
                    return text("application/json", answers().toString());
                default:
                    return missing();
            }
        } catch (IOException | JSONException e) {
            return missing();
        }
    }

    private String asset(String name) throws IOException {
        try (InputStream in = context.getAssets().open(name)) {
            return new String(in.readAllBytes(), StandardCharsets.UTF_8);
        }
    }

    private static WebResourceResponse reply(String type, InputStream body) {
        Map<String, String> headers = new HashMap<>();
        headers.put("Content-Security-Policy", POLICY);
        headers.put("Cache-Control", "no-store");
        headers.put("X-Content-Type-Options", "nosniff");
        return new WebResourceResponse(type, "utf-8", 200, "OK", headers, body);
    }

    private static WebResourceResponse text(String type, String body) {
        return reply(type, new ByteArrayInputStream(body.getBytes(StandardCharsets.UTF_8)));
    }

    private static WebResourceResponse missing() {
        return new WebResourceResponse("text/plain", "utf-8", 404, "Not found", new HashMap<>(), new ByteArrayInputStream(new byte[0]));
    }

    private static JSONArray pages(List<Store.Page> list, int most) throws JSONException {
        JSONArray out = new JSONArray();
        for (Store.Page p : list) {
            if (out.length() == most) break;
            out.put(new JSONObject().put("url", p.url).put("title", p.title.isEmpty() ? Links.shortHost(p.url) : p.title));
        }
        return out;
    }

    private JSONObject state() throws JSONException {
        JSONObject settings = settings()
                .put("shortcuts", pages(shortcuts(), 48))
                .put("bookmarks", pages(store.pages("bookmarks"), 24));
        JSONArray recent = new JSONArray();
        if (!secret) {
            Set<String> hosts = new HashSet<>();
            for (Store.Page p : store.pages("history")) {
                if (recent.length() == 16) break;
                if (hosts.add(Links.hostOf(p.url))) recent.put(new JSONObject().put("url", p.url).put("title", p.title.isEmpty() ? Links.shortHost(p.url) : p.title));
            }
        }
        File picture = wallpaper(context);
        return new JSONObject()
                .put("settings", settings)
                // The page's second and third numbers are relabelled by phone.js.
                .put("shields", new JSONObject().put("total", blocked).put("listSize", store.number("upgraded")))
                .put("threats", store.number("dangerous"))
                .put("engineName", Links.engine(store)[1])
                .put("recent", recent)
                .put("wallpaper", picture.isFile() ? picture.lastModified() : 0)
                .put("gaming", false);
    }

    // ---------------------------------------------------------------- widgets

    private JSONObject answers() throws JSONException {
        JSONObject all = new JSONObject().put("region", Locale.getDefault().getCountry()).put("sources", new JSONArray(sources));
        synchronized (widgets) {
            for (String kind : new String[] {"weather", "news", "holidays"}) {
                Cached c = widgets.get(kind);
                all.put(kind, c == null || c.value == null ? JSONObject.NULL : new JSONObject().put("key", c.key).put("data", c.value));
            }
        }
        return all;
    }

    /** Asks for whatever the page shows and does not have yet. Nothing is sent until you choose it. */
    void refresh(Runnable changed) {
        JSONObject s = settings();
        if (secret || !s.optBoolean("newtab_widgets")) return;
        Set<String> shown = new HashSet<>(java.util.Arrays.asList(s.optString("widgets").split(",")));
        String place = s.optString("weather_place");
        String unit = s.optString("weather_unit");
        String news = s.optString("news_sources");
        String country = s.optString("holiday_country");
        String year = String.valueOf(Calendar.getInstance().get(Calendar.YEAR));
        if (sources.equals("[]")) {
            sources = Rules.ask("sources", "", "");
            changed.run();
        }
        if (shown.contains("weather") && !place.isEmpty()) ask("weather", place + "|" + unit, 15 * 60_000, place, unit, changed);
        if (shown.contains("news") && !news.isEmpty()) ask("news", news, 15 * 60_000, news, "", changed);
        if (shown.contains("calendar") && country.matches("[A-Z]{2}")) ask("holidays", country + "|" + year, 24 * 60 * 60_000, country, year, changed);
    }

    private void ask(String kind, String key, long fresh, String a, String b, Runnable changed) {
        synchronized (widgets) {
            Cached c = widgets.computeIfAbsent(kind, k -> new Cached());
            boolean failed = c.value instanceof JSONObject && ((JSONObject) c.value).has("error");
            if (c.busy.equals(key) || (c.key.equals(key) && System.currentTimeMillis() - c.at < (failed ? 45_000 : fresh))) return;
            c.busy = key;
        }
        new Thread(() -> {
            String answer = Rules.ask(kind, a, b);
            synchronized (widgets) {
                Cached c = widgets.get(kind);
                try {
                    c.value = new JSONObject(answer);
                } catch (JSONException e) {
                    c.value = null;
                }
                c.key = key;
                c.busy = "";
                c.at = System.currentTimeMillis();
            }
            screen.post(changed);
        }, kind).start();
    }
}
