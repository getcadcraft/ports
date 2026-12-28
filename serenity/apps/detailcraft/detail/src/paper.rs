//! paper.js — the sheet sizes drawings and shop drawings are made on (0.4 D3). Millimeters.
//!
//! ISO 216 A4–A0 and ANSI/ASME Y14.1 B–E (11 × 17, 17 × 22, 22 × 34, 34 × 44 in, exactly 25.4 mm to the inch). Each from A3 and ANSI C up
//! also upright: its key and "-P" ("A3-P" is 297 wide, 420 high). And any size: "C-<width>x<height>" in whole millimeters, inside
//! `CUSTOM_MIN` and `CUSTOM_MAX` ("C-600x400"). `k` is the sheet's height against A3's 297 mm (0.6 at least); on an upright or custom
//! sheet, its width against 420 mm where that is less.

use crate::js::{max, min, round};

const IN: f64 = 25.4;

/// A sheet size, any key `isPaperKey` accepts (what `paperOf` returns).
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub key: String,
    pub w: f64,
    pub h: f64,
    pub family: &'static str,
    pub inches: Option<&'static str>,
    pub upright: bool,
    pub k: f64,
}

/// `PAPER_KEYS`: the standard sheets, landscape then upright.
pub const PAPER_KEYS: [&str; 16] = [
    "A4", "A3", "A2", "A1", "A0", "ANSI-B", "ANSI-C", "ANSI-D", "ANSI-E", "A3-P", "A2-P", "A1-P", "A0-P", "ANSI-C-P", "ANSI-D-P",
    "ANSI-E-P",
];
pub const DEFAULT_PAPER: &str = "A3";
/// The least width and height of a custom sheet, and the most either way.
pub const CUSTOM_MIN: [f64; 2] = [297.0, 210.0];
pub const CUSTOM_MAX: f64 = 2000.0;

