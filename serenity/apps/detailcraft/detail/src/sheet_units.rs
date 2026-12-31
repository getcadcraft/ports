//! sheet-units.js — the units the drawings and the lists are written in (GitHub detailcraft#46). No DOM. One choice for the whole
//! app: `mm` (as always) or `ftin` (feet and inches to the nearest 1/16 in.: under a foot in inches, 5 5/8", from a foot
//! 14'-9 3/16"; weights in pounds). The model and every value stay in millimeters and kilograms: only what is written changes. In
//! millimeters every sheet and list is exactly as before.

use crate::js::{num_to_string, round, str_to_number, to_fixed};
use std::cell::Cell;

pub const SHEET_UNITS: [&str; 2] = ["mm", "ftin"];
thread_local! {
    static FTIN: Cell<bool> = const { Cell::new(false) };
}
/// `setSheetUnits(u)`: anything but `ftin` is `mm`.
pub fn set_sheet_units(u: &str) {
    FTIN.with(|c| c.set(u == "ftin"));
}
/// `sheetUnits()`.
pub fn sheet_units() -> &'static str {
    if ftin() { "ftin" } else { "mm" }
}
/// `ftin()`.
pub fn ftin() -> bool {
    FTIN.with(Cell::get)
}

/// `inchText(inch)`: inches as a fabricator writes them, to the nearest 1/16: 5 5/8, 3/4, 12.
pub fn inch_text(inch: f64) -> String {
    let n = round(inch.abs() * 16.0);
    let whole = (n / 16.0).floor();
    let mut f = n % 16.0;
    let mut d = 16.0;
    while f != 0.0 && f % 2.0 == 0.0 {
        f /= 2.0;
        d /= 2.0;
    }
    let sign = if inch < 0.0 && n != 0.0 { "-" } else { "" };
    let body = if f != 0.0 && !f.is_nan() {
        format!(
            "{}{}/{}",
            if whole != 0.0 { format!("{} ", num_to_string(whole)) } else { String::new() },
            num_to_string(f),
            num_to_string(d)
        )
    } else {
        num_to_string(whole)
    };
    format!("{sign}{body}")
}
/// `inFeet(mm)`.
pub fn in_feet(mm: f64) -> String {
    let n = round(mm.abs() / 25.4 * 16.0);
    let sg = if mm < 0.0 && n != 0.0 { "-" } else { "" };
    if n < 12.0 * 16.0 {
        return format!("{sg}{}\"", inch_text(n / 16.0));
    }
    let i = n % 192.0;
    format!("{sg}{}'-{}{}\"", num_to_string((n / 192.0).floor()), if i != 0.0 && i < 16.0 { "0 " } else { "" }, inch_text(i / 16.0))
}
/// `lenText(mm)`: a length: whole millimeters, or feet and inches.
pub fn len_text(mm: f64) -> String {
    if ftin() { in_feet(mm) } else { num_to_string(round(mm)) }
}
/// `tenthText(mm)`: a length written to a tenth of a millimeter where the sheets did so (hole places, plate corners).
pub fn tenth_text(mm: f64) -> String {
    if ftin() { in_feet(mm) } else { num_to_string(round(mm * 10.0) / 10.0 + 0.0) }
}
fn is_space(c: char) -> bool {
    c.is_whitespace() || c == '\u{feff}'
}
fn digits(s: &[char], mut i: usize) -> Option<usize> {
    let st = i;
    while i < s.len() && s[i].is_ascii_digit() {
        i += 1;
    }
    if i > st { Some(i) } else { None }
}
fn skip_ws(s: &[char], mut i: usize) -> usize {
    while i < s.len() && is_space(s[i]) {
        i += 1;
    }
    i
}
/// The tail `(\d+)\/(\d+))?"\s*$` from position i: the fraction (as its two texts) and whether it matched.
fn frac_then_end(s: &[char], i: usize) -> Option<Option<(String, String)>> {
    // with the fraction first (greedy), then without
    if let Some(a) = digits(s, i) {
        if s.get(a) == Some(&'/') {
            if let Some(b) = digits(s, a + 1) {
                if s.get(b) == Some(&'"') && skip_ws(s, b + 1) == s.len() {
                    return Some(Some((s[i..a].iter().collect(), s[a + 1..b].iter().collect())));
                }
            }
        }
    }
    if s.get(i) == Some(&'"') && skip_ws(s, i + 1) == s.len() { Some(None) } else { None }
}
/// `/^\s*(?:(\d+)'-\s*)?(?:(\d+)(?:\s+(?=\d+\/))?)??(?:(\d+)\/(\d+))?"\s*$/` as `[m1, m2, m3, m4]`.
fn len_match(text: &str) -> Option<[Option<String>; 4]> {
    let s: Vec<char> = text.chars().collect();
    let i0 = skip_ws(&s, 0);
    let mut starts: Vec<(usize, Option<String>)> = Vec::new();
    // the feet group is greedy: with it first, then without it
    if let Some(a) = digits(&s, i0) {
        if s.get(a) == Some(&'\'') && s.get(a + 1) == Some(&'-') {
            starts.push((skip_ws(&s, a + 2), Some(s[i0..a].iter().collect())));
        }
    }
    starts.push((i0, None));
    for (p, m1) in starts {
        // the whole-inches group is lazy: left out first
        if let Some(fr) = frac_then_end(&s, p) {
            let (m3, m4) = fr.map_or((None, None), |(a, b)| (Some(a), Some(b)));
            return Some([m1, None, m3, m4]);
        }
        if let Some(a) = digits(&s, p) {
            // `\d+` is greedy but a shorter run cannot do better here: a digit is not `/`, `"` or a space
            let m2: String = s[p..a].iter().collect();
            let mut after = vec![a];
            // the optional spaces before a fraction (only when digits and a slash follow them)
            let w = skip_ws(&s, a);
            if w > a {
                if let Some(b) = digits(&s, w) {
                    if s.get(b) == Some(&'/') {
                        after.insert(0, w);
                    }
                }
            }
            for q in after {
                if let Some(fr) = frac_then_end(&s, q) {
                    let (m3, m4) = fr.map_or((None, None), |(a, b)| (Some(a), Some(b)));
                    return Some([m1, Some(m2), m3, m4]);
                }
            }
        }
    }
    None
}
/// `lenValue(s)`: a dimension figure read back to millimeters: a plain number (millimeters), or feet and inches as written above.
/// NaN for any other text.
pub fn len_value(text: &str) -> f64 {
    if let Some([m1, m2, m3, m4]) = len_match(text) {
        let some = |x: &Option<String>| x.as_deref().is_some_and(|v| !v.is_empty());
        if some(&m2) || some(&m3) {
            let n = |x: &Option<String>| x.as_deref().map_or(0.0, str_to_number);
            let fr = if some(&m3) { str_to_number(m3.as_deref().unwrap_or("")) / str_to_number(m4.as_deref().unwrap_or("")) } else { 0.0 };
            return (n(&m1) * 12.0 + n(&m2) + fr) * 25.4;
        }
    }
    let t: String = text.chars().filter(|c| !is_space(*c)).collect();
    if t.is_empty() { f64::NAN } else { str_to_number(&t) }
}
/// `sizeText(mm)`: a size the sheets and lists write as given in millimeters (a bolt, a weld, a plate's thickness); `given` is
/// `String(mm)`.
pub fn size_text(mm: f64, given: &str) -> String {
    if ftin() { in_feet(mm) } else { given.to_string() }
}
fn plate_nums(name: &str) -> Option<(f64, f64)> {
    let rest = name.strip_prefix("PL")?;
    let (a, b) = rest.split_once('x')?;
    let ok = |s: &str| {
        let mut it = s.splitn(2, '.');
        let i = it.next().unwrap_or("");
        let f = it.next();
        !i.is_empty() && i.bytes().all(|c| c.is_ascii_digit()) && f.is_none_or(|f| !f.is_empty() && f.bytes().all(|c| c.is_ascii_digit()))
    };
    if ok(a) && ok(b) { Some((str_to_number(a), str_to_number(b))) } else { None }
}
/// `plateText(name)`: a plate's name: PL10x150 → PL3/8"x5 7/8"; any other name, and every name in millimeters, as it is.
pub fn plate_text(name: &str) -> String {
    match plate_nums(name).filter(|_| ftin()) {
        Some((a, b)) => format!("PL{}x{}", in_feet(a), in_feet(b)),
        None => name.to_string(),
    }
}
const MM_WORDS: [&str; 6] = ["mm", "мм", "مم", "մմ", "მმ", "ມມ"];
/// `unitText(s)`: a sheet's sentence keeps no " mm" after a length that already carries its inch mark.
pub fn unit_text(s: &str) -> String {
    if !ftin() {
        return s.to_string();
    }
    let ch: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < ch.len() {
        if ch[i] == '"' {
            let j = skip_ws(&ch, i + 1);
            let rest: String = ch[j..].iter().collect();
            let hit = MM_WORDS.iter().find(|w| {
                rest.starts_with(**w) && (**w != "mm" || !rest[2..].chars().next().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_'))
            });
            if let Some(w) = hit {
                out.push('"');
                i = j + w.chars().count();
                continue;
            }
        }
        out.push(ch[i]);
        i += 1;
    }
    out
}
const LB: f64 = 2.204_622_621_8;
/// `weightText(kg, dec)`: a weight given in kilograms: kilograms, or pounds. (The JS default for `dec` is 1.)
pub fn weight_text(kg: f64, dec: usize) -> String {
    to_fixed(if ftin() { kg * LB } else { kg }, dec)
}
/// `weightUnit()`.
pub fn weight_unit() -> &'static str {
    if ftin() { "lb" } else { "kg" }
}
/// `metersText(m, dec)`: meters, or feet. (The JS default for `dec` is 2.)
pub fn meters_text(m: f64, dec: usize) -> String {
    to_fixed(if ftin() { m / 0.3048 } else { m }, dec)
}
fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}
/// `headText(s)`: a column heading with its unit put in step; some languages write the units in their own letters.
pub fn head_text(s: &str) -> String {
    if !ftin() {
        return s.to_string();
    }
    // [(（](?:mm|мм|مم|մմ|მმ|ມມ)[)）] → (ft-in)
    let ch: Vec<char> = s.chars().collect();
    let mut a = String::new();
    let mut i = 0;
    while i < ch.len() {
        if ch[i] == '(' || ch[i] == '（' {
            let rest: String = ch[i + 1..].iter().collect();
            if let Some(w) = MM_WORDS.iter().find(|w| rest.starts_with(**w)) {
                let n = w.chars().count();
                if matches!(ch.get(i + 1 + n), Some(')') | Some('）')) {
                    a.push_str("(ft-in)");
                    i += n + 2;
                    continue;
                }
            }
        }
        a.push(ch[i]);
        i += 1;
    }
    // \((?:m|м|م)\) → (ft)
    let ch: Vec<char> = a.chars().collect();
    let mut b = String::new();
    let mut i = 0;
    while i < ch.len() {
        if ch[i] == '(' && matches!(ch.get(i + 1), Some('m') | Some('м') | Some('م')) && ch.get(i + 2) == Some(&')') {
            b.push_str("(ft)");
            i += 3;
            continue;
        }
        b.push(ch[i]);
        i += 1;
    }
    // \bk[gq]\b|кг|كجم → lb
    let ch: Vec<char> = b.chars().collect();
    let mut c = String::new();
    let mut i = 0;
    while i < ch.len() {
        let before = i > 0 && is_word(ch[i - 1]);
        if ch[i] == 'k' && matches!(ch.get(i + 1), Some('g') | Some('q')) && !before && !ch.get(i + 2).is_some_and(|c| is_word(*c)) {
            c.push_str("lb");
            i += 2;
            continue;
        }
        if ch[i] == 'к' && ch.get(i + 1) == Some(&'г') {
            c.push_str("lb");
            i += 2;
            continue;
        }
        if ch[i] == 'ك' && ch.get(i + 1) == Some(&'ج') && ch.get(i + 2) == Some(&'م') {
            c.push_str("lb");
            i += 3;
            continue;
        }
        c.push(ch[i]);
        i += 1;
    }
    c
}
