package io.github.kurt2345rt.aeronix;

import android.app.AlertDialog;
import android.content.Context;
import android.text.format.DateUtils;
import android.view.Gravity;
import android.view.View;
import android.widget.LinearLayout;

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
        fillSettings(app, screen);
        return screen;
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

    private static void fillSettings(MainActivity app, Screen screen) {
        screen.content.removeAllViews();
        Runnable again = () -> fillSettings(app, screen);

        LinearLayout general = group(app, screen, "General");
        general.addView(Look.row(app, R.drawable.ic_search, "Search engine", null, Links.engine(app.store.text("engine", "google"))[1], () -> chooseEngine(app, again)));
        general.addView(Look.row(app, R.drawable.ic_text, "Page text size", null, app.store.text("textZoom", "100") + "%", () -> chooseTextSize(app, again)));
        general.addView(Look.row(app, R.drawable.ic_check, "Make default browser", null, null, app::makeDefault));

        LinearLayout shields = group(app, screen, "Shields");
        shields.addView(setting(app, R.drawable.ic_shield, "ads", "Block ads and trackers", "EasyList, EasyPrivacy and Aeronix's own list"));
        shields.addView(setting(app, R.drawable.ic_lock, "https", "Always use secure connections", "Turns http links into https"));
        shields.addView(setting(app, R.drawable.ic_link, "cleanLinks", "Clean tracking from links", "Removes codes like utm_ and fbclid"));
        shields.addView(setting(app, R.drawable.ic_popup, "popups", "Block pop-ups", "Only windows you tap are opened"));
        shields.addView(setting(app, R.drawable.ic_cookie, "cookies", "Block other sites' cookies", "Stops companies following you between sites"));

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
        data.addView(setting(app, R.drawable.ic_reload, "fresh", "Start fresh every time", "Forgets tabs, history and cookies when Aeronix starts"));
        data.addView(Look.row(app, R.drawable.ic_trash, "Clear browsing data", "History, cookies, site data and cache", null, app::clearData));

        LinearLayout about = group(app, screen, "About");
        about.addView(Look.row(app, R.drawable.ic_info, "Aeronix Browser for Android", "Version 0.1.0 (test)", null, null));
        about.addView(Look.row(app, R.drawable.ic_link, "Source code and updates", "github.com/Kurt2345rt", null, () -> {
            app.closeScreen();
            app.go("https://github.com/Kurt2345rt/Aeronix-Secured-Browser");
        }));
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
