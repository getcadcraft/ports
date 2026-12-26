//! `handlecolor.js` — the color of a selected object's grips and outline (0.15 VX.3), and `handles-item-to.js` — the color of a
//! selected mark's corner handles (0.15 VX.9): the mark's item color when the Settings > Global switch is on and the color shows
//! on the background (contrast 3:1); else the normal handle color.
//!
//! `handlecolor.js` reads a color it cannot parse by `#rgb`, `#rrggbb[aa]` or `rgb()` through a 1 × 1 canvas; there is no canvas
//! here, which is what the JS does under Node: any other CSS color (a name, `hsl()`, `color-mix()`) has contrast 0, so it never
//! shows and the fallback is used.

use serde_json::Value;

pub const MIN_CONTRAST: f64 = 3.0;

fn is_js_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}

fn hex_digits(s: &str) -> Option<Vec<u32>> {
    s.chars().map(|c| c.to_digit(16)).collect()
}

/// `Number(text)` for text made of digits and dots only.
fn dotted(s: &str) -> f64 {
    s.parse::<f64>().unwrap_or(f64::NAN)
}

/// `rgbFast(s)`: `#rgb`, `#rrggbb` (`aa` ignored) and `rgb(` / `rgba(` with three numbers.
fn rgb_fast(s: &str) -> Option<[f64; 3]> {
    if let Some(h) = s.strip_prefix('#') {
        let d = hex_digits(h)?;
        return match d.len() {
            3 => Some([0, 1, 2].map(|i| f64::from(d.get(i).copied().unwrap_or(0) * 17))),
            6 | 8 => {
                Some([0, 2, 4].map(|i| {
                    f64::from(d.get(i).copied().unwrap_or(0).saturating_mul(16).saturating_add(d.get(i + 1).copied().unwrap_or(0)))
                }))
            }
            _ => None,
        };
    }
    let lower = s.to_ascii_lowercase();
    let rest = lower.strip_prefix("rgb")?;
    let rest = rest.strip_prefix('a').unwrap_or(rest).strip_prefix('(')?;
    let rest = rest.trim_start_matches(is_js_space);
    fn num(t: &str) -> Option<(&str, usize)> {
        let n = t.chars().take_while(|c| c.is_ascii_digit() || *c == '.').count();
        if n == 0 { None } else { Some((t.get(..n)?, n)) }
    }
    fn sep(t: &str) -> Option<usize> {
        let n = t.chars().take_while(|c| is_js_space(*c) || *c == ',').count();
        if n == 0 { None } else { Some(n) }
    }
    let (a, na) = num(rest)?;
    let rest = rest.get(na..)?;
    let rest = rest.get(sep(rest)?..)?;
    let (b, nb) = num(rest)?;
    let rest = rest.get(nb..)?;
    let rest = rest.get(sep(rest)?..)?;
    let (c, _) = num(rest)?;
    Some([dotted(a), dotted(b), dotted(c)])
}

/// `rgbOf(c)`: the fast reading only (no canvas).
fn rgb_of(c: &str) -> Option<[f64; 3]> {
    let s = c.trim_matches(is_js_space);
    rgb_fast(s)
}

fn lum(c: [f64; 3]) -> f64 {
    let f = |v: f64| {
        let v = v / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
}

/// `contrast(a, b)`: the WCAG contrast ratio of two CSS colors; 0 when one cannot be read.
pub fn contrast(a: &str, b: &str) -> f64 {
    let (Some(x), Some(y)) = (rgb_of(a), rgb_of(b)) else { return 0.0 };
    let (l1, l2) = (lum(x), lum(y));
    // Math.max / Math.min give NaN when either is NaN (f64::max would skip it)
    if l1.is_nan() || l2.is_nan() {
        return f64::NAN;
    }
    (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
}

/// `handleColor(paint, bg, fallback)`: paint when it shows on bg with a ratio of at least `MIN_CONTRAST`, else fallback.
pub fn handle_color(paint: &str, bg: &str, fallback: &str) -> String {
    if contrast(paint, bg) >= MIN_CONTRAST { paint.to_string() } else { fallback.to_string() }
}

/// `handleMode(on)`: `"default"` when the setting is exactly `false`, else `"layer"`.
pub fn handle_mode(on: Option<&Value>) -> &'static str {
    if on == Some(&Value::Bool(false)) { "default" } else { "layer" }
}

/// `readHandlesSetting(storage)`: true unless Settings > Global (`cc-settings-global`, `handlesLayer`) is off. `stored` is what
/// `storage.getItem('cc-settings-global')` returned (None = null). Text that is not JSON counts as on.
pub fn read_handles_setting(stored: Option<&str>) -> bool {
    let raw = match stored {
        Some(s) if !s.is_empty() => s,
        _ => "null",
    };
    match serde_json::from_str::<Value>(raw) {
        Ok(g) => !g.get("handlesLayer").is_some_and(|v| *v == Value::Bool(false)),
        Err(_) => true,
    }
}

/// `markHandleColor(item, on, bg, normal)`: the item's own color when the switch is on and it shows on bg; else `normal`.
pub fn mark_handle_color(item: Option<&Value>, on: Option<&Value>, bg: &str, normal: &str) -> String {
    let color = item.and_then(|i| i.get("color")).and_then(Value::as_str).unwrap_or("");
    let hex6 = color.len() == 7 && color.starts_with('#') && color.chars().skip(1).all(|c| c.is_ascii_hexdigit());
    if handle_mode(on) != "layer" || item.is_none() || !hex6 {
        return normal.to_string();
    }
    handle_color(color, bg, normal)
}
