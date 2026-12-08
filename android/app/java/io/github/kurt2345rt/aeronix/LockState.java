package io.github.kurt2345rt.aeronix;

import android.content.Context;
import android.os.SystemClock;
import android.provider.Settings;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;

/**
 * Whether the app lock is on, and when Aeronix was last in view. Kept in a file that is read afresh
 * every time, because private tabs run in a process of their own.
 */
final class LockState {
    /** Moving between our own screens takes this long at most. */
    private static final long BLINK = 3000;

    private final File file;
    private final int boot;
    private final boolean first;

    LockState(Context context, boolean onBefore) {
        file = new File(context.getFilesDir(), "lock");
        boot = Settings.Global.getInt(context.getContentResolver(), Settings.Global.BOOT_COUNT, 0);
        first = onBefore; // an earlier version kept the switch elsewhere
    }

    /** on, delay in milliseconds, boot number, time last seen */
    private long[] read() {
        try {
            String[] parts = new String(Files.readAllBytes(file.toPath()), StandardCharsets.US_ASCII).trim().split(" ");
            return new long[] {Long.parseLong(parts[0]), Long.parseLong(parts[1]), Long.parseLong(parts[2]), Long.parseLong(parts[3])};
        } catch (IOException | RuntimeException e) {
            return new long[] {first ? 1 : 0, 0, 0, 0};
        }
    }

    private void write(long[] v) {
        try {
            File fresh = new File(file.getPath() + ".new");
            Files.write(fresh.toPath(), (v[0] + " " + v[1] + " " + v[2] + " " + v[3]).getBytes(StandardCharsets.US_ASCII));
            Files.move(fresh.toPath(), file.toPath(), StandardCopyOption.REPLACE_EXISTING);
        } catch (IOException e) {
            file.delete(); // unreadable state means locked
        }
    }

    boolean isOn() {
        return read()[0] == 1;
    }

    void setOn(boolean on) {
        write(new long[] {on ? 1 : 0, read()[1], boot, SystemClock.elapsedRealtime()});
    }

    long delay() {
        return read()[1];
    }

    void setDelay(long millis) {
        long[] v = read();
        v[1] = millis;
        write(v);
    }

    /** Remembers that the owner is here now; `allowance` covers a file picker we opened ourselves. */
    void seenNow(long allowance) {
        long[] v = read();
        v[2] = boot;
        v[3] = SystemClock.elapsedRealtime() + allowance;
        write(v);
    }

    /** The next look at any of our screens must ask again. */
    void forget() {
        long[] v = read();
        v[3] = 0;
        write(v);
    }

    boolean expired() {
        long[] v = read();
        return v[2] != boot || v[3] == 0 || SystemClock.elapsedRealtime() - v[3] > v[1] + BLINK;
    }
}
