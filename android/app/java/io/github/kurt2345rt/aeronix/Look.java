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
    static final int BG = Color.rgb(7, 10, 19);
    static final int PANEL = Color.rgb(16, 22, 42);
    static final int RAISED = Color.rgb(24, 33, 58);
    static final int LINE = Color.rgb(34, 45, 74);
    static final int TEXT = Color.rgb(233, 238, 249);
    static final int MUTED = Color.rgb(125, 137, 168);
    static final int ACCENT = Color.rgb(61, 123, 255);
    static final int CYAN = Color.rgb(34, 197, 235);
    static final int GREEN = Color.rgb(25, 201, 143);
    static final int AMBER = Color.rgb(245, 165, 36);
    static final int RED = Color.rgb(240, 71, 90);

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

    static TextView words(Context context, String text, int size, int color) {
        TextView view = new TextView(context);
        view.setText(text);
        view.setTextSize(size);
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
        row.setPadding(dp(context, 14), dp(context, 12), dp(context, 14), dp(context, 12));
        row.setMinimumHeight(dp(context, 58));
        ImageView mark = picture(context, icon, tint);
        mark.setBackground(box(RAISED, dp(context, 11)));
        row.addView(mark, new LinearLayout.LayoutParams(dp(context, 36), dp(context, 36)));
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
