//! Shared by the wave-3 slice a2 oracle tests: the tolerant comparison and the oracle's spelling of NaN/Infinity.
#![allow(dead_code)]
use cc_part::jv;
use serde_json::Value;

pub fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if x == y || (x.is_nan() && y.is_nan()) {
                return;
            }
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) || x.is_nan() != y.is_nan() {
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
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            if kx != ky {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            for (k, v) in x {
                if let Some(w) = y.get(k) {
                    close(v, w, &format!("{path}.{k}"), bad);
                }
            }
        }
        _ => {
            if a != b {
                bad.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

/// The oracle's spelling back to values: "$NaN" and friends to numbers, "$undef" members dropped.
pub fn dec(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "$NaN" => jv::num(f64::NAN),
        Value::String(s) if s == "$Inf" => jv::num(f64::INFINITY),
        Value::String(s) if s == "$-Inf" => jv::num(f64::NEG_INFINITY),
        Value::Array(a) => Value::Array(a.iter().map(|x| if x.as_str() == Some("$undef") { Value::Null } else { dec(x) }).collect()),
        Value::Object(m) => {
            Value::Object(m.iter().filter(|(_, x)| x.as_str() != Some("$undef")).map(|(k, x)| (k.clone(), dec(x))).collect())
        }
        _ => v.clone(),
    }
}

/// Replays every case: `answer(fn, input)` gives `Ok(value)` or `Err(message)`; the JS `{ok}` / `{error}` is compared.
pub fn replay(data: &str, answer: &dyn Fn(&str, &Value) -> Result<Value, String>) -> (usize, Vec<String>) {
    let cases: Vec<Value> = serde_json::from_str(data).unwrap_or_default();
    let mut bad: Vec<String> = Vec::new();
    for (n, c) in cases.iter().enumerate() {
        let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
        let input = dec(c.get("input").unwrap_or(&Value::Null));
        let want = dec(c.get("out").unwrap_or(&Value::Null));
        let got = match answer(f, &input) {
            Ok(v) => jv::obj(vec![("ok", v)]),
            Err(e) => jv::obj(vec![("error", Value::String(e))]),
        };
        let mut b = Vec::new();
        close(&want, &got, "", &mut b);
        for m in b.into_iter().take(3) {
            bad.push(format!(
                "case {n} {f} {}: {m}",
                c.get("input").map(|i| i.to_string().chars().take(160).collect::<String>()).unwrap_or_default()
            ));
        }
    }
    (cases.len(), bad)
}
