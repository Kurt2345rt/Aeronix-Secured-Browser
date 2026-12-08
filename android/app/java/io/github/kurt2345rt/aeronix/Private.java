package io.github.kurt2345rt.aeronix;

import android.app.ActivityManager;
import android.content.Context;

import java.io.File;
import java.util.List;

/** The files private tabs use while open, and removing them. */
final class Private {
    static final String PROCESS = ":private";
    static final String SUFFIX = "private";

    static boolean running(Context context) {
        List<ActivityManager.RunningAppProcessInfo> all = context.getSystemService(ActivityManager.class).getRunningAppProcesses();
        if (all == null) return false;
        for (ActivityManager.RunningAppProcessInfo one : all) {
            if (one.processName.endsWith(PROCESS)) return true;
        }
        return false;
    }

    static void erase(Context context) {
        for (File parent : new File[] {context.getDataDir(), context.getCacheDir()}) {
            File[] all = parent.listFiles();
            if (all == null) continue;
            for (File one : all) {
                if (one.getName().endsWith("_" + SUFFIX)) delete(one);
            }
        }
    }

    private static void delete(File file) {
        File[] inside = file.listFiles();
        if (inside != null) {
            for (File one : inside) delete(one);
        }
        file.delete();
    }
}
