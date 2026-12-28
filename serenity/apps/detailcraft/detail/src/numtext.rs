//! numtext.js (0.6 DF.3): what a person types into a number box of DetailCraft's panels — a number, a fraction
//! (1/2, 6-1/2, 6 1/2) or arithmetic over them (2*450, 4500/3, (1200-2*25)/2) through the shared lencalc evaluator.

#![allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)]

use cc_cad::lencalc::{Atom, calc};
use serde_json::{Value, json};

/// One number as typed: 12, 12.5, 1/2, 6-1/2, 6 1/2 -> its value, else None.
pub fn one(s: &str) -> Option<f64> {
    let t = crate::js::trim(s);
    if let Some(v) = num_plain(t) {
        return Some(v);
    }
    let digits = |x: &str| !x.is_empty() && x.bytes().all(|c| c.is_ascii_digit());
    let (a, den) = t.split_once('/')?;
    if !digits(den) {
        return None;
    }
    let d = crate::js::str_to_number(den);
    if d <= 0.0 {
        return None;
    }
    // /^(\d+)[- ](\d+)\/(\d+)$/ then /^(\d+)\/(\d+)$/
    if let Some(p) = a.find(['-', ' '])
        && digits(&a[..p])
        && digits(&a[p + 1..])
    {
        return Some(crate::js::str_to_number(&a[..p]) + crate::js::str_to_number(&a[p + 1..]) / d);
    }
    digits(a).then(|| crate::js::str_to_number(a) / d)
}
/// `/^(?:\d+(?:\.\d*)?|\.\d+)(?:e[-+]?\d+)?$/i` then `+t`.
fn num_plain(t: &str) -> Option<f64> {
    if t.is_empty() {
        return None;
    }
    let b = t.as_bytes();
    let mut i = 0usize;
    let mut digits_before = 0usize;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
        digits_before += 1;
    }
    let mut digits_after = 0usize;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
            digits_after += 1;
        }
    }
    if digits_before == 0 && digits_after == 0 {
        return None;
    }
    if digits_before == 0 && digits_after > 0 {
        // .5 form: an integer part is needed for Rust's parser
        // handled by normalizing below
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            i += 1;
        }
        let e0 = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == e0 {
            return None;
        }
    }
    if i != b.len() {
        return None;
    }
    let (mant, exp) = match t.find(['e', 'E']) {
        Some(p) => (&t[..p], &t[p..]),
        None => (t, ""),
    };
    let mut m = mant.to_string();
    if m.starts_with('.') {
        m.insert(0, '0');
    }
    if m.ends_with('.') {
        m.push('0');
    }
    let full = format!("{m}{exp}");
    full.parse::<f64>().ok()
}

