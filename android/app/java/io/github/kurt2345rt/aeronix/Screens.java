package io.github.kurt2345rt.aeronix;

import android.app.AlertDialog;
import android.content.Context;
import android.text.InputType;
import android.text.format.DateUtils;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.text.DateFormat;
import java.util.Date;
import java.util.List;

import static io.github.kurt2345rt.aeronix.Look.SNUG;
import static io.github.kurt2345rt.aeronix.Look.WIDE;
import static io.github.kurt2345rt.aeronix.Look.dp;

/** What the Bookmarks, History and Settings screens contain. */
final class Screens {
    static Screen bookmarks(MainActivity app) {
        Screen screen = new Screen(app, "Bookmarks", app::closeScreen);
        String[] filter = {""};
        Runnable fill = new Runnable() {
            @Override
            public void run() {
                list(app, screen, "bookmarks", filter[0], false, this);
            }
        };
        screen.search("Search bookmarks", text -> {
            filter[0] = text;
            fill.run();
        });
        fill.run();
        return screen;
    }

    static Screen history(MainActivity app) {
        Screen screen = new Screen(app, "History", app::closeScreen);
        String[] filter = {""};
        Runnable fill = new Runnable() {
            @Override
            public void run() {
                list(app, screen, "history", filter[0], true, this);
            }
        };
        screen.action("Clear all", () -> app.show(new AlertDialog.Builder(app)
                .setTitle("Clear all history?")
                .setPositiveButton("Clear", (d, which) -> {
                    app.store.forget();
                    fill.run();
                })
                .setNegativeButton("Cancel", null)));
        screen.search("Search history", text -> {
            filter[0] = text;
            fill.run();
        });
        fill.run();
        return screen;
    }

    private static String day(long time) {
        if (time == 0) return "Earlier";
        if (DateUtils.isToday(time)) return "Today";
        if (DateUtils.isToday(time + DateUtils.DAY_IN_MILLIS)) return "Yesterday";
        return DateFormat.getDateInstance(DateFormat.LONG).format(new Date(time));
    }

    private static void list(MainActivity app, Screen screen, String name, String filter, boolean byDay, Runnable again) {
        screen.content.removeAllViews();
        List<Store.Page> all = app.store.pages(name);
        LinearLayout card = null;
        String heading = null;
        for (Store.Page page : all) {
            if (!filter.isEmpty() && !(page.title + " " + page.url).toLowerCase().contains(filter)) continue;
            String today = byDay ? day(page.time) : null;
            if (card == null || (byDay && !today.equals(heading))) {
                heading = today;
                if (byDay) screen.heading(today);
                card = Look.card(app);
                screen.content.addView(card, new LinearLayout.LayoutParams(WIDE, SNUG));
            }
            card.addView(entry(app, page, name, again));
        }
        if (card != null) return;
        if (!filter.isEmpty()) {
            screen.empty(R.drawable.ic_search, "Nothing found", "Try different words.");
        } else if (name.equals("bookmarks")) {
            screen.empty(R.drawable.ic_star, "No bookmarks yet", "Open a page, then tap the menu and Bookmark. Bookmarks also appear on your home page.");
        } else {
            screen.empty(R.drawable.ic_history, "No history yet", "Pages you visit are listed here. They stay on this phone.");
        }
    }