struct Std {
    key: &'static str,
    w: f64,
    h: f64,
    family: &'static str,
    inches: Option<&'static str>,
}
fn std_of(key: &str) -> Option<Std> {
    let s = |key: &'static str, w: f64, h: f64, family: &'static str, inches: Option<&'static str>| Some(Std { key, w, h, family, inches });
    match key {
        "A4" => s("A4", 297.0, 210.0, "iso", None),
        "A3" => s("A3", 420.0, 297.0, "iso", None),
        "A2" => s("A2", 594.0, 420.0, "iso", None),
        "A1" => s("A1", 841.0, 594.0, "iso", None),
        "A0" => s("A0", 1189.0, 841.0, "iso", None),
        "ANSI-B" => s("ANSI-B", 17.0 * IN, 11.0 * IN, "ansi", Some("11 × 17")),
        "ANSI-C" => s("ANSI-C", 22.0 * IN, 17.0 * IN, "ansi", Some("17 × 22")),
        "ANSI-D" => s("ANSI-D", 34.0 * IN, 22.0 * IN, "ansi", Some("22 × 34")),
        "ANSI-E" => s("ANSI-E", 44.0 * IN, 34.0 * IN, "ansi", Some("34 × 44")),
        _ => None,
    }
}
/// `customKey(w, h)`: the key of a custom sheet, w × h mm rounded to whole millimeters and brought inside the limits; None when not
/// numbers.
pub fn custom_key(w: f64, h: f64) -> Option<String> {
    let f = |v: f64, lo: f64| min(CUSTOM_MAX, max(lo, round(v)));
    (w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0)
        .then(|| format!("C-{}x{}", crate::js::num_to_string(f(w, CUSTOM_MIN[0])), crate::js::num_to_string(f(h, CUSTOM_MIN[1]))))
}
/// `/^C-(\d+)x(\d+)$/.exec(key)`: the two digit runs.
fn custom_digits(key: &str) -> Option<(&str, &str)> {
    let rest = key.strip_prefix("C-")?;
    let (a, b) = rest.split_once('x')?;
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    (digits(a) && digits(b)).then_some((a, b))
}
fn num(s: &str) -> f64 {
    crate::js::str_to_number(s)
}
/// `isPaperKey(key)`: a key a setting may hold: a standard sheet, upright or not, or a custom size inside its limits.
pub fn is_paper_key(key: &str) -> bool {
    if PAPER_KEYS.contains(&key) {
        return true;
    }
    custom_digits(key).is_some_and(|(a, b)| custom_key(num(a), num(b)).as_deref() == Some(key))
}
/// `paperOf(key)` (unknown -> A3), with k.
pub fn sheet_of(key: &str) -> Sheet {
    let ok = is_paper_key(key);
    let custom = if ok { custom_digits(key) } else { None };
    let up = if custom.is_none() && ok && key.ends_with("-P") { std_of(&key[..key.len() - 2]) } else { None };
    let (key, w, h, family, inches, upright) = if let Some((a, b)) = custom {
        (key.to_string(), num(a), num(b), "custom", None, false)
    } else if let Some(u) = up {
        (key.to_string(), u.h, u.w, u.family, u.inches, true)
    } else {
        let p = std_of(key).or_else(|| std_of(DEFAULT_PAPER)).unwrap_or(Std { key: "A3", w: 420.0, h: 297.0, family: "iso", inches: None });
        (p.key.to_string(), p.w, p.h, p.family, p.inches, false)
    };
    let k = max(0.6, if custom.is_some() || upright { min(h / 297.0, w / 420.0) } else { h / 297.0 });
    Sheet { key, w, h, family, inches, upright, k }
}
fn name_of(p: &Sheet) -> String {
    p.key.strip_suffix("-P").unwrap_or(&p.key).to_string()
}
/// `paperLabel(key)`: "A1 (841 × 594 mm)", "ANSI D (22 × 34 in)", "A3 (297 × 420 mm, upright)", "600 × 400 mm".
pub fn sheet_label(key: &str) -> String {
    let p = sheet_of(key);
    let n = name_of(&p);
    let n_str = |v: f64| crate::js::num_to_string(v);
    if p.family == "custom" {
        return format!("{} × {} mm", n_str(p.w), n_str(p.h));
    }
    let up = if p.upright { format!(", {}", crate::i18n::t0("paper.upright")) } else { String::new() };
    if p.family == "ansi" {
        return format!("{} ({} in{})", n.replacen('-', " ", 1), p.inches.unwrap_or(""), up);
    }
    format!("{} ({} × {} mm{})", n, n_str(p.w), n_str(p.h), up)
}
/// `paperName(key)`: the same in a title block: "A1", "ANSI D", "A3 upright", "600 × 400 mm".
pub fn sheet_name(key: &str) -> String {
    let p = sheet_of(key);
    if p.family == "custom" {
        return sheet_label(key);
    }
    format!(
        "{}{}",
        name_of(&p).replacen('-', " ", 1),
        if p.upright { format!(" {}", crate::i18n::t0("paper.upright")) } else { String::new() }
    )
}

/// `key.replace('-', ' ')` (the first dash).
pub fn key_label(key: &str) -> String {
    key.replacen('-', " ", 1)
}

/// A standard sheet as the drawing code of this crate holds it (its key is one of the static keys; a custom sheet is a `Sheet`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paper {
    pub key: &'static str,
    pub w: f64,
    pub h: f64,
    pub family: &'static str,
    pub inches: Option<&'static str>,
    pub k: f64,
}
/// `paperOf(key)` for a standard sheet, upright or not (an unknown or custom key gives A3; `sheet_of` gives the custom sheet).
pub fn paper_of(key: &str) -> Paper {
    let s = sheet_of(key);
    let key = PAPER_KEYS.iter().copied().find(|k| *k == s.key).unwrap_or(DEFAULT_PAPER);
    if s.family == "custom" {
        return paper_of(DEFAULT_PAPER);
    }
    Paper { key, w: s.w, h: s.h, family: s.family, inches: s.inches, k: s.k }
}
/// `paperLabel(key)` for a standard sheet.
pub fn paper_label(key: &str) -> String {
    sheet_label(key)
}
