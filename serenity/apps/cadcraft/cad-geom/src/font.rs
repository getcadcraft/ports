//! The one text face CadCraft draws with: Helvetica metrics (font.js). Arial has the same widths; the screen and the
//! plotted PDFs both use them, so text boxes, wrapping and centring line up.

#[allow(unused_imports)]
use crate::ix::{at, put, sl};
use crate::nfd::NFD_ASCII;

/// Helvetica Bold's widths (Arial Bold has the same): a bold run of a formatted text is measured as it is drawn.
#[rustfmt::skip]
const HELV_BOLD: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556,
    333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667,
    611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556, 278, 889,
    611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
];

/// Helvetica advance widths (1/1000 em) for the printable ASCII range.
#[rustfmt::skip]
const HELV: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556,
    278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667,
    611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833,
    556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

/// Windows-1252 codes 0x80–0x9F (the PDF's WinAnsiEncoding).
pub const CP1252: [(char, u8); 27] = [
    ('€', 0x80),
    ('‚', 0x82),
    ('ƒ', 0x83),
    ('„', 0x84),
    ('…', 0x85),
    ('†', 0x86),
    ('‡', 0x87),
    ('ˆ', 0x88),
    ('‰', 0x89),
    ('Š', 0x8a),
    ('‹', 0x8b),
    ('Œ', 0x8c),
    ('Ž', 0x8e),
    ('‘', 0x91),
    ('’', 0x92),
    ('“', 0x93),
    ('”', 0x94),
    ('•', 0x95),
    ('–', 0x96),
    ('—', 0x97),
    ('˜', 0x98),
    ('™', 0x99),
    ('š', 0x9a),
    ('›', 0x9b),
    ('œ', 0x9c),
    ('ž', 0x9e),
    ('Ÿ', 0x9f),
];

/// Widths of characters above 0x7F (by Windows-1252 code) that differ from their base letter.
#[rustfmt::skip]
const WIDE: &[(u32, u16)] = &[
    (0x80, 556), (0x85, 1000), (0x89, 1000), (0x8c, 1000), (0x91, 222), (0x92, 222), (0x93, 333), (0x94, 333), (0x95, 350),
    (0x96, 556), (0x97, 1000), (0x99, 1000), (0x9c, 944), (0xa0, 278), (0xa1, 333), (0xa6, 260), (0xa7, 556), (0xa9, 737),
    (0xaa, 370), (0xab, 556), (0xac, 584), (0xad, 333), (0xae, 737), (0xb0, 400), (0xb1, 584), (0xb2, 333), (0xb3, 333),
    (0xb4, 333), (0xb5, 556), (0xb6, 537), (0xb7, 278), (0xb8, 333), (0xb9, 333), (0xba, 365), (0xbb, 556), (0xbc, 834),
    (0xbd, 834), (0xbe, 834), (0xbf, 611), (0xc6, 1000), (0xd7, 584), (0xd8, 778), (0xdf, 611), (0xe6, 889), (0xf7, 584),
    (0xf8, 611),
];

/// Characters drawn as a close Windows-1252 one (⌀ as Ø, the true minus as a hyphen …).
pub fn subst(c: char) -> char {
    match c {
        '⌀' => 'Ø',
        '−' => '-',
        '′' => '\'',
        '″' => '"',
        '\t' => ' ',
        _ => c,
    }
}

fn helv_t(code: u32, bold: bool) -> Option<f64> {
    let t = if bold { &HELV_BOLD } else { &HELV };
    if (32..127).contains(&code) { t.get(usize::try_from(code - 32).ok()?).map(|w| f64::from(*w)) } else { None }
}
fn wide(code: u32) -> Option<f64> {
    WIDE.iter().find(|(c, _)| *c == code).map(|(_, w)| f64::from(*w))
}