    private static View entry(MainActivity app, Store.Page page, String name, Runnable again) {
        Context context = app;
        LinearLayout row = new LinearLayout(context);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(context, 14), dp(context, 10), dp(context, 4), dp(context, 10));
        row.setBackgroundResource(Look.ripple(context, false));
        String title = page.title.isEmpty() ? Links.shortHost(page.url) : page.title;
        row.addView(Look.siteMark(context, app.icons.get(Links.hostOf(page.url)), title), new LinearLayout.LayoutParams(dp(context, 38), dp(context, 38)));
        LinearLayout text = new LinearLayout(context);
        text.setOrientation(LinearLayout.VERTICAL);
        text.setPadding(dp(context, 13), 0, dp(context, 6), 0);
        text.addView(Look.oneLine(context, title, 15, Look.TEXT));
        text.addView(Look.oneLine(context, Links.shortHost(page.url), 12, Look.MUTED));
        row.addView(text, new LinearLayout.LayoutParams(0, SNUG, 1));
        View remove = Look.icon(context, R.drawable.ic_close_small, "Remove " + title);
        remove.setAlpha(0.6f);
        remove.setOnClickListener(v -> {
            app.store.remove(name, page.url);
            again.run();
        });
        row.addView(remove, new LinearLayout.LayoutParams(dp(context, 42), dp(context, 42)));
        row.setOnClickListener(v -> {
            app.closeScreen();
            app.go(page.url);
        });
        return row;
    }

    // ---------------------------------------------------------------- settings

    static Screen settings(MainActivity app) {
        Screen screen = new Screen(app, "Settings", app::closeScreen);
        String[] filter = {""};
        screen.search("Search settings", text -> {
            filter[0] = text;
            show(screen, text);
        });
        fillSettings(app, screen, filter);
        return screen;
    }

    /** Leaves only the rows that mention what was typed, and the headings above them. */
    private static void show(Screen screen, String filter) {
        View heading = null;
        for (int i = 0; i < screen.content.getChildCount(); i++) {
            View child = screen.content.getChildAt(i);
            if (child instanceof TextView) {
                heading = child;
                continue;
            }
            LinearLayout card = (LinearLayout) child;
            boolean any = false;
            boolean all = heading instanceof TextView && ((TextView) heading).getText().toString().toLowerCase().contains(filter);
            for (int j = 0; j < card.getChildCount(); j++) {
                boolean match = all || words(card.getChildAt(j)).contains(filter);
                card.getChildAt(j).setVisibility(match ? View.VISIBLE : View.GONE);
                any |= match;
            }
            card.setVisibility(any ? View.VISIBLE : View.GONE);
            if (heading != null) heading.setVisibility(any ? View.VISIBLE : View.GONE);
        }
    }

    private static String words(View view) {
        if (view instanceof TextView) return ((TextView) view).getText().toString().toLowerCase() + " ";
        StringBuilder out = new StringBuilder();
        if (view instanceof ViewGroup) {
            for (int i = 0; i < ((ViewGroup) view).getChildCount(); i++) out.append(words(((ViewGroup) view).getChildAt(i)));
        }
        return out.toString();
    }

    private static LinearLayout group(MainActivity app, Screen screen, String title) {
        screen.heading(title);
        LinearLayout card = Look.card(app);
        screen.content.addView(card, new LinearLayout.LayoutParams(WIDE, SNUG));
        return card;
    }

    private static View setting(MainActivity app, int icon, String key, String title, String detail) {
        return Look.switchRow(app, icon, title, detail, app.store.on(key), on -> {
            app.store.set(key, on);
            app.applySettings();
        });
    }

    private static void fillSettings(MainActivity app, Screen screen, String[] filter) {
        screen.content.removeAllViews();
        Runnable again = () -> fillSettings(app, screen, filter);

        LinearLayout general = group(app, screen, "General");
        general.addView(Look.row(app, R.drawable.ic_search, "Search engine", null, Links.engine(app.store)[1], () -> chooseEngine(app, again)));
        general.addView(Look.row(app, R.drawable.ic_reload, "On startup", null, "home".equals(app.store.text("startup", "restore")) ? "New tab page" : "My last tabs", () -> chooseStartup(app, again)));
        general.addView(Look.row(app, R.drawable.ic_check, "Make default browser", null, null, app::makeDefault));

        LinearLayout look = group(app, screen, "Appearance");
        look.addView(Look.row(app, R.drawable.ic_eye_off, "Theme", null, nameIn(Look.THEMES, app.store.text("theme", "graphite")), () -> chooseLook(app, "theme", Look.THEMES, "graphite")));
        look.addView(Look.row(app, R.drawable.ic_star, "Accent colour", null, nameIn(Look.ACCENTS, app.store.text("accent", "#3d7bff")), () -> chooseLook(app, "accent", Look.ACCENTS, "#3d7bff")));
        look.addView(Look.row(app, R.drawable.ic_text, "Page text size", null, app.store.text("textZoom", "100") + "%", () -> chooseTextSize(app, again)));
        look.addView(setting(app, R.drawable.ic_eye_off, "darkSites", "Dark mode for websites", "Darkens pages that have no dark look of their own"));
        look.addView(Look.row(app, R.drawable.ic_search, "Search bar position", null, "top".equals(app.store.text("barPlace", "bottom")) ? "Top" : "Bottom", () -> choosePlace(app, again)));
        look.addView(setting(app, R.drawable.ic_eye_off, "barHides", "Auto-hide the search bar", "Scroll down a page to hide it, up to bring it back"));

        LinearLayout shields = group(app, screen, "Shields");
        shields.addView(setting(app, R.drawable.ic_shield, "ads", "Block ads and trackers", "EasyList, EasyPrivacy and Aeronix's own list"));
        shields.addView(setting(app, R.drawable.ic_lock, "https", "Always use secure connections", "Turns http links into https"));
        shields.addView(setting(app, R.drawable.ic_link, "cleanLinks", "Clean tracking from links", "Removes codes like utm_ and fbclid"));
        shields.addView(setting(app, R.drawable.ic_popup, "popups", "Block pop-ups", "Only windows you tap are opened"));
        shields.addView(setting(app, R.drawable.ic_cookie, "cookies", "Block other sites' cookies", "Stops companies following you between sites"));
        shields.addView(setting(app, R.drawable.ic_forward, "redirects", "Redirect Guard", "Stops pages sending you to advertising"));
        shields.addView(setting(app, R.drawable.ic_close, "traps", "Remove click traps", "Deletes invisible layers that turn a tap into an ad"));
        shields.addView(setting(app, R.drawable.ic_finger, "fingerprint", "Resist fingerprinting", "Makes your phone harder to recognise"));
        shields.addView(setting(app, R.drawable.ic_info, "gpc", "Global Privacy Control", "Asks sites not to sell or share your data"));
        shields.addView(setting(app, R.drawable.ic_popup, "autoplay", "Block autoplay", "Videos wait for your tap"));
        shields.addView(setting(app, R.drawable.ic_desktop, "memorySaver", "Memory saver", "Tabs you are not using give their memory back"));

        LinearLayout security = group(app, screen, "Security");
        security.addView(Look.switchRow(app, R.drawable.ic_finger, "Lock Aeronix", "Opens only with your fingerprint, face or PIN", app.lockOn(), on -> app.setLock(on, again)));
        if (app.lockOn()) {
            security.addView(Look.row(app, R.drawable.ic_lock, "Lock after", null, delayName(app.lockDelay()), () -> chooseDelay(app, again)));
        }
        security.addView(setting(app, R.drawable.ic_eye_off, "hideScreen", "Hide the screen", "No screenshots, and nothing shown in recent apps"));
        security.addView(setting(app, R.drawable.ic_warning, "safeBrowsing", "Google Safe Browsing", "A second check for harmful sites and downloads"));
        security.addView(setting(app, R.drawable.ic_code, "js", "Allow JavaScript", "Off is safest, but many sites stop working"));

        LinearLayout secrets = group(app, screen, "Passwords");
        secrets.addView(setting(app, R.drawable.ic_key, "passwords", "Offer to save passwords", "Encrypted on this phone, on secure sites only"));
        secrets.addView(Look.row(app, R.drawable.ic_eye_off, "Saved passwords", "Needs your fingerprint or PIN", null, app::openPasswords));

        LinearLayout data = group(app, screen, "Your data");
        data.addView(setting(app, R.drawable.ic_history, "saveHistory", "Save history", "The list of pages you visit"));
        data.addView(Look.row(app, R.drawable.ic_bookmark, "Import bookmarks", "From a bookmarks file another browser exported", null, app::chooseBookmarksFile));
        data.addView(setting(app, R.drawable.ic_reload, "fresh", "Start fresh every time", "Forgets tabs, history and cookies when Aeronix starts"));
        data.addView(Look.row(app, R.drawable.ic_trash, "Clear browsing data", "History, cookies, site data and cache", null, app::clearData));

        LinearLayout about = group(app, screen, "About");
        about.addView(Look.row(app, R.drawable.ic_info, "Aeronix Browser for Android", "Version 1.6.1", null, null));
        about.addView(Look.row(app, R.drawable.ic_link, "Source code and updates", "github.com/Kurt2345rt", null, () -> {
            app.closeScreen();
            app.go("https://github.com/Kurt2345rt/Aeronix-Secured-Browser");
        }));
        show(screen, filter[0]);
    }

    private static String nameIn(String[][] choices, String key) {
        for (String[] one : choices) {
            if (one[0].equals(key)) return one[1];
        }
        return choices[0][1];
    }

    private static void chooseLook(MainActivity app, String key, String[][] choices, String usual) {
        Sheet sheet = new Sheet(app);
        String now = app.store.text(key, usual);
        for (String[] one : choices) {
            sheet.row(R.drawable.ic_star, one[1], one[0].equals(now) ? "\u2713" : null, true, () -> {
                if (one[0].equals(now)) return;
                app.store.setText(key, one[0]);
                app.restyle();
            });
        }
        sheet.show();
    }

    private static void choosePlace(MainActivity app, Runnable done) {
        Sheet sheet = new Sheet(app);
        String now = app.store.text("barPlace", "bottom");
        for (String[] one : new String[][] {{"bottom", "Bottom, near your thumb"}, {"top", "Top of the screen"}}) {
            sheet.row(R.drawable.ic_search, one[1], one[0].equals(now) ? "\u2713" : null, true, () -> {
                app.store.setText("barPlace", one[0]);
                app.placeBar();
                done.run();
            });
        }
        sheet.show();
    }

    private static void chooseStartup(MainActivity app, Runnable done) {
        Sheet sheet = new Sheet(app);
        String now = app.store.text("startup", "restore");
        for (String[] one : new String[][] {{"restore", "Open my last tabs"}, {"home", "Open the new tab page"}}) {
            sheet.row(R.drawable.ic_reload, one[1], one[0].equals(now) ? "\u2713" : null, true, () -> {
                app.store.setText("startup", one[0]);
                done.run();
            });
        }
        sheet.show();
    }

    /** Any search page: its address with %s where the words go. */
    private static void ownEngine(MainActivity app, Runnable done) {
        EditText box = new EditText(app);
        box.setSingleLine(true);
        box.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        box.setHint("https://example.com/search?q=%s");
        box.setText(app.store.text("customEngine", ""));
        FrameLayout around = new FrameLayout(app);
        around.setPadding(dp(app, 20), dp(app, 8), dp(app, 20), 0);
        around.addView(box);
        app.show(new AlertDialog.Builder(app)
                .setTitle("My own search engine")
                .setMessage("Type its search address, with %s where your words go.")
                .setView(around)
                .setPositiveButton("Use it", (dialog, which) -> {
                    String address = box.getText().toString().trim();
                    if (!address.startsWith("https://") || !address.contains("%s") || address.contains(" ") || Links.hostOf(address.replace("%s", "a")).isEmpty()) {
                        app.say("It must start with https:// and contain %s.");
                        return;
                    }
                    app.store.setText("customEngine", address);
                    app.store.setText("engine", "custom");
                    done.run();
                })
                .setNegativeButton("Cancel", null));
    }

    private static final long[] DELAYS = {0, 60_000, 5 * 60_000};

    private static String delayName(long millis) {
        return millis == 0 ? "Right away" : millis == 60_000 ? "1 minute" : "5 minutes";
    }

    private static void chooseDelay(MainActivity app, Runnable done) {
        Sheet sheet = new Sheet(app);
        for (long delay : DELAYS) {
            sheet.row(R.drawable.ic_lock, delayName(delay), app.lockDelay() == delay ? "\u2713" : null, true, () -> {
                app.setLockDelay(delay);
                done.run();
            });
        }
        sheet.show();
    }

    private static void chooseEngine(MainActivity app, Runnable done) {
        Sheet sheet = new Sheet(app);
        String now = app.store.text("engine", "google");
        for (String[] engine : Links.ENGINES) {
            sheet.row(R.drawable.ic_search, engine[1], engine[0].equals(now) ? "✓" : null, true, () -> {
                app.store.setText("engine", engine[0]);
                done.run();
            });
        }
        sheet.row(R.drawable.ic_link, "My own search engine", now.equals("custom") ? "\u2713" : null, true, () -> ownEngine(app, done));
        sheet.show();
    }

    private static void chooseTextSize(MainActivity app, Runnable done) {
        Sheet sheet = new Sheet(app);
        String now = app.store.text("textZoom", "100");
        for (String size : new String[] {"85", "100", "115", "130", "150"}) {
            sheet.row(R.drawable.ic_text, size + "%", size.equals(now) ? "✓" : null, true, () -> {
                app.store.setText("textZoom", size);
                app.applySettings();
                done.run();
            });
        }
        sheet.show();
    }
}
