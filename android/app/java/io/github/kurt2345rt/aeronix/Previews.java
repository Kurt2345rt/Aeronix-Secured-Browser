package io.github.kurt2345rt.aeronix;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Rect;
import android.os.Handler;
import android.os.Looper;
import android.view.PixelCopy;
import android.view.View;
import android.view.Window;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.util.HashSet;
import java.util.List;
import java.util.Set;

/** The small pictures of each tab's page, kept in the app's own cache. */
final class Previews {
    private final File dir;

    Previews(File cache) {
        dir = new File(cache, "previews");
    }

    private File file(String url) {
        return new File(dir, Integer.toHexString(url.hashCode()) + "-" + url.length() + ".jpg");
    }

    private File iconFile(String url) {
        return new File(dir, file(url).getName() + ".icon");
    }

    /** Copies what `view` shows on screen right now, at a third of its size. */
    void capture(Window window, View view, Tab tab, Runnable after) {
        int width = view.getWidth();
        int height = view.getHeight();
        if (width < 3 || height < 3 || !view.isAttachedToWindow()) {
            after.run();
            return;
        }
        int[] at = new int[2];
        view.getLocationInWindow(at);
        Bitmap picture = Bitmap.createBitmap(width / 3, height / 3, Bitmap.Config.ARGB_8888);
        try {
            PixelCopy.request(window, new Rect(at[0], at[1], at[0] + width, at[1] + height), picture, result -> {
                if (result == PixelCopy.SUCCESS) {
                    tab.preview = picture;
                    tab.previewChanged = true;
                }
                after.run();
            }, new Handler(Looper.getMainLooper()));
        } catch (IllegalArgumentException e) {
            after.run(); // the window is not on screen
        }
    }

    /** A tab reopened after a restart gets its last picture back. */
    void restore(Tab tab) {
        if (tab.url == null) return;
        tab.preview = BitmapFactory.decodeFile(file(tab.url).getPath());
        tab.icon = BitmapFactory.decodeFile(iconFile(tab.url).getPath());
    }

    /** Saves the open tabs' pictures and removes those of closed tabs. */
    void save(List<Tab> tabs) {
        if (!dir.isDirectory() && !dir.mkdirs()) return;
        Set<String> wanted = new HashSet<>();
        for (Tab tab : tabs) {
            if (tab.url == null) continue;
            File target = file(tab.url);
            wanted.add(target.getName());
            wanted.add(iconFile(tab.url).getName());
            if (tab.icon != null) {
                try (OutputStream out = new FileOutputStream(iconFile(tab.url))) {
                    tab.icon.compress(Bitmap.CompressFormat.PNG, 100, out);
                } catch (IOException e) {
                    // a missing icon does no harm
                }
            }
            if (tab.preview == null || (!tab.previewChanged && target.exists())) continue;
            try (OutputStream out = new FileOutputStream(target)) {
                tab.preview.compress(Bitmap.CompressFormat.JPEG, 80, out);
                tab.previewChanged = false;
            } catch (IOException e) {
                // the picture is only a convenience
            }
        }
        File[] all = dir.listFiles();
        if (all == null) return;
        for (File old : all) {
            if (!wanted.contains(old.getName())) old.delete();
        }
    }

    void clear() {
        File[] all = dir.listFiles();
        if (all == null) return;
        for (File old : all) old.delete();
    }
}
