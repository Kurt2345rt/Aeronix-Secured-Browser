package io.github.kurt2345rt.aeronix;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.app.AlertDialog;
import android.app.admin.DevicePolicyManager;
import android.content.Context;
import android.app.DownloadManager;
import android.app.role.RoleManager;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.res.ColorStateList;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Insets;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.net.http.SslError;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.os.Message;
import android.os.SystemClock;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.webkit.CookieManager;
import android.webkit.GeolocationPermissions;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.SslErrorHandler;
import android.webkit.URLUtil;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebStorage;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Button;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageButton;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;
import android.window.OnBackInvokedDispatcher;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayInputStream;
import java.io.File;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.concurrent.atomic.AtomicLong;

import static io.github.kurt2345rt.aeronix.Look.*;

public class MainActivity extends Activity {
    private static final String HOME = "file:///android_asset/home.html";
    private static final int PICK_FILE = 1;
    private static final int DEFAULT_BROWSER = 2;
    /** The same empty ad slots the Windows browser hides. */
    private static final String HIDE_ADS = "ins.adsbygoogle,[id^=\"google_ads_iframe\"],[id^=\"div-gpt-ad\"],iframe[src*=\"doubleclick.net\"],"
            + "iframe[src*=\"googlesyndication\"],.ad-slot,.adslot,.ad-banner,.advertisement,.sponsored-ad,amp-ad,[data-ad-slot],[data-google-query-id]{display:none!important}";
    /** Shown on the home page until there are enough bookmarks. */
    private static final String[][] SUGGESTED = {
        {"https://www.google.com/", "Google"}, {"https://m.youtube.com/", "YouTube"}, {"https://m.facebook.com/", "Facebook"},
        {"https://www.wikipedia.org/", "Wikipedia"}, {"https://mail.google.com/", "Gmail"}, {"https://maps.google.com/", "Maps"},
        {"https://shopee.ph/", "Shopee"}, {"https://github.com/", "GitHub"},
    };

    Store store;
    Icons icons;
    private Previews previews;
    private final List<Tab> tabs = new ArrayList<>();
    private Tab current;
    private volatile Set<String> adsOff = new HashSet<>();
    private volatile boolean blockAds = true;
    private final AtomicLong blockedEver = new AtomicLong();
    /** Dangerous sites the user chose to open anyway, until the app closes. */
    private final Set<String> allowed = Collections.synchronizedSet(new HashSet<>());
    /** Sites without https that the user chose to open anyway. */
    private final Set<String> allowedPlain = new HashSet<>();

    private FrameLayout frame;
    private LinearLayout root;
    private FrameLayout holder;
    private LinearLayout topBar;
    private LinearLayout findBar;
    private EditText findBox;
    private TextView findCount;
    private ImageView lockMark;
    private EditText address;
    private ImageButton reload;
    private ImageButton back;
    private ImageButton forward;
    private ImageView shield;
    private TextView badge;
    private TextView tabCount;
    private ProgressBar progress;
    private View warning;
    private TabSwitcher switcher;
    private Screen panel;
    private View lockCover;
    private boolean asking;
    private boolean prompted;
    private boolean justCreated;
    private boolean wantLock;
    private Runnable lockChanged;
    private LockState lock;
    private Passwords passwords;
    LinearLayout fillBar;
    private final List<AlertDialog> questions = new ArrayList<>();
    private boolean awaitingResult;
    private View fullScreen;
    private WebChromeClient.CustomViewCallback fullScreenDone;
    private ValueCallback<Uri[]> chosenFile;
    private boolean loading;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        store = new Store(this, isPrivate());
        // Decided first, before anything slow.
        lock = new LockState(this, store.on("lock"));
        boolean locked = lock.isOn() && AppLock.possible(this) && lock.expired();
        icons = new Icons(getFilesDir(), isPrivate());
        previews = new Previews(getCacheDir());
        passwords = new Passwords(this);
        adsOff = store.words("adsOff");
        blockedEver.set(store.number("blocked"));
        build();
        File lists = new File(getFilesDir(), "lists");
        if (isPrivate()) {
            new Thread(() -> Rules.load(lists.getPath()), "lists").start();
            // Nothing from an earlier private session may be left.
            CookieManager.getInstance().removeAllCookies(null);
            WebStorage.getInstance().deleteAllData();
        } else {
            new Thread(() -> Rules.update(lists), "lists").start();
            if (!Private.running(this)) Private.erase(this);
        }
        applySettings();

