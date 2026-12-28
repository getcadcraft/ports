//! JavaScript value helpers for the views, sheets and plan modules (FP19 slice f): the records those modules read
//! are untrusted JSON, so they are held as `serde_json::Value` and read the way the JavaScript reads them
//! (`Number(v)`, `String(v ?? '')`, truthiness, `Number.isFinite`). No DOM.

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use serde_json::{Map, Value as J};

use crate::js::{self, num_str, str_num};

/// A number as `JSON.stringify` writes it: whole numbers without a point, NaN and the infinities as `null`.
pub fn jnum(x: f64) -> J {
    if !x.is_finite() {
        J::Null
    } else if x == x.trunc() && x.abs() < 9e15 {
        J::from(x as i64)
    } else {
        serde_json::Number::from_f64(x).map_or(J::Null, J::Number)
    }
}
pub fn jstr(s: &str) -> J {
    J::String(s.to_string())
}
pub fn jobj(pairs: Vec<(&str, J)>) -> J {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.to_string(), v);
    }
    J::Object(m)
}
pub fn jarr_f(v: &[f64]) -> J {
    J::Array(v.iter().map(|x| jnum(*x)).collect())
}
/// `String(v ?? '')`.
pub fn sval(v: Option<&J>) -> String {
    match v {
        None | Some(J::Null) => String::new(),
        Some(J::String(s)) => s.clone(),
        Some(J::Number(n)) => num_str(n.as_f64().unwrap_or(f64::NAN)),
        Some(J::Bool(b)) => b.to_string(),
        Some(J::Array(a)) => a.iter().map(|x| if x.is_null() { String::new() } else { sval(Some(x)) }).collect::<Vec<_>>().join(","),
        Some(J::Object(_)) => "[object Object]".to_string(),
    }
}
/// `String(v)`: as [`sval`] but a missing value is "undefined" and null is "null".
pub fn sstr(v: Option<&J>) -> String {
    match v {
        None => "undefined".to_string(),
        Some(J::Null) => "null".to_string(),
        other => sval(other),
    }
}
/// `Number(v)`.
pub fn num(v: Option<&J>) -> f64 {
    match v {
        None => f64::NAN,
        Some(J::Null) => 0.0,
        Some(J::Number(n)) => n.as_f64().unwrap_or(f64::NAN),
        Some(J::String(s)) => str_num(s),
        Some(J::Bool(b)) => f64::from(u8::from(*b)),
        Some(J::Array(a)) => match a.len() {
            0 => 0.0,
            1 => num(a.first()),
            _ => f64::NAN,
        },
        Some(J::Object(_)) => f64::NAN,
    }
}
/// `Number.isFinite(Number(v))`.
pub fn is_fin(v: Option<&J>) -> bool {
    num(v).is_finite()
}
/// `fin(x, d)`: `Number(x)` when finite, else d.
pub fn fin(v: Option<&J>, d: f64) -> f64 {
    let n = num(v);
    if n.is_finite() { n } else { d }
}
/// JavaScript truthiness.
pub fn truthy(v: Option<&J>) -> bool {
    match v {
        None | Some(J::Null) => false,
        Some(J::Bool(b)) => *b,
        Some(J::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(J::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}
/// `v.key` (None for a non-object).
pub fn get<'a>(v: &'a J, k: &str) -> Option<&'a J> {
    v.as_object().and_then(|m| m.get(k))
}
pub fn get_o<'a>(v: Option<&'a J>, k: &str) -> Option<&'a J> {
    v.and_then(|x| get(x, k))
}
/// `typeof v === 'object' && v !== null` and not an array.
pub fn is_obj(v: Option<&J>) -> bool {
    matches!(v, Some(J::Object(_)))
}
/// `s.replace(/[\u0000-\u001f\u007f]/g, ' ').replace(/\s+/g, ' ').trim().slice(0, n)`.
pub fn one_line(s: &str, n: usize) -> String {
    let t: String = s.chars().map(|c| if (c as u32) <= 0x1f || c as u32 == 0x7f { ' ' } else { c }).collect();
    js::slice16(&t.split(cc_cad::js::is_ws).filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" "), n)
}
/// `Math.round(v * 10^d) / 10^d` (the `round(v, d)` of model-write.js).
pub fn round_d(v: f64, d: i32) -> f64 {
    let k = 10f64.powi(d);
    js::round(v * k) / k
}
/// JSON text as `JSON.stringify` writes it (compact).
pub fn stringify(v: &J) -> String {
    serde_json::to_string(v).unwrap_or_default()
}
/// `JSON.parse(text)` or None.
pub fn parse(text: &str) -> Option<J> {
    serde_json::from_str(text).ok()
}
/// A string slice test: `/^prefix\d+$/` style helpers.
pub fn digits_after(s: &str, prefix: &str) -> bool {
    s.strip_prefix(prefix).is_some_and(|r| !r.is_empty() && r.chars().all(|c| c.is_ascii_digit()))
}

/// The own keys of a JSON object in the order JavaScript lists them: array-index keys ("0", "17") first, ascending,
/// then the others as they were added.
pub fn js_keys(m: &Map<String, J>) -> Vec<&String> {
    let idx = |k: &str| -> Option<u64> {
        if k == "0" || (!k.is_empty() && !k.starts_with('0') && k.len() <= 10 && k.chars().all(|c| c.is_ascii_digit())) {
            k.parse::<u64>().ok().filter(|v| *v < 4_294_967_295)
        } else {
            None
        }
    };
    let mut nums: Vec<(u64, &String)> = m.keys().filter_map(|k| idx(k).map(|v| (v, k))).collect();
    nums.sort_by_key(|x| x.0);
    let mut out: Vec<&String> = nums.into_iter().map(|x| x.1).collect();
    out.extend(m.keys().filter(|k| idx(k).is_none()));
    out
}
/// `x | 0` (ToInt32) for a number.
pub fn to_int32(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let m = x.trunc().rem_euclid(4_294_967_296.0);
    (if m >= 2_147_483_648.0 { m - 4_294_967_296.0 } else { m }) as i32
}
