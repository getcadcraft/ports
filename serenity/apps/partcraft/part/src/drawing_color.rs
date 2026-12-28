//! drawing-color.js (0.14 MW.178, 0.17.0): a color of its own for the notes, dimensions, balloons and symbols of a drawing sheet.
//! The reading half: `readColor`, `readColors`, `readLineColors` and the kinds they read.

use crate::jv;
use serde_json::{Map, Value};
use std::collections::HashSet;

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

/// `PALETTE`: `[name, color]`, black being no color at all.
pub const PALETTE: [(&str, Option<&str>); 6] = [
    ("black", None),
    ("red", Some("#c0161c")),
    ("blue", Some("#1447b8")),
    ("green", Some("#17803d")),
    ("orange", Some("#d06000")),
    ("gray", Some("#6b6b6b")),
];
/// The names every JS object has: `KIND_OF[q.kind]` answers a function for them, which is truthy (and names no kind of color).
const OBJECT_NAMES: [&str; 12] = [
    "constructor",
    "hasOwnProperty",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
    "toString",
    "valueOf",
    "__defineGetter__",
    "__defineSetter__",
    "__lookupGetter__",
    "__lookupSetter__",
    "__proto__",
];
/// `KIND_OF[kind]`: `Some(Some(kind of color))`, `Some(None)` for a name every object has (truthy, but no color kind), `None` for nothing.
fn kind_of(kind: Option<&Value>) -> Option<Option<&'static str>> {
    let k = kind.and_then(Value::as_str)?;
    match k {
        "note" | "leader" | "table" => Some(Some("notes")),
        "balloon" => Some(Some("balloons")),
        "revtag" | "sketch" | "datum" | "fcf" | "finish" | "weld" | "edge" => Some(Some("symbols")),
        _ if OBJECT_NAMES.contains(&k) => Some(None),
        _ => None,
    }
}
/// Every thing of a drawing that can have a color, in the JS order: items, notes, dims, ordinates. `f(thing, kind of color)`.
fn colorables_mut(d: &mut Value, f: &mut dyn FnMut(&mut Value, Option<&'static str>)) {
    if !d.is_object() {
        return;
    }
    for (list, fixed) in [("items", false), ("notes", true), ("dims", true), ("ordinates", true)] {
        let Some(a) = d.get_mut(list).and_then(Value::as_array_mut) else { continue };
        for q in a {
            let own = kind_of(q.get("kind"));
            match (list, own) {
                ("items", Some(k)) => f(q, k),
                ("notes", Some(_)) => f(q, Some("symbols")),
                ("dims" | "ordinates", _) if fixed => f(q, Some("dims")),
                _ => {}
            }
        }
    }
}
fn colorables(d: Option<&Value>) -> Vec<(&Value, Option<&'static str>)> {
    let mut out = Vec::new();
    let Some(d) = d.filter(|d| d.is_object()) else { return out };
    for (list, fixed) in [("items", false), ("notes", true), ("dims", true), ("ordinates", true)] {
        for q in jv::arr(d.get(list)) {
            match (list, kind_of(q.get("kind"))) {
                ("items", Some(k)) => out.push((q, k)),
                ("notes", Some(_)) => out.push((q, Some("symbols"))),
                ("dims" | "ordinates", _) if fixed => out.push((q, Some("dims"))),
                _ => {}
            }
        }
    }
    out
}
fn includes(ids: &[Value], id: Option<&Value>) -> bool {
    ids.iter().any(|x| jv::strict_eq(Some(x), id))
}
/// `setLineColor(d, kind, color)`.
pub fn set_line_color(d: &mut Value, kind: &str, color: Option<&Value>) {
    if !LINE_KINDS.contains(&kind) {
        return;
    }
    let mut all = d.get("lineColors").filter(|v| jv::truthy(Some(v))).cloned().unwrap_or_else(|| Value::Object(Map::new()));
    match read_color(color) {
        Some(c) => jv::set(&mut all, kind, Value::String(c)),
        None => jv::del(&mut all, kind),
    }
    if all.as_object().is_some_and(|o| !o.is_empty()) {
        jv::set(d, "lineColors", all);
    } else {
        jv::del(d, "lineColors");
    }
}
/// `colorableIds(d, ids)`.
pub fn colorable_ids(d: Option<&Value>, ids: &[Value]) -> Vec<Value> {
    colorables(d)
        .into_iter()
        .filter(|(q, _)| includes(ids, q.get("id")))
        .map(|(q, _)| q.get("id").cloned().unwrap_or(Value::Null))
        .collect()
}
/// `colorOf(d, id)`: the color of the first thing with that id, or null.
pub fn color_of(d: Option<&Value>, id: Option<&Value>) -> Value {
    colorables(d)
        .into_iter()
        .find(|(q, _)| jv::strict_eq(q.get("id"), id))
        .and_then(|(q, _)| q.get("color").filter(|c| jv::truthy(Some(c))).cloned())
        .unwrap_or(Value::Null)
}
/// `setColor(d, ids, color)`.
pub fn set_color(d: &mut Value, ids: &[Value], color: Option<&Value>) {
    let c = read_color(color);
    colorables_mut(d, &mut |q, _| {
        if includes(ids, q.get("id")) {
            match &c {
                Some(c) => jv::set(q, "color", Value::String(c.clone())),
                None => jv::del(q, "color"),
            }
        }
    });
}
/// `setDefaultColor(d, kind, color)`: what a newly placed thing of that kind starts with.
pub fn set_default_color(d: &mut Value, kind: &str, color: Option<&Value>) {
    let mut all = d.get("colors").filter(|v| jv::truthy(Some(v))).cloned().unwrap_or_else(|| Value::Object(Map::new()));
    match read_color(color) {
        Some(c) => jv::set(&mut all, kind, Value::String(c)),
        None => jv::del(&mut all, kind),
    }
    if all.as_object().is_some_and(|o| !o.is_empty()) {
        jv::set(d, "colors", all);
    } else {
        jv::del(d, "colors");
    }
}
/// How a `Set` of ids tells two ids apart.
pub fn id_key(v: Option<&Value>) -> String {
    match v {
        None => "u".to_string(),
        Some(Value::Number(n)) => format!("n{}", crate::js::num_str(n.as_f64().unwrap_or(f64::NAN))),
        Some(x) => format!("j{x}"),
    }
}
/// `idsNow(d)`: the ids there are now (as keys to give to `start_colors`).
pub fn ids_now(d: Option<&Value>) -> HashSet<String> {
    colorables(d).into_iter().map(|(q, _)| id_key(q.get("id"))).collect()
}
/// `startColors(d, had)`: what is new gets its kind's color.
pub fn start_colors(d: &mut Value, had: &HashSet<String>) {
    let Some(colors) = d.get("colors").filter(|c| jv::truthy(Some(c))).cloned() else { return };
    colorables_mut(d, &mut |q, kind| {
        if had.contains(&id_key(q.get("id"))) || jv::truthy(q.get("color")) {
            return;
        }
        if let Some(c) = kind.and_then(|k| colors.get(k)).filter(|c| jv::truthy(Some(c))) {
            jv::set(q, "color", c.clone());
        }
    });
}
/// `parseInt(s, 16)`.
fn parse_hex(s: &str) -> f64 {
    let t = s.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    let (neg, t) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let t = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")).unwrap_or(t);
    let digits: String = t.chars().take_while(char::is_ascii_hexdigit).collect();
    if digits.is_empty() {
        return f64::NAN;
    }
    let v = digits.chars().fold(0.0, |a, c| a * 16.0 + f64::from(c.to_digit(16).unwrap_or(0)));
    if neg { -v } else { v }
}
/// `rgbUnit(hex)`: '#rrggbb' → [r, g, b] from 0 to 1.
pub fn rgb_unit(hex: &str) -> [f64; 3] {
    [1, 3, 5].map(|i| parse_hex(&String::from_utf16_lossy(&hex.encode_utf16().skip(i).take(2).collect::<Vec<u16>>())) / 255.0)
}
/// `blackSheet(sheet)`: a composed sheet with every line, fill and word black. None where the JS would throw (no strokes, fills or texts).
pub fn black_sheet(sheet: &Value) -> Option<Value> {
    let plain = |q: &Value| -> Value {
        if !jv::truthy(q.get("color")) {
            return q.clone();
        }
        let mut r = q.clone();
        jv::del(&mut r, "color");
        r
    };
    let list = |k: &str| -> Option<Value> { Some(Value::Array(sheet.get(k).and_then(Value::as_array)?.iter().map(plain).collect())) };
    let (strokes, fills, texts) = (list("strokes")?, list("fills")?, list("texts")?);
    let mut out = sheet.clone();
    jv::del(&mut out, "lineColors");
    jv::set(&mut out, "strokes", strokes);
    jv::set(&mut out, "fills", fills);
    jv::set(&mut out, "texts", texts);
    if let Some(s) = sheet.get("statusStamp").filter(|s| jv::truthy(Some(s))) {
        let mut st = s.clone();
        jv::set(&mut st, "color", serde_json::json!({"rgb": [0, 0, 0], "aci": 7, "hex": "#000000"}));
        jv::set(&mut out, "statusStamp", st);
    }
    Some(out)
}
