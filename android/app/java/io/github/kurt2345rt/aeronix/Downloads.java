package io.github.kurt2345rt.aeronix;

import android.app.AlertDialog;
import android.app.DownloadManager;
import android.content.ClipData;
import android.content.ContentValues;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.res.ColorStateList;
import android.database.Cursor;
import android.graphics.drawable.ClipDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.LayerDrawable;
import android.net.Uri;
import android.provider.MediaStore;
import android.provider.OpenableColumns;
import android.provider.Settings;
import android.text.InputType;
import android.text.format.DateUtils;
import android.text.format.Formatter;
import android.view.Gravity;
import android.view.View;
import android.webkit.MimeTypeMap;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.TextView;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;

import static io.github.kurt2345rt.aeronix.Look.SNUG;
import static io.github.kurt2345rt.aeronix.Look.WIDE;
import static io.github.kurt2345rt.aeronix.Look.dp;

/**
 * The Downloads screen: what came down, how far it is, and what to do with it. Android's own
 * download service still does the downloading, so a file carries on when Aeronix is closed.
 */
final class Downloads {
    private static final String APK = "application/vnd.android.package-archive";
    private static final int KEPT = 200;
    /** Downloads made in private tabs are remembered only while the private window lives. */
    private static final List<Item> secretItems = new ArrayList<>();

    private static final class Item {
        long id;
        String name = "";
        String url = "";
        long time;
        long size;
        /** The finished file; empty while it is still coming. */
        String file = "";
        // Asked again each time, never saved.
        int status;
        long got;
        long total;
        boolean gone;
    }

    /** The parts of a card that move while a file downloads. */
    private static final class Moving {
        TextView status;
        ProgressBar bar;
    }

    private final MainActivity app;
    private final boolean secret;
    private final SharedPreferences prefs;
    private final Map<Long, Moving> moving = new HashMap<>();
    private String drawn = "";

    Downloads(MainActivity app, boolean secret) {
        this.app = app;
        this.secret = secret;
        prefs = app.getSharedPreferences("downloads", Context.MODE_PRIVATE);
    }

    private DownloadManager manager() {
        return app.getSystemService(DownloadManager.class);
    }

    // ---------------------------------------------------------------- the list

    /** A download that has just been started. */
    void added(long id, String name, String url) {
        List<Item> all = load();
        // The first list is read from Android, which already knows this one.
        all.removeIf(i -> i.id == id);
        Item item = new Item();
        item.id = id;
        item.name = name;
        item.url = url;
        item.time = System.currentTimeMillis();
        all.add(0, item);
        while (all.size() > KEPT) all.remove(all.size() - 1);
        save(all);
    }

    private List<Item> load() {
        if (secret) return new ArrayList<>(secretItems);
        List<Item> all = new ArrayList<>();
        if (!prefs.contains("items")) {
            // Files downloaded before there was a list.
            try (Cursor c = manager().query(new DownloadManager.Query())) {
                while (c != null && c.moveToNext()) {
                    Item item = new Item();
                    item.id = c.getLong(c.getColumnIndexOrThrow(DownloadManager.COLUMN_ID));
                    item.name = String.valueOf(c.getString(c.getColumnIndexOrThrow(DownloadManager.COLUMN_TITLE)));
                    item.url = String.valueOf(c.getString(c.getColumnIndexOrThrow(DownloadManager.COLUMN_URI)));
                    item.time = c.getLong(c.getColumnIndexOrThrow(DownloadManager.COLUMN_LAST_MODIFIED_TIMESTAMP));
                    if (item.name.isEmpty()) item.name = String.valueOf(Uri.parse(item.url).getLastPathSegment());
                    all.add(0, item);
                }
            }
            save(all);
            return all;
        }
        try {
            JSONArray saved = new JSONArray(prefs.getString("items", "[]"));
            for (int i = 0; i < saved.length(); i++) {
                JSONObject one = saved.getJSONObject(i);
                Item item = new Item();
                item.id = one.getLong("i");
                item.name = one.optString("n");
                item.url = one.optString("u");
                item.time = one.optLong("w");
                item.size = one.optLong("s");
                item.file = one.optString("f");
                all.add(item);
            }
        } catch (JSONException e) {
            all.clear();
        }
        return all;
    }

