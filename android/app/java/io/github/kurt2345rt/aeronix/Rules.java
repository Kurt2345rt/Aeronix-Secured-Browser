package io.github.kurt2345rt.aeronix;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;

/** The safety rules in the native library, and the daily download of the lists they read. */
final class Rules {
    static {
        System.loadLibrary("aeronix");
    }

    static native void load(String dir);

    static native boolean blocks(String address, String page, String kind);

    /** "level|reason" for a dangerous host (2: dangerous, 1: suspicious), or null. */
    static native String warning(String host);

    static native boolean isLocal(String host);

    /** Weather, places, news or holidays for the new tab page, as JSON. Not for the screen's thread. */
    static native String ask(String kind, String a, String b);

    /** The download the native code asks for: https only, no cookies, nothing about you. */
    @SuppressWarnings("unused") // called from the native library
    static String get(String address) {
        HttpURLConnection connection = null;
        try {
            if (!address.startsWith("https://")) return null;
            connection = (HttpURLConnection) new URL(address).openConnection();
            connection.setConnectTimeout(12000);
            connection.setReadTimeout(12000);
            connection.setRequestProperty("User-Agent", "AeronixBrowser");
            if (connection.getResponseCode() != 200) return null;
            byte[] bytes = readAll(connection.getInputStream());
            return bytes == null || bytes.length > 3 << 20 ? null : new String(bytes, StandardCharsets.UTF_8);
        } catch (Exception e) {
            return null;
        } finally {
            if (connection != null) connection.disconnect();
        }
    }

    private static final long A_DAY = 24L * 60 * 60 * 1000;
    private static final int LARGEST = 60 * 1024 * 1024;

    /** Reads the saved lists, then fetches any that are missing or old. Not for the screen's thread. */
    static void update(File dir) {
        if (!dir.isDirectory() && !dir.mkdirs()) return;
        load(dir.getPath());
        boolean changed = fetch(new File(dir, "easylist.txt"), "https://easylist.to/easylist/easylist.txt", true);
        changed |= fetch(new File(dir, "easyprivacy.txt"), "https://easylist.to/easylist/easyprivacy.txt", true);
        changed |= fetch(new File(dir, "phishing.txt"), "https://raw.githubusercontent.com/Phishing-Database/Phishing.Database/master/phishing-domains-ACTIVE.txt", false);
        if (changed) load(dir.getPath());
    }

    private static boolean fetch(File file, String address, boolean adList) {
        if (file.exists() && System.currentTimeMillis() - file.lastModified() < A_DAY) return false;
        HttpURLConnection connection = null;
        try {
            connection = (HttpURLConnection) new URL(address).openConnection();
            connection.setConnectTimeout(20000);
            connection.setReadTimeout(30000);
            if (connection.getResponseCode() != 200) return false;
            byte[] bytes = readAll(connection.getInputStream());
            if (bytes == null || !looksRight(bytes, adList)) return false;
            File fresh = new File(file.getPath() + ".new");
            try (OutputStream out = new FileOutputStream(fresh)) {
                out.write(bytes);
            }
            return fresh.renameTo(file);
        } catch (IOException e) {
            return false; // no internet: keep the old list
        } finally {
            if (connection != null) connection.disconnect();
        }
    }

    private static byte[] readAll(InputStream in) throws IOException {
        try (InputStream source = in) {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            byte[] block = new byte[65536];
            for (int n; (n = source.read(block)) > 0; ) {
                out.write(block, 0, n);
                if (out.size() > LARGEST) return null;
            }
            return out.toByteArray();
        }
    }

    /** A hotel's sign-in page or a cut-off download must not replace a list. */
    private static boolean looksRight(byte[] bytes, boolean adList) {
        if (adList) {
            return bytes.length > 100000 && new String(bytes, 0, 8, StandardCharsets.US_ASCII).equals("[Adblock");
        }
        int lines = 0;
        for (byte b : bytes) {
            if (b == '\n') lines++;
        }
        return lines >= 1000 && bytes[0] != '<';
    }
}
