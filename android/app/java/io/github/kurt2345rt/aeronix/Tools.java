package io.github.kurt2345rt.aeronix;

import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.ContentValues;
import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Rect;
import android.net.Uri;
import android.os.Environment;
import android.os.Handler;
import android.os.Looper;
import android.print.PrintAttributes;
import android.print.PrintManager;
import android.provider.MediaStore;
import android.text.Html;
import android.view.PixelCopy;
import android.view.View;
import android.view.Window;
import android.webkit.CookieManager;
import android.webkit.WebStorage;
import android.webkit.WebView;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** The things in "Page tools" and the tab menu that do one job each. */
final class Tools {
    static void copyLink(MainActivity app, String url) {
        app.getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("link", Links.forCopy(url)));
        app.say("Link copied without trackers.");
    }

    /** What is known about a site, said plainly. */
    static void safety(MainActivity app, String url, int blocked, boolean shields) {
        String host = Links.hostOf(url);
        Sheet sheet = new Sheet(app);
        sheet.add(Look.row(app, R.drawable.ic_shield, "Site safety check", Links.shortHost(url), null, null));
        boolean secure = url.startsWith("https:");
        sheet.add(Look.row(app, secure ? R.drawable.ic_check : R.drawable.ic_warning, secure ? "Encrypted connection" : "Not encrypted",
                secure ? "Others on the network cannot read it" : "Others on your network can read it", null, null));
        String found = Rules.warning(host);
        sheet.add(Look.row(app, found == null ? R.drawable.ic_check : R.drawable.ic_warning,
                found == null ? "Not on the dangerous-site list" : found.startsWith("2") ? "Dangerous site" : "Looks suspicious",
                found == null ? null : found.substring(found.indexOf('|') + 1), null, null));
        sheet.add(Look.row(app, shields ? R.drawable.ic_check : R.drawable.ic_warning, shields ? "Shields are on" : "Shields are off here",
                shields ? "Ads and trackers blocked on this page: " + blocked : null, null, null));
        sheet.add(Look.row(app, R.drawable.ic_info, "A site with no warnings can still be unsafe.", null, null, null));
        sheet.show();
    }

    static void print(MainActivity app, WebView web, String title) {
        PrintManager printer = app.getSystemService(PrintManager.class);
        String name = title.isEmpty() ? "Web page" : title;
        printer.print(name, web.createPrintDocumentAdapter(name), new PrintAttributes.Builder().build());
    }

    /** What the page shows now, saved with your other pictures. */
    static void screenshot(MainActivity app, Window window, View view) {
        int width = view.getWidth();
        int height = view.getHeight();
        if (width < 3 || height < 3) return;
        int[] at = new int[2];
        view.getLocationInWindow(at);
        Bitmap picture = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
        try {
            PixelCopy.request(window, new Rect(at[0], at[1], at[0] + width, at[1] + height), picture, result -> {
                if (result == PixelCopy.SUCCESS && keep(app, picture)) app.say("Screenshot saved in Pictures, folder Aeronix.");
                else app.say("The screenshot could not be taken.");
            }, new Handler(Looper.getMainLooper()));
        } catch (IllegalArgumentException e) {
            app.say("The screenshot could not be taken.");
        }
    }

    private static boolean keep(Context context, Bitmap picture) {
        ContentValues about = new ContentValues();
        about.put(MediaStore.Images.Media.DISPLAY_NAME, "Aeronix-" + System.currentTimeMillis() + ".png");
        about.put(MediaStore.Images.Media.MIME_TYPE, "image/png");
        about.put(MediaStore.Images.Media.RELATIVE_PATH, Environment.DIRECTORY_PICTURES + "/Aeronix");
        Uri where = context.getContentResolver().insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, about);
        if (where == null) return false;
        try (OutputStream out = context.getContentResolver().openOutputStream(where)) {
            return out != null && picture.compress(Bitmap.CompressFormat.PNG, 100, out);
        } catch (IOException e) {
            context.getContentResolver().delete(where, null, null);
            return false;
        }
    }

    /** Cookies and stored data of one site. The page's own storage is cleared by the caller. */
    static void forgetSiteData(String url) {
        String host = Links.hostOf(url);
        String site = Guard.site(url);
        CookieManager cookies = CookieManager.getInstance();
        for (String name : new String[] {host, site, "www." + site, "m." + site}) {
            String address = "https://" + name + "/";
            String all = cookies.getCookie(address);
            if (all != null) {
                for (String one : all.split(";")) {
                    String key = one.split("=", 2)[0].trim();
                    String gone = key + "=; Max-Age=0; Path=/; Secure";
                    cookies.setCookie(address, gone);
                    cookies.setCookie(address, gone + "; Domain=" + name);
                    cookies.setCookie(address, gone + "; Domain=" + site);
                }
            }
            WebStorage.getInstance().deleteOrigin("https://" + name);
        }
        cookies.flush();
    }

    private static final Pattern LINK = Pattern.compile("<a\\s[^>]*?href\\s*=\\s*\"(https?://[^\"]+)\"[^>]*>(.*?)</a>", Pattern.CASE_INSENSITIVE | Pattern.DOTALL);

    /** A bookmarks file as other browsers export it. Only web addresses are taken. */
    static void importBookmarks(MainActivity app, Uri file) {
        new Thread(() -> {
            String text = read(app, file);
            app.runOnUiThread(() -> {
                if (text == null) {
                    app.say("That file could not be read.");
                    return;
                }
                List<Store.Page> all = app.store.pages("bookmarks");
                Set<String> have = new HashSet<>();
                for (Store.Page p : all) have.add(p.url);
                int added = 0;
                for (Matcher m = LINK.matcher(text); m.find() && all.size() < 2000; ) {
                    String url = Html.fromHtml(m.group(1), Html.FROM_HTML_MODE_LEGACY).toString();
                    if (url.length() > 2000 || !have.add(url)) continue;
                    String title = Html.fromHtml(m.group(2), Html.FROM_HTML_MODE_LEGACY).toString().trim();
                    all.add(new Store.Page(url, title.length() > 200 ? title.substring(0, 200) : title));
                    added++;
                }
                app.store.save("bookmarks", all);
                app.say(added == 0 ? "No new bookmarks were found in that file." : added == 1 ? "1 bookmark added." : added + " bookmarks added.");
            });
        }, "bookmarks").start();
    }

    private static String read(Context context, Uri file) {
        try (InputStream in = context.getContentResolver().openInputStream(file)) {
            if (in == null) return null;
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] block = new byte[16384];
            for (int n; (n = in.read(block)) > 0; ) {
                out.write(block, 0, n);
                if (out.size() > 5 * 1024 * 1024) return null;
            }
            return new String(out.toByteArray(), StandardCharsets.UTF_8);
        } catch (IOException | SecurityException e) {
            return null;
        }
    }
}
