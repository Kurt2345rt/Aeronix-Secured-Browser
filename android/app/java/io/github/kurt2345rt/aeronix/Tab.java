package io.github.kurt2345rt.aeronix;

import android.graphics.Bitmap;
import android.webkit.WebView;

final class Tab {
    /** Null until the tab is first shown, so reopening many tabs stays quick. */
    WebView web;
    String url;
    String title = "";
    /** The page the current requests belong to. Read by the request filter's thread. */
    volatile String page = "";
    volatile int blocked;
    /** Set while a dangerous-site warning covers this tab. */
    String warnedUrl;
    int warnedLevel;
    String warnedReason;
    /** The host whose http address was just turned into https. */
    String upgraded;
    boolean desktop;
    /** The site's small icon, and a picture of the page for the tab cards. */
    Bitmap icon;
    Bitmap preview;
    boolean previewChanged;

    boolean isHome() {
        return "file:///android_asset/home.html".equals(url);
    }

    /** The password helper's connection to the page now shown. */
    boolean watched;
    android.webkit.WebMessagePort channel;
    /** Marks the sign-in that was filled in, so it is not offered for saving again. */
    int filled;

    Tab(String url) {
        this.url = url;
    }
}