        if (!isPrivate()) {
            if (store.on("fresh")) {
                wipe();
                store.save("tabs", new ArrayList<>());
            }
            for (Store.Page p : store.pages("tabs")) {
                Tab tab = new Tab(p.url);
                tab.title = p.title;
                previews.restore(tab);
                tabs.add(tab);
            }
        }
        int selected = store.selected();
        Uri sent = webAddress(getIntent());
        if (sent != null) {
            open(sent.toString());
        } else if (tabs.isEmpty()) {
            open(HOME);
        } else {
            select(tabs.get(Math.max(0, Math.min(selected, tabs.size() - 1))));
        }
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::goBack);
        }
        if (locked) showLock();
        justCreated = true;
    }

    /** True in the private tabs' window. */
    boolean isPrivate() {
        return false;
    }

    Tab currentTab() {
        return current;
    }

    boolean isLocked() {
        return lockCover != null;
    }

    void later(Runnable action, long millis) {
        root.postDelayed(action, millis);
    }
    /** A link another app sent here. Only web addresses are taken. */
    private static Uri webAddress(Intent intent) {
        Uri data = intent == null || !Intent.ACTION_VIEW.equals(intent.getAction()) ? null : intent.getData();
        if (data == null || data.getScheme() == null) return null;
        String scheme = data.getScheme().toLowerCase(Locale.ROOT);
        return scheme.equals("http") || scheme.equals("https") ? data : null;
    }

    @Override
    protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        // Only our own app can open the private window, so its request can be trusted.
        if (isPrivate() && intent.getBooleanExtra("fresh-tab", false)) {
            closeScreen();
            hideTabs();
            open(HOME);
            return;
        }
        Uri sent = webAddress(intent);
        if (sent == null) return;
        closeScreen();
        hideTabs();
        open(sent.toString());
    }

    @Override
    protected void onPause() {
        if (!isPrivate()) {
            List<Store.Page> open = new ArrayList<>();
            for (Tab t : tabs) open.add(new Store.Page(t.url, t.title));
            store.save("tabs", open);
            store.select(tabs.indexOf(current));
            store.setNumber("blocked", blockedEver.get());
            previews.save(tabs);
        }
        CookieManager.getInstance().flush();
        // Remember when the owner left: coming back later asks again.
        if (lockCover == null && lock.isOn()) lock.seenNow(awaitingResult ? 60_000 : 0);
        if (current != null && current.web != null) current.web.onPause();
        super.onPause();
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (current != null && current.web != null) current.web.onResume();
        if (lockCover != null && !asking && !prompted) unlock();
        if (wantLock) {
            wantLock = false;
            if (AppLock.possible(this)) setLock(true, lockChanged);
        }
        if (!isPrivate() && !Private.running(this)) Private.erase(this);
    }

    @Override
    protected void onStart() {
        super.onStart();
        if (justCreated) {
            justCreated = false;
            return;
        }
        if (!lock.isOn()) return;
        if (!AppLock.possible(this)) {
            lock.setOn(false);
            say("The Aeronix lock is off, because your phone no longer has a screen lock.");
        } else if (lock.expired()) {
            showLock();
        }
    }

    /** Shows a question and remembers it, so that locking can take it away. */
    AlertDialog show(AlertDialog.Builder question) {
        questions.removeIf(q -> !q.isShowing());
        AlertDialog shown = question.show();
        questions.add(shown);
        return shown;
    }
    @Override
    protected void onDestroy() {
        Sheet.closeOpen();
        if (isPrivate() && isFinishing()) {
            CookieManager.getInstance().removeAllCookies(null);
            WebStorage.getInstance().deleteAllData();
        }
        for (Tab t : tabs) {
            if (t.web != null) t.web.destroy();
        }
        super.onDestroy();
    }

    // ------------------------------------------------------------ screen

    private int dp(int value) {
        return Look.dp(this, value);
    }

    private ImageButton icon(int picture, String name, View.OnClickListener action) {
        ImageButton button = Look.icon(this, picture, name);
        button.setOnClickListener(action);
        return button;
    }

    private void build() {
        root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        int chrome = isPrivate() ? Color.rgb(32, 18, 54) : PANEL;
        root.setBackgroundColor(chrome);
        // Takes the first focus, so the address box does not open the keyboard by itself.
        root.setFocusableInTouchMode(true);
        root.setDefaultFocusHighlightEnabled(false); // or a grey sheet covers the whole screen

        buildTopBar();
        root.addView(topBar);
        buildFindBar();
        root.addView(findBar);

        progress = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        progress.setProgressTintList(ColorStateList.valueOf(CYAN));
        root.addView(progress, new LinearLayout.LayoutParams(WIDE, dp(3)));

        holder = new FrameLayout(this);
        holder.setBackgroundColor(BG);
        root.addView(holder, new LinearLayout.LayoutParams(WIDE, 0, 1));

        fillBar = new LinearLayout(this);
        fillBar.setGravity(Gravity.CENTER_VERTICAL);
        fillBar.setPadding(dp(8), dp(6), dp(6), dp(6));
        fillBar.setBackgroundColor(RAISED);
        fillBar.setVisibility(View.GONE);
        root.addView(fillBar);

        LinearLayout bottom = new LinearLayout(this);
        bottom.setGravity(Gravity.CENTER_VERTICAL);
        LinearLayout.LayoutParams each = new LinearLayout.LayoutParams(0, dp(54), 1);
        back = icon(R.drawable.ic_back, "Back", v -> {
            if (current.warnedUrl != null) leaveWarning();
            else if (current.web != null && current.web.canGoBack()) current.web.goBack();
        });
        forward = icon(R.drawable.ic_forward, "Forward", v -> {
            if (current.web != null && current.web.canGoForward()) current.web.goForward();
        });
        bottom.addView(back, each);
        bottom.addView(forward, each);
        FrameLayout homeSpot = new FrameLayout(this);
        ImageButton home = icon(R.drawable.ic_home, "Home", v -> go(HOME));
        GradientDrawable glow = new GradientDrawable(GradientDrawable.Orientation.TL_BR, new int[] {ACCENT, CYAN});
        glow.setShape(GradientDrawable.OVAL);
        home.setBackground(glow);
        homeSpot.addView(home, new FrameLayout.LayoutParams(dp(42), dp(42), Gravity.CENTER));
        bottom.addView(homeSpot, each);
        FrameLayout count = new FrameLayout(this);
        count.setBackgroundResource(ripple(this, true));
        count.setContentDescription("Tabs");
        count.setOnClickListener(v -> showTabs());
        tabCount = bold(this, "1", 13, TEXT);
        tabCount.setGravity(Gravity.CENTER);
        GradientDrawable square = box(Color.TRANSPARENT, dp(7));
        square.setStroke(dp(2), TEXT);
        tabCount.setBackground(square);
        count.addView(tabCount, new FrameLayout.LayoutParams(dp(24), dp(24), Gravity.CENTER));
        bottom.addView(count, each);
        bottom.addView(icon(R.drawable.ic_menu, "Menu", v -> showMenu()), each);
        root.addView(bottom);

        // Other screens (tabs, settings, the lock) are laid over the browser.
        frame = new FrameLayout(this);
        frame.setBackgroundColor(chrome);
        frame.addView(root);

        // Newer Android draws apps behind the status and navigation bars: keep clear of them.
        if (Build.VERSION.SDK_INT >= 30) {
            frame.setOnApplyWindowInsetsListener((v, insets) -> {
                Insets space = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                v.setPadding(space.left, space.top, space.right, space.bottom);
                return WindowInsets.CONSUMED;
            });
        }
        setContentView(frame);
    }

    private void buildTopBar() {
        topBar = new LinearLayout(this);
        topBar.setGravity(Gravity.CENTER_VERTICAL);
        topBar.setPadding(dp(10), dp(7), dp(6), dp(6));

        LinearLayout pill = new LinearLayout(this);
        pill.setGravity(Gravity.CENTER_VERTICAL);
        GradientDrawable back = box(BG, dp(22));
        back.setStroke(dp(1), isPrivate() ? Color.rgb(139, 92, 246) : LINE);
        pill.setBackground(back);
        lockMark = picture(this, R.drawable.ic_search, MUTED);
        pill.addView(lockMark, new LinearLayout.LayoutParams(dp(36), dp(42)));

        address = new EditText(this);
        address.setSingleLine(true);
        address.setTextSize(15);
        address.setTextColor(TEXT);
        address.setHintTextColor(MUTED);
        address.setHint(isPrivate() ? "Private search or website" : "Search or type a website");
        address.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI);
        address.setImeOptions(EditorInfo.IME_ACTION_GO | EditorInfo.IME_FLAG_NO_EXTRACT_UI | (isPrivate() ? EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING : 0));
        address.setBackground(null);
        address.setPadding(0, 0, 0, 0);
        address.setOnEditorActionListener((v, action, event) -> {
            if (action != EditorInfo.IME_ACTION_GO && (event == null || event.getKeyCode() != KeyEvent.KEYCODE_ENTER || event.getAction() != KeyEvent.ACTION_DOWN)) return false;
            // Read first: leaving the box puts the old address back in it.
            String typed = address.getText().toString();
            hideKeyboard();
            go(typed);
            return true;
        });
        address.setOnFocusChangeListener((v, focused) -> {
            if (focused) {
                // The whole address, selected, ready to be typed over.
                address.setText(current.isHome() ? "" : current.url);
                address.post(address::selectAll);
            } else {
                refresh();
            }
        });
        pill.addView(address, new LinearLayout.LayoutParams(0, dp(42), 1));
        reload = icon(R.drawable.ic_reload, "Reload", v -> {
            if (current.web == null) return;
            if (loading) current.web.stopLoading();
            else current.web.reload();
        });
        pill.addView(reload, new LinearLayout.LayoutParams(dp(42), dp(42)));
        topBar.addView(pill, new LinearLayout.LayoutParams(0, dp(44), 1));

        FrameLayout shields = new FrameLayout(this);
        shields.setBackgroundResource(ripple(this, true));
        shields.setContentDescription("Shields");
        shields.setOnClickListener(v -> showShields());
        shield = picture(this, R.drawable.ic_shield_big, GREEN);
        shields.addView(shield, new FrameLayout.LayoutParams(WIDE, WIDE));
        badge = bold(this, "", 9, Color.WHITE);
        badge.setGravity(Gravity.CENTER);
        badge.setBackground(box(ACCENT, dp(8)));
        badge.setPadding(dp(4), 0, dp(4), 0);
        badge.setMinWidth(dp(16));
        FrameLayout.LayoutParams corner = new FrameLayout.LayoutParams(SNUG, dp(15), Gravity.TOP | Gravity.END);
        corner.topMargin = dp(4);
        shields.addView(badge, corner);
        topBar.addView(shields, new LinearLayout.LayoutParams(dp(46), dp(44)));
    }

    private void buildFindBar() {
        findBar = new LinearLayout(this);
        findBar.setGravity(Gravity.CENTER_VERTICAL);
        findBar.setPadding(dp(12), dp(6), dp(4), dp(6));
        findBar.setVisibility(View.GONE);
        findBox = new EditText(this);
        findBox.setSingleLine(true);
        findBox.setHint("Find on this page");
        findBox.setHintTextColor(MUTED);
        findBox.setTextColor(TEXT);
        findBox.setTextSize(15);
        findBox.setBackground(box(BG, dp(21)));
        findBox.setPadding(dp(16), 0, dp(16), 0);
        findBox.setImeOptions(EditorInfo.IME_ACTION_SEARCH | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        findBox.addTextChangedListener(new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence s, int start, int count, int after) {
            }

            @Override
            public void onTextChanged(CharSequence s, int start, int before, int count) {
                if (current.web != null) current.web.findAllAsync(s.toString());
            }

            @Override
            public void afterTextChanged(Editable s) {
            }
        });
        findBar.addView(findBox, new LinearLayout.LayoutParams(0, dp(42), 1));
        findCount = words(this, "", 12, MUTED);
        findCount.setPadding(dp(8), 0, 0, 0);
        findBar.addView(findCount);
        ImageButton previous = icon(R.drawable.ic_back, "Previous match", v -> current.web.findNext(false));
        previous.setRotation(90);
        findBar.addView(previous, new LinearLayout.LayoutParams(dp(40), dp(42)));
        ImageButton next = icon(R.drawable.ic_forward, "Next match", v -> current.web.findNext(true));
        next.setRotation(90);
        findBar.addView(next, new LinearLayout.LayoutParams(dp(40), dp(42)));
        findBar.addView(icon(R.drawable.ic_close, "Close find", v -> endFind()), new LinearLayout.LayoutParams(dp(42), dp(42)));
    }

    private void startFind() {
        topBar.setVisibility(View.GONE);
        findBar.setVisibility(View.VISIBLE);
        findBox.setText("");
        findCount.setText("");
        current.web.setFindListener((index, matches, done) -> findCount.setText(matches == 0 ? "0" : (index + 1) + "/" + matches));
        findBox.requestFocus();
        getSystemService(InputMethodManager.class).showSoftInput(findBox, 0);
    }

    private void endFind() {
        if (findBar.getVisibility() != View.VISIBLE) return;
        getSystemService(InputMethodManager.class).hideSoftInputFromWindow(findBox.getWindowToken(), 0);
        findBar.setVisibility(View.GONE);
        topBar.setVisibility(View.VISIBLE);
        if (current.web != null) current.web.clearMatches();
        root.requestFocus();
    }

    private void hideKeyboard() {
        address.clearFocus();
        getSystemService(InputMethodManager.class).hideSoftInputFromWindow(address.getWindowToken(), 0);
    }

    void say(String text) {
        Toast.makeText(this, text, Toast.LENGTH_LONG).show();
    }

    // ------------------------------------------------------------ settings and lock

    /** Puts the Settings choices into effect. */
    void applySettings() {
        blockAds = store.on("ads");
        for (Tab t : tabs) {
            if (t.web != null) apply(t.web, t.url);
        }
        // Private tabs and a locked browser are hidden from recent apps and screenshots.
        if (isPrivate() || store.on("hideScreen") || lock.isOn()) keepSecret();
        else getWindow().clearFlags(WindowManager.LayoutParams.FLAG_SECURE);
    }

    @SuppressLint("SetJavaScriptEnabled")
    private void apply(WebView web, String url) {
        // Websites expect white paper under them; our own home page is dark.
        web.setBackgroundColor(HOME.equals(url) ? BG : Color.WHITE);
        WebSettings settings = web.getSettings();
        settings.setJavaScriptEnabled(HOME.equals(url) || store.on("js"));
        settings.setJavaScriptCanOpenWindowsAutomatically(!store.on("popups"));
        settings.setSafeBrowsingEnabled(store.on("safeBrowsing"));
        settings.setTextZoom(Integer.parseInt(store.text("textZoom", "100")));
        CookieManager.getInstance().setAcceptThirdPartyCookies(web, !store.on("cookies"));
    }

    /** No screenshots, and nothing in the recent apps list. */
    void keepSecret() {
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
    }

    boolean lockOn() {
        return lock.isOn();
    }

    long lockDelay() {
        return lock.delay();
    }

    void setLockDelay(long millis) {
        lock.setDelay(millis);
    }

    void openPasswords() {
        passwords.open();
    }

    /** Turning the lock on or off needs the owner both times. */
    void setLock(boolean on, Runnable changed) {
        if (on == lock.isOn()) return;
        if (!AppLock.possible(this)) {
            lockChanged = changed;
            needScreenLock("The Aeronix lock uses it.");
            wantLock = true;
            changed.run();
            return;
        }
        AppLock.ask(this, on ? "Turn on Aeronix lock" : "Turn off Aeronix lock", () -> {
            lock.setOn(on);
            store.set("lock", on);
            applySettings();
            changed.run();
            say(on ? "Aeronix now locks when you leave it." : "The lock is off.");
        }, changed);
    }

    /** The lock and the passwords both rest on the phone's own screen lock. */
    void needScreenLock(String why) {
        show(new AlertDialog.Builder(this)
                .setTitle("Set a screen lock first")
                .setMessage(why + " Aeronix uses your phone's own PIN, pattern or fingerprint, and never sees or keeps it.\n\nSet one on the next screen, then come back.")
                .setPositiveButton("Open phone settings", (dialog, which) -> {
                    try {
                        startActivity(new Intent(DevicePolicyManager.ACTION_SET_NEW_PASSWORD));
                    } catch (ActivityNotFoundException e) {
                        startActivity(new Intent(Settings.ACTION_SECURITY_SETTINGS));
                    }
                })
                .setNegativeButton("Not now", (dialog, which) -> wantLock = false)
                .setOnCancelListener(dialog -> wantLock = false));
    }

    private void showLock() {
        lock.forget(); // our other window must ask too
        if (!asking) prompted = false;
        if (lockCover != null) return;
        // Nothing may stay on top of the lock, or be read from under it.
        Sheet.closeOpen();
        for (AlertDialog question : questions) question.dismiss();
        questions.clear();
        leaveFullScreen();
        hideKeyboard();
        closeScreen();
        if (switcher != null) {
            frame.removeView(switcher);
            switcher = null;
        }
        passwords.hideFillBar();
        root.setVisibility(View.INVISIBLE);
        LinearLayout cover = new LinearLayout(this);
        cover.setOrientation(LinearLayout.VERTICAL);
        cover.setGravity(Gravity.CENTER);
        cover.setClickable(true);
        cover.setBackground(new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,
                new int[] {isPrivate() ? Color.rgb(48, 22, 82) : Color.rgb(17, 30, 66), BG, BG}));
        cover.setPadding(dp(32), 0, dp(32), 0);
        ImageView logo = new ImageView(this);
        logo.setImageResource(R.drawable.logo);
        cover.addView(logo, new LinearLayout.LayoutParams(dp(96), dp(96)));
        TextView title = bold(this, "Aeronix is locked", 21, TEXT);
        title.setGravity(Gravity.CENTER);
        title.setPadding(0, dp(18), 0, dp(8));
        cover.addView(title);
        TextView hidden = words(this, "Your tabs, history and passwords are hidden.", 14, MUTED);
        hidden.setGravity(Gravity.CENTER);
        hidden.setPadding(0, 0, 0, dp(30));
        cover.addView(hidden);
        Button button = bigButton("Unlock");
        button.setOnClickListener(v -> unlock());
        cover.addView(button, new LinearLayout.LayoutParams(dp(200), dp(48)));
        lockCover = cover;
        frame.addView(cover);
    }

    private void unlock() {
        asking = true;
        prompted = true;
        AppLock.ask(this, "Unlock Aeronix", () -> {
            asking = false;
            lock.seenNow(0);
            root.setVisibility(View.VISIBLE);
            frame.removeView(lockCover);
            lockCover = null;
        }, () -> asking = false);
    }

    private Button bigButton(String label) {
        Button button = new Button(this);
        button.setText(label);
        button.setAllCaps(false);
        button.setTextColor(Color.WHITE);
        button.setBackground(box(ACCENT, dp(14)));
        return button;
    }

    // ------------------------------------------------------------ tabs

    private void open(String url) {
        Tab tab = new Tab(url);
        tabs.add(tab);
        select(tab);
    }

    private void select(Tab tab) {
        endFind();
        passwords.hideFillBar();
        if (current != null && current != tab && current.web != null) {
            if (switcher == null) snapshot(current, () -> { });
            current.web.onPause();
        }
        current = tab;
        holder.removeAllViews();
        warning = null;
        boolean fresh = tab.web == null;
        if (fresh) tab.web = makeWebView(tab);
        holder.addView(tab.web, new FrameLayout.LayoutParams(WIDE, WIDE));
        tab.web.onResume();
        loading = false;
        progress.setVisibility(View.INVISIBLE);
        if (tab.warnedUrl != null) showWarning(tab);
        else if (fresh && tab.url != null) load(tab, tab.url);
        else if (tab.isHome()) fillHome(tab);
        refresh();
    }

    private void close(Tab tab) {
        int index = tabs.indexOf(tab);
        if (index < 0) return;
        tabs.remove(index);
        if (tab.web != null) {
            holder.removeView(tab.web);
            tab.web.destroy();
        }
        if (tabs.isEmpty()) {
            current = null;
            if (isPrivate()) endPrivate();
            else open(HOME);
        } else if (tab == current) {
            current = null;
            select(tabs.get(Math.max(0, index - 1)));
        } else {
            refresh();
        }
    }

    private void refresh() {
        if (current == null) return;
        tabCount.setText(String.valueOf(tabs.size()));
        String url = current.warnedUrl != null ? current.warnedUrl : current.url;
        boolean home = current.isHome() && current.warnedUrl == null;
        boolean plain = url != null && url.startsWith("http:");
        // Out of use, the box shows only the site's name.
        if (!address.hasFocus()) address.setText(home || url == null ? "" : Links.shortHost(url));
        lockMark.setImageResource(home || url == null ? R.drawable.ic_search : plain || current.warnedUrl != null ? R.drawable.ic_warning : R.drawable.ic_lock);
        lockMark.setImageTintList(ColorStateList.valueOf(current.warnedUrl != null ? RED : plain ? AMBER : home ? MUTED : GREEN));
        back.setAlpha(current.warnedUrl != null || (current.web != null && current.web.canGoBack()) ? 1f : 0.35f);
        forward.setAlpha(current.web != null && current.web.canGoForward() ? 1f : 0.35f);
        reload.setImageResource(loading ? R.drawable.ic_close : R.drawable.ic_reload);
        boolean off = !blockAds || adsOff.contains(Links.hostOf(url));
        badge.setText(current.blocked > 99 ? "99+" : String.valueOf(current.blocked));
        badge.setVisibility(current.blocked > 0 && !off ? View.VISIBLE : View.GONE);
        shield.setImageTintList(ColorStateList.valueOf(current.warnedUrl != null ? RED : off && !home ? MUTED : CYAN));
    }

    // ------------------------------------------------------------ home page

    /** Page titles are long: the part before the first dash or bar is usually the name. */
    private static String tileName(Store.Page page) {
        String name = page.title.split("\\s+[-|\\u00b7\\u2013\\u2014]\\s+|: ", 2)[0].trim();
        return name.isEmpty() ? Links.shortHost(page.url) : name;
    }

    /** Gives the home page this phone's own numbers and sites. */
    private void fillHome(Tab tab) {
        if (tab.web == null || !HOME.equals(tab.web.getUrl())) return;
        List<String[]> sites = new ArrayList<>();
        Set<String> hosts = new HashSet<>();
        for (Store.Page p : store.pages("bookmarks")) {
            if (sites.size() < 8 && hosts.add(Links.hostOf(p.url))) sites.add(new String[] {p.url, tileName(p)});
        }
        for (String[] s : SUGGESTED) {
            if (sites.size() < 8 && hosts.add(Links.hostOf(s[0]))) sites.add(s);
        }
        try {
            JSONArray list = new JSONArray();
            for (String[] s : sites) list.put(new JSONObject().put("url", s[0]).put("name", s[1]).put("icon", icons.inline(Links.hostOf(s[0]))));
            String[] engine = Links.engine(store.text("engine", "google"));
            JSONObject data = new JSONObject()
                    .put("private", isPrivate())
                    .put("engine", engine[2])
                    .put("engineName", engine[1])
                    .put("blocked", blockedEver.get())
                    .put("dangerous", store.number("dangerous"))
                    .put("upgraded", store.number("upgraded"))
                    .put("sites", list);
            tab.web.evaluateJavascript("setup(" + data + ")", null);
        } catch (JSONException e) {
            return; // the page keeps working without it
        }
        if (isPrivate()) return;
        List<String> wanted = new ArrayList<>(hosts);
        icons.fetch(wanted, () -> {
            if (tab == current && tab.isHome()) fillHome(tab);
        });
    }

    // ------------------------------------------------------------ going to a page

    void go(String typed) {
        if (typed.trim().isEmpty()) return;
        current.warnedUrl = null;
        if (warning != null) {
            holder.removeView(warning);
            warning = null;
        }
        load(current, typed.equals(HOME) ? HOME : Links.addressFor(typed, store.text("engine", "google")));
        refresh();
    }

    private void load(Tab tab, String url) {
        String safe = secured(tab, tidied(url));
        tab.url = safe;
        if (stopIfDangerous(tab, safe)) return;
        apply(tab.web, safe);
        tab.web.loadUrl(safe);
    }

    private String tidied(String url) {
        return url.startsWith("http") && store.on("cleanLinks") ? Links.clean(url) : url;
    }

    /** The https version of an http address, unless the site is local or the user said to keep it. */
    private String secured(Tab tab, String url) {
        if (!url.regionMatches(true, 0, "http://", 0, 7) || !store.on("https")) return url;
        String host = Links.hostOf(url);
        if (host.isEmpty() || allowedPlain.contains(host) || Rules.isLocal(host)) return url;
        tab.upgraded = host;
        store.setNumber("upgraded", store.number("upgraded") + 1);
        return "https://" + url.substring(7);
    }

    private boolean isDangerous(String url) {
        String host = Links.hostOf(url);
        return !host.isEmpty() && !allowed.contains(host) && Rules.warning(host) != null;
    }

    private boolean stopIfDangerous(Tab tab, String url) {
        String host = Links.hostOf(url);
        if (host.isEmpty() || allowed.contains(host)) return false;
        String found = Rules.warning(host);
        if (found == null) return false;
        if (!url.equals(tab.warnedUrl)) store.setNumber("dangerous", store.number("dangerous") + 1);
        tab.warnedUrl = url;
        tab.warnedLevel = found.startsWith("2") ? 2 : 1;
        tab.warnedReason = found.substring(found.indexOf('|') + 1);
        if (tab == current) {
            showWarning(tab);
            refresh();
        }
        return true;
    }

    /** Drawn by the app, not by a web page, so no page can press its buttons. */
    private void showWarning(Tab tab) {
        if (warning != null) holder.removeView(warning);
        ScrollView scroll = new ScrollView(this);
        int color = tab.warnedLevel == 2 ? RED : AMBER;
        scroll.setBackground(new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, new int[] {Color.argb(80, Color.red(color), Color.green(color), Color.blue(color)), BG, BG}));
        scroll.setClickable(true);
        scroll.setFillViewport(true);
        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setGravity(Gravity.CENTER_VERTICAL);
        page.setPadding(dp(24), dp(24), dp(24), dp(24));
        ImageView mark = picture(this, R.drawable.ic_warning_big, color);
        mark.setBackground(box(Color.argb(40, Color.red(color), Color.green(color), Color.blue(color)), dp(22)));
        LinearLayout.LayoutParams size = new LinearLayout.LayoutParams(dp(72), dp(72));
        size.bottomMargin = dp(20);
        page.addView(mark, size);
        page.addView(bold(this, tab.warnedLevel == 2 ? "Dangerous site blocked" : "This site looks suspicious", 25, TEXT));
        TextView host = words(this, Links.hostOf(tab.warnedUrl), 15, color);
        host.setPadding(0, dp(8), 0, dp(16));
        page.addView(host);
        TextView why = words(this, tab.warnedReason, 15, TEXT);
        why.setBackground(box(PANEL, dp(16)));
        why.setPadding(dp(16), dp(14), dp(16), dp(14));
        page.addView(why);
        TextView note = words(this, "Sites like this try to steal passwords or card numbers. Aeronix did not load anything from it.", 13, MUTED);
        note.setPadding(0, dp(14), 0, dp(22));
        page.addView(note);
        Button safety = bigButton("Go back to safety");
        safety.setOnClickListener(v -> leaveWarning());
        page.addView(safety, new LinearLayout.LayoutParams(WIDE, dp(50)));
        TextView anyway = words(this, "Open the site anyway (not recommended)", 13, MUTED);
        anyway.setGravity(Gravity.CENTER);
        anyway.setPadding(0, dp(18), 0, dp(8));
        anyway.setOnClickListener(v -> {
            String url = tab.warnedUrl;
            allowed.add(Links.hostOf(url));
            tab.warnedUrl = null;
            holder.removeView(warning);
            warning = null;
            load(tab, url);
            refresh();
        });
        page.addView(anyway);
        scroll.addView(page);
        warning = scroll;
        holder.addView(warning);
    }

    private void leaveWarning() {
        Tab tab = current;
        tab.warnedUrl = null;
        holder.removeView(warning);
        warning = null;
        String shown = tab.web.getUrl();
        if (shown != null && !isDangerous(shown)) {
            tab.url = shown;
        } else if (tab.web.canGoBack()) {
            tab.web.goBack();
        } else {
            load(tab, HOME);
        }
        refresh();
    }

    private void askPlain(Tab tab, String url) {
        String host = Links.hostOf(url);
        show(new AlertDialog.Builder(this)
                .setTitle("No secure connection")
                .setMessage(host + " could not be opened safely (https). Others on the network could read or change what you see and type.")
                .setPositiveButton("Go back", null)
                .setNegativeButton("Open anyway", (dialog, which) -> {
                    allowedPlain.add(host);
                    tab.upgraded = null;
                    load(tab, "http://" + url.substring(url.indexOf("//") + 2));
                }));
    }

    /** tel:, mailto: and app links: only after a tap, and only if the user agrees. */
    private void openOutside(String url) {
        show(new AlertDialog.Builder(this)
                .setTitle("Open another app?")
                .setMessage(url.length() > 120 ? url.substring(0, 120) + "..." : url)
                .setPositiveButton("Open", (dialog, which) -> {
                    try {
                        Intent intent = url.startsWith("intent:") ? Intent.parseUri(url, Intent.URI_INTENT_SCHEME) : new Intent(Intent.ACTION_VIEW, Uri.parse(url));
                        intent.addCategory(Intent.CATEGORY_BROWSABLE);
                        intent.setComponent(null);
                        intent.setSelector(null);
                        startActivity(intent);
                    } catch (Exception e) {
                        say("No app can open this link.");
                    }
                })
                .setNegativeButton("Cancel", null));
    }

    // ------------------------------------------------------------ the web view

    private static String kindOf(WebResourceRequest request) {
        Map<String, String> headers = request.getRequestHeaders();
        String accept = headers == null ? "" : String.valueOf(headers.get("Accept"));
        String path = String.valueOf(request.getUrl().getPath()).toLowerCase(Locale.ROOT);
        if (accept.startsWith("text/html")) return "sub_frame";
        if (accept.startsWith("text/css") || path.endsWith(".css")) return "stylesheet";
        if (path.endsWith(".js") || path.endsWith(".mjs")) return "script";
        if (accept.startsWith("image/") || path.matches(".*\\.(png|jpe?g|gif|webp|avif|svg|ico)")) return "image";
        if (path.matches(".*\\.(woff2?|ttf|otf)")) return "font";
        if (path.matches(".*\\.(mp4|webm|m3u8|mp3|m4a)")) return "media";
        return "xmlhttprequest";
    }

    private static WebResourceResponse nothing() {
        return new WebResourceResponse("text/plain", "utf-8", new ByteArrayInputStream(new byte[0]));
    }

    private WebView makeWebView(Tab tab) {
        WebView web = new WebView(this);
        web.setBackgroundColor(BG);
        WebSettings settings = web.getSettings();
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        settings.setSupportMultipleWindows(true);
        settings.setBuiltInZoomControls(true);
        settings.setDisplayZoomControls(false);
        settings.setUseWideViewPort(true);
        settings.setLoadWithOverviewMode(true);
        apply(web, tab.url);
        // Password apps are not offered anything typed in private tabs.
        if (isPrivate()) web.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);

        web.setWebViewClient(new WebViewClient() {
            @Override
            public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
                Uri uri = request.getUrl();
                String url = uri.toString();
                String scheme = String.valueOf(uri.getScheme()).toLowerCase(Locale.ROOT);
                if (scheme.equals("http") || scheme.equals("https")) {
                    if (!request.isForMainFrame()) return false;
                    if (scheme.equals("http") && request.isRedirect() && Links.hostOf(url).equals(tab.upgraded)) {
                        // A secure address that sends us straight back would loop for ever.
                        askPlain(tab, url);
                        return true;
                    }
                    String better = secured(tab, tidied(url));
                    if (!better.equals(url)) {
                        load(tab, better);
                        return true;
                    }
                    if (stopIfDangerous(tab, url)) return true;
                    apply(view, url);
                    return false;
                }
                if (scheme.equals("about") || scheme.equals("blob") || scheme.equals("data")) return false;
                if (scheme.equals("file") || scheme.equals("content") || scheme.equals("javascript")) return true;
                if (request.hasGesture()) openOutside(url);
                return true;
            }

            @Override
            public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
                String url = request.getUrl().toString();
                if (!url.startsWith("http")) return null;
                if (request.isForMainFrame()) {
                    // Nothing is fetched from a dangerous site, however the page got there.
                    return isDangerous(url) ? nothing() : null;
                }
                String page = tab.page;
                if (!blockAds || adsOff.contains(Links.hostOf(page)) || !Rules.blocks(url, page, kindOf(request))) return null;
                tab.blocked++;
                blockedEver.incrementAndGet();
                root.post(() -> {
                    if (tab == current) refresh();
                });
                return nothing();
            }

            @Override
            public void onPageStarted(WebView view, String url, Bitmap icon) {
                tab.page = url;
                tab.url = url;
                tab.blocked = 0;
                tab.watched = false;
                if (tab == current) passwords.hideFillBar();
                apply(view, url);
                if (stopIfDangerous(tab, url)) {
                    view.stopLoading();
                    return;
                }
                if (tab == current) {
                    loading = true;
                    progress.setVisibility(View.VISIBLE);
                    refresh();
                }
            }

            @Override
            public void onPageCommitVisible(WebView view, String url) {
                passwords.watch(tab);
            }

            @Override
            public void onPageFinished(WebView view, String url) {
                passwords.watch(tab);
                if (tab == current) {
                    loading = false;
                    progress.setVisibility(View.INVISIBLE);
                    refresh();
                }
                if (HOME.equals(url)) {
                    tab.title = "Home";
                    fillHome(tab);
                }
                // A moment later, once the page is drawn.
                root.postDelayed(() -> {
                    if (tab == current && switcher == null && warning == null) snapshot(tab, () -> { });
                }, 700);
                if (!url.startsWith("http") || tab.warnedUrl != null) return;
                store.visited(url, view.getTitle() == null ? "" : view.getTitle());
                if (blockAds && !adsOff.contains(Links.hostOf(url))) {
                    view.evaluateJavascript("(()=>{const s=document.createElement('style');s.textContent=" + JSONObject.quote(HIDE_ADS)
                            + ";(document.head||document.documentElement).appendChild(s)})()", null);
                }
            }

            @Override
            public void doUpdateVisitedHistory(WebView view, String url, boolean isReload) {
                if (tab.warnedUrl == null) tab.url = url;
                if (tab == current) refresh();
            }

            @Override
            public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
                if (!request.isForMainFrame() || !Links.hostOf(request.getUrl().toString()).equals(tab.upgraded)) return;
                int code = error.getErrorCode();
                if (code == ERROR_CONNECT || code == ERROR_FAILED_SSL_HANDSHAKE || code == ERROR_TIMEOUT) {
                    askPlain(tab, request.getUrl().toString());
                }
            }

            @Override
            public void onReceivedSslError(WebView view, SslErrorHandler handler, SslError error) {
                handler.cancel(); // a bad certificate is never accepted
                if (Links.hostOf(error.getUrl()).equals(tab.upgraded)) askPlain(tab, error.getUrl());
                else say("The security certificate of " + Links.hostOf(error.getUrl()) + " is not valid, so it was not opened.");
            }

            @Override
            public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
                // The page's process crashed: replace this tab instead of closing the browser.
                root.post(() -> {
                    Tab again = new Tab(tab.url);
                    int index = tabs.indexOf(tab);
                    if (index < 0) return;
                    tabs.set(index, again);
                    holder.removeView(tab.web);
                    tab.web.destroy();
                    if (tab == current) {
                        current = null;
                        select(again);
                    }
                });
                return true;
            }
        });

        web.setWebChromeClient(new WebChromeClient() {
            @Override
            public void onProgressChanged(WebView view, int percent) {
                if (tab == current) progress.setProgress(percent);
            }

            @Override
            public void onReceivedTitle(WebView view, String title) {
                tab.title = title;
            }

            @Override
            public void onReceivedIcon(WebView view, Bitmap icon) {
                tab.icon = icon;
                if (tab.url != null && tab.url.startsWith("http")) icons.put(Links.hostOf(tab.url), icon);
            }

            @Override
            public boolean onCreateWindow(WebView view, boolean dialog, boolean fromTap, Message result) {
                if (!fromTap && store.on("popups")) return false;
                Tab child = new Tab(null);
                tabs.add(child);
                select(child);
                ((WebView.WebViewTransport) result.obj).setWebView(child.web);
                result.sendToTarget();
                return true;
            }

            @Override
            public void onCloseWindow(WebView window) {
                root.post(() -> close(tab)); // not while the page is still calling
            }

            @Override
            public void onGeolocationPermissionsShowPrompt(String origin, GeolocationPermissions.Callback callback) {
                callback.invoke(origin, false, false); // this app never asks for your location
            }

            @Override
            public void onShowCustomView(View view, CustomViewCallback done) {
                leaveFullScreen();
                fullScreen = view;
                fullScreenDone = done;
                view.setBackgroundColor(Color.BLACK);
                ((ViewGroup) getWindow().getDecorView()).addView(view, new FrameLayout.LayoutParams(WIDE, WIDE));
                if (Build.VERSION.SDK_INT >= 30) {
                    WindowInsetsController bars = getWindow().getInsetsController();
                    bars.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                    bars.hide(WindowInsets.Type.systemBars());
                }
            }

            @Override
            public void onHideCustomView() {
                leaveFullScreen();
            }

            @Override
            public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> callback, FileChooserParams params) {
                if (chosenFile != null) chosenFile.onReceiveValue(null);
                chosenFile = callback;
                try {
                    awaitingResult = true;
                    startActivityForResult(params.createIntent(), PICK_FILE);
                } catch (ActivityNotFoundException e) {
                    awaitingResult = false;
                    chosenFile = null;
                    return false;
                }
                return true;
            }
        });

        web.setDownloadListener((url, agent, disposition, type, length) -> download(url, agent, disposition, type));
        return web;
    }

    private void leaveFullScreen() {
        if (fullScreen == null) return;
        ((ViewGroup) getWindow().getDecorView()).removeView(fullScreen);
        fullScreen = null;
        fullScreenDone.onCustomViewHidden();
        fullScreenDone = null;
        if (Build.VERSION.SDK_INT >= 30) getWindow().getInsetsController().show(WindowInsets.Type.systemBars());
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        awaitingResult = false;
        if (request == PICK_FILE && chosenFile != null) {
            chosenFile.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(result, data));
            chosenFile = null;
        }
    }

    private void download(String url, String agent, String disposition, String type) {
        if (!url.startsWith("http")) {
            say("This kind of download is not supported yet.");
            return;
        }
        String name = URLUtil.guessFileName(url, disposition, type);
        StringBuilder message = new StringBuilder(name).append("\n\nfrom ").append(Links.hostOf(url));
        if (name.toLowerCase(Locale.ROOT).endsWith(".apk")) message.append("\n\nThis is an app. Only install apps from people you trust.");
        if (url.startsWith("http:")) message.append("\n\nThe connection is not encrypted, so the file could be changed on the way.");
        if (isPrivate()) message.append("\n\nThe file stays on your phone after you close private tabs.");
        show(new AlertDialog.Builder(this)
                .setTitle("Download this file?")
                .setMessage(message)
                .setPositiveButton("Download", (dialog, which) -> {
                    try {
                        DownloadManager.Request request = new DownloadManager.Request(Uri.parse(url));
                        request.setMimeType(type);
                        String cookie = CookieManager.getInstance().getCookie(url);
                        if (cookie != null) request.addRequestHeader("Cookie", cookie);
                        request.addRequestHeader("User-Agent", agent);
                        request.setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED);
                        request.setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name);
                        getSystemService(DownloadManager.class).enqueue(request);
                        say("Downloading " + name);
                    } catch (Exception e) {
                        say("The download could not start.");
                    }
                })
                .setNegativeButton("Cancel", null));
    }

    // ------------------------------------------------------------ menu, shields and screens

    private void showMenu() {
        hideKeyboard();
        boolean web = current.url != null && current.url.startsWith("http") && current.warnedUrl == null;
        boolean saved = web && store.isBookmarked(current.url);
        Sheet menu = new Sheet(this).tile(R.drawable.ic_plus, "New tab", true, () -> open(HOME));
        if (isPrivate()) {
            menu.tile(R.drawable.ic_share, "Share", web, this::share)
                    .tile(R.drawable.ic_search, "Find", web, this::startFind)
                    .row(R.drawable.ic_download, "Downloads", null, true, () -> startActivity(new Intent(DownloadManager.ACTION_VIEW_DOWNLOADS)))
                    .row(R.drawable.ic_desktop, "Desktop site", current.desktop ? "On" : "Off", web, this::desktopSite)
                    .row(R.drawable.ic_back, "Back to normal tabs", null, true, this::toNormal)
                    .row(R.drawable.ic_trash, "Close private tabs", "erases everything", true, this::endPrivate);
        } else {
            menu.tile(R.drawable.ic_private, "Private tab", true, this::toPrivate)
                    .tile(saved ? R.drawable.ic_bookmark_full : R.drawable.ic_bookmark, saved ? "Saved" : "Bookmark", web, this::toggleBookmark)
                    .tile(R.drawable.ic_share, "Share", web, this::share)
                    .row(R.drawable.ic_search, "Find in page", null, web, this::startFind)
                    .row(R.drawable.ic_star, "Bookmarks", null, true, () -> showScreen(Screens.bookmarks(this)))
                    .row(R.drawable.ic_history, "History", null, true, () -> showScreen(Screens.history(this)))
                    .row(R.drawable.ic_key, "Passwords", null, true, passwords::open)
                    .row(R.drawable.ic_download, "Downloads", null, true, () -> startActivity(new Intent(DownloadManager.ACTION_VIEW_DOWNLOADS)))
                    .row(R.drawable.ic_desktop, "Desktop site", current.desktop ? "On" : "Off", web, this::desktopSite)
                    .row(R.drawable.ic_settings, "Settings", null, true, () -> showScreen(Screens.settings(this)));
            if (lock.isOn()) menu.row(R.drawable.ic_lock, "Lock now", null, true, this::showLock);
        }
        menu.show();
    }

    private void toPrivate() {
        startActivity(new Intent(this, PrivateActivity.class).putExtra("fresh-tab", true));
    }

    private void toNormal() {
        startActivity(new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK));
    }

    /** Erases the private session and ends its process, so nothing is left in memory either. */
    private void endPrivate() {
        holder.removeAllViews();
        for (Tab t : tabs) {
            if (t.web != null) t.web.destroy();
        }
        tabs.clear();
        current = null;
        CookieManager.getInstance().removeAllCookies(null);
        CookieManager.getInstance().flush();
        WebStorage.getInstance().deleteAllData();
        toNormal();
        finishAndRemoveTask();
        Context all = getApplicationContext();
        new Handler(Looper.getMainLooper()).postDelayed(() -> {
            Private.erase(all);
            android.os.Process.killProcess(android.os.Process.myPid());
        }, 800);
    }
    /** The shield next to the address: what is being done for this site. */
    private void showShields() {
        hideKeyboard();
        String host = Links.hostOf(current.url);
        if (host.isEmpty()) {
            if (isPrivate()) say("Shields are on in private tabs.");
            else showScreen(Screens.settings(this));
            return;
        }
        boolean up = !adsOff.contains(host);
        LinearLayout head = new LinearLayout(this);
        head.setOrientation(LinearLayout.VERTICAL);
        head.setGravity(Gravity.CENTER_HORIZONTAL);
        head.setPadding(0, 0, 0, dp(14));
        TextView name = bold(this, Links.shortHost(current.url), 18, TEXT);
        name.setGravity(Gravity.CENTER);
        head.addView(name);
        TextView number = bold(this, up && blockAds ? String.valueOf(current.blocked) : "0", 46, up && blockAds ? CYAN : MUTED);
        number.setGravity(Gravity.CENTER);
        head.addView(number);
        TextView caption = words(this, "ads and trackers blocked on this page", 12, MUTED);
        caption.setGravity(Gravity.CENTER);
        head.addView(caption);

        Sheet sheet = new Sheet(this).add(head);
        LinearLayout control = card(this);
        control.setBackground(box(RAISED, dp(18)));
        control.addView(switchRow(this, R.drawable.ic_shield, "Shields for this site", up ? "Turn off if the site does not work" : "Ads are allowed here", up, on -> {
            Set<String> next = new HashSet<>(adsOff);
            if (on) next.remove(host);
            else next.add(host);
            adsOff = next;
            store.setWords("adsOff", next);
            Sheet.closeOpen();
            current.web.reload();
            refresh();
        }));
        sheet.add(control);
        boolean secure = current.url.startsWith("https:");
        sheet.add(row(this, secure ? R.drawable.ic_lock : R.drawable.ic_warning, secure ? "Encrypted connection" : "NOT encrypted",
                secure ? "Others on the network cannot read it" : "Do not type passwords here", null, null));
        sheet.add(row(this, R.drawable.ic_check, "Dangerous site check", current.warnedUrl == null && !allowed.contains(host) ? "Nothing known against this site" : "You were warned about this site", null, null));
        sheet.add(row(this, R.drawable.ic_cookie, "Other sites' cookies", store.on("cookies") ? "Blocked" : "Allowed", null, null));
        if (!isPrivate()) sheet.row(R.drawable.ic_settings, "All Shields settings", null, true, () -> showScreen(Screens.settings(this)));
        sheet.show();
    }

    void showScreen(Screen screen) {
        endFind();
        closeScreen();
        panel = screen;
        frame.addView(screen, lockCover == null ? -1 : frame.indexOfChild(lockCover), new FrameLayout.LayoutParams(WIDE, WIDE));
        screen.setAlpha(0f);
        screen.setTranslationX(dp(40));
        screen.animate().alpha(1f).translationX(0).setDuration(180).start();
    }

    void closeScreen() {
        if (panel == null) return;
        getSystemService(InputMethodManager.class).hideSoftInputFromWindow(panel.getWindowToken(), 0);
        frame.removeView(panel);
        panel = null;
        applySettings(); // the passwords screen hid itself from screenshots
        root.requestFocus();
        if (current != null && current.isHome()) fillHome(current);
        refresh();
    }

    private void toggleBookmark() {
        if (store.isBookmarked(current.url)) {
            store.remove("bookmarks", current.url);
            say("Bookmark removed");
        } else {
            List<Store.Page> all = store.pages("bookmarks");
            all.add(0, new Store.Page(current.url, current.title));
            store.save("bookmarks", all);
            say("Bookmark added");
        }
    }

    private void share() {
        Intent send = new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, current.url);
        startActivity(Intent.createChooser(send, "Share page"));
    }

    private void desktopSite() {
        current.desktop = !current.desktop;
        WebSettings settings = current.web.getSettings();
        String usual = WebSettings.getDefaultUserAgent(this);
        settings.setUserAgentString(current.desktop ? usual.replaceFirst("\\(Linux; Android[^)]*\\)", "(X11; Linux x86_64)").replace(" Mobile ", " ") : null);
        current.web.reload();
    }

    /** Removes everything websites left behind, and the history. */
    private void wipe() {
        store.forget();
        previews.clear();
        for (Tab t : tabs) t.preview = null;
        CookieManager.getInstance().removeAllCookies(null);
        WebStorage.getInstance().deleteAllData();
        WebView any = current != null && current.web != null ? current.web : new WebView(this);
        any.clearCache(true);
        for (Tab t : tabs) {
            if (t.web != null) t.web.clearHistory();
        }
    }

    void clearData() {
        show(new AlertDialog.Builder(this)
                .setTitle("Clear browsing data?")
                .setMessage("History, cookies, saved site data and cached files are removed. You will be signed out of websites. Bookmarks stay.")
                .setPositiveButton("Clear", (dialog, which) -> {
                    wipe();
                    refresh();
                    say("Browsing data cleared");
                })
                .setNegativeButton("Cancel", null));
    }

    void makeDefault() {
        RoleManager roles = getSystemService(RoleManager.class);
        if (roles.isRoleHeld(RoleManager.ROLE_BROWSER)) {
            say("Aeronix is already your default browser.");
        } else if (roles.isRoleAvailable(RoleManager.ROLE_BROWSER)) {
            awaitingResult = true;
            startActivityForResult(roles.createRequestRoleIntent(RoleManager.ROLE_BROWSER), DEFAULT_BROWSER);
        }
    }

    // ------------------------------------------------------------ tab cards

    /** Takes the tab's picture, unless its page is still arriving and the old picture is better. */
    private void snapshot(Tab tab, Runnable after) {
        // Not while the lock or another screen covers the page: that would be its picture.
        if (lockCover != null || panel != null) after.run();
        else if (tab.preview != null && tab.web != null && tab.web.getProgress() < 100) after.run();
        else previews.capture(getWindow(), holder, tab, after);
    }

    private void showTabs() {
        if (switcher != null) return;
        hideKeyboard();
        endFind();
        snapshot(current, () -> {
            if (switcher != null || isFinishing()) return;
            switcher = new TabSwitcher(this, tabs, current, isPrivate(), new TabSwitcher.Actions() {
                @Override
                public void pick(Tab tab) {
                    if (tab != current) select(tab);
                    hideTabs();
                }

                @Override
                public void close(Tab tab) {
                    boolean last = tabs.size() == 1;
                    MainActivity.this.close(tab);
                    if (switcher == null) return;
                    if (last) {
                        hideTabs(); // a fresh home tab took its place
                    } else {
                        switcher.setCurrent(current);
                        switcher.fill(false);
                    }
                }

                @Override
                public void closeAll() {
                    MainActivity.this.show(new AlertDialog.Builder(MainActivity.this)
                            .setTitle("Close all tabs?")
                            .setPositiveButton("Close all", (d, which) -> {
                                for (Tab tab : new ArrayList<>(tabs)) {
                                    if (tab != current) MainActivity.this.close(tab);
                                }
                                MainActivity.this.close(current);
                                hideTabs();
                            })
                            .setNegativeButton("Cancel", null));
                }

                @Override
                public void newTab() {
                    open(HOME);
                    hideTabs();
                }

                @Override
                public void done() {
                    hideTabs();
                }
            });
            frame.addView(switcher, lockCover == null ? -1 : frame.indexOfChild(lockCover));
            switcher.setAlpha(0f);
            switcher.animate().alpha(1f).setDuration(160).start();
        });
    }

    private void hideTabs() {
        TabSwitcher leaving = switcher;
        if (leaving == null) return;
        switcher = null;
        leaving.animate().alpha(0f).scaleX(1.06f).scaleY(1.06f).setDuration(160).withEndAction(() -> frame.removeView(leaving)).start();
    }

    // ------------------------------------------------------------ back

    private void goBack() {
        if (lockCover != null) {
            moveTaskToBack(true);
        } else if (fullScreen != null) {
            leaveFullScreen();
        } else if (panel != null) {
            closeScreen();
        } else if (switcher != null) {
            hideTabs();
        } else if (findBar.getVisibility() == View.VISIBLE) {
            endFind();
        } else if (address.hasFocus()) {
            hideKeyboard();
        } else if (current.warnedUrl != null) {
            leaveWarning();
        } else if (current.web.canGoBack()) {
            current.web.goBack();
        } else if (tabs.size() > 1) {
            close(current);
        } else {
            moveTaskToBack(true);
        }
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        goBack(); // Android 12 and older
    }
}
