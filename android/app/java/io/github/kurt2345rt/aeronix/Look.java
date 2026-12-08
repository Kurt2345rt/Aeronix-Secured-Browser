package io.github.kurt2345rt.aeronix;

import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.LayerDrawable;
import android.graphics.drawable.StateListDrawable;
import android.text.TextUtils;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.FrameLayout;
import android.widget.ImageButton;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.Switch;
import android.widget.TextView;

/** Colours and the pieces every screen is made of. */
final class Look {
    // The colours of the chosen theme. The same values as the Windows browser's themes.
    static int BG = Color.rgb(7, 10, 19);
    static int PANEL = Color.rgb(16, 22, 42);
    static int RAISED = Color.rgb(24, 33, 58);
    static int LINE = Color.rgb(34, 45, 74);
    static int TEXT = Color.rgb(233, 238, 249);
    static int MUTED = Color.rgb(125, 137, 168);
    static int ACCENT = Color.rgb(61, 123, 255);
    static int CYAN = Color.rgb(34, 197, 235);
    static final int GREEN = Color.rgb(25, 201, 143);
    static final int AMBER = Color.rgb(245, 165, 36);
    static final int RED = Color.rgb(240, 71, 90);

    /** Theme keys and names; the light theme of the PC is not offered, as the phone's icons are white. */
    static final String[][] THEMES = {{"dark", "Aeronix Blue"}, {"midnight", "Midnight"}, {"graphite", "Aeronix Graphite"}};
    static final String[][] ACCENTS = {{"#3d7bff", "Blue"}, {"#8b5cf6", "Purple"}, {"#e5484d", "Red"}, {"#f76b15", "Orange"}, {"#12a594", "Teal"}, {"#e93d82", "Pink"}};
    private static String css = "";

    static void theme(String name, String accent) {
        // bg, side, panel, raised, hover, line, line-soft, text, sub, muted, field, deep
        String[] p = "midnight".equals(name)
                ? new String[] {"#000000", "#050506", "#0d0d10", "#17171c", "#212128", "#2a2a32", "#1b1b21", "#f2f2f6", "#b9b9c4", "#80808c", "#000000", "#08080a"}
                : "graphite".equals(name)
                ? new String[] {"#16171a", "#1b1c20", "#232529", "#2c2f34", "#373b42", "#3b3f47", "#2f3239", "#eceef2", "#b9bdc7", "#868b97", "#17181b", "#1c1d21"}
                : new String[] {"#070a13", "#0a0e1a", "#10162a", "#18213a", "#1f2a48", "#222d4a", "#1a2340", "#e9eef9", "#b4bfd8", "#7d89a8", "#070a13", "#0b1020"};
        BG = Color.parseColor(p[0]);
        PANEL = Color.parseColor(p[2]);
        RAISED = Color.parseColor(p[3]);
        LINE = Color.parseColor(p[5]);
        TEXT = Color.parseColor(p[7]);
        MUTED = Color.parseColor(p[9]);
        ACCENT = Color.parseColor(accent);
        boolean usual = accent.equals("#3d7bff");
        CYAN = usual ? Color.rgb(34, 197, 235) : lighter(ACCENT);
        String second = String.format("#%06x", CYAN & 0xffffff);
        String[] names = {"bg", "side", "panel", "raised", "hover", "line", "line-soft", "text", "sub", "muted", "field", "deep"};
        StringBuilder out = new StringBuilder(":root{");
        for (int i = 0; i < names.length; i++) out.append("--").append(names[i]).append(':').append(p[i]).append(';');
        css = out.append("--accent:").append(accent).append(";--accent-2:").append(second).append(";--on-accent:#ffffff;--grad:linear-gradient(135deg,")
                .append(accent).append(',').append(second).append(");--accent-soft:").append(accent).append("26;--dur:.18s;--tab-w:200px;color-scheme:dark;}").toString();
    }

    private static int lighter(int c) {
        return Color.rgb(mix(Color.red(c)), mix(Color.green(c)), mix(Color.blue(c)));
    }

    private static int mix(int part) {
        return Math.round(part + (255 - part) * 0.38f);
    }

    static String css() {
        return css;
    }

    static final int WIDE = ViewGroup.LayoutParams.MATCH_PARENT;
    static final int SNUG = ViewGroup.LayoutParams.WRAP_CONTENT;

    static int dp(Context context, float value) {
        return Math.round(value * context.getResources().getDisplayMetrics().density);
    }

    static GradientDrawable box(int color, float radius) {
        GradientDrawable shape = new GradientDrawable();
        shape.setColor(color);
        shape.setCornerRadius(radius);
        return shape;
    }

    /** Phone screens are small: the bigger a size asks to be, the more it is brought down. */
    static float fit(int size) {
        return size >= 20 ? size - 4 : size >= 15 ? size - 1.5f : size >= 13 ? size - 0.5f : size;
    }

    static TextView words(Context context, String text, int size, int color) {
        TextView view = new TextView(context);
        view.setText(text);
        view.setTextSize(fit(size));
        view.setTextColor(color);
        return view;
    }

    static TextView bold(Context context, String text, int size, int color) {
        TextView view = words(context, text, size, color);
        view.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        return view;
    }

