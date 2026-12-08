package io.github.kurt2345rt.aeronix;

import android.annotation.SuppressLint;
import android.content.Context;
import android.graphics.Color;
import android.graphics.Matrix;
import android.graphics.Outline;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.ViewGroup;
import android.view.ViewOutlineProvider;
import android.view.animation.DecelerateInterpolator;
import android.widget.FrameLayout;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.List;

import static io.github.kurt2345rt.aeronix.Look.dp;

/** All open tabs as cards showing their pages. Tap to open, swipe or press the cross to close. */
@SuppressLint("ViewConstructor")
final class TabSwitcher extends LinearLayout {
    interface Actions {
        void pick(Tab tab);

        void close(Tab tab);

        void closeAll();

        void newTab();

        void newTabChoice();

        /** The card was held. */
        void menu(Tab tab);

        void done();
    }

    private final List<Tab> tabs;
    private final Actions actions;
    private final TextView count;
    private final LinearLayout grid;
    private final ScrollView scroll;
    private Tab current;

    TabSwitcher(Context context, List<Tab> tabs, Tab current, boolean secret, Actions actions) {
        super(context);
        this.tabs = tabs;
        this.current = current;
        this.actions = actions;
        setOrientation(VERTICAL);
        setClickable(true); // nothing behind gets the touches
        GradientDrawable sky = new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM, new int[] {secret ? Color.rgb(48, 22, 82) : Color.rgb(17, 30, 66), Look.BG, Look.BG});
        setBackground(sky);