/// The JS `\s` set.
fn is_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}
/// Every end of a greedy `\s*` from `i`, longest first.
fn ws(s: &[char], i: usize) -> Vec<usize> {
    let mut j = i;
    while s.get(j).is_some_and(|c| is_space(*c)) {
        j += 1;
    }
    (i..=j).rev().collect()
}
fn digits_from(s: &[char], i: usize) -> usize {
    let mut j = i;
    while s.get(j).is_some_and(char::is_ascii_digit) {
        j += 1;
    }
    j
}
/// The ends `NF` can match to from `i`, in the order the regex tries them:
/// `(?:\d+(?:\.\d*)?|\.\d+)|\d+[- ]\d+\/\d+|\d+\/\d+`.
fn nf(s: &[char], i: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let d = digits_from(s, i);
    for e in (i + 1..=d).rev() {
        if s.get(e) == Some(&'.') {
            let f = digits_from(s, e + 1);
            out.extend((e + 1..=f).rev());
        }
        out.push(e);
    }
    if s.get(i) == Some(&'.') {
        let f = digits_from(s, i + 1);
        out.extend((i + 2..=f).rev());
    }
    if d > i && matches!(s.get(d), Some('-' | ' ')) {
        let e = digits_from(s, d + 1);
        if e > d + 1 && s.get(e) == Some(&'/') {
            let f = digits_from(s, e + 1);
            out.extend((e + 2..=f).rev());
        }
    }
    if d > i && s.get(d) == Some(&'/') {
        let f = digits_from(s, d + 1);
        out.extend((d + 2..=f).rev());
    }
    out
}
fn text(s: &[char], a: usize, b: usize) -> String {
    s[a..b].iter().collect()
}
fn lower_is(s: &[char], i: usize, word: &str) -> bool {
    word.chars().enumerate().all(|(k, w)| s.get(i + k).is_some_and(|c| c.to_ascii_lowercase() == w))
}
/// The metric pattern `^(NF)\s*(mm|cm|m)$` (any case): the number and the unit.
fn metric(s: &[char]) -> Option<(String, &'static str)> {
    for e in nf(s, 0) {
        for w in ws(s, e) {
            for u in ["mm", "cm", "m"] {
                if lower_is(s, w, u) && w + u.len() == s.len() {
                    return Some((text(s, 0, e), u));
                }
            }
        }
    }
    None
}
/// What the imperial pattern found: the feet, the inches and whether a unit followed the inches.
struct Imperial {
    feet: Option<String>,
    inches: Option<String>,
    unit: bool,
}
/// The imperial pattern `^(?:(NF)\s*')?\s*-?\s*(?:(NF)\s*("|''|in\.?|inch|inches)?)?$` (any case).
fn imperial(s: &[char]) -> Option<Imperial> {
    let mut starts: Vec<(usize, Option<String>)> = Vec::new();
    for e in nf(s, 0) {
        for w in ws(s, e) {
            if s.get(w) == Some(&'\'') {
                starts.push((w + 1, Some(text(s, 0, e))));
            }
        }
    }
    starts.push((0, None));
    for (p, feet) in starts {
        for a in ws(s, p) {
            let dash: Vec<usize> = if s.get(a) == Some(&'-') { vec![a + 1, a] } else { vec![a] };
            for b in dash {
                for c in ws(s, b) {
                    // the optional inches group, greedy, then the end
                    for e in nf(s, c) {
                        for w in ws(s, e) {
                            let units: [(&str, bool); 5] =
                                [("\"", false), ("''", false), ("in.", true), ("inch", false), ("inches", false)];
                            for (u, dot) in units {
                                let m = if dot {
                                    // `in\.?`: with the dot, then without
                                    let mut r = Vec::new();
                                    if lower_is(s, w, "in") {
                                        if s.get(w + 2) == Some(&'.') {
                                            r.push(w + 3);
                                        }
                                        r.push(w + 2);
                                    }
                                    r
                                } else if (u == "\"" && s.get(w) == Some(&'"')) || lower_is(s, w, u) {
                                    vec![w + u.chars().count()]
                                } else {
                                    vec![]
                                };
                                for end in m {
                                    if end == s.len() {
                                        return Some(Imperial { feet, inches: Some(text(s, c, e)), unit: true });
                                    }
                                }
                            }
                            if w == s.len() {
                                return Some(Imperial { feet, inches: Some(text(s, c, e)), unit: false });
                            }
                        }
                    }
                    if c == s.len() {
                        return Some(Imperial { feet, inches: None, unit: false });
                    }
                }
            }
        }
    }
    None
}
fn r6(v: f64) -> f64 {
    crate::js::round(v * 1e6) / 1e6
}
/// `lengthMm(s)`: one length with its unit, in millimeters (12'-6 1/2", 12'6, 3/4", 6 in, 3 ft 6 in, 2', 450mm, 45 cm, 1.2 m), else None. A
/// number with no unit is not a length by itself.
pub fn length_mm(s: &str) -> Option<f64> {
    let t: Vec<char> = crate::js::trim(&plain_marks(s)).chars().collect();
    if let Some((n, u)) = metric(&t) {
        let v = one(&n)?;
        return Some(r6(v * match u {
            "mm" => 1.0,
            "cm" => 10.0,
            _ => 1000.0,
        }));
    }
    let m = imperial(&t)?;
    if m.feet.is_none() && !m.unit {
        return None;
    }
    let ft = match &m.feet {
        Some(f) => one(f)?,
        None => 0.0,
    };
    let inch = match &m.inches {
        Some(i) => one(i)?,
        None => 0.0,
    };
    Some(r6((ft * 12.0 + inch) * 25.4))
}
/// `plainMarks(s)`: every way a foot or an inch mark is typed or pasted (curved quotes, primes, ft, feet) as the plain ' and " that
/// lencalc knows, so that 12'-6" and 12ft-6in are lengths and not subtractions. The text keeps its length.
pub fn plain_marks(s: &str) -> String {
    let quoted: Vec<char> = s
        .chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' | '\u{201b}' | '\u{2032}' | '\u{b4}' | '\u{2b9}' | '\u{2bc}' => '\'',
            '\u{201c}' | '\u{201d}' | '\u{201f}' | '\u{2033}' | '\u{2ba}' => '"',
            c => c,
        })
        .collect();
    let mut out = String::new();
    let mut i = 0;
    while i < quoted.len() {
        let c = quoted[i];
        if c.is_ascii_digit() {
            // (\d)(\s*(?:feet|foot|ft\.?))(?![a-z])
            let st = ws(&quoted, i + 1)[0];
            let mut hit: Option<usize> = None;
            for w in ["feet", "foot"] {
                if lower_is(&quoted, st, w) && !quoted.get(st + 4).is_some_and(char::is_ascii_alphabetic) {
                    hit = Some(st + 4);
                    break;
                }
            }
            if hit.is_none() && lower_is(&quoted, st, "ft") {
                if quoted.get(st + 2) == Some(&'.') && !quoted.get(st + 3).is_some_and(char::is_ascii_alphabetic) {
                    hit = Some(st + 3);
                } else if !quoted.get(st + 2).is_some_and(char::is_ascii_alphabetic) {
                    hit = Some(st + 2);
                }
            }
            if let Some(e) = hit {
                out.push(c);
                for _ in 0..(e - i - 2) {
                    out.push(' ');
                }
                out.push('\'');
                i = e;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}
fn atom(x: &str) -> Option<Atom> {
    if let Some(v) = one(x) {
        return Some(Atom { value: v, unit: false });
    }
    length_mm(x).map(|v| Atom { value: v, unit: true })
}
/// `readNum(raw)`: a number box's text -> `{ ok: true, value }` or the lencalc error with the text as it was typed.
pub fn read_num(raw: &str) -> Value {
    let s = crate::js::trim(raw);
    let r = calc(&plain_marks(s), &atom, None);
    if r.get("ok").and_then(Value::as_bool) == Some(true) {
        return json!({ "ok": true, "value": r.get("value").cloned().unwrap_or(Value::Null) });
    }
    let mut r = r;
    let chars: Vec<char> = s.chars().collect();
    let pos = r.get("pos").and_then(Value::as_f64).unwrap_or(0.0);
    let n = r.get("text").and_then(Value::as_str).map_or(0, |t| t.chars().count());
    let start = crate::js::min(crate::js::max(pos, 0.0), chars.len() as f64) as usize;
    let end = (start + n).min(chars.len());
    if let Some(m) = r.as_object_mut() {
        m.insert("text".into(), json!(chars[start..end].iter().collect::<String>()));
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numtext_oracle() {
        // oracle: node on app/numtext.js readNum
        let ok = |src: &str, want: f64| {
            let r = read_num(src);
            assert_eq!(r["ok"], json!(true), "{src}: {r}");
            let v = r["value"].as_f64().unwrap_or(f64::NAN);
            assert!((v - want).abs() <= 1e-12 * (1.0 + want.abs()), "{src}: {v} vs {want}");
        };
        ok("12", 12.0);
        ok("12.5", 12.5);
        ok("1/2", 0.5);
        ok("6-1/2", 6.5);
        ok("6 1/2", 6.5);
        ok("2*450", 900.0);
        ok("4500/3", 1500.0);
        ok("(1200-2*25)/2", 575.0);
        ok(".5", 0.5);
        ok("12.", 12.0);
        assert_eq!(read_num("4+"), json!({ "ok": false, "code": "end", "pos": 2, "text": "" }));
        assert_eq!(read_num("4 2"), json!({ "ok": false, "code": "length", "pos": 0, "text": "4 2" }));
        assert_eq!(read_num("2/0"), json!({ "ok": false, "code": "divide", "pos": 1, "text": "" }));
        assert_eq!(one("12"), Some(12.0));
        assert_eq!(one("1/2"), Some(0.5));
        assert_eq!(one("6-1/2"), Some(6.5));
        assert_eq!(one("6 1/2"), Some(6.5));
        assert_eq!(one("1/0"), None);
        assert_eq!(one("x"), None);
    }
}