/// Width of one character in 1/1000 em.
pub fn char_advance(ch: char) -> f64 {
    char_advance_b(ch, false)
}
/// `charAdvance(ch, bold)`: width of one character in 1/1000 em (bold: in the bold face).
pub fn char_advance_b(ch: char, bold: bool) -> f64 {
    let helv = |c: u32| helv_t(c, bold);
    let ch = subst(ch);
    let code = u32::from(ch);
    if let Some(w) = helv(code) {
        return w;
    }
    let w = match CP1252.iter().find(|(c, _)| *c == ch) {
        Some((_, k)) => wide(u32::from(*k)),
        None => wide(code),
    };
    if let Some(w) = w {
        return w;
    }
    let base = u16::try_from(code)
        .ok()
        .and_then(|c| NFD_ASCII.binary_search_by_key(&c, |(k, _)| *k).ok())
        .and_then(|i| NFD_ASCII.get(i))
        .map(|(_, b)| u32::from(*b));
    if let Some(w) = base.and_then(helv) {
        return w;
    }
    if code >= 0x2e80 { 1000.0 } else { 556.0 }
}

/// Width of a string in 1/1000 em.
pub fn advance(s: &str) -> f64 {
    advance_b(s, false)
}

// ---- right-to-left scripts (1.0 ORS.17): Hebrew and Arabic-script letters are not in the Helvetica table ----
fn rtl_re(c: u32) -> bool {
    matches!(c, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFC)
}
fn rtl_class(c: u32) -> bool {
    rtl_re(c) || c == 0x200C || c == 0x200D
}
fn rtl_mark(c: u32) -> bool {
    crate::ucat::is_mn_me(c) || c == 0x200C || c == 0x200D
}
/// The built-in face's CSS stack (the screen's drawing font).
pub const BUILTIN_STACK: &str = "Helvetica, Arial, \"Liberation Sans\", sans-serif";
/// Without a measurer (Node, a worker): marks take no room, Arabic-script letters about half an em joined, Hebrew a little more.
fn rtl_guess(part: &str) -> f64 {
    let mut w = 0.0;
    for ch in part.chars() {
        let c = u32::from(ch);
        if rtl_mark(c) {
            continue;
        }
        w += if ch == ' ' || ch == '\u{a0}' {
            278.0
        } else if (0x0590..=0x05FF).contains(&c) {
            560.0
        } else if (0x0660..=0x0669).contains(&c) || (0x06F0..=0x06F9).contains(&c) {
            556.0
        } else {
            500.0
        };
    }
    w
}
fn advance_rtl(s: &str, bold: bool) -> f64 {
    // s.split(RTL_SPLIT): the groups of right-to-left characters (a group may run on over blanks) and what lies between them
    let cs: Vec<char> = s.chars().collect();
    let mut w = 0.0;
    let mut i = 0;
    let plain = |from: usize, to: usize| -> f64 { cs.iter().skip(from).take(to - from).map(|c| char_advance_b(*c, bold)).sum() };
    let mut plain_from = 0;
    while i < cs.len() {
        if !rtl_class(u32::from(at(&cs, i))) {
            i += 1;
            continue;
        }
        w += plain(plain_from, i);
        let start = i;
        let mut end = i;
        loop {
            while end < cs.len() && rtl_class(u32::from(at(&cs, end))) {
                end += 1;
            }
            // (?:[ \u00A0]+ group)*
            let mut k = end;
            while k < cs.len() && (at(&cs, k) == ' ' || at(&cs, k) == '\u{a0}') {
                k += 1;
            }
            if k > end && k < cs.len() && rtl_class(u32::from(at(&cs, k))) {
                end = k;
            } else {
                break;
            }
        }
        let part: String = sl(&cs, start, end).iter().collect();
        if part.chars().any(|c| rtl_re(u32::from(c))) {
            w += rtl_guess(&part);
        } else {
            w += plain(start, end);
        }
        i = end;
        plain_from = end;
    }
    w + plain(plain_from, cs.len())
}

