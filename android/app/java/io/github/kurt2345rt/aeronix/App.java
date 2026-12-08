package io.github.kurt2345rt.aeronix;

import android.app.Application;
import android.webkit.WebView;

/** Gives private tabs a separate, empty store for cookies and site data, in their own process. */
public final class App extends Application {
    @Override
    public void onCreate() {
        super.onCreate();
        if (getProcessName().endsWith(Private.PROCESS)) {
            Private.erase(this); // anything left by an earlier session, before a web view can read it
            WebView.setDataDirectorySuffix(Private.SUFFIX);
        }
    }
}
