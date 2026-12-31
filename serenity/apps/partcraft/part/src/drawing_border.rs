//! drawing-border.js (0.15 MW.663): a drawing's own border and title block (`part.drawing.border`), as plain lines and words. A
//! border is a JSON value `{ name, w, h, lines: [[x1, y1, x2, y2, heavy 0|1]], texts: [{ x, y, size, text, anchor, bold?, rot? }] }`
//! in millimeters, y up, from the lower-left corner; words may hold `{title}`, `{date}` ... ([`FIELDS`]). It is drawn on any sheet of
//! the same shape (sides in the same proportion within 2 %), stretched to fit.

use crate::{js, jv};
use serde_json::Value;

/// `MAX_BORDER_SEGS`.
pub const MAX_BORDER_SEGS: usize = 6000;
/// `MAX_BORDER_TEXTS`.
pub const MAX_BORDER_TEXTS: usize = 200;
/// `MAX_BORDER_WORDS`.
pub const MAX_BORDER_WORDS: usize = 200;
/// `ASPECT_TOL`.
pub const ASPECT_TOL: f64 = 0.02;
/// The words in braces a border text may hold; each is filled from the drawing's title block.
pub const FIELDS: [&str; 15] = [
    "title",
    "drawn_by",
    "date",
    "scale",
    "sheet",
    "material",
    "number",
    "revision",
    "company",
    "checked_by",
    "approved_by",
    "size",
    "mass",
    "tolerance",
    "finish",
];

/// `num(v, lo, hi)`: a finite number in range.
fn num(v: Option<&Value>, lo: f64, hi: f64) -> bool {
    v.and_then(Value::as_f64).is_some_and(|x| x.is_finite() && x >= lo && x <= hi)
}
fn at(v: Option<&Value>) -> bool {
    num(v, -20000.0, 20000.0)
}

/// `readBorder(b)`: a clean copy of a border from a file or the browser's store, or None.
pub fn read_border(b: &Value) -> Option<Value> {
    if !b.is_object() || !num(b.get("w"), 50.0, 6000.0) || !num(b.get("h"), 50.0, 6000.0) {
        return None;
    }
    let (ls, ts) = (b.get("lines")?.as_array()?, b.get("texts")?.as_array()?);
    if b.get("lines").is_none() || ls.len() > MAX_BORDER_SEGS || ts.len() > MAX_BORDER_TEXTS {
        return None;
    }
    let mut lines = Vec::new();
    for g in ls {
        let g = g.as_array()?;
        if !(at(g.first()) && at(g.get(1)) && at(g.get(2)) && at(g.get(3))) {
            return None;
        }
        let heavy = jv::truthy(g.get(4));
        lines.push(Value::Array(vec![
            g.first()?.clone(),
            g.get(1)?.clone(),
            g.get(2)?.clone(),
            g.get(3)?.clone(),
            jv::num(if heavy { 1.0 } else { 0.0 }),
        ]));
    }
    let mut texts = Vec::new();
    for q in ts {
        if !jv::truthy(Some(q)) || !at(q.get("x")) || !at(q.get("y")) || !num(q.get("size"), 0.1, 500.0) {
            return None;
        }
        let Some(raw) = q.get("text").and_then(Value::as_str) else { return None };
        let swapped: String = raw.chars().map(|c| if c <= '\u{1f}' || ('\u{7f}'..='\u{9f}').contains(&c) { ' ' } else { c }).collect();
        let text = js::slice16(&swapped, MAX_BORDER_WORDS);
        if js::trim(&text).is_empty() {
            continue;
        }
        let anchor = match q.get("anchor").and_then(Value::as_str) {
            Some(a @ ("middle" | "end")) => a,
            _ => "start",
        };
        let mut o = jv::obj(vec![
            ("x", q.get("x")?.clone()),
            ("y", q.get("y")?.clone()),
            ("size", q.get("size")?.clone()),
            ("text", Value::String(text)),
            ("anchor", Value::String(anchor.into())),
        ]);
        if jv::truthy(q.get("bold")) {
            jv::set(&mut o, "bold", Value::Bool(true));
        }
        if num(q.get("rot"), -360.0, 360.0) && jv::truthy(q.get("rot")) {
            jv::set(&mut o, "rot", q.get("rot")?.clone());
        }
        texts.push(o);
    }
    if lines.is_empty() && texts.is_empty() {
        return None;
    }
    let name = js::slice16(&js::strip_ctrl_c1(&js::str_of(b.get("name"))), 80);
    Some(jv::obj(vec![
        ("name", Value::String(name)),
        ("w", b.get("w")?.clone()),
        ("h", b.get("h")?.clone()),
        ("lines", Value::Array(lines)),
        ("texts", Value::Array(texts)),
    ]))
}

