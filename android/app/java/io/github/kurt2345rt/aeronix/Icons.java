package io.github.kurt2345rt.aeronix;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Rect;
import android.os.Handler;
import android.os.Looper;
import android.util.Base64;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** Each site's own icon: asked from that site itself, then kept on the phone. */
final class Icons {
    private static final int SIZE = 96;
    private final File dir;
    // Also read by the new tab page's thread.
    private final Map<String, Bitmap> memory = new java.util.concurrent.ConcurrentHashMap<>();
    private final Set<String> asked = new HashSet<>();
    private final Handler screen = new Handler(Looper.getMainLooper());

    private final boolean memoryOnly;

    Icons(File files, boolean memoryOnly) {
        dir = new File(files, "icons");
        this.memoryOnly = memoryOnly;
    }

    private File file(String host) {
        return new File(dir, host.replaceAll("[^a-z0-9.-]", "_") + ".png");
    }

    Bitmap get(String host) {
        Bitmap found = memory.get(host);
        if (found == null && !host.isEmpty()) {
            found = BitmapFactory.decodeFile(file(host).getPath());
            if (found != null) memory.put(host, found);
        }
        return found;
    }

    /** Some sites send a white icon meant for dark places: it gets a dark backing, or it would not show. */
    private static Bitmap visible(Bitmap icon) {
        Bitmap small = Bitmap.createScaledBitmap(icon, 24, 24, true);
        int clear = 0;
        int dark = 0;
        for (int x = 0; x < 24; x++) {
            for (int y = 0; y < 24; y++) {
                int c = small.getPixel(x, y);
                if (Color.alpha(c) < 60) clear++;
                else if (Color.luminance(c) < 0.7f) dark++;
            }
        }
        if (dark > 8) return icon;
        if (clear < 24) return null; // a blank square is no icon
        Bitmap backed = Bitmap.createBitmap(SIZE, SIZE, Bitmap.Config.ARGB_8888);
        Canvas canvas = new Canvas(backed);
        canvas.drawColor(Look.PANEL);
        canvas.drawBitmap(icon, null, new Rect(14, 14, SIZE - 14, SIZE - 14), new Paint(Paint.FILTER_BITMAP_FLAG));
        return backed;
    }

    /** Keeps the biggest icon seen for a site. */
    void put(String host, Bitmap seen) {
        Bitmap icon = seen == null ? null : visible(seen);
        Bitmap old = get(host);
        if (host.isEmpty() || icon == null || (old != null && old.getWidth() >= icon.getWidth())) return;
        memory.put(host, icon);
        if (memoryOnly) return;
        if (!dir.isDirectory() && !dir.mkdirs()) return;
        try (OutputStream out = new FileOutputStream(file(host))) {
            icon.compress(Bitmap.CompressFormat.PNG, 100, out);
        } catch (IOException e) {
            // an icon is only decoration
        }
    }

    /** For a web page: the icon as an inline picture, or an empty text. */
    String inline(String host) {
        Bitmap icon = get(host);
        if (icon == null) return "";
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        icon.compress(Bitmap.CompressFormat.PNG, 100, out);
        return "data:image/png;base64," + Base64.encodeToString(out.toByteArray(), Base64.NO_WRAP);
    }

    /** Fetches the icons that are missing, once, then calls `done` if any arrived. */
    void fetch(List<String> hosts, Runnable done) {
        List<String> missing = new ArrayList<>();
        for (String host : hosts) {
            if (get(host) == null && asked.add(host)) missing.add(host);
        }
        if (missing.isEmpty()) return;
        new Thread(() -> {
            for (String host : missing) {
                Bitmap icon = download("https://" + host + "/apple-touch-icon.png");
                if (icon == null) icon = download("https://" + host + "/favicon.ico");
                if (icon == null) continue;
                Bitmap sized = icon.getWidth() > SIZE ? Bitmap.createScaledBitmap(icon, SIZE, SIZE, true) : icon;
                screen.post(() -> {
                    put(host, sized);
                    done.run();
                });
            }
        }, "icons").start();
    }

    private static Bitmap download(String address) {
        HttpURLConnection connection = null;
        try {
            connection = (HttpURLConnection) new URL(address).openConnection();
            connection.setConnectTimeout(8000);
            connection.setReadTimeout(8000);
            if (connection.getResponseCode() != 200) return null;
            try (InputStream in = connection.getInputStream()) {
                ByteArrayOutputStream out = new ByteArrayOutputStream();
                byte[] block = new byte[16384];
                for (int n; (n = in.read(block)) > 0; ) {
                    out.write(block, 0, n);
                    if (out.size() > 1024 * 1024) return null;
                }
                byte[] bytes = out.toByteArray();
                return BitmapFactory.decodeByteArray(bytes, 0, bytes.length);
            }
        } catch (IOException e) {
            return null;
        } finally {
            if (connection != null) connection.disconnect();
        }
    }
}
