package io.github.kurt2345rt.aeronix;

import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipDescription;
import android.content.ClipboardManager;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.PersistableBundle;
import android.text.InputType;
import android.view.Gravity;
import android.view.View;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.webkit.WebMessage;
import android.webkit.WebMessagePort;
import android.webkit.WebView;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.IOException;
import java.security.GeneralSecurityException;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;

import static io.github.kurt2345rt.aeronix.Look.SNUG;
import static io.github.kurt2345rt.aeronix.Look.WIDE;
import static io.github.kurt2345rt.aeronix.Look.dp;

/**
 * Offering to save a password, filling it back in, and the list of saved ones. A password is only
 * ever filled into the exact website it was saved on, into the page itself (never a frame inside
 * it), and only after the owner taps and unlocks.
 */
final class Passwords {
    /** Watches the page's own sign-in form and tells the app, over a private channel. */
    private static final String WATCH = "(()=>{if(window.__aeronix)return;window.__aeronix=true;let port=null,waiting=[];"
            + "const send=m=>{const s=JSON.stringify(m);if(port)port.postMessage(s);else waiting.push(s)};"
            + "addEventListener('message',e=>{if(e.data!=='aeronix'||!e.ports[0])return;e.stopImmediatePropagation();port=e.ports[0];waiting.forEach(s=>port.postMessage(s));waiting=[]},true);"
            + "const boxes=()=>[...document.querySelectorAll('input[type=password]')];"
            + "const nameFor=pw=>{const all=[...(pw.form||document).querySelectorAll('input')];for(let i=all.indexOf(pw)-1;i>=0;i--){if(['text','email','tel'].includes(all[i].type)&&all[i].value)return all[i].value}"
            + "const hint=document.querySelector('input[autocomplete~=username]');return hint?hint.value:''};"
            + "const grab=()=>{const filled=boxes().filter(b=>b.value);if(!filled.length)return;const pw=filled[filled.length-1];send({save:{u:nameFor(pw),p:pw.value}})};"
            + "addEventListener('submit',grab,true);"
            + "addEventListener('keydown',e=>{if(e.key==='Enter')grab()},true);"
            + "addEventListener('click',e=>{const b=e.target.closest&&e.target.closest('button,input[type=submit],input[type=button],[role=button],a');"
            + "if(b&&(b.type==='submit'||/log.?in|sign.?in|sign.?up|continue|submit|next|register|create/i.test(b.innerText||b.value||'')))grab()},true);"
            + "const look=()=>{if(boxes().some(b=>b.offsetParent!==null))send({form:true})};"
            + "addEventListener('focusin',e=>{if(e.target.tagName==='INPUT')look()},true);look();setTimeout(look,1500)})()";

    /** Puts a saved sign-in into the form, after checking once more that this is the right website. */
    private static final String FILL = "((site,user,pass)=>{if(location.origin!==site)return false;"
            + "const pw=[...document.querySelectorAll('input[type=password]')].find(b=>b.offsetParent!==null);if(!pw)return false;"
            + "const set=(el,v)=>{Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(el,v);el.dispatchEvent(new Event('input',{bubbles:true}));el.dispatchEvent(new Event('change',{bubbles:true}))};"
            + "const all=[...(pw.form||document).querySelectorAll('input')];"
            + "for(let i=all.indexOf(pw)-1;i>=0;i--){if(['text','email','tel'].includes(all[i].type)){if(user)set(all[i],user);break}}"
            + "set(pw,pass);return true})";

    private final MainActivity app;
    private final Vault vault;
    /** Sign-ins already offered for saving since the app started (only their fingerprints). */
    private final Set<Integer> offered = new HashSet<>();

    Passwords(MainActivity app) {
        this.app = app;
        vault = new Vault(app);
    }

    /** The exact origin passwords belong to, or null where none are saved or filled. */
    static String siteOf(String url) {
        if (url == null) return null;
        Uri address = Uri.parse(url);
        String scheme = address.getScheme();
        String host = address.getHost();
        if (scheme == null || host == null || host.isEmpty()) return null;
        host = host.toLowerCase(Locale.ROOT);
        boolean here = host.equals("localhost") || host.equals("127.0.0.1");
        if (!scheme.equals("https") && !(scheme.equals("http") && here)) return null; // never over an open connection
        int port = address.getPort();
        boolean usual = port < 0 || port == (scheme.equals("https") ? 443 : 80);
        return scheme + "://" + host + (usual ? "" : ":" + port);
    }

    private static String name(String site) {
        return Links.shortHost(site);
    }

    private static int mark(String site, String user, String password) {
        return (site + "\n" + user + "\n" + password).hashCode();
    }