    private void save(List<Item> all) {
        if (secret) {
            secretItems.clear();
            secretItems.addAll(all);
            return;
        }
        JSONArray out = new JSONArray();
        try {
            for (Item i : all) out.put(new JSONObject().put("i", i.id).put("n", i.name).put("u", i.url).put("w", i.time).put("s", i.size).put("f", i.file));
        } catch (JSONException e) {
            return;
        }
        prefs.edit().putString("items", out.toString()).apply();
    }

    /** Asks Android how the unfinished ones are doing. */
    private void ask(List<Item> all) {
        boolean changed = false;
        for (Item item : all) {
            if (!item.file.isEmpty()) {
                item.status = DownloadManager.STATUS_SUCCESSFUL;
                continue;
            }
            item.status = DownloadManager.STATUS_FAILED;
            try (Cursor c = manager().query(new DownloadManager.Query().setFilterById(item.id))) {
                if (c == null || !c.moveToFirst()) continue;
                item.status = c.getInt(c.getColumnIndexOrThrow(DownloadManager.COLUMN_STATUS));
                item.got = c.getLong(c.getColumnIndexOrThrow(DownloadManager.COLUMN_BYTES_DOWNLOADED_SO_FAR));
                item.total = c.getLong(c.getColumnIndexOrThrow(DownloadManager.COLUMN_TOTAL_SIZE_BYTES));
                if (item.status != DownloadManager.STATUS_SUCCESSFUL) continue;
                String media = c.getString(c.getColumnIndexOrThrow(DownloadManager.COLUMN_MEDIAPROVIDER_URI));
                Uri file = media != null ? Uri.parse(media) : manager().getUriForDownloadedFile(item.id);
                if (file == null) continue;
                item.file = file.toString();
                item.size = Math.max(item.got, item.total);
                // Android adds a number when the name was taken.
                String local = c.getString(c.getColumnIndexOrThrow(DownloadManager.COLUMN_LOCAL_URI));
                String real = local == null ? null : Uri.parse(local).getLastPathSegment();
                if (real != null) item.name = real;
                changed = true;
            }
        }
        if (changed) save(all);
    }