    static TextView oneLine(Context context, String text, int size, int color) {
        TextView view = words(context, text, size, color);
        view.setSingleLine(true);
        view.setEllipsize(TextUtils.TruncateAt.END);
        return view;
    }

    /** The ripple a view shows while pressed. */
    static int ripple(Context context, boolean round) {
        TypedValue value = new TypedValue();
        int attribute = round ? android.R.attr.selectableItemBackgroundBorderless : android.R.attr.selectableItemBackground;
        context.getTheme().resolveAttribute(attribute, value, true);
        return value.resourceId;
    }

    static ImageView picture(Context context, int icon, int color) {
        ImageView view = new ImageView(context);
        view.setImageResource(icon);
        view.setImageTintList(ColorStateList.valueOf(color));
        view.setScaleType(ImageView.ScaleType.CENTER);
        return view;
    }

    static ImageButton icon(Context context, int picture, String name) {
        ImageButton button = new ImageButton(context);
        button.setImageResource(picture);
        button.setContentDescription(name);
        button.setBackgroundResource(ripple(context, true));
        button.setScaleType(ImageView.ScaleType.CENTER);
        return button;
    }

    /** A site's icon on a light tile, or its first letter while there is none. */
    static View siteMark(Context context, Bitmap icon, String name) {
        FrameLayout tile = new FrameLayout(context);
        tile.setBackground(box(icon == null ? RAISED : Color.WHITE, dp(context, 11)));
        if (icon == null) {
            TextView letter = bold(context, name.isEmpty() ? "?" : name.substring(0, 1).toUpperCase(), 16, CYAN);
            letter.setGravity(Gravity.CENTER);
            tile.addView(letter, new FrameLayout.LayoutParams(WIDE, WIDE));
        } else {
            ImageView image = new ImageView(context);
            image.setImageBitmap(icon);
            tile.addView(image, new FrameLayout.LayoutParams(dp(context, 24), dp(context, 24), Gravity.CENTER));
        }
        return tile;
    }

    /** A rounded group that rows are put in. */
    static LinearLayout card(Context context) {
        LinearLayout card = new LinearLayout(context);
        card.setOrientation(LinearLayout.VERTICAL);
        card.setBackground(box(PANEL, dp(context, 18)));
        card.setClipToOutline(true);
        return card;
    }

    private static LinearLayout line(Context context, int icon, int tint, String title, String detail) {
        LinearLayout row = new LinearLayout(context);
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(context, 13), dp(context, 9), dp(context, 13), dp(context, 9));
        row.setMinimumHeight(dp(context, 52));
        ImageView mark = picture(context, icon, tint);
        mark.setBackground(box(RAISED, dp(context, 11)));
        row.addView(mark, new LinearLayout.LayoutParams(dp(context, 34), dp(context, 34)));
        LinearLayout text = new LinearLayout(context);
        text.setOrientation(LinearLayout.VERTICAL);
        text.setPadding(dp(context, 14), 0, dp(context, 10), 0);
        text.addView(words(context, title, 15, TEXT));
        if (detail != null) text.addView(words(context, detail, 12, MUTED));
        row.addView(text, new LinearLayout.LayoutParams(0, SNUG, 1));
        return row;
    }

    /** A row that does something when tapped; `value` is shown at the end. */
    static LinearLayout row(Context context, int icon, String title, String detail, String value, Runnable action) {
        LinearLayout row = line(context, icon, CYAN, title, detail);
        if (value != null) row.addView(words(context, value, 13, MUTED));
        if (action != null) {
            row.setBackgroundResource(ripple(context, false));
            row.setOnClickListener(v -> action.run());
        }
        return row;
    }

    interface Changed {
        void to(boolean on);
    }

    static Switch toggle(Context context, boolean on) {
        Switch toggle = new Switch(context);
        StateListDrawable track = new StateListDrawable();
        track.addState(new int[] {android.R.attr.state_checked}, pill(context, ACCENT, 52, 28));
        track.addState(new int[] {}, pill(context, LINE, 52, 28));
        LayerDrawable thumb = new LayerDrawable(new Drawable[] {pill(context, Color.WHITE, 22, 22)});
        int edge = dp(context, 3);
        thumb.setLayerInset(0, edge, edge, edge, edge);
        toggle.setTrackDrawable(track);
        toggle.setThumbDrawable(thumb);
        toggle.setShowText(false);
        toggle.setBackground(null);
        toggle.setChecked(on);
        toggle.jumpDrawablesToCurrentState();
        return toggle;
    }

    private static GradientDrawable pill(Context context, int color, int width, int height) {
        GradientDrawable shape = box(color, dp(context, height / 2f));
        shape.setSize(dp(context, width), dp(context, height));
        return shape;
    }

    /** A row with an on/off switch. */
    static LinearLayout switchRow(Context context, int icon, String title, String detail, boolean on, Changed changed) {
        LinearLayout row = line(context, icon, CYAN, title, detail);
        Switch toggle = toggle(context, on);
        toggle.setContentDescription(title);
        toggle.setOnCheckedChangeListener((button, checked) -> changed.to(checked));
        row.addView(toggle);
        row.setBackgroundResource(ripple(context, false));
        row.setOnClickListener(v -> toggle.toggle());
        return row;
    }
}
