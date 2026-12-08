package io.github.kurt2345rt.aeronix;

import android.content.Context;
import android.net.Uri;
import android.webkit.WebView;

import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.Locale;

/** Redirect Guard, the file name check and the helpers that run inside pages. */
final class Guard {
    /** The same networks as the Windows browser: they live on pop-unders and forced redirects. */
    private static final String[] REDIRECT_NETWORKS = {
        "popads.net", "popcash.net", "popmyads.com", "propellerads.com", "propellerclick.com", "monetag.com", "onclickads.net",
        "onclickalgo.com", "adsterra.com", "hilltopads.net", "clickadu.com", "admaven.com", "ad-maven.com", "adcash.com",
        "exoclick.com", "exosrv.com", "juicyads.com", "trafficstars.com", "trafficjunky.net",
    };
    /** Where people are sent to sign in or pay. */
    private static final String[] SIGN_IN = {
        "accounts.google.com", "appleid.apple.com", "login.microsoftonline.com", "login.live.com", "facebook.com", "github.com",
        "gitlab.com", "paypal.com", "stripe.com", "okta.com", "auth0.com", "discord.com", "twitter.com", "x.com", "linkedin.com",
        "slack.com", "adyen.com", "braintreegateway.com", "razorpay.com", "klarna.com", "gcash.com", "maya.ph",
    };

    private static boolean within(String host, String domain) {
        return host.equals(domain) || host.endsWith("." + domain);
    }

    /** "a.news.example.com" belongs to "example.com". */
    static String site(String url) {
        String host = Links.hostOf(url);
        String[] parts = host.split("\\.");
        if (parts.length < 3 || host.matches("[0-9.]+")) return host;
        int keep = parts[parts.length - 2].length() <= 3 && parts[parts.length - 1].length() == 2 ? 3 : 2;
        return String.join(".", java.util.Arrays.copyOfRange(parts, parts.length - keep, parts.length));
    }

    /** Should the page at `from` be stopped from sending you to `to`? `tapped`: you touched it. */
    static boolean stops(String from, String to, boolean tapped, boolean redirected) {
        if (from == null || !from.startsWith("http") || Home.is(from) || !to.startsWith("http")) return false;
        String there = Links.hostOf(to);
        if (there.isEmpty() || site(from).equals(site(to))) return false;
        for (String network : REDIRECT_NETWORKS) {
            if (within(there, network)) return true;
        }
        if (Rules.blocks(to, from, "document")) return true;
        if (tapped || redirected) return false;
        for (String sign : SIGN_IN) {
            if (within(there, sign)) return false;
        }
        Uri uri = Uri.parse(to);
        String rest = (uri.getPath() + "?" + uri.getEncodedQuery()).toLowerCase(Locale.ROOT);
        for (String mark : new String[] {"zoneid=", "zone_id=", "clickid=", "popunder", "/afu.php", "/apu.php", "smartlink"}) {
            if (rest.contains(mark)) return true;
        }
        return there.matches(".*\\.(xyz|top|click|icu|buzz|monster|cfd|sbs|quest|rest)");
    }

    /**
     * Why a download is a trick, or null. Android may rename the file it saves, so the name the
     * site gave it is checked too.
     */
    static String disguised(String saved, String url, String disposition) {
        String found = disguised(saved);
        if (found == null) found = disguised(String.valueOf(Uri.parse(url).getLastPathSegment()));
        if (found == null && disposition != null) found = disguised(Uri.decode(disposition).replaceAll("[\"';]+$", ""));
        return found;
    }

    private static String disguised(String name) {
        if (name.matches("(?s).*[\\u202a-\\u202e\\u2066-\\u2069].*")) return "Its name uses hidden characters to look like a different kind of file.";
        if (name.toLowerCase(Locale.ROOT).matches(".*\\.(pdf|jpe?g|png|gif|docx?|xlsx?|pptx?|txt|mp3|mp4|zip)[ ._-]*\\.(apk|exe|scr|bat|cmd|com|msi|js|vbs|ps1|jar|lnk)$")) {
            return "It pretends to be a document or picture, but it is a program.";
        }
        return null;
    }

    private final String privacy;
    private final String page;

    /** The two scripts are copied out of the Windows browser's own source when the app is built. */
    Guard(Context context) {
        privacy = read(context, "shields.js");
        page = read(context, "guard.js");
    }

    private static String read(Context context, String name) {
        try (InputStream in = context.getAssets().open(name)) {
            return new String(in.readAllBytes(), StandardCharsets.UTF_8);
        } catch (IOException e) {
            return "";
        }
    }

    /**
     * Global Privacy Control, fingerprinting protection, click-trap removal and YouTube ad skipping.
     * Safe to call more than once for the same page.
     */
    void protect(WebView view, boolean fingerprint, boolean gpc, boolean traps, boolean ads) {
        view.evaluateJavascript(privacy.replace("__AERONIX_FP__", String.valueOf(fingerprint))
                .replace("__AERONIX_ADS__", String.valueOf(ads)).replace("__AERONIX_GPC__", String.valueOf(gpc)), null);
        view.evaluateJavascript(page.replace("__AERONIX_TRAPS__", String.valueOf(traps)).replace("__AERONIX_ADS__", String.valueOf(ads))
                .replace("__AERONIX_TOKEN__", "").replace("__AERONIX_OFF__", "[]"), null);
    }
}