        LinearLayout header = new LinearLayout(context);
        header.setGravity(Gravity.CENTER_VERTICAL);
        header.setPadding(dp(context, 20), dp(context, 14), dp(context, 12), dp(context, 8));
        LinearLayout names = new LinearLayout(context);
        names.setOrientation(VERTICAL);
        TextView title = Look.words(context, secret ? "Private tabs" : "Your tabs", 24, Look.TEXT);
        title.setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL));
        names.addView(title);
        count = Look.words(context, "", 13, Look.MUTED);
        names.addView(count);
        header.addView(names, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1));
        header.addView(pill("Close all", Look.MUTED, Look.box(Look.RAISED, dp(context, 18)), v -> actions.closeAll()),
                new LayoutParams(LayoutParams.WRAP_CONTENT, dp(context, 36)));
        addView(header);

        scroll = new ScrollView(context);
        scroll.setClipToPadding(false);
        grid = new LinearLayout(context);
        grid.setOrientation(VERTICAL);
        grid.setPadding(dp(context, 10), dp(context, 4), dp(context, 10), dp(context, 12));
        scroll.addView(grid);
        addView(scroll, new LayoutParams(LayoutParams.MATCH_PARENT, 0, 1));

        FrameLayout bottom = new FrameLayout(context);
        bottom.setPadding(dp(context, 16), dp(context, 8), dp(context, 16), dp(context, 14));
        GradientDrawable blue = new GradientDrawable(GradientDrawable.Orientation.LEFT_RIGHT, new int[] {Look.ACCENT, Look.CYAN});
        blue.setCornerRadius(dp(context, 23));
        TextView add = pill("+  New tab", Color.WHITE, blue, v -> actions.newTab());
        add.setTextSize(14);
        add.setPadding(dp(context, 28), 0, dp(context, 28), 0);
        add.setElevation(dp(context, 6));
        add.setOnLongClickListener(v -> {
            actions.newTabChoice();
            return true;
        });
        bottom.addView(add, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(context, 46), Gravity.CENTER));
        bottom.addView(pill("Done", Look.ACCENT, null, v -> actions.done()),
                new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, dp(context, 46), Gravity.END | Gravity.CENTER_VERTICAL));
        addView(bottom);
    }

    /** The cards are sized from the real width, now and when the phone is turned. */
    @Override
    protected void onSizeChanged(int width, int height, int oldWidth, int oldHeight) {
        super.onSizeChanged(width, height, oldWidth, oldHeight);
        if (width != oldWidth) post(() -> fill(oldWidth == 0));
    }

    private TextView pill(String text, int color, GradientDrawable back, OnClickListener action) {
        TextView view = Look.words(getContext(), text, 14, color);
        view.setTypeface(Typeface.DEFAULT_BOLD);
        view.setGravity(Gravity.CENTER);
        view.setPadding(dp(getContext(), 14), 0, dp(getContext(), 14), 0);
        if (back != null) view.setBackground(back);
        else view.setBackgroundResource(Look.ripple(getContext(), true));
        view.setOnClickListener(action);
        return view;
    }

    /** Draws the cards again, after a tab is closed or the phone is turned. */
    void fill(boolean entering) {
        Context context = getContext();
        grid.removeAllViews();
        count.setText(tabs.size() == 1 ? "1 open" : tabs.size() + " open");
        int screen = getWidth();
        int columns = Math.max(2, Math.min(5, screen / dp(context, 190)));
        int gap = dp(context, 6);
        int width = (screen - dp(context, 20)) / columns - gap * 2;
        LinearLayout row = null;
        List<View> cards = new ArrayList<>();
        View shown = null;
        for (int i = 0; i < tabs.size(); i++) {
            if (i % columns == 0) {
                row = new LinearLayout(context);
                grid.addView(row);
            }
            Tab tab = tabs.get(i);
            View card = card(tab, width);
            LayoutParams place = new LayoutParams(width, LayoutParams.WRAP_CONTENT);
            place.setMargins(gap, gap, gap, gap);
            row.addView(card, place);
            cards.add(card);
            if (tab == current) shown = card;
        }
        if (!entering) {
            scroll.scrollTo(0, 0);
            return;
        }
        for (int i = 0; i < cards.size(); i++) {
            View card = cards.get(i);
            card.setAlpha(0f);
            card.setTranslationY(dp(context, 28));
            card.animate().alpha(1f).translationY(0).setStartDelay(Math.min(i, 8) * 35L).setDuration(220).setInterpolator(new DecelerateInterpolator()).start();
        }
        View here = shown;
        if (here != null) scroll.post(() -> scroll.scrollTo(0, Math.max(0, ((View) here.getParent()).getTop() - dp(context, 40))));
    }

    void setCurrent(Tab tab) {
        current = tab;
    }

    private static String nameOf(Tab tab) {
        if (tab.isHome()) return "Home";
        if (!tab.title.isEmpty()) return tab.title;
        String host = tab.url == null ? null : Uri.parse(tab.url).getHost();
        return host == null ? "New tab" : host;
    }

    private View card(Tab tab, int width) {
        Context context = getContext();
        LinearLayout card = new LinearLayout(context);
        card.setOrientation(VERTICAL);
        GradientDrawable edge = Look.box(tab == current ? Look.ACCENT : Look.RAISED, dp(context, 18));
        edge.setStroke(dp(context, tab == current ? 2 : 1), tab == current ? Look.CYAN : Look.LINE);
        card.setBackground(edge);
        card.setClipToOutline(true);
        card.setElevation(dp(context, tab == current ? 8 : 3));
        card.setPadding(dp(context, 2), dp(context, 2), dp(context, 2), dp(context, 2));
        card.setContentDescription("Tab: " + nameOf(tab));

        LinearLayout head = new LinearLayout(context);
        head.setGravity(Gravity.CENTER_VERTICAL);
        head.setPadding(dp(context, 9), 0, 0, 0);
        ImageView mark = new ImageView(context);
        if (tab.isHome()) mark.setImageResource(R.drawable.logo);
        else if (tab.icon != null) mark.setImageBitmap(tab.icon);
        else mark.setImageResource(R.drawable.ic_shield);
        head.addView(mark, new LayoutParams(dp(context, 16), dp(context, 16)));
        TextView name = Look.words(context, nameOf(tab), 12, Look.TEXT);
        name.setSingleLine(true);
        name.setEllipsize(TextUtils.TruncateAt.END);
        name.setPadding(dp(context, 7), 0, 0, 0);
        head.addView(name, new LayoutParams(0, LayoutParams.WRAP_CONTENT, 1));
        // A pinned tab has a pin where the others have a cross.
        android.widget.ImageButton cross = Look.icon(context, tab.pinned ? R.drawable.ic_pin : R.drawable.ic_close_small, (tab.pinned ? "Pinned " : "Close ") + nameOf(tab));
        if (!tab.pinned) cross.setOnClickListener(v -> dismiss(card, tab, 1));
        else cross.setOnClickListener(v -> actions.menu(tab));
        head.addView(cross, new LayoutParams(dp(context, 36), dp(context, 36)));
        card.addView(head);

        int inner = width - dp(context, 4);
        // Held sideways, a whole card still fits on the screen.
        int height = Math.min(Math.round(inner * 1.35f), Math.round(getResources().getDisplayMetrics().heightPixels * 0.45f));
        FrameLayout page = new FrameLayout(context);
        page.setBackgroundColor(Look.BG);
        // Round at the bottom only. Android before 13 cannot cut a shape with mixed corners, and the
        // picture then covered the blue edge, so this is a round box that starts above the page.
        int round = dp(context, 16);
        page.setOutlineProvider(new ViewOutlineProvider() {
            @Override
            public void getOutline(View view, Outline outline) {
                outline.setRoundRect(0, -round, view.getWidth(), view.getHeight(), round);
            }
        });
        page.setClipToOutline(true);
        if (tab.preview != null) {
            // Fill the width and keep the top of the page, where it is recognised.
            ImageView picture = new ImageView(context);
            picture.setScaleType(ImageView.ScaleType.MATRIX);
            float scale = Math.max(inner / (float) tab.preview.getWidth(), height / (float) tab.preview.getHeight());
            Matrix matrix = new Matrix();
            matrix.setScale(scale, scale);
            picture.setImageMatrix(matrix);
            picture.setImageBitmap(tab.preview);
            page.addView(picture);
        } else {
            String letter = nameOf(tab).substring(0, 1).toUpperCase();
            TextView blank = Look.words(context, letter, 40, Look.MUTED);
            blank.setGravity(Gravity.CENTER);
            page.addView(blank, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        }
        if (!tab.group.isEmpty()) {
            // Each group has its own colour.
            int[] colours = {0xff3d7bff, 0xff8b5cf6, 0xff12a594, 0xfff76b15, 0xffe93d82, 0xffe5484d};
            TextView chip = Look.oneLine(context, tab.group, 11, Color.WHITE);
            chip.setBackground(Look.box(colours[Math.floorMod(tab.group.hashCode(), colours.length)], dp(context, 10)));
            chip.setPadding(dp(context, 9), dp(context, 3), dp(context, 9), dp(context, 3));
            FrameLayout.LayoutParams corner = new FrameLayout.LayoutParams(ViewGroup.LayoutParams.WRAP_CONTENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM | Gravity.START);
            corner.setMargins(dp(context, 7), 0, dp(context, 7), dp(context, 7));
            page.addView(chip, corner);
        }
        card.addView(page, new LayoutParams(inner, height));

        swipeable(card, tab);
        card.setOnClickListener(v -> actions.pick(tab));
        return card;
    }

    private void dismiss(View card, Tab tab, int direction) {
        card.animate().translationX(direction * card.getWidth() * 1.2f).alpha(0f).setStartDelay(0).setDuration(180).withEndAction(() -> actions.close(tab)).start();
    }

    @SuppressLint("ClickableViewAccessibility")
    private void swipeable(View card, Tab tab) {
        int slop = ViewConfiguration.get(getContext()).getScaledTouchSlop();
        float[] start = new float[2];
        boolean[] sliding = new boolean[1];
        boolean[] held = new boolean[1];
        Runnable hold = () -> {
            held[0] = true;
            card.performHapticFeedback(android.view.HapticFeedbackConstants.LONG_PRESS);
            card.animate().scaleX(1f).scaleY(1f).setDuration(90).start();
            actions.menu(tab);
        };
        card.setOnTouchListener((view, event) -> {
            float dx = event.getRawX() - start[0];
            float dy = event.getRawY() - start[1];
            switch (event.getActionMasked()) {
                case MotionEvent.ACTION_DOWN:
                    start[0] = event.getRawX();
                    start[1] = event.getRawY();
                    sliding[0] = false;
                    held[0] = false;
                    view.postDelayed(hold, ViewConfiguration.getLongPressTimeout());
                    view.animate().scaleX(0.97f).scaleY(0.97f).setStartDelay(0).setDuration(90).start();
                    return true;
                case MotionEvent.ACTION_MOVE:
                    if (Math.abs(dx) > slop || Math.abs(dy) > slop) view.removeCallbacks(hold);
                    if (held[0]) return true;
                    if (!sliding[0] && Math.abs(dx) > slop && Math.abs(dx) > Math.abs(dy)) {
                        sliding[0] = true;
                        view.getParent().requestDisallowInterceptTouchEvent(true);
                    }
                    if (sliding[0]) {
                        view.setTranslationX(dx);
                        view.setAlpha(Math.max(0.25f, 1 - Math.abs(dx) / view.getWidth()));
                    }
                    return true;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_CANCEL:
                    view.removeCallbacks(hold);
                    if (held[0]) return true;
                    view.animate().scaleX(1f).scaleY(1f).setStartDelay(0).setDuration(90).start();
                    boolean up = event.getActionMasked() == MotionEvent.ACTION_UP;
                    if (sliding[0] && up && Math.abs(dx) > view.getWidth() * 0.4f) {
                        dismiss(view, tab, dx > 0 ? 1 : -1);
                    } else if (sliding[0]) {
                        view.animate().translationX(0).alpha(1f).setDuration(160).start();
                    } else if (up && Math.abs(dx) <= slop && Math.abs(dy) <= slop) {
                        view.performClick();
                    }
                    return true;
                default:
                    return false;
            }
        });
    }
}
