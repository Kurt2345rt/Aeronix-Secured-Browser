package io.github.kurt2345rt.aeronix;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.app.AlertDialog;
import android.app.admin.DevicePolicyManager;
import android.content.Context;
import android.app.DownloadManager;
import android.app.role.RoleManager;
import android.content.ActivityNotFoundException;
import android.app.PictureInPictureParams;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.content.res.ColorStateList;
import android.util.Rational;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.ImageDecoder;
import android.graphics.Insets;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.LayerDrawable;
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
import android.view.MotionEvent;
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
import android.webkit.WebMessage;
import android.webkit.WebMessagePort;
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
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.OutputStream;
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
    private static final int PICK_FILE = 1;
    private static final int DEFAULT_BROWSER = 2;
    private static final int PICK_PICTURE = 3;
    private static final int PICK_BOOKMARKS = 4;
    /** Most pages kept awake at once while memory saving is on, and how long one may sit unused. */
    private static final int AWAKE = 6;
    private static final long NAP_AFTER = 20 * 60_000;
    /** Set while the app rebuilds itself for a new theme, which is not a new start. */
    private static boolean restyling;
    private Guard guard;
    /** Tabs closed lately, newest first. Kept in memory only. */
    private final List<Store.Page> closed = new ArrayList<>();
    private Suggest suggest;
    private ScrollView hints;
    private LinearLayout hintList;
    private boolean filling;
    private LinearLayout notice;
    private LinearLayout dock;
    /** "Full screen" and "Pop-out video" from the menu. */
    private boolean immersive;
    private boolean popped;
    Store store;
    Icons icons;
    private Previews previews;
    /** The new tab page, and its address in this window. */
    private Home home;
    private String HOME;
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
    /** The bottom of the screen: the address box, then the buttons. */
    private LinearLayout addressBar;
    private LinearLayout nav;
    /** The address box can sit above the page instead of with the buttons. */
    private LinearLayout topDock;
    private boolean barTop;
    /** Scrolling down a page also hides the address box. */
    private boolean barHides;
    private LinearLayout findBar;
    /** The buttons are tucked away while a page is being scrolled down. */
    private boolean tucked;
    private int pulled;
    private long tuckedAt;
    private boolean typingShown;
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
    private Downloads downloads;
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
        Look.theme(store.text("theme", "graphite"), store.text("accent", "#3d7bff"));
        home = new Home(this, store, icons, isPrivate());
        HOME = home.address();
        previews = new Previews(getCacheDir());
        passwords = new Passwords(this);
        downloads = new Downloads(this, isPrivate());
        guard = new Guard(this);
        boolean again = restyling;
        restyling = false;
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

        boolean startHome = !again && "home".equals(store.text("startup", "restore"));
        if (!isPrivate()) {
            if (store.on("fresh") && !again) {
                wipe();
                store.save("tabs", new ArrayList<>());
            }
            restoreTabs();
        }
        int selected = store.selected();
        Uri sent = again ? null : webAddress(getIntent());
        if (startHome) tabs.removeIf(t -> !t.pinned);
        if (sent != null) {
            open(sent.toString());
        } else if (tabs.isEmpty() || startHome) {
            open(HOME);
        } else {
            select(tabs.get(Math.max(0, Math.min(selected, tabs.size() - 1))));
        }
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::goBack);
        }
        if (locked) showLock();
        else if (again) showScreen(Screens.settings(this));
        justCreated = true;
    }

    private void restoreTabs() {
        JSONArray marks;
        try {
            marks = new JSONArray(store.text("tabMarks", "[]"));
        } catch (JSONException e) {
            marks = new JSONArray();
        }
        int at = 0;
        for (Store.Page p : store.pages("tabs")) {
            // Version 1.4 kept its home page as a file.
            Tab tab = new Tab(p.url.startsWith("file:") ? HOME : p.url);
            tab.title = p.title;
            JSONObject mark = marks.optJSONObject(at++);
            if (mark != null) {
                tab.pinned = mark.optBoolean("p");
                tab.group = mark.optString("g");
            }
            previews.restore(tab);
            tabs.add(tab);
        }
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
        // Our own two windows ask each other for a new tab. At worst another app gets a home page.
        if (intent.getBooleanExtra("fresh-tab", false)) {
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
            JSONArray marks = new JSONArray();
            for (Tab t : tabs) {
                // A window a page opened may not have an address yet.
                open.add(new Store.Page(t.url == null ? HOME : t.url, t.title));
                try {
                    marks.put(new JSONObject().put("p", t.pinned).put("g", t.group));
                } catch (JSONException e) {
                    marks.put(JSONObject.NULL);
                }
            }
            store.save("tabs", open);
            store.setText("tabMarks", marks.toString());
            store.select(tabs.indexOf(current));
            store.setNumber("blocked", blockedEver.get());
            previews.save(tabs);
        }
        CookieManager.getInstance().flush();
        // Remember when the owner left: coming back later asks again.
        if (lockCover == null && lock.isOn()) lock.seenNow(awaitingResult ? 60_000 : 0);
        // A video popped out of the window keeps playing.
        if (current != null && current.web != null && !isInPictureInPictureMode()) current.web.onPause();
        super.onPause();
    }

    @Override
    protected void onStop() {
        if (popped && current != null && current.web != null) current.web.onPause();
        super.onStop();
    }

    @Override
    protected void onUserLeaveHint() {
        super.onUserLeaveHint();
        // Leaving while a video fills the screen carries it along in a small window.
        if (fullScreen != null) floatWindow();
    }

    @Override
    public void onPictureInPictureModeChanged(boolean small, android.content.res.Configuration now) {
        super.onPictureInPictureModeChanged(small, now);
        if (small) return;
        popped = false;
        if (current != null && current.web != null) {
            current.web.evaluateJavascript("(()=>{const v=document.querySelector('video[data-aeronix]');"
                    + "if(v){v.style.cssText=v.dataset.aeronix;v.removeAttribute('data-aeronix')}})()", null);
        }
        arrange();
    }

    /** A video in a small window over other apps. Not for private tabs or a locked browser. */
    private boolean floatWindow() {
        if (isPrivate() || lock.isOn() || !getPackageManager().hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)) return false;
        try {
            return enterPictureInPictureMode(new PictureInPictureParams.Builder().setAspectRatio(new Rational(16, 9)).build());
        } catch (IllegalStateException e) {
            return false;
        }
    }

    void popOutVideo() {
        if (isPrivate() || lock.isOn()) {
            say("Pop-out video is off for private tabs and while Aeronix lock is on.");
            return;
        }
        current.web.evaluateJavascript("(()=>{const all=[...document.querySelectorAll('video')].filter(v=>v.videoWidth>0);"
                + "all.sort((a,b)=>b.clientWidth*b.clientHeight-a.clientWidth*a.clientHeight);const v=all[0];if(!v)return false;"
                + "v.dataset.aeronix=v.style.cssText;v.style.cssText='position:fixed;left:0;top:0;width:100vw;height:100vh;z-index:2147483647;background:#000;object-fit:contain';"
                + "v.play();return true})()", found -> {
            if (!"true".equals(found)) {
                say("No video to pop out here. Start the video, or tap its full screen button and then press Home.");
                return;
            }
            popped = true;
            arrange();
            if (!floatWindow()) {
                onPictureInPictureModeChanged(false, getResources().getConfiguration());
                say("This phone does not allow pop-out video.");
            }
        });
    }

    /** The page alone, without the bars. Back brings them back. */
    private void fillScreen(boolean on) {
        immersive = on;
        arrange();
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController bars = getWindow().getInsetsController();
            if (on) {
                bars.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                bars.hide(WindowInsets.Type.systemBars());
            } else {
                bars.show(WindowInsets.Type.systemBars());
            }
        }
        if (on) say("Press Back to leave full screen.");
    }

    @Override
    public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        if (level >= TRIM_MEMORY_RUNNING_LOW && level != TRIM_MEMORY_UI_HIDDEN && store.on("memorySaver")) {
            for (Tab t : tabs) sleep(t);
        }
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
        int sky = isPrivate() ? Color.rgb(19, 11, 33) : BG;
        int chrome = isPrivate() ? Color.rgb(32, 18, 54) : PANEL;
        root.setBackgroundColor(sky);
        // Takes the first focus, so the address box does not open the keyboard by itself.
        root.setFocusableInTouchMode(true);
        root.setDefaultFocusHighlightEnabled(false); // or a grey sheet covers the whole screen

        // Only used when the address box is set to the top.
        topDock = new LinearLayout(this);
        topDock.setOrientation(LinearLayout.VERTICAL);
        topDock.setBackground(box(chrome, dp(22)));
        topDock.setVisibility(View.GONE);
        LinearLayout.LayoutParams above = new LinearLayout.LayoutParams(WIDE, SNUG);
        above.setMargins(dp(6), dp(4), dp(6), dp(4));
        root.addView(topDock, above);

        FrameLayout stage = new FrameLayout(this);
        holder = new FrameLayout(this);
        holder.setBackgroundColor(BG);
        stage.addView(holder, new FrameLayout.LayoutParams(WIDE, WIDE));
        // The address suggestions lie over the page, the best one next to the box.
        hints = new ScrollView(this);
        hints.setFillViewport(true);
        hints.setBackgroundColor(sky);
        hints.setClickable(true);
        hints.setVisibility(View.GONE);
        hintList = new LinearLayout(this);
        hintList.setOrientation(LinearLayout.VERTICAL);
        hintList.setGravity(Gravity.BOTTOM);
        hintList.setPadding(dp(8), dp(8), dp(8), dp(4));
        hints.addView(hintList);
        stage.addView(hints, new FrameLayout.LayoutParams(WIDE, WIDE));
        root.addView(stage, new LinearLayout.LayoutParams(WIDE, 0, 1));

        notice = new LinearLayout(this);
        notice.setGravity(Gravity.CENTER_VERTICAL);
        notice.setPadding(dp(14), dp(6), dp(6), dp(6));
        notice.setBackgroundColor(RAISED);
        notice.setVisibility(View.GONE);
        root.addView(notice);

        fillBar = new LinearLayout(this);
        fillBar.setGravity(Gravity.CENTER_VERTICAL);
        fillBar.setPadding(dp(8), dp(6), dp(6), dp(6));
        fillBar.setBackgroundColor(RAISED);
        fillBar.setVisibility(View.GONE);
        root.addView(fillBar);

        dock = new LinearLayout(this);
        dock.setOrientation(LinearLayout.VERTICAL);
        GradientDrawable shelf = box(chrome, 0);
        float round = dp(24);
        shelf.setCornerRadii(new float[] {round, round, round, round, 0, 0, 0, 0});
        dock.setBackground(shelf);

        progress = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        progress.setProgressTintList(ColorStateList.valueOf(CYAN));
        LinearLayout.LayoutParams thin = new LinearLayout.LayoutParams(WIDE, dp(3));
        thin.setMargins(dp(24), 0, dp(24), 0);
        dock.addView(progress, thin);
        buildAddressBar();
        dock.addView(addressBar);
        buildFindBar();
        dock.addView(findBar);

        nav = new LinearLayout(this);
        nav.setGravity(Gravity.CENTER_VERTICAL);
        LinearLayout.LayoutParams each = new LinearLayout.LayoutParams(0, dp(54), 1);
        back = icon(R.drawable.ic_back, "Back", v -> {
            if (current.warnedUrl != null) leaveWarning();
            else if (current.web != null && current.web.canGoBack()) current.web.goBack();
        });
        forward = icon(R.drawable.ic_forward, "Forward", v -> {
            if (current.web != null && current.web.canGoForward()) current.web.goForward();
        });
        nav.addView(back, each);
        nav.addView(forward, each);
        FrameLayout homeSpot = new FrameLayout(this);
        ImageButton home = icon(R.drawable.ic_home, "Home", v -> go(HOME));
        // A soft rounded tile with a thin coloured edge.
        GradientDrawable glass = new GradientDrawable(GradientDrawable.Orientation.TL_BR,
                new int[] {ACCENT & 0xffffff | 90 << 24, CYAN & 0xffffff | 50 << 24});
        glass.setCornerRadius(dp(15));
        glass.setStroke(dp(1), CYAN & 0xffffff | 150 << 24);
        home.setBackground(glass);
        homeSpot.addView(home, new FrameLayout.LayoutParams(dp(58), dp(40), Gravity.CENTER));
        nav.addView(homeSpot, each);
        FrameLayout count = new FrameLayout(this);
        count.setBackgroundResource(ripple(this, true));
        count.setContentDescription("Tabs");
        count.setOnClickListener(v -> showTabs());
        count.setOnLongClickListener(v -> {
            newTabChoice();
            return true;
        });
        tabCount = bold(this, "1", 13, TEXT);
        tabCount.setGravity(Gravity.CENTER);
        GradientDrawable square = box(Color.TRANSPARENT, dp(7));
        // Private tabs have a broken outline, so it is plain which kind you are in.
        if (isPrivate()) square.setStroke(dp(2), Color.rgb(190, 160, 255), dp(4), dp(3));
        else square.setStroke(dp(2), TEXT);
        tabCount.setBackground(square);
        count.addView(tabCount, new FrameLayout.LayoutParams(dp(25), dp(25), Gravity.CENTER));
        nav.addView(count, each);
        nav.addView(icon(R.drawable.ic_menu, "Menu", v -> showMenu()), each);
        dock.addView(nav);
        root.addView(dock);

        // Other screens (tabs, settings, the lock) are laid over the browser.
        frame = new FrameLayout(this);
        frame.setBackgroundColor(sky);
        frame.addView(root);

        // Newer Android draws apps behind the status and navigation bars: keep clear of them.
        if (Build.VERSION.SDK_INT >= 30) {
            frame.setOnApplyWindowInsetsListener((v, insets) -> {
                Insets space = insets.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                v.setPadding(space.left, space.top, space.right, space.bottom);
                // The strip under the buttons has their colour, the one above the page its own.
                LayerDrawable around = new LayerDrawable(new Drawable[] {new ColorDrawable(sky), new ColorDrawable(chrome)});
                around.setLayerGravity(1, Gravity.BOTTOM);
                around.setLayerHeight(1, space.bottom);
                v.setBackground(around);
                // Closing the keyboard also finishes typing an address.
                boolean keyboard = insets.isVisible(WindowInsets.Type.ime());
                if (typingShown && !keyboard && address.hasFocus()) address.clearFocus();
                typingShown = keyboard;
                return WindowInsets.CONSUMED;
            });
        }
        setContentView(frame);
        getWindow().setStatusBarColor(sky);
        getWindow().setNavigationBarColor(chrome);
        placeBar();
    }

    /** Puts the address box where Settings says: above the page, or below it with the buttons. */
    void placeBar() {
        barTop = "top".equals(store.text("barPlace", "bottom"));
        barHides = store.on("barHides");
        ((ViewGroup) progress.getParent()).removeView(progress);
        ((ViewGroup) addressBar.getParent()).removeView(addressBar);
        LinearLayout.LayoutParams thin = new LinearLayout.LayoutParams(WIDE, dp(3));
        thin.setMargins(dp(24), 0, dp(24), 0);
        if (barTop) {
            topDock.addView(addressBar);
            topDock.addView(progress, thin);
        } else {
            dock.addView(progress, 0, thin);
            dock.addView(addressBar, 1);
        }
        // Suggestions open next to the box.
        hintList.setGravity(barTop ? Gravity.TOP : Gravity.BOTTOM);
        tucked = false;
        arrange();
    }

    /** Which parts of the bars show. */
    private void arrange() {
        boolean finding = findBar.getVisibility() == View.VISIBLE;
        boolean typing = address.hasFocus();
        // The home page has its own search box, so the address box waits until it is wanted.
        boolean home = current != null && current.isHome() && current.warnedUrl == null;
        boolean scrolledAway = tucked && !home && !typing;
        boolean noBox = finding || (home && !typing) || (barHides && scrolledAway);
        addressBar.setVisibility(noBox ? View.GONE : View.VISIBLE);
        nav.setVisibility(finding || typing || (tucked && !home) ? View.GONE : View.VISIBLE);
        boolean away = immersive || popped;
        dock.setVisibility(away || (barHides && scrolledAway && !finding) ? View.GONE : View.VISIBLE);
        topDock.setVisibility(away || !barTop || noBox ? View.GONE : View.VISIBLE);
    }

    /** Fills the list over the address box. */
    private void showHints(String typed) {
        if (suggest == null) return;
        List<Suggest.Row> rows = suggest.rows(typed, Links.engine(store));
        hintList.removeAllViews();
        for (int n = 0; n < rows.size(); n++) {
            int i = barTop ? n : rows.size() - 1 - n; // the best one nearest the box
            Suggest.Row row = rows.get(i);
            // What the keyboard's Go button opens is marked.
            boolean first = i == 0 && !typed.trim().isEmpty();
            boolean search = row.kind.equals("search");
            LinearLayout line = new LinearLayout(this);
            line.setGravity(Gravity.CENTER_VERTICAL);
            line.setPadding(dp(10), dp(8), dp(10), dp(8));
            if (first) line.setBackground(box(PANEL, dp(16)));
            else line.setBackgroundResource(ripple(this, false));
            String name = row.title.isEmpty() ? Links.shortHost(row.url) : row.title;
            View mark;
            if (search) {
                ImageView glass = picture(this, R.drawable.ic_search, CYAN);
                glass.setBackground(box(RAISED, dp(11)));
                mark = glass;
            } else {
                mark = siteMark(this, icons.get(Links.hostOf(row.url)), name);
            }
            line.addView(mark, new LinearLayout.LayoutParams(dp(36), dp(36)));
            LinearLayout text = new LinearLayout(this);
            text.setOrientation(LinearLayout.VERTICAL);
            text.setPadding(dp(13), 0, 0, 0);
            text.addView(oneLine(this, name, 15, TEXT));
            String under = search ? "Search with " + Links.engine(store)[1]
                    : (row.kind.equals("bookmark") ? "Bookmark  ·  " : "") + Suggest.plain(row.url);
            text.addView(oneLine(this, under, 12, MUTED));
            line.addView(text, new LinearLayout.LayoutParams(0, SNUG, 1));
            line.setOnClickListener(v -> {
                hideKeyboard();
                go(row.url);
            });
            hintList.addView(line, new LinearLayout.LayoutParams(WIDE, SNUG));
        }
        hints.setVisibility(rows.isEmpty() ? View.GONE : View.VISIBLE);
        hints.post(() -> hints.scrollTo(0, barTop ? 0 : hintList.getHeight())); // not fullScroll(), which takes the cursor
    }

    private void hideHints() {
        suggest = null;
        hints.setVisibility(View.GONE);
        hintList.removeAllViews();
    }

    /** A line above the bars about something Aeronix just stopped, with one thing to do about it. */
    private void notice(String text, String action, Runnable run) {
        notice.removeAllViews();
        notice.addView(words(this, text, 13, TEXT), new LinearLayout.LayoutParams(0, SNUG, 1));
        if (action != null) {
            TextView button = bold(this, action, 13, ACCENT);
            button.setPadding(dp(12), dp(10), dp(8), dp(10));
            button.setOnClickListener(v -> {
                notice.setVisibility(View.GONE);
                run.run();
            });
            notice.addView(button);
        }
        notice.addView(icon(R.drawable.ic_close_small, "Dismiss", v -> notice.setVisibility(View.GONE)), new LinearLayout.LayoutParams(dp(40), dp(40)));
        notice.setVisibility(View.VISIBLE);
        int turn = notice.getChildAt(0).hashCode();
        later(() -> {
            if (notice.getChildCount() > 0 && notice.getChildAt(0).hashCode() == turn) notice.setVisibility(View.GONE);
        }, 9000);
    }

    private void tuck(boolean away) {
        pulled = 0;
        if (tucked == away) return;
        tucked = away;
        tuckedAt = SystemClock.uptimeMillis();
        arrange();
    }

    /** Scrolling down a page gives it more room; scrolling up brings the buttons back. */
    private void scrolled(int y, int by) {
        // The page changes size when they move, which scrolls it a little by itself.
        if (SystemClock.uptimeMillis() - tuckedAt < 300) return;
        pulled = (by > 0) == (pulled > 0) ? pulled + by : by;
        if (y <= 0 || pulled < -dp(24)) tuck(false);
        else if (pulled > dp(56) && y > dp(120)) tuck(true);
    }

    private void typeAddress() {
        addressBar.setVisibility(View.VISIBLE);
        (barTop ? topDock : dock).setVisibility(View.VISIBLE);
        address.requestFocus();
        // After it has been laid out, or the keyboard may not come up.
        address.post(() -> getSystemService(InputMethodManager.class).showSoftInput(address, 0));
    }

    /** The tab before or after this one, for a swipe along the address box. */
    private void step(int by) {
        int next = tabs.indexOf(current) + by;
        if (next >= 0 && next < tabs.size()) select(tabs.get(next));
    }

    @SuppressLint("ClickableViewAccessibility")
    private void buildAddressBar() {
        addressBar = new LinearLayout(this);
        addressBar.setGravity(Gravity.CENTER_VERTICAL);
        addressBar.setPadding(dp(12), dp(7), dp(6), dp(5));

        LinearLayout pill = new LinearLayout(this);
        pill.setGravity(Gravity.CENTER_VERTICAL);
        GradientDrawable back = box(BG, dp(22));
        back.setStroke(dp(1), isPrivate() ? Color.rgb(139, 92, 246) : LINE);
        pill.setBackground(back);
        lockMark = picture(this, R.drawable.ic_search, MUTED);
        pill.addView(lockMark, new LinearLayout.LayoutParams(dp(36), dp(42)));

        address = new EditText(this);
        address.setSingleLine(true);
        address.setTextSize(14);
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
            // A well known or often used site that was recognised opens, as marked in the list.
            if (suggest != null && !typed.trim().isEmpty()) {
                List<Suggest.Row> rows = suggest.rows(typed, Links.engine(store));
                if (!rows.isEmpty() && rows.get(0).kind.equals("site")) typed = rows.get(0).url;
            }
            hideKeyboard();
            go(typed);
            return true;
        });
        address.setOnFocusChangeListener((v, focused) -> {
            if (focused) {
                suggest = new Suggest(store, isPrivate());
                // The whole address, selected, ready to be typed over.
                filling = true;
                address.setText(current.isHome() ? "" : current.url);
                filling = false;
                address.post(address::selectAll);
                arrange();
                showHints("");
            } else {
                hideHints();
                refresh();
            }
        });
        address.addTextChangedListener(new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence s, int start, int count, int after) {
            }

            @Override
            public void onTextChanged(CharSequence s, int start, int before, int count) {
                if (!filling && address.hasFocus()) showHints(s.toString());
            }

            @Override
            public void afterTextChanged(Editable s) {
            }
        });
        // Out of use, a tap on the box starts typing and a swipe along it changes tab.
        float[] from = new float[2];
        address.setOnTouchListener((v, event) -> {
            if (address.hasFocus()) return false;
            if (event.getActionMasked() == MotionEvent.ACTION_DOWN) {
                from[0] = event.getRawX();
                from[1] = event.getRawY();
            } else if (event.getActionMasked() == MotionEvent.ACTION_UP) {
                float across = event.getRawX() - from[0];
                float down = event.getRawY() - from[1];
                if (Math.abs(across) > dp(64) && Math.abs(across) > 2 * Math.abs(down)) step(across < 0 ? 1 : -1);
                else if (Math.abs(across) < dp(12) && Math.abs(down) < dp(12)) typeAddress();
            }
            return true;
        });
        pill.addView(address, new LinearLayout.LayoutParams(0, dp(42), 1));
        reload = icon(R.drawable.ic_reload, "Reload", v -> {
            if (current.web == null) return;
            if (loading) current.web.stopLoading();
            else current.web.reload();
        });
        pill.addView(reload, new LinearLayout.LayoutParams(dp(42), dp(42)));
        addressBar.addView(pill, new LinearLayout.LayoutParams(0, dp(44), 1));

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
        addressBar.addView(shields, new LinearLayout.LayoutParams(dp(46), dp(44)));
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
        findBox.setTextSize(14);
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
        findBar.setVisibility(View.VISIBLE);
        arrange();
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
        arrange();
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
        barHides = store.on("barHides");
        tucked = false;
        arrange();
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
        web.setBackgroundColor(Home.is(url) ? BG : Color.WHITE);
        WebSettings settings = web.getSettings();
        settings.setJavaScriptEnabled(Home.is(url) || store.on("js"));
        settings.setJavaScriptCanOpenWindowsAutomatically(!store.on("popups"));
        settings.setSafeBrowsingEnabled(store.on("safeBrowsing"));
        settings.setTextZoom(zoomFor(url));
        settings.setMediaPlaybackRequiresUserGesture(store.on("autoplay"));
        boolean dark = store.on("darkSites") && !Home.is(url);
        if (Build.VERSION.SDK_INT >= 33) settings.setAlgorithmicDarkeningAllowed(dark);
        else settings.setForceDark(dark ? WebSettings.FORCE_DARK_ON : WebSettings.FORCE_DARK_OFF);
        CookieManager.getInstance().setAcceptThirdPartyCookies(web, !store.on("cookies"));
    }

    private JSONObject zooms() {
        try {
            return new JSONObject(store.text("zooms", "{}"));
        } catch (JSONException e) {
            return new JSONObject();
        }
    }

    /** The size chosen for this site, or the usual one from Settings. */
    private int zoomFor(String url) {
        int usual = Integer.parseInt(store.text("textZoom", "100"));
        return Home.is(url) ? usual : zooms().optInt(Links.hostOf(url), usual);
    }

    void chooseZoom() {
        String host = Links.hostOf(current.url);
        int now = zoomFor(current.url);
        Sheet sheet = new Sheet(this);
        for (int size : new int[] {70, 85, 100, 115, 130, 150, 200}) {
            sheet.row(R.drawable.ic_text, size + "%", size == now ? "✓" : null, true, () -> {
                JSONObject all = zooms();
                try {
                    if (size == Integer.parseInt(store.text("textZoom", "100"))) all.remove(host);
                    else all.put(host, size);
                } catch (JSONException e) {
                    return;
                }
                // A private tab changes size for now, but nothing is written down.
                store.setText("zooms", all.toString());
                current.web.getSettings().setTextZoom(size);
            });
        }
        sheet.show();
    }

    private boolean shieldsOn(String url) {
        return !adsOff.contains(Links.hostOf(url));
    }

    /** What runs inside a website for you. Asked for at each stage of loading; it only runs once. */
    private void protect(WebView view, String url) {
        if (url == null || !url.startsWith("http") || Home.is(url) || !store.on("js") || !shieldsOn(url)) return;
        guard.protect(view, store.on("fingerprint"), store.on("gpc"), store.on("traps"), blockAds);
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
        if (immersive) fillScreen(false);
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
        notice.setVisibility(View.GONE);
        if (current != null && current != tab && current.web != null) {
            if (switcher == null) snapshot(current, () -> { });
            current.web.onPause();
            current.seen = SystemClock.uptimeMillis();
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
        tuck(false);
        // A sleeping tab wakes with its back and forward pages.
        Bundle kept = tab.kept;
        tab.kept = null;
        if (tab.warnedUrl != null) showWarning(tab);
        else if (fresh && kept != null && tab.web.restoreState(kept) != null) apply(tab.web, tab.url);
        else if (fresh && tab.url != null) load(tab, tab.url);
        else if (tab.isHome()) fillHome(tab);
        refresh();
        saveMemory();
    }

    /** Lets a tab that is not in front give its memory back. */
    private void sleep(Tab tab) {
        if (tab == current || tab.web == null || tab.pinned || tab.warnedUrl != null || tab.url == null) return;
        Bundle kept = new Bundle();
        if (tab.web.saveState(kept) != null) tab.kept = kept;
        holder.removeView(tab.web);
        tab.web.destroy();
        tab.web = null;
        tab.watched = false;
        tab.channel = null;
    }

    private void saveMemory() {
        if (!store.on("memorySaver")) return;
        List<Tab> awake = new ArrayList<>();
        for (Tab t : tabs) {
            if (t != current && t.web != null) awake.add(t);
        }
        awake.sort((a, b) -> Long.compare(b.seen, a.seen));
        long now = SystemClock.uptimeMillis();
        for (int i = 0; i < awake.size(); i++) {
            Tab t = awake.get(i);
            // A window just opened by a page has not been in front yet.
            if (t.seen > 0 && (i >= AWAKE - 1 || now - t.seen > NAP_AFTER)) sleep(t);
        }
    }

    private void close(Tab tab) {
        int index = tabs.indexOf(tab);
        if (index < 0) return;
        tabs.remove(index);
        if (tab.url != null && tab.url.startsWith("http") && !tab.isHome() && tab.opener == null) {
            closed.add(0, new Store.Page(tab.url, tab.title));
            if (closed.size() > 15) closed.remove(closed.size() - 1);
        }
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
        arrange();
    }

    // ------------------------------------------------------------ new tab page

    /** The buttons on the new tab page itself. No other page can press them. */
    private void homeButton(String name) {
        if (isPrivate()) return;
        if ("private".equals(name)) {
            toPrivate();
        } else if ("bookmarks".equals(name)) {
            showScreen(Screens.bookmarks(this));
        } else if ("history".equals(name)) {
            showScreen(Screens.history(this));
        } else if ("passwords".equals(name)) {
            passwords.open();
        }
    }

    /** Gives the page a line to the app that only it can use. */
    private void connect(Tab tab) {
        WebMessagePort[] line = tab.web.createWebMessageChannel();
        line[0].setWebMessageCallback(new WebMessagePort.WebMessageCallback() {
            @Override
            public void onMessage(WebMessagePort port, WebMessage message) {
                if (tab == current && tab.isHome() && lockCover == null) fromHome(message.getData());
            }
        });
        tab.web.postWebMessage(new WebMessage("aeronix", new WebMessagePort[] {line[1]}), Uri.parse("https://aeronix.newtab"));
    }

    private void fromHome(String data) {
        try {
            JSONObject m = new JSONObject(data);
            String url = m.optString("url");
            switch (m.optString("cmd")) {
                case "type":
                    typeAddress();
                    break;
                case "navigate":
                    go(m.optString("text"));
                    break;
                case "open":
                    if (url.startsWith("http")) open(url);
                    break;
                case "drawer":
                    if (isPrivate()) say("Shields are on in private tabs.");
                    else showScreen(Screens.settings(this));
                    break;
                case "quick":
                    homeButton(m.optString("name"));
                    break;
                case "nt-set":
                    home.set(m.optString("key"), m.get("value"));
                    widgets();
                    break;
                case "sc-save":
                    if (!isPrivate()) home.saveShortcut(m.optString("orig"), m.optString("title"), url);
                    break;
                case "sc-remove":
                    store.remove("shortcuts", url);
                    break;
                case "sc-move":
                    if (!isPrivate()) home.moveShortcut(m.optInt("from", -1), m.optInt("to", -1));
                    break;
                case "recent-remove":
                    store.remove("history", url);
                    break;
                case "widgets":
                    widgets();
                    break;
                case "place-search":
                    findPlaces(m.optString("text").trim());
                    break;
                case "bg-choose":
                    choosePicture();
                    break;
                default:
                    break;
            }
        } catch (JSONException e) {
            // not a message of ours
        }
    }

    private void tellHome(String script) {
        if (current != null && current.web != null && current.isHome()) current.web.evaluateJavascript(script, null);
    }

    private void widgets() {
        home.refresh(() -> tellHome("window.__widgets && __widgets()"));
    }

    private void findPlaces(String text) {
        if (isPrivate() || text.length() < 2 || text.length() > 60) return;
        new Thread(() -> {
            String found = Rules.ask("places", text, "");
            root.post(() -> tellHome("window.__places && __places(" + found + ")"));
        }, "places").start();
    }

    private void choosePicture() {
        if (isPrivate()) return;
        try {
            awaitingResult = true;
            startActivityForResult(new Intent(Intent.ACTION_GET_CONTENT).setType("image/*").addCategory(Intent.CATEGORY_OPENABLE), PICK_PICTURE);
        } catch (ActivityNotFoundException e) {
            awaitingResult = false;
            say("No app on this phone can pick a picture.");
        }
    }

    /** Keeps a copy of the picture, no larger than a screen needs. */
    private void keepPicture(Uri picked) {
        try {
            Bitmap picture = ImageDecoder.decodeBitmap(ImageDecoder.createSource(getContentResolver(), picked), (decoder, info, source) -> {
                int longest = Math.max(info.getSize().getWidth(), info.getSize().getHeight());
                if (longest > 2200) decoder.setTargetSampleSize((longest + 2199) / 2200);
                decoder.setAllocator(ImageDecoder.ALLOCATOR_SOFTWARE);
            });
            try (OutputStream out = new FileOutputStream(Home.wallpaper(this))) {
                picture.compress(Bitmap.CompressFormat.JPEG, 88, out);
            }
            home.set("newtab_background", "image");
            tellHome("window.__refresh && __refresh()");
        } catch (IOException e) {
            say("That picture could not be read.");
        }
    }

    /** Fresh numbers and sites for a new tab page that is already open. */
    private void fillHome(Tab tab) {
        home.blocked = blockedEver.get();
        if (tab.web != null && Home.is(tab.web.getUrl())) tab.web.evaluateJavascript("window.__refresh && __refresh()", null);
    }
    // ------------------------------------------------------------ going to a page

    void go(String typed) {
        if (typed.trim().isEmpty()) return;
        current.warnedUrl = null;
        if (warning != null) {
            holder.removeView(warning);
            warning = null;
        }
        load(current, typed.equals(HOME) ? HOME : Links.addressFor(typed, Links.engine(store)));
        refresh();
    }

    private void load(Tab tab, String url) {
        String safe = secured(tab, tidied(url));
        tab.url = safe;
        if (stopIfDangerous(tab, safe)) return;
        apply(tab.web, safe);
        if (safe.startsWith("http") && !Home.is(safe) && store.on("gpc")) tab.web.loadUrl(safe, Map.of("Sec-GPC", "1"));
        else tab.web.loadUrl(safe);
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
        return !host.isEmpty() && !Home.is(url) && !allowed.contains(host) && Rules.warning(host) != null;
    }

    private boolean stopIfDangerous(Tab tab, String url) {
        String host = Links.hostOf(url);
        if (host.isEmpty() || Home.is(url) || allowed.contains(host)) return false;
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
        // A tint over solid colour, so nothing of the page behind shows through.
        GradientDrawable tint = new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, new int[] {Color.argb(80, Color.red(color), Color.green(color), Color.blue(color)), BG, BG});
        scroll.setBackground(new LayerDrawable(new Drawable[] {new ColorDrawable(BG), tint}));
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
        if (tab.desktop) settings.setUserAgentString(desktopAgent());
        // Password apps are not offered anything typed in private tabs.
        if (isPrivate()) web.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);
        web.setOnScrollChangeListener((v, x, y, oldX, oldY) -> {
            if (tab == current) scrolled(y, y - oldY);
        });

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
                    // Redirect Guard: a page may not send you off to advertising.
                    String from = tab.opener != null ? tab.opener : tab.url;
                    if (store.on("redirects") && from != null && shieldsOn(from) && Guard.stops(from, url, request.hasGesture(), request.isRedirect())) {
                        stopped(tab, url);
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
                if (scheme.equals("aeronix")) return true;
                if (scheme.equals("about") || scheme.equals("blob") || scheme.equals("data")) return false;
                if (scheme.equals("file") || scheme.equals("content") || scheme.equals("javascript")) return true;
                if (request.hasGesture()) openOutside(url);
                return true;
            }

            @Override
            public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
                String url = request.getUrl().toString();
                if (!url.startsWith("http")) return null;
                if (request.isForMainFrame() && Home.is(url)) {
                    tab.page = url;
                    home.blocked = blockedEver.get();
                }
                WebResourceResponse own = home.serve(request, tab.page);
                if (own != null) return own;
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
                // A pop-up whose first page is advertising is closed again.
                if (tab.opener != null && store.on("redirects") && shieldsOn(tab.opener) && Guard.stops(tab.opener, url, true, false)) {
                    view.stopLoading();
                    stopped(tab, url);
                    return;
                }
                if (stopIfDangerous(tab, url)) {
                    view.stopLoading();
                    return;
                }
                protect(view, url);
                if (tab == current) {
                    loading = true;
                    progress.setVisibility(View.VISIBLE);
                    tuck(false);
                    refresh();
                }
            }

            @Override
            public void onPageCommitVisible(WebView view, String url) {
                passwords.watch(tab);
                protect(view, url);
            }

            @Override
            public void onPageFinished(WebView view, String url) {
                passwords.watch(tab);
                protect(view, url);
                if (url.startsWith("http")) tab.opener = null;
                if (tab == current) {
                    loading = false;
                    progress.setVisibility(View.INVISIBLE);
                    refresh();
                }
                if (Home.is(url)) {
                    tab.title = "Home";
                    connect(tab);
                    widgets();
                }
                // A moment later, once the page is drawn.
                root.postDelayed(() -> {
                    if (tab == current && switcher == null && warning == null) snapshot(tab, () -> { });
                }, 700);
                if (!url.startsWith("http") || Home.is(url) || tab.warnedUrl != null) return;
                if (store.on("saveHistory")) store.visited(url, view.getTitle() == null ? "" : view.getTitle());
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
                if (tab.url != null && tab.url.startsWith("http") && !tab.isHome()) icons.put(Links.hostOf(tab.url), icon);
            }

            @Override
            public boolean onCreateWindow(WebView view, boolean dialog, boolean fromTap, Message result) {
                if (!fromTap && store.on("popups")) {
                    if (tab == current) notice("Blocked a pop-up window.", null, null);
                    return false;
                }
                Tab child = new Tab(null);
                child.opener = tab.url;
                child.group = tab.group;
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

    /** Redirect Guard stopped a page. A window opened only for that is closed again. */
    private void stopped(Tab tab, String url) {
        boolean popup = tab.opener != null;
        root.post(() -> {
            if (popup && tabs.size() > 1) close(tab);
            notice("Stopped this page from opening " + Links.shortHost(url), "Open anyway", () -> open(url));
        });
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
        if (request == PICK_PICTURE && result == RESULT_OK && data != null && data.getData() != null) keepPicture(data.getData());
        if (request == PICK_BOOKMARKS && result == RESULT_OK && data != null && data.getData() != null) Tools.importBookmarks(this, data.getData());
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
        String trick = Guard.disguised(name, url, disposition);
        if (trick != null) message.append("\n\nWARNING: ").append(trick);
        show(new AlertDialog.Builder(this)
                .setTitle(trick == null ? "Download this file?" : "This file looks like a trick")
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
                        downloads.added(getSystemService(DownloadManager.class).enqueue(request), name, url);
                        notice("Downloading " + name, "View", () -> showScreen(downloads.screen()));
                    } catch (Exception e) {
                        say("The download could not start.");
                    }
                })
                .setNegativeButton("Cancel", null));
    }

    // ------------------------------------------------------------ menu, shields and screens

    private void showMenu() {
        hideKeyboard();
        boolean web = current.url != null && current.url.startsWith("http") && !current.isHome() && current.warnedUrl == null;
        boolean saved = web && store.isBookmarked(current.url);
        Runnable files = () -> showScreen(downloads.screen());
        Sheet menu = new Sheet(this).tile(R.drawable.ic_plus, "New tab", true, false, () -> open(HOME));
        if (isPrivate()) {
            menu.tile(R.drawable.ic_share, "Share", web, false, this::share)
                    .tile(R.drawable.ic_search, "Find in page", web, false, this::startFind)
                    .tile(R.drawable.ic_desktop, "Desktop site", web, current.desktop, this::desktopSite)
                    .tile(R.drawable.ic_download, "Downloads", true, false, files)
                    .tile(R.drawable.ic_back, "Normal tabs", true, false, this::toNormal)
                    .tile(R.drawable.ic_trash, "Erase all", true, false, this::endPrivate);
        } else {
            menu.tile(R.drawable.ic_private, "Private tab", true, false, this::toPrivate)
                    .tile(saved ? R.drawable.ic_bookmark_full : R.drawable.ic_bookmark, saved ? "Saved" : "Bookmark", web, saved, () -> toggleBookmark(current))
                    .tile(R.drawable.ic_share, "Share", web, false, this::share)
                    .tile(R.drawable.ic_star, "Bookmarks", true, false, () -> showScreen(Screens.bookmarks(this)))
                    .tile(R.drawable.ic_history, "History", true, false, () -> showScreen(Screens.history(this)))
                    .tile(R.drawable.ic_download, "Downloads", true, false, files)
                    .tile(R.drawable.ic_key, "Passwords", true, false, passwords::open)
                    .tile(R.drawable.ic_search, "Find in page", web, false, this::startFind)
                    .tile(R.drawable.ic_desktop, "Desktop site", web, current.desktop, this::desktopSite)
                    .tile(R.drawable.ic_settings, "Settings", true, false, () -> showScreen(Screens.settings(this)));
            if (lock.isOn()) menu.tile(R.drawable.ic_lock, "Lock now", true, false, this::showLock);
            else menu.tile(R.drawable.ic_trash, "Clear data", true, false, this::clearData);
        }
        menu.row(R.drawable.ic_code, "Page tools", "›", true, this::pageTools);
        menu.show();
    }

    private static boolean isWeb(Tab tab) {
        return tab.url != null && tab.url.startsWith("http") && !tab.isHome() && tab.warnedUrl == null;
    }

    private void pageTools() {
        boolean web = isWeb(current);
        Tab tab = current;
        Sheet sheet = new Sheet(this);
        sheet.row(R.drawable.ic_history, "Recently closed", closed.isEmpty() ? null : String.valueOf(closed.size()), !closed.isEmpty(), this::showClosed);
        if (!isPrivate()) sheet.row(R.drawable.ic_plus, "Add to new tab page", null, web, () -> addToHome(tab));
        sheet.row(R.drawable.ic_text, "Page zoom", web ? zoomFor(tab.url) + "%" : null, web, this::chooseZoom);
        sheet.row(R.drawable.ic_download, "Print or save as PDF", null, web, () -> Tools.print(this, tab.web, tab.title));
        // Where screenshots are switched off, this is too.
        sheet.row(R.drawable.ic_desktop, "Save a screenshot", null, !isPrivate() && !store.on("hideScreen"),
                () -> later(() -> Tools.screenshot(this, getWindow(), holder), 350));
        sheet.row(R.drawable.ic_forward, "Full screen", null, web, () -> fillScreen(true));
        sheet.row(R.drawable.ic_popup, "Pop-out video", null, web, this::popOutVideo);
        sheet.row(R.drawable.ic_shield, "Site safety check", null, web, () -> Tools.safety(this, tab.url, tab.blocked, blockAds && shieldsOn(tab.url)));
        sheet.row(R.drawable.ic_link, "Copy link without trackers", null, web, () -> Tools.copyLink(this, tab.url));
        sheet.row(R.drawable.ic_trash, "Forget this site", null, web, () -> askForget(tab, () -> { }));
        sheet.show();
    }

    private void addToHome(Tab tab) {
        home.saveShortcut("", tab.title, tab.url);
        say("Added to your new tab page.");
    }

    private void showClosed() {
        Sheet sheet = new Sheet(this);
        for (Store.Page p : closed) {
            sheet.row(R.drawable.ic_history, p.title.isEmpty() ? Links.shortHost(p.url) : p.title.length() > 40 ? p.title.substring(0, 40) + "…" : p.title, null, true, () -> {
                closed.remove(p);
                open(p.url);
            });
        }
        sheet.show();
    }

    private void askForget(Tab tab, Runnable after) {
        String site = Guard.site(tab.url);
        show(new AlertDialog.Builder(this)
                .setTitle("Forget " + site + "?")
                .setMessage("Deletes its cookies, stored data and history from this phone. You will be signed out there. Bookmarks and saved passwords stay.")
                .setPositiveButton("Forget", (dialog, which) -> {
                    forget(tab);
                    after.run();
                })
                .setNegativeButton("Cancel", null));
    }

    private void forget(Tab tab) {
        String url = tab.url;
        String site = Guard.site(url);
        java.util.function.Predicate<String> there = u -> u != null && Guard.site(u).equals(site);
        // The page empties its own storage first; then every tab on the site leaves it.
        Runnable rest = () -> {
            Tools.forgetSiteData(url);
            for (Tab t : tabs) {
                if (!there.test(t.url)) continue;
                t.kept = null;
                t.preview = null;
                if (t.web == null) {
                    t.url = HOME;
                    t.title = "";
                } else {
                    t.web.clearHistory();
                    load(t, HOME);
                }
            }
            closed.removeIf(p -> there.test(p.url));
            List<Store.Page> history = store.pages("history");
            history.removeIf(p -> there.test(p.url));
            store.save("history", history);
            refresh();
            say(site + " was forgotten.");
        };
        if (tab.web == null) {
            rest.run();
            return;
        }
        tab.web.evaluateJavascript("(()=>{try{localStorage.clear();sessionStorage.clear()}catch(e){}"
                + "try{indexedDB.databases().then(a=>a.forEach(d=>indexedDB.deleteDatabase(d.name)))}catch(e){}"
                + "try{caches.keys().then(a=>a.forEach(k=>caches.delete(k)))}catch(e){}"
                + "try{navigator.serviceWorker.getRegistrations().then(a=>a.forEach(r=>r.unregister()))}catch(e){}})()", done -> later(rest, 400));
    }

    private void toggleShields(Tab tab) {
        String host = Links.hostOf(tab.url);
        Set<String> next = new HashSet<>(adsOff);
        if (!next.remove(host)) next.add(host);
        adsOff = next;
        store.setWords("adsOff", next);
        tab.blocked = 0;
        if (tab.web != null) tab.web.reload();
        else tab.kept = null;
        refresh();
        say(next.contains(host) ? "Shields are off for " + Links.shortHost(tab.url) : "Shields are on for " + Links.shortHost(tab.url));
    }

    // ------------------------------------------------------------ the tab menu

    private void redrawTabs() {
        if (switcher == null) return;
        switcher.setCurrent(current);
        switcher.fill(false);
        tabCount.setText(String.valueOf(tabs.size()));
    }

    /** Holding a tab's card. */
    private void tabMenu(Tab tab) {
        boolean web = isWeb(tab);
        Sheet sheet = new Sheet(this);
        sheet.row(R.drawable.ic_bookmark, tab.pinned ? "Unpin tab" : "Pin tab", null, true, () -> {
            tab.pinned = !tab.pinned;
            tabs.sort((a, b) -> Boolean.compare(b.pinned, a.pinned));
            redrawTabs();
        });
        sheet.row(R.drawable.ic_plus, "Duplicate tab", null, tab.url != null, () -> {
            Tab copy = new Tab(tab.url);
            copy.title = tab.title;
            copy.group = tab.group;
            copy.desktop = tab.desktop;
            tabs.add(tabs.indexOf(tab) + 1, copy);
            tabs.sort((a, b) -> Boolean.compare(b.pinned, a.pinned));
            select(copy);
            hideTabs();
        });
        sheet.row(R.drawable.ic_star, tab.group.isEmpty() ? "Add to group" : "Change group", tab.group.isEmpty() ? null : tab.group, true, () -> chooseGroup(tab));
        if (!isPrivate()) {
            boolean saved = web && store.isBookmarked(tab.url);
            sheet.row(R.drawable.ic_bookmark_full, saved ? "Remove bookmark" : "Bookmark", null, web, () -> toggleBookmark(tab));
            sheet.row(R.drawable.ic_home, "Add to new tab page", null, web, () -> addToHome(tab));
        }
        sheet.row(R.drawable.ic_link, "Copy link without trackers", null, web, () -> Tools.copyLink(this, tab.url));
        sheet.row(R.drawable.ic_shield, "Site safety check", null, web, () -> Tools.safety(this, tab.url, tab.blocked, blockAds && shieldsOn(tab.url)));
        sheet.row(R.drawable.ic_check, web && !shieldsOn(tab.url) ? "Turn Shields on for this site" : "Turn Shields off for this site", null, web && blockAds, () -> toggleShields(tab));
        sheet.row(R.drawable.ic_trash, "Forget this site", null, web, () -> askForget(tab, this::redrawTabs));
        sheet.row(R.drawable.ic_close, "Close other tabs", null, tabs.size() > 1, () -> {
            if (tab != current) select(tab);
            for (Tab t : new ArrayList<>(tabs)) {
                if (t != tab && !t.pinned) close(t);
            }
            redrawTabs();
        });
        sheet.show();
    }

    private void chooseGroup(Tab tab) {
        Set<String> names = new java.util.LinkedHashSet<>();
        for (Tab t : tabs) {
            if (!t.group.isEmpty()) names.add(t.group);
        }
        Sheet sheet = new Sheet(this);
        for (String name : names) {
            sheet.row(R.drawable.ic_star, name, name.equals(tab.group) ? "✓" : null, true, () -> group(tab, name));
        }
        sheet.row(R.drawable.ic_plus, "New group", null, true, () -> {
            EditText box = new EditText(this);
            box.setSingleLine(true);
            box.setHint("Group name");
            FrameLayout around = new FrameLayout(this);
            around.setPadding(dp(20), dp(8), dp(20), 0);
            around.addView(box);
            show(new AlertDialog.Builder(this)
                    .setTitle("New group")
                    .setView(around)
                    .setPositiveButton("Create", (dialog, which) -> {
                        String name = box.getText().toString().trim();
                        if (!name.isEmpty()) group(tab, name.length() > 24 ? name.substring(0, 24) : name);
                    })
                    .setNegativeButton("Cancel", null));
        });
        if (!tab.group.isEmpty()) sheet.row(R.drawable.ic_close, "Remove from group", null, true, () -> group(tab, ""));
        sheet.show();
    }

    /** Tabs of one group sit together. */
    private void group(Tab tab, String name) {
        tab.group = name;
        int last = -1;
        for (int i = 0; i < tabs.size(); i++) {
            if (tabs.get(i) != tab && !name.isEmpty() && tabs.get(i).group.equals(name)) last = i;
        }
        if (last >= 0) {
            int from = tabs.indexOf(tab);
            tabs.remove(from);
            tabs.add(from < last ? last : last + 1, tab);
            tabs.sort((a, b) -> Boolean.compare(b.pinned, a.pinned));
        }
        redrawTabs();
    }

    // ------------------------------------------------------------ asked for by Settings

    /** Themes are painted when the screen is built, so it is built again. */
    void restyle() {
        restyling = true;
        awaitingResult = true; // not leaving the browser, so no new unlock is asked
        recreate();
    }

    void chooseBookmarksFile() {
        try {
            awaitingResult = true;
            startActivityForResult(new Intent(Intent.ACTION_GET_CONTENT).setType("text/html").addCategory(Intent.CATEGORY_OPENABLE), PICK_BOOKMARKS);
        } catch (ActivityNotFoundException e) {
            awaitingResult = false;
            say("No app on this phone can pick a file.");
        }
    }

    private void toPrivate() {
        startActivity(new Intent(this, PrivateActivity.class).putExtra("fresh-tab", true));
    }

    /** Holding a new tab or tabs button asks which kind of tab. */
    private void newTabChoice() {
        Sheet sheet = new Sheet(this);
        if (isPrivate()) {
            sheet.row(R.drawable.ic_private, "New private tab", null, true, () -> {
                open(HOME);
                hideTabs();
            });
            sheet.row(R.drawable.ic_plus, "New normal tab", null, true, () -> {
                hideTabs();
                startActivity(new Intent(this, MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK).putExtra("fresh-tab", true));
            });
        } else {
            sheet.row(R.drawable.ic_plus, "New tab", null, true, () -> {
                open(HOME);
                hideTabs();
            });
            sheet.row(R.drawable.ic_private, "New private tab", null, true, () -> {
                hideTabs();
                toPrivate();
            });
        }
        sheet.show();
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
        String host = current.isHome() ? "" : Links.hostOf(current.url);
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
        screenGone = android.os.SystemClock.uptimeMillis();
        applySettings(); // the passwords screen hid itself from screenshots
        root.requestFocus();
        if (current != null && current.isHome()) fillHome(current);
        refresh();
    }

    private void toggleBookmark(Tab tab) {
        if (store.isBookmarked(tab.url)) {
            store.remove("bookmarks", tab.url);
            say("Bookmark removed");
        } else {
            List<Store.Page> all = store.pages("bookmarks");
            all.add(0, new Store.Page(tab.url, tab.title));
            store.save("bookmarks", all);
            say("Bookmark added");
        }
    }

    private void share() {
        Intent send = new Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, current.url);
        startActivity(Intent.createChooser(send, "Share page"));
    }

    private String desktopAgent() {
        return WebSettings.getDefaultUserAgent(this).replaceFirst("\\(Linux; Android[^)]*\\)", "(X11; Linux x86_64)").replace(" Mobile ", " ");
    }

    private void desktopSite() {
        current.desktop = !current.desktop;
        current.web.getSettings().setUserAgentString(current.desktop ? desktopAgent() : null);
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

    private long screenGone; // when a full screen was last closed

    /** Takes the tab's picture, unless its page is still arriving and the old picture is better. */
    private void snapshot(Tab tab, Runnable after) {
        // Not while the lock or another screen covers the page: that would be its picture.
        // Just after one closes it is still on the glass, so wait for the redraw too.
        if (lockCover != null || panel != null || android.os.SystemClock.uptimeMillis() - screenGone < 300) after.run();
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
                            .setMessage("Pinned tabs stay.")
                            .setPositiveButton("Close all", (d, which) -> {
                                for (Tab tab : new ArrayList<>(tabs)) {
                                    if (tab != current && !tab.pinned) MainActivity.this.close(tab);
                                }
                                if (!current.pinned) MainActivity.this.close(current);
                                hideTabs();
                            })
                            .setNegativeButton("Cancel", null));
                }

                @Override
                public void menu(Tab tab) {
                    tabMenu(tab);
                }

                @Override
                public void newTab() {
                    open(HOME);
                    hideTabs();
                }

                @Override
                public void newTabChoice() {
                    MainActivity.this.newTabChoice();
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
        } else if (immersive) {
            fillScreen(false);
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
