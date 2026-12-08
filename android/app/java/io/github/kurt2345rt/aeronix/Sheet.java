package io.github.kurt2345rt.aeronix;

import android.app.Activity;
import android.app.Dialog;
import android.graphics.Color;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.GradientDrawable;
import android.view.Gravity;
import android.view.View;
import android.view.Window;
import android.view.WindowManager;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import static io.github.kurt2345rt.aeronix.Look.SNUG;
import static io.github.kurt2345rt.aeronix.Look.WIDE;
import static io.github.kurt2345rt.aeronix.Look.dp;

/** A panel that slides up from the bottom: the menu, Shields and the choosers. */
final class Sheet {
    private static final int PER_LINE = 4;
    private static Dialog open;

    private final Activity activity;
    private final Dialog dialog;
    private final LinearLayout body;
    private LinearLayout tiles;
    private boolean secret;

    Sheet(Activity activity) {
        this.activity = activity;
        dialog = new Dialog(activity);
        dialog.requestWindowFeature(Window.FEATURE_NO_TITLE);

        body = new LinearLayout(activity);
        body.setOrientation(LinearLayout.VERTICAL);
        // A card that floats just above the bottom of the screen.
        GradientDrawable back = Look.box(Look.PANEL, dp(activity, 28));
        back.setStroke(dp(activity, 1), Look.LINE);
        body.setBackground(back);
        body.setPadding(dp(activity, 12), dp(activity, 10), dp(activity, 12), dp(activity, 14));

        View handle = new View(activity);
        handle.setBackground(Look.box(Look.LINE, dp(activity, 3)));
        LinearLayout.LayoutParams middle = new LinearLayout.LayoutParams(dp(activity, 40), dp(activity, 5));
        middle.gravity = Gravity.CENTER_HORIZONTAL;
        middle.bottomMargin = dp(activity, 12);
        body.addView(handle, middle);

        ScrollView scroll = new ScrollView(activity); // for small or sideways screens
        scroll.addView(body);
        scroll.setPadding(dp(activity, 8), 0, dp(activity, 8), dp(activity, 8));
        dialog.setContentView(scroll);
    }

    /** For sheets with passwords in them: no screenshots. */
    Sheet secure() {
        secret = true;
        return this;
    }

    Sheet add(View view) {
        body.addView(view);
        return this;
    }

    /** A round button with its name under it, four to a line. `lit` shows that it is on. */
    Sheet tile(int icon, String label, boolean enabled, boolean lit, Runnable action) {
        if (tiles == null || tiles.getChildCount() == PER_LINE) {
            tiles = new LinearLayout(activity);
            tiles.setWeightSum(PER_LINE);
            tiles.setPadding(0, 0, 0, dp(activity, 8));
            body.addView(tiles, new LinearLayout.LayoutParams(WIDE, SNUG));
        }
        LinearLayout tile = new LinearLayout(activity);
        tile.setOrientation(LinearLayout.VERTICAL);
        tile.setGravity(Gravity.CENTER_HORIZONTAL);
        tile.setPadding(0, dp(activity, 6), 0, dp(activity, 4));
        tile.setBackgroundResource(Look.ripple(activity, false));
        ImageView mark = Look.picture(activity, icon, lit ? Color.WHITE : Look.TEXT);
        mark.setBackground(Look.box(lit ? Look.ACCENT : Look.RAISED, dp(activity, 20)));
        tile.addView(mark, new LinearLayout.LayoutParams(dp(activity, 56), dp(activity, 56)));
        TextView name = Look.oneLine(activity, label, 12, Look.MUTED);
        name.setGravity(Gravity.CENTER);
        name.setPadding(0, dp(activity, 7), 0, 0);
        tile.addView(name, new LinearLayout.LayoutParams(WIDE, SNUG));
        tile.setContentDescription(label);
        tile.setEnabled(enabled);
        tile.setAlpha(enabled ? 1f : 0.35f);
        tile.setOnClickListener(v -> then(action));
        tiles.addView(tile, new LinearLayout.LayoutParams(0, SNUG, 1));
        return this;
    }

    Sheet row(int icon, String label, String value, boolean enabled, Runnable action) {
        LinearLayout row = Look.row(activity, icon, label, null, value, () -> then(action));
        row.setEnabled(enabled);
        row.setAlpha(enabled ? 1f : 0.35f);
        row.setMinimumHeight(dp(activity, 52));
        row.setPadding(dp(activity, 6), dp(activity, 6), dp(activity, 10), dp(activity, 6));
        body.addView(row, new LinearLayout.LayoutParams(WIDE, SNUG));
        return this;
    }

    private void then(Runnable action) {
        dialog.dismiss();
        action.run();
    }

    void show() {
        open = dialog;
        dialog.show();
        Window window = dialog.getWindow();
        window.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
        window.setGravity(Gravity.BOTTOM);
        window.setLayout(WIDE, SNUG);
        window.setWindowAnimations(android.R.style.Animation_InputMethod);
        window.setDimAmount(0.6f);
        // A hidden or locked browser stays hidden here too.
        if (secret || (activity.getWindow().getAttributes().flags & WindowManager.LayoutParams.FLAG_SECURE) != 0) {
            window.addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        }
    }

    static void closeOpen() {
        if (open != null && open.isShowing()) open.dismiss();
        open = null;
    }
}