    /** The name the phone has for a finished file, or null when the file is no longer there. */
    private String nameNow(String file) {
        try (Cursor c = app.getContentResolver().query(Uri.parse(file), new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) {
            return c != null && c.moveToFirst() ? c.getString(0) : null;
        } catch (Exception e) {
            return null;
        }
    }

    // ---------------------------------------------------------------- the screen

    Screen screen() {
        Screen screen = new Screen(app, "Downloads", app::closeScreen);
        screen.action("Clear list", () -> app.show(new AlertDialog.Builder(app)
                .setTitle("Clear the list?")
                .setMessage("Your files stay on the phone. Downloads still running are kept.")
                .setPositiveButton("Clear", (d, which) -> {
                    List<Item> all = load();
                    ask(all);
                    all.removeIf(i -> !running(i));
                    save(all);
                    fill(screen, all);
                })
                .setNegativeButton("Cancel", null)));
        List<Item> all = load();
        ask(all);
        fill(screen, all);
        screen.postDelayed(new Runnable() {
            @Override
            public void run() {
                if (!screen.isAttachedToWindow()) return;
                List<Item> now = load();
                ask(now);
                if (shape(now).equals(drawn)) move(now);
                else fill(screen, now);
                screen.postDelayed(this, 600);
            }
        }, 600);
        return screen;
    }

    private static boolean running(Item item) {
        return item.status == DownloadManager.STATUS_RUNNING || item.status == DownloadManager.STATUS_PENDING || item.status == DownloadManager.STATUS_PAUSED;
    }

    /** What decides which cards and buttons there are. Numbers moving does not count. */
    private static String shape(List<Item> all) {
        StringBuilder out = new StringBuilder();
        for (Item i : all) out.append(i.id).append(':').append(running(i) ? 'r' : i.status == DownloadManager.STATUS_SUCCESSFUL ? 'd' : 'f').append(i.name).append(';');
        return out.toString();
    }

    private void fill(Screen screen, List<Item> all) {
        screen.content.removeAllViews();
        moving.clear();
        boolean renamed = false;
        for (Item item : all) {
            if (item.file.isEmpty()) continue;
            String name = nameNow(item.file);
            item.gone = name == null;
            if (name != null && !name.equals(item.name)) {
                item.name = name;
                renamed = true;
            }
        }
        if (renamed) save(all);
        drawn = shape(all);
        if (all.isEmpty()) {
            screen.empty(R.drawable.ic_download, "No downloads yet", "Files you download are listed here. You can open, share, rename or install them.");
            return;
        }
        for (Item item : all) {
            LinearLayout.LayoutParams place = new LinearLayout.LayoutParams(WIDE, SNUG);
            place.topMargin = dp(app, 10);
            screen.content.addView(card(screen, item), place);
        }
    }

    private void move(List<Item> all) {
        for (Item item : all) {
            Moving m = moving.get(item.id);
            if (m == null) continue;
            m.status.setText(line(item));
            if (item.total > 0) m.bar.setProgress((int) (item.got * 1000 / item.total), true);
        }
    }

    private String line(Item item) {
        if (running(item)) {
            String state = item.status == DownloadManager.STATUS_PAUSED ? "Waiting for the network" : item.status == DownloadManager.STATUS_PENDING ? "Starting" : "Downloading";
            if (item.total > 0) return item.got * 100 / item.total + "%  ·  " + Formatter.formatShortFileSize(app, item.got) + " of " + Formatter.formatShortFileSize(app, item.total);
            return item.got > 0 ? state + "  ·  " + Formatter.formatShortFileSize(app, item.got) : state;
        }
        if (item.status != DownloadManager.STATUS_SUCCESSFUL) return "Download failed";
        if (item.gone) return "The file was moved or deleted";
        String when = System.currentTimeMillis() - item.time < DateUtils.MINUTE_IN_MILLIS ? "Just now"
                : DateUtils.getRelativeTimeSpanString(item.time, System.currentTimeMillis(), DateUtils.MINUTE_IN_MILLIS).toString();
        String host = Links.hostOf(item.url);
        return Formatter.formatShortFileSize(app, item.size) + "  ·  " + when + (host.isEmpty() ? "" : "  ·  " + host);
    }

    private static String ending(String name) {
        int dot = name.lastIndexOf('.');
        return dot < 0 ? "" : name.substring(dot + 1).toLowerCase(Locale.ROOT);
    }

    private static String type(String name) {
        String ending = ending(name);
        if (ending.equals("apk")) return APK;
        String known = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ending);
        return known != null ? known : "application/octet-stream";
    }

    private static int colour(String type) {
        if (type.equals(APK)) return 0xff2dd4bf;
        if (type.startsWith("image/")) return 0xffa78bfa;
        if (type.startsWith("video/")) return 0xfff472b6;
        if (type.startsWith("audio/")) return 0xfffb923c;
        if (type.startsWith("text/") || type.contains("pdf") || type.contains("document") || type.contains("sheet")) return 0xff60a5fa;
        if (type.contains("zip") || type.contains("compressed")) return 0xfffacc15;
        return 0xff94a3b8;
    }

