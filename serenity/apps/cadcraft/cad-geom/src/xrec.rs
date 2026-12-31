//! xrec.js `cleanXrec` (CadCraft 0.17.0): the extended records another program or an add-on keeps on an object, checked and copied.
//!
//! `xrec` = `[{ name, cloning, hard, data: [[group code, value], …] }, …]`. Supported: records that hold text, numbers, points and binary
//! chunks. Not supported (the whole list is refused): a record that refers to other objects (a handle or object id means nothing in another
//! file), the records AutoCAD makes for itself (names starting ACAD, ACDB, ADSK, AEC_ or `*`), values of the wrong kind for their group code.
//! The clipboard's check of an object's `xrec` field is this one.

use serde_json::{Map, Value};

/// `XREC_LIMITS`.
pub const MAX_RECORDS: usize = 64;
pub const MAX_ITEMS: usize = 8192;
pub const MAX_NAME: usize = 255;
pub const MAX_TEXT: usize = 65_536;
pub const MAX_CHUNK: usize = 255;

/// `RESERVED`: `/^(acad|acdb|adsk|aec_|\*)/i`.
fn reserved(name: &str) -> bool {
    let low = name.to_lowercase();
    ["acad", "acdb", "adsk", "aec_", "*"].iter().any(|p| low.starts_with(p))
}

fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// `Number.isInteger(v)` of a JSON value: the number, when it is a whole one.
fn integer(v: &Value) -> Option<f64> {
    let n = v.as_f64()?;
    (n.is_finite() && n.fract() == 0.0).then_some(n)
}

/// `isRef(c)`: group codes that hold a handle or an object id.
fn is_ref(c: f64) -> bool {
    let r = |a: f64, b: f64| c >= a && c <= b;
    c == 5.0 || c == 105.0 || r(320.0, 369.0) || r(390.0, 399.0) || c == 480.0 || c == 481.0 || c == 1005.0
}

#[derive(PartialEq)]
enum Kind {
    Str,
    Pt,
    Num,
    Int,
    Bin,
}

/// `kind(c)`: the kind of value a group code holds, or None.
fn kind(c: &Value) -> Option<Kind> {
    let c = integer(c)?;
    let r = |a: f64, b: f64| c >= a && c <= b;
    if !(0.0..=1071.0).contains(&c) || is_ref(c) {
        return None;
    }
    if r(0.0, 9.0)
        || r(100.0, 102.0)
        || r(300.0, 309.0)
        || r(410.0, 419.0)
        || r(430.0, 439.0)
        || r(470.0, 479.0)
        || c == 999.0
        || r(1000.0, 1009.0)
    {
        Some(Kind::Str)
    } else if r(10.0, 39.0) || r(110.0, 139.0) || r(210.0, 239.0) || r(1010.0, 1039.0) {
        Some(Kind::Pt)
    } else if r(40.0, 59.0) || r(140.0, 149.0) || r(460.0, 469.0) || r(1040.0, 1059.0) {
        Some(Kind::Num)
    } else if r(60.0, 99.0)
        || r(160.0, 179.0)
        || r(270.0, 299.0)
        || r(370.0, 389.0)
        || r(400.0, 409.0)
        || r(420.0, 429.0)
        || r(440.0, 459.0)
        || r(1060.0, 1071.0)
    {
        Some(Kind::Int)
    } else if r(310.0, 319.0) {
        Some(Kind::Bin)
    } else {
        None
    }
}

fn finite(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite())
}

/// `cleanValue(code, v)`: the clean value, or None.
fn clean_value(code: &Value, v: &Value) -> Option<Value> {
    match kind(code)? {
        Kind::Str => v.as_str().filter(|s| utf16_len(s) <= MAX_TEXT).map(|_| v.clone()),
        Kind::Num => finite(Some(v)).map(|_| v.clone()),
        Kind::Int => {
            // a 64-bit number beyond 2^53 would come back changed, so it is not supported
            let n = match v {
                Value::Bool(b) => f64::from(u8::from(*b)),
                other => integer(other)?,
            };
            (n.abs() <= 9_007_199_254_740_991.0).then(|| serde_json::json!(n as i64))
        }
        Kind::Pt => {
            let o = v.as_object()?;
            let (x, y) = (finite(o.get("x"))?, finite(o.get("y"))?);
            match o.get("z") {
                None => Some(serde_json::json!({ "x": x, "y": y })),
                Some(z) => Some(serde_json::json!({ "x": x, "y": y, "z": finite(Some(z))? })),
            }
        }
        Kind::Bin => {
            let s = v.as_str()?;
            (utf16_len(s) <= MAX_CHUNK * 2 && s.len() % 2 == 0 && s.chars().all(|c| c.is_ascii_hexdigit())).then(|| v.clone())
        }
    }
}

/// `cleanRecord(r)`.
pub fn clean_record(r: &Value) -> Option<Value> {
    let o = r.as_object()?;
    let name = o.get("name")?.as_str()?;
    if name.is_empty() || utf16_len(name) > MAX_NAME || name.chars().any(|c| (c as u32) < 0x20) || reserved(name) || name == "__proto__" {
        return None;
    }
    let data = o.get("data")?.as_array()?;
    if data.len() > MAX_ITEMS {
        return None;
    }
    let mut out = Vec::with_capacity(data.len());
    for pair in data {
        let p = pair.as_array().filter(|p| p.len() == 2)?;
        let (code, raw) = (p.first()?, p.get(1)?);
        out.push(Value::Array(vec![code.clone(), clean_value(code, raw)?]));
    }
    let cloning = o.get("cloning").and_then(integer).filter(|c| (0.0..=5.0).contains(c)).unwrap_or(1.0);
    let mut m = Map::new();
    m.insert("name".into(), Value::String(name.into()));
    m.insert("cloning".into(), serde_json::json!(cloning as i64));
    m.insert("hard".into(), Value::Bool(o.get("hard") != Some(&Value::Bool(false))));
    m.insert("data".into(), Value::Array(out));
    Some(Value::Object(m))
}

/// `cleanXrec(value)`: a clean copy, or None when anything in it is not supported (also the clipboard's check).
pub fn clean_xrec(value: &Value) -> Option<Value> {
    let list = value.as_array().filter(|l| !l.is_empty() && l.len() <= MAX_RECORDS)?;
    let mut out = Vec::with_capacity(list.len());
    let mut names: Vec<String> = Vec::new();
    for r in list {
        let c = clean_record(r)?;
        let up = c.get("name")?.as_str()?.to_uppercase();
        if names.contains(&up) {
            return None;
        }
        names.push(up);
        out.push(c);
    }
    Some(Value::Array(out))
}
