//! The themes and accent colours of the Windows browser, as the CSS variables every screen reads.

struct Palette {
    /// Window background, side, panel, raised, hover, line, soft line, text, soft text, muted text,
    /// text field, deep background.
    colours: [&'static str; 12],
    scheme: &'static str,
}

fn palette(theme: &str) -> Palette {
    let (colours, scheme) = match theme {
        "midnight" => (["#000000", "#050506", "#0d0d10", "#17171c", "#212128", "#2a2a32", "#1b1b21", "#f2f2f6", "#b9b9c4", "#80808c", "#000000", "#08080a"], "dark"),
        "graphite" => (["#16171a", "#1b1c20", "#232529", "#2c2f34", "#373b42", "#3b3f47", "#2f3239", "#eceef2", "#b9bdc7", "#868b97", "#17181b", "#1c1d21"], "dark"),
        "light" => (["#e7ebf3", "#f1f3f9", "#ffffff", "#f0f3f9", "#e1e7f2", "#d1d9e8", "#e3e8f1", "#131a2c", "#3c4762", "#6a7693", "#edf0f6", "#f5f7fb"], "light"),
        _ => (["#070a13", "#0a0e1a", "#10162a", "#18213a", "#1f2a48", "#222d4a", "#1a2340", "#e9eef9", "#b4bfd8", "#7d89a8", "#070a13", "#0b1020"], "dark"),
    };
    Palette { colours, scheme }
}

fn part(hex: &str, at: usize) -> u8 {
    hex.get(at..at + 2).and_then(|s| u8::from_str_radix(s, 16).ok()).unwrap_or(0)
}

/// The window background, as numbers from 0 to 1.
pub fn background(theme: &str) -> (f64, f64, f64) {
    let hex = palette(theme).colours[0];
    let value = |at| f64::from(part(hex, at)) / 255.0;
    (value(1), value(3), value(5))
}

/// A colour moved towards white by `t`.
fn lighten(hex: &str, t: f64) -> String {
    let move_up = |at| {
        let from = f64::from(part(hex, at));
        (from + (255.0 - from) * t).round().clamp(0.0, 255.0) as u8
    };
    format!("#{:02x}{:02x}{:02x}", move_up(1), move_up(3), move_up(5))
}

/// Served to every screen as /theme.css.
pub fn css(theme: &str, accent: &str, animations: bool, tab_width: i64) -> String {
    let p = palette(theme);
    let [bg, side, panel, raised, hover, line, line_soft, text, sub, muted, field, deep] = p.colours;
    let second = if accent == "#3d7bff" { "#22c5eb".to_string() } else { lighten(accent, 0.38) };
    format!(
        ":root{{--bg:{bg};--side:{side};--panel:{panel};--raised:{raised};--hover:{hover};--line:{line};--line-soft:{line_soft};\
         --text:{text};--sub:{sub};--muted:{muted};--field:{field};--deep:{deep};--accent:{accent};--accent-2:{second};--on-accent:#ffffff;\
         --grad:linear-gradient(135deg,{accent},{second});--accent-soft:{accent}26;--dur:{};--tab-w:{tab_width}px;color-scheme:{};}}",
        if animations { ".18s" } else { "0s" },
        p.scheme
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_theme_and_accent_reach_the_screens() {
        let css = css("light", "#f0475a", false, 200);
        assert!(css.contains("--bg:#e7ebf3") && css.contains("--accent:#f0475a") && css.contains("--tab-w:200px"));
        assert!(css.contains("color-scheme:light") && css.contains("--dur:0s"));
        assert_eq!(background("midnight"), (0.0, 0.0, 0.0));
    }
}
