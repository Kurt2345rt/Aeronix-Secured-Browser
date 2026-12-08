package io.github.kurt2345rt.aeronix;

import android.content.Context;
import android.content.SharedPreferences;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/** Settings, bookmarks, history and open tabs, kept only on this phone. */
final class Store {
    static final class Page {
        final String url;
        final String title;
        final long time;

        Page(String url, String title, long time) {
            this.url = url;
            this.title = title;
            this.time = time;
        }

        Page(String url, String title) {
            this(url, title, System.currentTimeMillis());
        }
    }

    private static final int HISTORY_KEPT = 500;
    private final SharedPreferences prefs;
    /** Private tabs read the settings and bookmarks but never write anything. */
    private final boolean readOnly;

    Store(Context context, boolean readOnly) {
        prefs = context.getSharedPreferences("aeronix", Context.MODE_PRIVATE);
        this.readOnly = readOnly;
    }

    // ---------------------------------------------------------------- settings

    /** A switch in Settings. Everything protective starts on. */
    boolean on(String key) {
        boolean off = key.equals("lock") || key.equals("hideScreen") || key.equals("fresh") || key.equals("darkSites") || key.equals("barHides");
        return prefs.getBoolean(key, !off);
    }

    void set(String key, boolean value) {
        if (readOnly) return;
        prefs.edit().putBoolean(key, value).apply();
    }

    String text(String key, String usual) {
        return prefs.getString(key, usual);
    }

    void setText(String key, String value) {
        if (readOnly) return;
        prefs.edit().putString(key, value).apply();
    }

    long number(String key) {
        return prefs.getLong(key, 0);
    }

    void setNumber(String key, long value) {
        if (readOnly) return;
        prefs.edit().putLong(key, value).apply();
    }

    // ---------------------------------------------------------------- lists

    List<Page> pages(String name) {
        List<Page> out = new ArrayList<>();
        try {
            JSONArray all = new JSONArray(prefs.getString(name, "[]"));
            for (int i = 0; i < all.length(); i++) {
                JSONObject one = all.getJSONObject(i);
                out.add(new Page(one.getString("u"), one.optString("t"), one.optLong("w")));
            }
        } catch (JSONException e) {
            out.clear();
        }
        return out;
    }

    void save(String name, List<Page> pages) {
        if (readOnly) return;
        JSONArray all = new JSONArray();
        try {
            for (Page p : pages) all.put(new JSONObject().put("u", p.url).put("t", p.title).put("w", p.time));
        } catch (JSONException e) {
            return;
        }
        prefs.edit().putString(name, all.toString()).apply();
    }

    void remove(String name, String url) {
        List<Page> all = pages(name);
        all.removeIf(p -> p.url.equals(url));
        save(name, all);
    }

    boolean isBookmarked(String url) {
        for (Page p : pages("bookmarks")) {
            if (p.url.equals(url)) return true;
        }
        return false;
    }

    /** Puts a page at the top of the history. */
    void visited(String url, String title) {
        List<Page> all = pages("history");
        all.removeIf(p -> p.url.equals(url));
        all.add(0, new Page(url, title));
        while (all.size() > HISTORY_KEPT) all.remove(all.size() - 1);
        save("history", all);
    }

    int selected() {
        return prefs.getInt("selected", 0);
    }

    void select(int index) {
        if (readOnly) return;
        prefs.edit().putInt("selected", index).apply();
    }

    Set<String> words(String name) {
        return new HashSet<>(prefs.getStringSet(name, new HashSet<>()));
    }

    void setWords(String name, Set<String> words) {
        if (readOnly) return;
        prefs.edit().putStringSet(name, words).apply();
    }

    void forget() {
        if (readOnly) return;
        prefs.edit().remove("history").apply();
    }
}
