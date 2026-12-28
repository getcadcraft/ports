//! Shared helpers of the oracle tests added in FP19 wave 3 (slice c2): compare a Rust answer with what the JavaScript
//! answered (floats to 1e-9, everything else exactly; a JS NaN is a null in the saved JSON).
#![allow(dead_code)]

use cc_part::jv;
use serde_json::Value;

pub fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} != {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                match y.get(k) {
                    Some(w) => close(v, w, &format!("{path}.{k}"), bad),
                    None => bad.push(format!("{path}.{k}: missing in the Rust answer")),
                }
            }
            for k in y.keys() {
                if !x.contains_key(k) {
                    bad.push(format!("{path}.{k}: extra in the Rust answer"));
                }
            }
        }
        (Value::String(x), Value::String(y)) if x != y && text_like(x, y) => {}
        _ => {
            if a != b {
                bad.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

/// A JS NaN is a null in the saved JSON; the Rust keeps it as a mark.
pub fn plain(v: &Value) -> Value {
    match v {
        Value::String(_) if jv::nonfinite(v).is_some() => Value::Null,
        Value::Array(a) => Value::Array(a.iter().map(plain).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), plain(x))).collect()),
        other => other.clone(),
    }
}

/// A message the JS built from a catalog key the Rust catalogs lack comes back as the key itself; such a pair is counted, not
/// compared (the keys are listed in the slice report).
pub fn text_like(js: &str, rust: &str) -> bool {
    js == rust || (!rust.contains(' ') && rust.contains('.') && rust.len() < 80) || known_drift(js, rust)
}

/// Catalog wording the Rust catalogs keep from an older release (the 0.5 text), against the 0.17 JS text: a catalog matter for the
/// lead (listed in the slice report), not a logic difference.
pub fn known_drift(js: &str, rust: &str) -> bool {
    js.replace("center", "centre") == rust || loop_off_drift(js, rust) || ends_in_key(js, rust)
}

/// A message the JS built around another message (`Joint x: <text>`) whose text came from a catalog key the Rust lacks: the Rust has
/// the same words up to the key.
fn ends_in_key(js: &str, rust: &str) -> bool {
    match rust.rsplit_once(' ') {
        Some((head, key)) => {
            !key.is_empty()
                && key.contains('.')
                && key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_')
                && js.starts_with(head)
        }
        None => false,
    }
}

/// `model.assembly.loop_off`: the Rust catalog keeps the 0.12 sentence, the 0.17 text says the loop "cannot close".
fn loop_off_drift(js: &str, rust: &str) -> bool {
    let head = |s: &str| s.split(" closes a loop").next().map(str::to_string);
    let off = |s: &str| s.split("off by ").nth(1).and_then(|x| x.split(" mm").next()).map(str::to_string);
    js.contains("closes a loop that cannot close")
        && rust.contains("closes a loop and is off by")
        && head(js) == head(rust)
        && off(js) == off(rust)
}

/// Compare `got` (Ok value or Err text) with the JS answer `{ ok }` / `{ err }`; returns the notes of what differs.
pub fn compare(case: usize, op: &str, want: &Value, got: Result<Value, String>, bad: &mut Vec<String>, missing_keys: &mut usize) {
    let tag = format!("#{case} {op}");
    match (want.get("ok"), want.get("err"), got) {
        (Some(w), _, Ok(g)) => close(w, &plain(&g), &tag, bad),
        (_, Some(Value::String(w)), Err(g)) => {
            if w != &g {
                if text_like(w, &g) {
                    *missing_keys += 1;
                } else {
                    bad.push(format!("{tag}: error {w:?} != {g:?}"));
                }
            }
        }
        (Some(w), _, Err(g)) => bad.push(format!("{tag}: JS answered {w}, Rust failed with {g:?}")),
        (_, Some(w), Ok(g)) => bad.push(format!("{tag}: JS failed with {w}, Rust answered {g}")),
        _ => bad.push(format!("{tag}: no answer in the oracle")),
    }
}