/// `sameShape(w, h, W, H)`: do a W × H sheet and a w × h one have the same shape (within 2 %)?
pub fn same_shape(w: f64, h: f64, big_w: f64, big_h: f64) -> bool {
    ((w / h) / (big_w / big_h) - 1.0).abs() <= ASPECT_TOL
}

/// The match of `\{([a-z_]+|(?:prop|param):[^{}]*)\}` that starts at byte `i` of `s`: (the name, the length).
fn field_at(s: &str, i: usize) -> Option<(&str, usize)> {
    let rest = s.get(i..)?.strip_prefix('{')?;
    let n = rest.bytes().take_while(|c| c.is_ascii_lowercase() || *c == b'_').count();
    if n > 0 && rest.as_bytes().get(n) == Some(&b'}') {
        return Some((rest.get(..n)?, n.checked_add(2)?));
    }
    let tail = ["prop:", "param:"].iter().find_map(|p| rest.strip_prefix(p).map(|t| (p.len(), t)))?;
    let m = tail.1.bytes().take_while(|c| *c != b'{' && *c != b'}').count();
    if tail.1.as_bytes().get(m) != Some(&b'}') {
        return None;
    }
    let name_len = tail.0.checked_add(m)?;
    Some((rest.get(..name_len)?, name_len.checked_add(2)?))
}

/// `fillFields(text, values, lookup)`: the words with each `{field}` that is in `values` filled in, then `{prop:Name}` and
/// `{param:name}` through `lookup` (MW.1021); other braces stay as written.
pub fn fill_fields(text: &str, values: &Value, lookup: Option<&dyn Fn(&str) -> Option<String>>) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut i, mut last) = (0usize, 0usize);
    while i < text.len() {
        if !text.is_char_boundary(i) {
            i = i.saturating_add(1);
            continue;
        }
        if let Some((k, n)) = field_at(text, i) {
            out.push_str(text.get(last..i).unwrap_or(""));
            let m = text.get(i..i.saturating_add(n)).unwrap_or("");
            match values.as_object().and_then(|o| o.get(k)) {
                Some(v) => out.push_str(&js::str_of(Some(v))),
                None => out.push_str(&lookup.and_then(|f| f(k)).unwrap_or_else(|| m.to_string())),
            }
            i = i.saturating_add(n);
            last = i;
        } else {
            i = i.saturating_add(1);
        }
    }
    out.push_str(text.get(last..).unwrap_or(""));
    out
}

/// `placeBorder(border, W, H, values, lookup)` → `{ thin, heavy, texts }`, or None when the sheet's shape is another.
pub fn place_border(
    border: &Value,
    big_w: f64,
    big_h: f64,
    values: &Value,
    lookup: Option<&dyn Fn(&str) -> Option<String>>,
) -> Option<Value> {
    if !border.is_object() || !same_shape(jv::n(border, "w"), jv::n(border, "h"), big_w, big_h) {
        return None;
    }
    let (kx, ky) = (big_w / jv::n(border, "w"), big_h / jv::n(border, "h"));
    let k = js::min(kx, ky);
    let (mut thin, mut heavy) = (Vec::new(), Vec::new());
    for g in jv::arr(border.get("lines")) {
        let c = |i: usize, f: f64| jv::num(jv::as_num(g.get(i)).unwrap_or(f64::NAN) * f);
        let row = Value::Array(vec![c(0, kx), c(1, ky), c(2, kx), c(3, ky)]);
        if jv::truthy(g.get(4)) { heavy.push(row) } else { thin.push(row) }
    }
    let mut texts = Vec::new();
    for q in jv::arr(border.get("texts")) {
        let text = fill_fields(&js::str_of(q.get("text")), values, lookup);
        if js::trim(&text).is_empty() {
            continue;
        }
        let mut o = jv::obj(vec![
            ("x", jv::num(jv::n(q, "x") * kx)),
            ("y", jv::num(jv::n(q, "y") * ky)),
            ("size", jv::num(jv::n(q, "size") * k)),
            ("text", Value::String(text)),
            ("anchor", q.get("anchor").cloned().unwrap_or(Value::Null)),
        ]);
        if jv::truthy(q.get("bold")) {
            jv::set(&mut o, "bold", Value::Bool(true));
        }
        if jv::truthy(q.get("rot")) {
            jv::set(&mut o, "rot", q.get("rot").cloned().unwrap_or(Value::Null));
        }
        texts.push(o);
    }
    Some(jv::obj(vec![("thin", Value::Array(thin)), ("heavy", Value::Array(heavy)), ("texts", Value::Array(texts))]))
}