    // ---------------------------------------------------------------- watching pages

    /** Connects a freshly loaded page. */
    void watch(Tab tab) {
        WebView web = tab.web;
        String site = web == null ? null : siteOf(web.getUrl());
        if (site == null || tab.watched || tab.warnedUrl != null || !web.getSettings().getJavaScriptEnabled()) return;
        tab.watched = true;
        if (tab.channel != null) tab.channel.close();
        WebMessagePort[] ends = web.createWebMessageChannel();
        tab.channel = ends[0];
        ends[0].setWebMessageCallback(new WebMessagePort.WebMessageCallback() {
            @Override
            public void onMessage(WebMessagePort port, WebMessage message) {
                heard(tab, site, message.getData());
            }
        });
        web.evaluateJavascript(WATCH, null);
        web.postWebMessage(new WebMessage("aeronix", new WebMessagePort[] {ends[1]}), Uri.parse(site));
    }

    private void heard(Tab tab, String site, String text) {
        if (text == null || text.length() > 4000) return;
        try {
            JSONObject message = new JSONObject(text);
            if (message.has("form")) {
                if (tab == app.currentTab() && !vault.forSite(site).isEmpty()) showFillBar(tab, site);
            } else if (message.has("save")) {
                JSONObject save = message.getJSONObject("save");
                offer(tab, site, save.optString("u"), save.optString("p"));
            }
        } catch (JSONException e) {
            // a page sending nonsense gets nothing
        }
    }

    // ---------------------------------------------------------------- saving

    private void offer(Tab tab, String site, String user, String password) {
        if (app.isPrivate() || !app.store.on("passwords") || app.store.words("neverSave").contains(site)) return;
        if (password.isEmpty() || password.length() > 512 || user.length() > 256) return;
        int mark = mark(site, user, password);
        if (mark == tab.filled || !offered.add(mark)) return;
        // After the sign-in has had a moment to happen.
        app.later(() -> {
            if (tab == app.currentTab() && !app.isLocked()) askToSave(site, user, password);
        }, 1200);
    }

    private void askToSave(String site, String user, String password) {
        Sheet sheet = new Sheet(app).secure();
        LinearLayout box = new LinearLayout(app);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(app, 8), 0, dp(app, 8), 0);
        box.addView(Look.bold(app, "Save password?", 20, Look.TEXT));
        TextView where = Look.words(app, "for " + name(site), 14, Look.CYAN);
        where.setPadding(0, dp(app, 2), 0, dp(app, 14));
        box.addView(where);

