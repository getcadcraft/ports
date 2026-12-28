//! drawing-color.js (0.14 MW.178, 0.17.0): a color of its own for the notes, dimensions, balloons and symbols of a drawing sheet.
//! The reading half: `readColor`, `readColors`, `readLineColors` and the kinds they read.

use crate::jv;
use serde_json::{Map, Value};

/// `COLOR_KINDS`.
pub const COLOR_KINDS: [&str; 4] = ["notes", "dims", "balloons", "symbols"];
/// `LINE_KINDS`: the kinds of model line a drawing can give a color of their own.
pub const LINE_KINDS: [&str; 5] = ["visible", "hidden", "center", "section", "tangent"];

/// `readColor(v)`: '#rrggbb' in lower case, or none for black and for anything that is not a color.
pub fn read_color(v: Option<&Value>) -> Option<String> {
    let s = v.and_then(Value::as_str)?;
    let b = s.as_bytes();
    if b.len() != 7 || b[0] != b'#' || !b[1..].iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let c = s.to_ascii_lowercase();
    if c == "#000000" { None } else { Some(c) }
}
fn read_set(raw: Option<&Value>, kinds: &[&str]) -> Option<Value> {
    let mut out = Map::new();
    for k in kinds {
        if let Some(c) = read_color(raw.and_then(|r| r.get(*k))) {
            out.insert((*k).into(), Value::String(c));
        }
    }
    if out.is_empty() { None } else { Some(Value::Object(out)) }
}
/// `readColors(raw)`.
pub fn read_colors(raw: Option<&Value>) -> Option<Value> {
    read_set(raw.filter(|r| jv::truthy(Some(r))), &COLOR_KINDS)
}
/// `readLineColors(raw)`.
pub fn read_line_colors(raw: Option<&Value>) -> Option<Value> {
    read_set(raw.filter(|r| jv::truthy(Some(r))), &LINE_KINDS)
}