    private View card(Screen screen, Item item) {
        LinearLayout card = Look.card(app);
        card.setPadding(dp(app, 12), dp(app, 12), dp(app, 12), dp(app, 12));

        LinearLayout top = new LinearLayout(app);
        top.setGravity(Gravity.CENTER_VERTICAL);
        int colour = colour(type(item.name));
        String ending = ending(item.name);
        TextView mark = Look.bold(app, ending.isEmpty() ? "FILE" : ending.substring(0, Math.min(4, ending.length())).toUpperCase(Locale.ROOT), 10, colour);
        mark.setGravity(Gravity.CENTER);
        mark.setBackground(Look.box(colour & 0x00ffffff | 0x2e000000, dp(app, 13)));
        top.addView(mark, new LinearLayout.LayoutParams(dp(app, 42), dp(app, 42)));
        LinearLayout text = new LinearLayout(app);
        text.setOrientation(LinearLayout.VERTICAL);
        text.setPadding(dp(app, 12), 0, 0, 0);
        text.addView(Look.oneLine(app, item.name, 15, Look.TEXT));
        TextView status = Look.words(app, line(item), 11, item.status == DownloadManager.STATUS_FAILED ? Look.RED : Look.MUTED);
        text.addView(status);
        top.addView(text, new LinearLayout.LayoutParams(0, SNUG, 1));
        card.addView(top);

        LinearLayout actions = new LinearLayout(app);
        if (running(item)) {
            ProgressBar bar = bar();
            if (item.total > 0) bar.setProgress((int) (item.got * 1000 / item.total));
            LinearLayout.LayoutParams under = new LinearLayout.LayoutParams(WIDE, dp(app, 7));
            under.topMargin = dp(app, 11);
            card.addView(bar, under);
            Moving m = new Moving();
            m.status = status;
            m.bar = bar;
            moving.put(item.id, m);
            action(actions, "Cancel", Look.RED, () -> {
                manager().remove(item.id);
                forget(screen, item);
            });
        } else if (item.status == DownloadManager.STATUS_SUCCESSFUL && !item.gone) {
            boolean isApp = type(item.name).equals(APK);
            action(actions, isApp ? "Install" : "Open", Look.CYAN, () -> {
                if (isApp) install(item);
                else open(item);
            });
            action(actions, "Share", Look.TEXT, () -> share(item));
            action(actions, "Rename", Look.TEXT, () -> rename(screen, item));
            action(actions, "Delete", Look.RED, () -> delete(screen, item));
        } else {
            action(actions, "Remove", Look.TEXT, () -> forget(screen, item));
        }
        LinearLayout.LayoutParams row = new LinearLayout.LayoutParams(WIDE, SNUG);
        row.topMargin = dp(app, 11);
        card.addView(actions, row);
        return card;
    }

    private ProgressBar bar() {
        ProgressBar bar = new ProgressBar(app, null, android.R.attr.progressBarStyleHorizontal);
        GradientDrawable track = Look.box(Look.LINE, dp(app, 4));
        GradientDrawable fill = new GradientDrawable(GradientDrawable.Orientation.LEFT_RIGHT, new int[] {Look.ACCENT, Look.CYAN});
        fill.setCornerRadius(dp(app, 4));
        LayerDrawable layers = new LayerDrawable(new Drawable[] {track, new ClipDrawable(fill, Gravity.START, ClipDrawable.HORIZONTAL)});
        layers.setId(0, android.R.id.background);
        layers.setId(1, android.R.id.progress);
        bar.setProgressDrawable(layers);
        bar.setProgressTintList((ColorStateList) null);
        bar.setMax(1000);
        return bar;
    }

    /** One of the buttons under a download. */
    private void action(LinearLayout row, String label, int colour, Runnable run) {
        TextView button = Look.bold(app, label, 12, colour);
        button.setGravity(Gravity.CENTER);
        button.setBackground(Look.box(Look.RAISED, dp(app, 16)));
        button.setOnClickListener(v -> run.run());
        LinearLayout.LayoutParams share = new LinearLayout.LayoutParams(0, dp(app, 34), 1);
        if (row.getChildCount() > 0) share.leftMargin = dp(app, 7);
        row.addView(button, share);
    }

    private void forget(Screen screen, Item item) {
        List<Item> all = load();
        all.removeIf(i -> i.id == item.id);
        save(all);
        ask(all);
        fill(screen, all);
    }

    // ---------------------------------------------------------------- what can be done with a file

    private void start(Intent intent, String sorry) {
        try {
            app.startActivity(intent);
        } catch (Exception e) {
            app.say(sorry);
        }
    }

