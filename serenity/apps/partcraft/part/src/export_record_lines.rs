//! export-record-lines.js (0.17.0): the checked shape of a part's export record (MW.1434): the lines of the files this part exported
//! and the designs kept with them. `Date.parse` is [`crate::illustrate_manual::parse_date`], which reads the ISO 8601 forms a record is
//! written in; text V8 would also read as a date ("Jan 1, 2020") is not read here.

use crate::illustrate_manual::parse_date;
use crate::{js, jv};
use serde_json::Value;

pub const RECORD_KINDS: [&str; 5] = ["stl", "3mf", "obj", "glb", "step"];
pub const MAX_LINES: usize = 200;
/// A larger design is not kept: each one is a whole copy of the part inside its own file.
pub const MAX_DESIGN_BYTES: f64 = 2_000_000.0;
/// All kept designs together: past this a part file is slow to save, to open and to autosave. The oldest go first.
pub const MAX_DESIGNS_BYTES: f64 = 20_000_000.0;
const WHY: [&str; 2] = ["large", "dropped"];

/// `HEX.test(s)`: 64 lower-case hex digits.
pub fn is_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn safe_int(v: Option<&Value>) -> Option<f64> {
    jv::as_num(v).filter(|n| n.is_finite() && n.fract() == 0.0 && js::abs(*n) <= 9_007_199_254_740_991.0)
}
fn good_at(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str).filter(|s| js::len16(s) <= 40 && parse_date(s).is_some_and(|d| !d.is_nan()))
}

/// `cleanLine(v)`: one line of the record, or None.
pub fn clean_line(v: Option<&Value>) -> Option<Value> {
    let v = v.filter(|v| v.is_object())?;
    let kind = v.get("kind").and_then(Value::as_str).filter(|k| RECORD_KINDS.contains(k))?;
    let name = v
        .get("name")
        .and_then(Value::as_str)
        .map_or(String::new(), |n| js::slice16(&n.chars().map(|c| if c <= '\u{1f}' { ' ' } else { c }).collect::<String>(), 200));
    let at = good_at(v.get("at")).unwrap_or("");
    if name.is_empty() || at.is_empty() {
        return None;
    }
    let hex = |k: &str| v.get(k).and_then(Value::as_str).filter(|s| is_hex(s)).unwrap_or("").to_string();
    Some(jv::obj(vec![
        ("name", Value::String(name)),
        ("kind", Value::String(kind.into())),
        ("bytes", safe_int(v.get("bytes")).filter(|b| *b >= 0.0).map_or(jv::unum(0), jv::num)),
        ("sha256", Value::String(hex("sha256"))),
        ("partPrint", Value::String(hex("partPrint"))),
        ("at", Value::String(at.into())),
    ]))
}

/// `cleanRecord(v)`: the lines of a record, the newest 200 at most, in order.
pub fn clean_record(v: Option<&Value>) -> Vec<Value> {
    let Some(a) = v.and_then(Value::as_array) else { return Vec::new() };
    let mut out: Vec<Value> = Vec::new();
    for x in a.iter().rev() {
        if out.len() >= MAX_LINES {
            break;
        }
        if let Some(l) = clean_line(Some(x)) {
            out.push(l);
        }
    }
    out.reverse();
    out
}

/// `trimDesigns(map)`: drops the text of the oldest designs until the total fits; their entries stay and say so. Changes `map`.
pub fn trim_designs(map: &mut Value) {
    let Some(o) = map.as_object() else { return };
    let when = |k: &String| o.get(k).and_then(|e| e.get("at")).and_then(Value::as_str).and_then(parse_date).unwrap_or(f64::NAN);
    let mut held: Vec<String> = o.iter().filter(|(_, e)| jv::truthy(e.get("text"))).map(|(k, _)| k.clone()).collect();
    held.sort_by(|a, b| (when(a) - when(b)).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    let bytes = |k: &String| o.get(k).and_then(|e| jv::as_num(e.get("bytes"))).unwrap_or(f64::NAN);
    let mut total = held.iter().fold(0.0, |n, k| n + bytes(k));
    let mut drops: Vec<(String, Value)> = Vec::new();
    for k in &held {
        if total <= MAX_DESIGNS_BYTES {
            break;
        }
        total -= bytes(k);
        let e = o.get(k);
        let mut d = jv::obj(vec![]);
        for f in ["bytes", "at"] {
            if let Some(v) = e.and_then(|e| e.get(f)) {
                jv::set(&mut d, f, v.clone());
            }
        }
        jv::set(&mut d, "too", Value::String("dropped".into()));
        drops.push((k.clone(), d));
    }
    for (k, d) in drops {
        jv::set(map, &k, d);
    }
}

/// `cleanDesigns(v, record)`: `exportDesigns` as a part file may hold it, checked and bounded: only designs a line of `record` names.
pub fn clean_designs(v: Option<&Value>, record: Option<&Value>) -> Value {
    let mut out = jv::obj(vec![]);
    let Some(src) = v.and_then(Value::as_object) else { return out };
    for l in clean_record(record) {
        let k = jv::s(&l, "partPrint");
        let e = if k.is_empty() { None } else { src.get(k) };
        if !jv::truthy(out.get(k)) {
            let Some(e) = e.filter(|e| jv::truthy(Some(e)) && (e.is_object() || e.is_array())) else { continue };
            let at = good_at(e.get("at")).unwrap_or_else(|| jv::s(&l, "at")).to_string();
            let bytes = safe_int(e.get("bytes")).filter(|b| *b >= 0.0).unwrap_or(0.0);
            let text = e.get("text").and_then(Value::as_str).filter(|t| !t.is_empty());
            if let Some(text) = text {
                let n = js::f(js::len16(text));
                let size = js::max(bytes, n);
                let entry = if n > MAX_DESIGN_BYTES {
                    jv::obj(vec![("bytes", jv::num(size)), ("at", Value::String(at)), ("too", Value::String("large".into()))])
                } else {
                    jv::obj(vec![("text", Value::String(text.into())), ("bytes", jv::num(size)), ("at", Value::String(at))])
                };
                jv::set(&mut out, k, entry);
            } else if let Some(too) = e.get("too").and_then(Value::as_str).filter(|t| WHY.contains(t)) {
                jv::set(
                    &mut out,
                    k,
                    jv::obj(vec![("bytes", jv::num(bytes)), ("at", Value::String(at)), ("too", Value::String(too.into()))]),
                );
            }
        }
    }
    trim_designs(&mut out);
    out
}