/// Width of a string in 1/1000 em (bold: set in the bold face).
pub fn advance_b(s: &str, bold: bool) -> f64 {
    if s.chars().any(|c| rtl_re(u32::from(c))) {
        return advance_rtl(s, bold);
    }
    let mut w = 0.0;
    for ch in s.chars() {
        w += char_advance_b(ch, bold);
    }
    w
}

// ---- other typefaces (0.9 FX.92: TEXTSTYLE + the MTEXT editor's font list) ----
/// The faces of the font list, by CSS generic.
pub const FONT_LIST: [(&str, &str); 12] = [
    ("Arial", "sans-serif"),
    ("Calibri", "sans-serif"),
    ("Verdana", "sans-serif"),
    ("Tahoma", "sans-serif"),
    ("Segoe UI", "sans-serif"),
    ("Times New Roman", "serif"),
    ("Georgia", "serif"),
    ("Cambria", "serif"),
    ("Courier New", "monospace"),
    ("Consolas", "monospace"),
    ("Comic Sans MS", "cursive"),
    ("Impact", "sans-serif"),
];
fn is_mono(n: &str) -> bool {
    let l = n.to_lowercase();
    ["courier", "consolas", "lucida console", "monaco", "menlo", "monospace", "dejavu sans mono", "liberation mono"]
        .iter()
        .any(|p| l.starts_with(p))
}
fn is_same(n: &str) -> bool {
    let l = n.to_lowercase();
    if matches!(l.as_str(), "helvetica" | "arial" | "liberation sans" | "txt" | "standard" | "roman" | "romans" | "simplex") {
        return true;
    }
    if let Some(r) = l.strip_prefix("isocp")
        && r.chars().all(|c| c.is_ascii_digit())
    {
        return true;
    }
    l.strip_prefix("iso3098").is_some_and(|r| r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

/// A font name as written in a file or typed (path, ".ttf", ".shx", quotes) -> the bare family name, or None for the built-in face.
pub fn font_name(name: &str) -> Option<String> {
    use cc_cad::js;
    let mut n = js::trim(name).to_string();
    // .replace(/^.*[\\/]/, ''): `.` stops at a line terminator
    let head_len = n.find(['\n', '\r', '\u{2028}', '\u{2029}']).unwrap_or(n.len());
    if let Some(p) = n.get(..head_len).and_then(|h| h.rfind(['\\', '/'])) {
        n = n.get(p + 1..).unwrap_or("").to_string();
    }
    let low = n.to_lowercase();
    for ext in [".ttf", ".ttc", ".otf", ".shx"] {
        if low.ends_with(ext) && n.len() >= ext.len() {
            n.truncate(n.len() - ext.len());
            break;
        }
    }
    let n: String = n.chars().filter(|c| !matches!(c, '"' | '\'' | ';' | '{' | '}' | '\\' | '|')).collect();
    let n = js::trim(&n).to_string();
    if n.is_empty() || is_same(&n) {
        return None;
    }
    Some(js::slice16(&n, 80))
}
/// The CSS font-family for a font name (None: the fallback).
pub fn family_of(name: &str, fallback: Option<&str>) -> Option<String> {
    let Some(n) = font_name(name) else { return fallback.map(str::to_string) };
    let g = FONT_LIST.iter().find(|(k, _)| *k == n).map(|(_, g)| *g).unwrap_or(if is_mono(&n) { "monospace" } else { "sans-serif" });
    Some(format!("\"{n}\", {g}"))
}
/// `fontInstalled(name)`: true for the built-in names; without a measurer (no page) `None` for every other.
pub fn font_installed(name: &str) -> Option<bool> {
    if font_name(name).is_none() { Some(true) } else { None }
}
/// Width of a string in 1/1000 em in the named font (None / the built-in names: Helvetica's metrics). No page measurer: a monospace
/// name is 600 a letter, any other face has Helvetica's widths.
pub fn advance_in(name: Option<&str>, s: &str, bold: bool) -> f64 {
    let Some(n) = name.and_then(font_name) else { return advance_b(s, bold) };
    if is_mono(&n) { 600.0 * s.chars().count() as f64 } else { advance_b(s, bold) }
}

const AVG_WEIGHTS: [(char, f64); 27] = [
    ('a', 64.0),
    ('b', 14.0),
    ('c', 27.0),
    ('d', 35.0),
    ('e', 100.0),
    ('f', 20.0),
    ('g', 14.0),
    ('h', 42.0),
    ('i', 63.0),
    ('j', 3.0),
    ('k', 6.0),
    ('l', 35.0),
    ('m', 20.0),
    ('n', 56.0),
    ('o', 56.0),
    ('p', 17.0),
    ('q', 4.0),
    ('r', 49.0),
    ('s', 56.0),
    ('t', 71.0),
    ('u', 31.0),
    ('v', 10.0),
    ('w', 18.0),
    ('x', 3.0),
    ('y', 18.0),
    ('z', 2.0),
    (' ', 166.0),
];
/// A face's average letter width in 1/1000 em (Arial 441, Arial Bold 480): the letters a to z and the space, weighted by how often
/// English uses them. Without a page measurer: Helvetica's widths (a monospace name 600 a letter).
pub fn avg_char_of(name: Option<&str>, bold: bool) -> f64 {
    let n = name.and_then(font_name);
    let mut a = 0.0;
    for (ch, wt) in AVG_WEIGHTS {
        a += wt * if n.as_deref().is_some_and(is_mono) { 600.0 } else { char_advance_b(ch, bold) };
    }
    a / 1000.0
}

/// A letter's side bearings in 1/1000 em (`{ l, r }`). Without a page: none (0, 0).
pub fn bearings_of(_name: Option<&str>, _ch: &str, _bold: bool) -> (f64, f64) {
    (0.0, 0.0)
}
/// Without a page: a capital with a mark above it is this many capital heights tall (Arial: 1.20 to 1.30).
pub const ACCENT_RISE: f64 = 1.23;
/// How far the tallest glyph of `s` rises above the baseline, as a multiple of the face's capital height; 1 unless a glyph is
/// clearly taller than a capital (an accented capital). Plain ASCII is never measured.
pub fn ink_rise(_name: Option<&str>, s: &str) -> f64 {
    if s.chars().all(|c| u32::from(c) < 0x80) {
        return 1.0;
    }
    let r = if s.chars().any(|c| crate::ucat::is_accent_cap(u32::from(c))) { ACCENT_RISE } else { 1.0 };
    if r >= 1.05 { r } else { 1.0 }
}
/// A typeface's capital height as a fraction of its size: the known faces' own ratios (no page to measure); the built-in names and
/// unknown faces 0.718.
pub fn cap_of(name: Option<&str>) -> f64 {
    let Some(n) = name.and_then(font_name) else { return 0.718 };
    let c = match n.to_lowercase().as_str() {
        "arial" | "arial narrow" => 0.716,
        "calibri" => 0.632,
        "verdana" | "tahoma" => 0.727,
        "segoe ui" => 0.7,
        "times new roman" => 0.662,
        "georgia" => 0.693,
        "cambria" => 0.667,
        "courier new" => 0.571,
        "consolas" => 0.638,
        "impact" => 0.79,
        "century gothic" => 0.72,
        _ => 0.0,
    };
    if c > 0.0 { c } else { 0.718 }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn widths() {
        assert_eq!(advance("Hi"), 722.0 + 222.0);
        assert_eq!(char_advance('é'), 556.0);
        assert_eq!(char_advance('€'), 556.0);
        assert_eq!(char_advance('—'), 1000.0);
        assert_eq!(char_advance('中'), 1000.0);
        assert_eq!(char_advance('\t'), 278.0);
        assert_eq!(char_advance('≠'), 584.0);
    }
}
