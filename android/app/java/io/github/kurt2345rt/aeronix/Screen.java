package io.github.kurt2345rt.aeronix;

import android.annotation.SuppressLint;
import android.content.Context;
import android.graphics.drawable.GradientDrawable;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.view.Gravity;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import static io.github.kurt2345rt.aeronix.Look.SNUG;
import static io.github.kurt2345rt.aeronix.Look.WIDE;
import static io.github.kurt2345rt.aeronix.Look.dp;

/** A full screen with a title and a way back: Bookmarks, History and Settings. */
@SuppressLint("ViewConstructor")
final class Screen extends LinearLayout {
    interface Query {
        void changed(String text);
    }

    final LinearLayout content;
    private final LinearLayout header;
    private final ScrollView scroll;

    Screen(Context context, String title, Runnable back) {
        super(context);
        setOrientation(VERTICAL);
        setClickable(true);
        setBackgroundColor(Look.BG);

        header = new LinearLayout(context);
        header.setGravity(Gravity.CENTER_VERTICAL);
        header.setPadding(dp(context, 6), dp(context, 8), dp(context, 12), dp(context, 8));
        View arrow = Look.icon(context, R.drawable.ic_back, "Back");
        arrow.setOnClickListener(v -> back.run());
        header.addView(arrow, new LayoutParams(dp(context, 48), dp(context, 48)));
        header.addView(Look.bold(context, title, 21, Look.TEXT), new LayoutParams(0, SNUG, 1));
        addView(header);

        scroll = new ScrollView(context);
        content = new LinearLayout(context);
        content.setOrientation(VERTICAL);
        content.setPadding(dp(context, 14), dp(context, 4), dp(context, 14), dp(context, 28));
        scroll.addView(content);
        addView(scroll, new LayoutParams(WIDE, 0, 1));
    }

    void action(String label, Runnable run) {
        TextView button = Look.bold(getContext(), label, 14, Look.ACCENT);
        button.setPadding(dp(getContext(), 12), dp(getContext(), 10), dp(getContext(), 8), dp(getContext(), 10));
        button.setBackgroundResource(Look.ripple(getContext(), true));
        button.setOnClickListener(v -> run.run());
        header.addView(button);
    }

    /** A search box that stays above the list. */
    void search(String hint, Query query) {
        Context context = getContext();
        EditText box = new EditText(context);
        box.setSingleLine(true);
        box.setHint(hint);
        box.setHintTextColor(Look.MUTED);
        box.setTextColor(Look.TEXT);
        box.setTextSize(14);
        box.setInputType(InputType.TYPE_CLASS_TEXT);
        box.setImeOptions(EditorInfo.IME_ACTION_SEARCH | EditorInfo.IME_FLAG_NO_EXTRACT_UI);
        GradientDrawable back = Look.box(Look.PANEL, dp(context, 22));
        back.setStroke(dp(context, 1), Look.LINE);
        box.setBackground(back);
        box.setCompoundDrawablesWithIntrinsicBounds(R.drawable.ic_search, 0, 0, 0);
        box.setCompoundDrawablePadding(dp(context, 10));
        box.setPadding(dp(context, 14), 0, dp(context, 14), 0);
        box.addTextChangedListener(new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence s, int start, int count, int after) {
            }

            @Override
            public void onTextChanged(CharSequence s, int start, int before, int count) {
                query.changed(s.toString().trim().toLowerCase());
            }

            @Override
            public void afterTextChanged(Editable s) {
            }
        });
        LayoutParams place = new LayoutParams(WIDE, dp(context, 44));
        place.setMargins(dp(context, 14), 0, dp(context, 14), dp(context, 8));
        addView(box, 1, place);
    }

    /** A small heading above a group. */
    void heading(String text) {
        TextView title = Look.bold(getContext(), text, 13, Look.CYAN);
        title.setPadding(dp(getContext(), 6), dp(getContext(), 16), 0, dp(getContext(), 8));
        content.addView(title);
    }

    /** What an empty list shows instead. */
    void empty(int icon, String title, String detail) {
        Context context = getContext();
        LinearLayout box = new LinearLayout(context);
        box.setOrientation(VERTICAL);
        box.setGravity(Gravity.CENTER_HORIZONTAL);
        box.setPadding(dp(context, 24), dp(context, 72), dp(context, 24), 0);
        android.widget.ImageView mark = Look.picture(context, icon, Look.CYAN);
        mark.setBackground(Look.box(Look.PANEL, dp(context, 36)));
        box.addView(mark, new LayoutParams(dp(context, 72), dp(context, 72)));
        TextView name = Look.bold(context, title, 17, Look.TEXT);
        name.setGravity(Gravity.CENTER);
        name.setPadding(0, dp(context, 16), 0, dp(context, 6));
        box.addView(name);
        TextView small = Look.words(context, detail, 13, Look.MUTED);
        small.setGravity(Gravity.CENTER);
        box.addView(small);
        content.addView(box);
    }
}