    private void open(Item item) {
        start(new Intent(Intent.ACTION_VIEW).setDataAndType(Uri.parse(item.file), type(item.name)).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION),
                "No app on this phone can open this kind of file.");
    }

    private void share(Item item) {
        Uri file = Uri.parse(item.file);
        Intent send = new Intent(Intent.ACTION_SEND).setType(type(item.name)).putExtra(Intent.EXTRA_STREAM, file).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        send.setClipData(ClipData.newRawUri(item.name, file));
        start(Intent.createChooser(send, "Share " + item.name), "The file could not be shared.");
    }

    /** Android shows its own installer, and asks the first time whether Aeronix may use it. */
    private void install(Item item) {
        if (!app.getPackageManager().canRequestPackageInstalls()) {
            app.show(new AlertDialog.Builder(app)
                    .setTitle("Allow installing apps?")
                    .setMessage("Android asks you this once. Turn on \"Allow from this source\" for Aeronix, come back, and press Install again.")
                    .setPositiveButton("Open settings", (d, which) -> start(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + app.getPackageName())), "Open Settings and allow Aeronix to install apps."))
                    .setNegativeButton("Cancel", null));
            return;
        }
        String host = Links.hostOf(item.url);
        app.show(new AlertDialog.Builder(app)
                .setTitle("Install this app?")
                .setMessage(item.name + (host.isEmpty() ? "" : "\n\nfrom " + host) + "\n\nAn app can read and change things on your phone. Only install apps from people you trust.")
                .setPositiveButton("Install", (d, which) -> start(new Intent(Intent.ACTION_VIEW).setDataAndType(Uri.parse(item.file), APK).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION),
                        "Android could not open this app file."))
                .setNegativeButton("Cancel", null));
    }

    /** A name the phone accepts, keeping the old ending when none is typed. */
    private static String tidy(String typed, String old) {
        String name = typed.replaceAll("[\\\\/:*?\"<>|\\p{Cntrl}]", "").trim();
        while (name.startsWith(".")) name = name.substring(1);
        if (name.length() > 120) name = name.substring(name.length() - 120);
        if (name.isEmpty()) return old;
        return ending(name).isEmpty() && !ending(old).isEmpty() ? name + "." + ending(old) : name;
    }

    private void rename(Screen screen, Item item) {
        EditText box = new EditText(app);
        box.setSingleLine(true);
        box.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        box.setText(item.name);
        int dot = item.name.lastIndexOf('.');
        box.setSelection(0, dot > 0 ? dot : item.name.length());
        FrameLayout around = new FrameLayout(app);
        around.setPadding(dp(app, 20), dp(app, 8), dp(app, 20), 0);
        around.addView(box);
        app.show(new AlertDialog.Builder(app)
                .setTitle("Rename")
                .setView(around)
                .setPositiveButton("Rename", (d, which) -> {
                    String name = tidy(box.getText().toString(), item.name);
                    if (name.equals(item.name)) return;
                    ContentValues values = new ContentValues();
                    values.put(MediaStore.MediaColumns.DISPLAY_NAME, name);
                    boolean done = false;
                    try {
                        done = app.getContentResolver().update(Uri.parse(item.file), values, null, null) > 0;
                    } catch (Exception e) {
                        // said below
                    }
                    if (!done) {
                        app.say("Android did not let Aeronix rename this file.");
                        return;
                    }
                    List<Item> all = load();
                    for (Item i : all) {
                        if (i.id == item.id) i.name = name;
                    }
                    save(all);
                    ask(all);
                    fill(screen, all);
                })
                .setNegativeButton("Cancel", null));
        box.requestFocus();
    }

    private void delete(Screen screen, Item item) {
        app.show(new AlertDialog.Builder(app)
                .setTitle("Delete this file?")
                .setMessage(item.name + "\n\nIt is removed from your phone for good.")
                .setPositiveButton("Delete", (d, which) -> {
                    try {
                        app.getContentResolver().delete(Uri.parse(item.file), null, null);
                    } catch (Exception e) {
                        // checked below
                    }
                    manager().remove(item.id);
                    if (nameNow(item.file) != null) {
                        app.say("Android did not let Aeronix delete this file.");
                        return;
                    }
                    forget(screen, item);
                })
                .setNegativeButton("Cancel", null));
    }
}
