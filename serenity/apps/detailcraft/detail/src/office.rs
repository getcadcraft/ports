//! office.js — the office's name and address on a corner title block, from the fields of the office standard. No DOM: the settings inputs are
//! named by [`OFFICE_BOXES`], [`office_fill`] says what goes into them and [`office_box`] draws through the caller's `P` (polyline) and `T` (text).

use crate::js::{slice16, to_js_string, trim};
use crate::sideblock::{safe_width, wrap_text};
use serde_json::Value;
use std::collections::HashMap;

/// How much of a corner title block's width that box takes.
pub const OFFICE_BOX: f64 = 48.0;
/// The inputs of settings.inc: the input's name, the field's key, its label's string and the label's `n` when it has one.
pub const OFFICE_BOXES: [(&str, &str, &str, Option<f64>); 5] = [
    ("dcOfficeFirm", "firm", "set.office.name", None),
    ("dcOfficeAddress1", "address1", "set.office.address-line", Some(1.0)),
    ("dcOfficeAddress2", "address2", "set.office.address-line", Some(2.0)),
    ("dcOfficeAddress3", "address3", "set.office.address-line", Some(3.0)),
    ("dcOfficeDrawn", "drawn", "set.office.drawn", None),
];
const ADDRESS: [&str; 3] = ["address1", "address2", "address3"];

/// One field of the office standard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Field {
    pub key: String,
    pub label: String,
    pub value: String,
}
/// `{ name, address: [lines], drawnBy }`: what a title block prints ('' and [] where nothing is set).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Office {
    pub name: String,
    pub address: Vec<String>,
    pub drawn_by: String,
}

/// `/^[a-z][a-z0-9_]{0,31}$/`: a field's key in cc-office-standard.
fn key_ok(k: &str) -> bool {
    let mut it = k.chars();
    it.next().is_some_and(|c| c.is_ascii_lowercase())
        && k.chars().count() <= 32
        && it.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}
fn is_space(c: char) -> bool {
    cc_cad::js::is_ws(c)
}
/// `text(v, n)`: control and direction marks become spaces, as the office standard reads a value; runs of spaces become one, at most n UTF-16 units.
fn text(v: Option<&Value>, n: usize) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(v) => to_js_string(v),
    };
    let s: String = s
        .chars()
        .map(|c| if matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') { ' ' } else { c })
        .collect();
    let mut out = String::new();
    let mut gap = false;
    for c in s.chars() {
        if is_space(c) {
            gap = true;
        } else {
            if gap {
                out.push(' ');
                gap = false;
            }
            out.push(c);
        }
    }
    // a leading run of spaces was collapsed to one: trim takes it
    slice16(trim(&out), n)
}
fn falsy_text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::String(s)) if s.is_empty() => String::new(),
        Some(Value::Number(x)) if x.as_f64().is_some_and(|f| f == 0.0 || f.is_nan()) => String::new(),
        Some(v) => to_js_string(v),
    }
}

/// `cleanFields(raw)`: the fields of an untrusted list: a valid and new key, a value, at most 24.
pub fn clean_fields(raw: &Value) -> Vec<Field> {
    let mut out: Vec<Field> = Vec::new();
    for f in raw.as_array().map_or(&[][..], Vec::as_slice) {
        let key = falsy_text(f.get("key"));
        let value = text(f.get("value"), 200);
        if !key_ok(&key) || out.iter().any(|g| g.key == key) || value.is_empty() || out.len() >= 24 {
            continue;
        }
        let label = text(f.get("label"), 60);
        out.push(Field { label: if label.is_empty() { key.clone() } else { label }, key, value });
    }
    out
}
fn to_value(list: &[Field]) -> Value {
    Value::Array(list.iter().map(|f| serde_json::json!({ "key": f.key, "label": f.label, "value": f.value })).collect())
}

/// `withField(fields, key, label, value)`: the fields with that one set, or left out when the value is empty.
pub fn with_field(fields: &Value, key: &str, label: &str, value: &Value) -> Vec<Field> {
    let mut list = to_value(&clean_fields(fields)).as_array().cloned().unwrap_or_default();
    let field = serde_json::json!({ "key": key, "label": label, "value": value });
    match list.iter().position(|f| f["key"] == key) {
        None => list.push(field),
        Some(at) => list[at] = field,
    }
    clean_fields(&Value::Array(list))
}

/// `officeWords(fields)`.
pub fn office_words(fields: &Value) -> Office {
    let v: HashMap<String, String> = clean_fields(fields).into_iter().map(|f| (f.key, f.value)).collect();
    let get = |k: &str| v.get(k).cloned().unwrap_or_default();
    Office { name: get("firm"), address: ADDRESS.iter().map(|k| get(k)).filter(|s| !s.is_empty()).collect(), drawn_by: get("drawn") }
}

/// `officeTyped(fields, box, value, t)`: the fields after one of the settings boxes was typed in; None for a box that is not one of [`OFFICE_BOXES`]
/// (the JS fails on it).
pub fn office_typed(fields: &Value, box_name: &str, value: &Value, t: &dyn Fn(&str, Option<f64>) -> String) -> Option<Vec<Field>> {
    let (_, key, label, n) = OFFICE_BOXES.iter().find(|b| b.0 == box_name)?;
    Some(with_field(fields, key, &t(label, *n), value))
}

/// `officeFill(fields, q, active)`: the text for each settings box (by its name) that is there (`present`) and is not the one being typed in.
pub fn office_fill(fields: &[Field], present: &dyn Fn(&str) -> bool, active: Option<&str>) -> Vec<(&'static str, String)> {
    OFFICE_BOXES
        .iter()
        .filter(|(name, ..)| present(name) && Some(*name) != active)
        .map(|(name, key, ..)| (*name, fields.iter().find(|f| f.key == *key).map(|f| f.value.clone()).unwrap_or_default()))
        .collect()
}

/// `officeBox({ P, T }, [x0, y0, x1, y1], office)`: the name and address, in a box at the right end of a corner title block. `p(points, width)` and
/// `t(text, x, y, height, bold)` draw.
pub fn office_box(p: &mut dyn FnMut(&[[f64; 2]], f64), t: &mut dyn FnMut(&str, f64, f64, f64, bool), b: [f64; 4], office: &Office) {
    let [x0, y0, x1, y1] = b;
    p(&[[x0, y0], [x0, y1]], 0.18);
    let mut paras: Vec<(&str, f64, bool)> = vec![(office.name.as_str(), 2.8, true)];
    paras.extend(office.address.iter().map(|s| (s.as_str(), 1.9, false)));
    let wrap = |k: f64| -> Vec<(String, f64, bool)> {
        paras
            .iter()
            .flat_map(|(s, h, bold)| {
                wrap_text(s, h * k, (x1 - x0 - 3.0) / if *bold { 1.1 } else { 1.0 }, *bold, &safe_width)
                    .into_iter()
                    .map(|line| (line, h * k, *bold))
                    .collect::<Vec<_>>()
            })
            .collect()
    };
    let tall = |lines: &[(String, f64, bool)]| lines.iter().fold(0.0, |sum, (_, h, _)| sum + h * 1.45);
    let mut k = 1.0;
    let mut lines = wrap(k);
    while k > 0.5 && tall(&lines) > y1 - y0 - 1.0 {
        k -= 0.05; // long words for a small box: all of it, written smaller
        lines = wrap(k);
    }
    let mut y = y1 - 0.5;
    for (s, h, bold) in &lines {
        y -= h * 1.45;
        if y < y0 - 0.1 {
            break; // never out of its box
        }
        t(s, x0 + 1.5, y + h * 0.35, *h, *bold);
    }
}