        EditText who = new EditText(app);
        who.setText(user);
        who.setHint("Username or email");
        who.setSingleLine(true);
        who.setTextColor(Look.TEXT);
        who.setHintTextColor(Look.MUTED);
        who.setTextSize(14);
        who.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS);
        who.setImeOptions(EditorInfo.IME_ACTION_DONE | EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        who.setBackground(Look.box(Look.BG, dp(app, 12)));
        who.setPadding(dp(app, 14), 0, dp(app, 14), 0);
        box.addView(who, new LinearLayout.LayoutParams(WIDE, dp(app, 46)));

        TextView dots = Look.words(app, "••••••••••", 18, Look.MUTED);
        dots.setBackground(Look.box(Look.BG, dp(app, 12)));
        dots.setGravity(Gravity.CENTER_VERTICAL);
        dots.setPadding(dp(app, 14), 0, dp(app, 14), 0);
        LinearLayout.LayoutParams place = new LinearLayout.LayoutParams(WIDE, dp(app, 46));
        place.topMargin = dp(app, 8);
        box.addView(dots, place);

        TextView note = Look.words(app, "Encrypted on this phone. It opens only with your fingerprint, face or PIN.", 12, Look.MUTED);
        note.setPadding(0, dp(app, 10), 0, dp(app, 12));
        box.addView(note);

        TextView save = button("Save", Color.WHITE, Look.ACCENT, () -> {
            String typed = who.getText().toString().trim();
            Sheet.closeOpen();
            if (!AppLock.possible(app)) {
                offered.remove(mark(site, user, password));
                app.needScreenLock("Saved passwords are locked with it.");
                return;
            }
            AppLock.askStrong(app, "Save password", () -> {
                try {
                    vault.save(site, typed, password);
                    app.say("Password saved");
                } catch (GeneralSecurityException | IOException | IllegalStateException e) {
                    app.say("The password could not be saved.");
                }
            });
        });
        box.addView(save, new LinearLayout.LayoutParams(WIDE, dp(app, 48)));

        LinearLayout others = new LinearLayout(app);
        others.addView(button("Not now", Look.TEXT, 0, Sheet::closeOpen), new LinearLayout.LayoutParams(0, dp(app, 46), 1));
        others.addView(button("Never for this site", Look.MUTED, 0, () -> {
            Set<String> never = app.store.words("neverSave");
            never.add(site);
            app.store.setWords("neverSave", never);
            Sheet.closeOpen();
        }), new LinearLayout.LayoutParams(0, dp(app, 46), 1));
        box.addView(others);
        sheet.add(box).show();
    }

    private TextView button(String label, int color, int back, Runnable action) {
        TextView view = Look.bold(app, label, 15, color);
        view.setGravity(Gravity.CENTER);
        if (back != 0) view.setBackground(Look.box(back, dp(app, 14)));
        else view.setBackgroundResource(Look.ripple(app, false));
        view.setOnClickListener(v -> action.run());
        return view;
    }

    // ---------------------------------------------------------------- filling

    void hideFillBar() {
        app.fillBar.removeAllViews();
        app.fillBar.setVisibility(View.GONE);
    }

    private void showFillBar(Tab tab, String site) {
        hideFillBar();
        View key = Look.picture(app, R.drawable.ic_key, Look.CYAN);
        app.fillBar.addView(key, new LinearLayout.LayoutParams(dp(app, 40), dp(app, 40)));
        app.fillBar.addView(Look.oneLine(app, "Saved password for " + name(site), 14, Look.TEXT), new LinearLayout.LayoutParams(0, SNUG, 1));
        app.fillBar.addView(button("Fill", Color.WHITE, Look.ACCENT, () -> fill(tab, site)), new LinearLayout.LayoutParams(dp(app, 72), dp(app, 36)));
        View close = Look.icon(app, R.drawable.ic_close_small, "Not now");
        close.setOnClickListener(v -> hideFillBar());
        app.fillBar.addView(close, new LinearLayout.LayoutParams(dp(app, 40), dp(app, 40)));
        app.fillBar.setVisibility(View.VISIBLE);
    }

    private void fill(Tab tab, String site) {
        if (!AppLock.possible(app)) {
            app.needScreenLock("Saved passwords are locked with it.");
            return;
        }
        AppLock.askStrong(app, "Use saved password", () -> {
            List<String[]> found = new ArrayList<>();
            try {
                for (Vault.Entry e : vault.forSite(site)) found.add(new String[] {vault.user(e), vault.password(e)});
            } catch (GeneralSecurityException | IOException e) {
                app.say("The saved password could not be opened.");
                return;
            }
            if (found.size() == 1) {
                put(tab, site, found.get(0)[0], found.get(0)[1]);
                return;
            }
            Sheet sheet = new Sheet(app).secure();
            for (String[] one : found) {
                sheet.row(R.drawable.ic_key, one[0].isEmpty() ? "(no username)" : one[0], null, true, () -> put(tab, site, one[0], one[1]));
            }
            sheet.show();
        });
    }

    private void put(Tab tab, String site, String user, String password) {
        hideFillBar();
        if (tab != app.currentTab() || tab.web == null || tab.warnedUrl != null || !site.equals(siteOf(tab.web.getUrl()))) {
            app.say("The page changed, so nothing was filled in.");
            return;
        }
        tab.filled = mark(site, user, password);
        tab.web.evaluateJavascript(FILL + "(" + JSONObject.quote(site) + "," + JSONObject.quote(user) + "," + JSONObject.quote(password) + ")", result -> {
            if (!"true".equals(result)) app.say("No password box was found.");
        });
    }

    // ---------------------------------------------------------------- the list

    /** Opens the list, after the owner unlocks. */
    void open() {
        if (!AppLock.possible(app)) {
            app.needScreenLock("Saved passwords are locked with it.");
            return;
        }
        AppLock.askStrong(app, "Open saved passwords", () -> {
            Screen screen = new Screen(app, "Passwords", app::closeScreen);
            String[] filter = {""};
            screen.search("Search passwords", text -> {
                filter[0] = text;
                list(screen, filter[0], names);
            });
            names.clear();
            try {
                for (Vault.Entry e : vault.all()) names.add(new Named(e, vault.user(e)));
            } catch (GeneralSecurityException | IOException e) {
                app.say("Some passwords could not be opened. If you removed your screen lock, they are gone for good.");
            }
            list(screen, "", names);
            app.showScreen(screen);
            app.keepSecret();
        });
    }

    private static final class Named {
        final Vault.Entry entry;
        final String user;

        Named(Vault.Entry entry, String user) {
            this.entry = entry;
            this.user = user;
        }
    }

    private final List<Named> names = new ArrayList<>();

    private void list(Screen screen, String filter, List<Named> all) {
        screen.content.removeAllViews();
        LinearLayout card = null;
        for (Named one : all) {
            if (!(one.entry.site + " " + one.user).toLowerCase(Locale.ROOT).contains(filter)) continue;
            if (card == null) {
                card = Look.card(app);
                screen.content.addView(card, new LinearLayout.LayoutParams(WIDE, SNUG));
            }
            card.addView(row(screen, one, all));
        }
        if (card == null) {
            screen.empty(R.drawable.ic_key, filter.isEmpty() ? "No saved passwords" : "Nothing found",
                    filter.isEmpty() ? "Sign in to a website and Aeronix will ask if you want to save it." : "Try different words.");
        }
        Set<String> never = app.store.words("neverSave");
        if (never.isEmpty() || !filter.isEmpty()) return;
        screen.heading("Never saved for (tap to allow again)");
        LinearLayout blocked = Look.card(app);
        screen.content.addView(blocked, new LinearLayout.LayoutParams(WIDE, SNUG));
        for (String site : never) {
            blocked.addView(Look.row(app, R.drawable.ic_close_small, name(site), null, null, () -> {
                Set<String> rest = app.store.words("neverSave");
                rest.remove(site);
                app.store.setWords("neverSave", rest);
                list(screen, filter, all);
            }));
        }
    }

    private View row(Screen screen, Named one, List<Named> all) {
        LinearLayout row = new LinearLayout(app);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(app, 14), dp(app, 11), dp(app, 14), dp(app, 11));
        row.setBackgroundResource(Look.ripple(app, false));
        row.addView(Look.siteMark(app, app.icons.get(Links.hostOf(one.entry.site)), name(one.entry.site)), new LinearLayout.LayoutParams(dp(app, 38), dp(app, 38)));
        LinearLayout text = new LinearLayout(app);
        text.setOrientation(LinearLayout.VERTICAL);
        text.setPadding(dp(app, 13), 0, 0, 0);
        text.addView(Look.oneLine(app, name(one.entry.site), 15, Look.TEXT));
        text.addView(Look.oneLine(app, one.user.isEmpty() ? "(no username)" : one.user, 12, Look.MUTED));
        row.addView(text, new LinearLayout.LayoutParams(0, SNUG, 1));
        row.setOnClickListener(v -> new Sheet(app).secure()
                .row(R.drawable.ic_eye_off, "Show password", null, true, () -> reveal(one, false))
                .row(R.drawable.ic_link, "Copy password", "clears in 1 min", true, () -> reveal(one, true))
                .row(R.drawable.ic_trash, "Delete", null, true, () -> app.show(new AlertDialog.Builder(app)
                        .setTitle("Delete this password?")
                        .setMessage(name(one.entry.site) + "\n" + one.user)
                        .setPositiveButton("Delete", (d, which) -> {
                            try {
                                vault.delete(one.entry.id);
                                all.remove(one);
                                list(screen, "", all);
                            } catch (IOException e) {
                                app.say("It could not be deleted.");
                            }
                        })
                        .setNegativeButton("Cancel", null)))
                .show());
        return row;
    }

    /** Showing or copying asks again every time. */
    private void reveal(Named one, boolean copy) {
        AppLock.askStrong(app, copy ? "Copy password" : "Show password", () -> {
            String password;
            try {
                password = vault.password(one.entry);
            } catch (GeneralSecurityException | IOException e) {
                app.say("The password could not be opened.");
                return;
            }
            if (copy) {
                copy(password);
                return;
            }
            AlertDialog dialog = app.show(new AlertDialog.Builder(app).setTitle(name(one.entry.site)).setMessage(password).setPositiveButton("Hide", null));
            dialog.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        });
    }

    private void copy(String password) {
        ClipboardManager clipboard = app.getSystemService(ClipboardManager.class);
        ClipData clip = ClipData.newPlainText("aeronix-password", password);
        if (Build.VERSION.SDK_INT >= 33) {
            PersistableBundle secret = new PersistableBundle();
            secret.putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true); // not shown in previews
            clip.getDescription().setExtras(secret);
        }
        clipboard.setPrimaryClip(clip);
        app.say("Copied. It is cleared in a minute.");
        app.later(() -> {
            ClipDescription now = clipboard.getPrimaryClipDescription();
            if (now == null || "aeronix-password".contentEquals(now.getLabel() == null ? "" : now.getLabel())) clipboard.clearPrimaryClip();
        }, 60_000);
    }
}
