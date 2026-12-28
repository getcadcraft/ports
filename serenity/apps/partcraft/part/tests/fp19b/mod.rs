//! Helpers shared by the FP19 slice b oracle tests: the oracle's JSON spelling back to values and a tolerant compare
//! (numbers at 1e-9 relative, keys as sets unless `ordered`).
#![allow(dead_code)]

use cc_part::jv;
use serde_json::Value;

pub fn close(a: &Value, b: &Value, ordered: bool, path: &str, bad: &mut Vec<String>) {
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
                close(p, q, ordered, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let kx: Vec<&String> = x.keys().collect();
            let ky: Vec<&String> = y.keys().collect();
            let mut sx = kx.clone();
            let mut sy = ky.clone();
            sx.sort();
            sy.sort();
            if sx != sy {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            if ordered && kx != ky {
                bad.push(format!("{path}: key order {kx:?} != {ky:?}"));
            }
            for (k, v) in x {
                if let Some(w) = y.get(k) {
                    close(v, w, ordered, &format!("{path}.{k}"), bad);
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

/// The oracle's spelling back to values: "$NaN" … to the document's non-finite marks, "$undef" dropped.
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

/// A result's non-finite marks as the oracle spells them, so `close` compares like with like.
pub fn enc(v: &Value) -> Value {
    match v {
        Value::String(s) if s.starts_with(jv::NONFINITE) => match jv::nonfinite(v) {
            Some(x) if x.is_nan() => "$NaN".into(),
            Some(x) if x > 0.0 => "$Inf".into(),
            Some(_) => "$-Inf".into(),
            None => v.clone(),
        },
        Value::Array(a) => Value::Array(a.iter().map(enc).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), enc(x))).collect()),
        _ => v.clone(),
    }
}

pub fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
pub fn arr3(v: Option<&Value>) -> [f64; 3] {
    let a = jv::arr(v);
    [0, 1, 2].map(|k| a.get(k).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN))
}
pub fn arr2(v: Option<&Value>) -> [f64; 2] {
    let a = jv::arr(v);
    [0, 1].map(|k| a.get(k).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN))
}
pub fn nums(v: Option<&Value>) -> Vec<f64> {
    jv::arr(v).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect()
}
/// `{ ok: x }` / `{ error: e }` as the oracle writes a result.
pub fn ok(v: Value) -> Value {
    jv::obj(vec![("ok", v)])
}
pub fn err(e: impl Into<String>) -> Value {
    jv::obj(vec![("error", Value::String(e.into()))])
}
/// Run every case through `f(fn, input) -> Some(result)`; collect mismatches.
pub fn replay(data: &str, f: &dyn Fn(&str, &Value) -> Option<Value>) -> (usize, Vec<String>) {
    replay_with(data, f, &|_, _| {})
}

/// [`replay`] with `tweak(fn, &mut value)` applied to the Rust answer and the JS answer alike before they are compared.
pub fn replay_with(data: &str, f: &dyn Fn(&str, &Value) -> Option<Value>, tweak: &dyn Fn(&str, &mut Value)) -> (usize, Vec<String>) {
    let cases: Vec<Value> = serde_json::from_str(data).unwrap_or_default();
    let mut bad = Vec::new();
    let mut seen = 0;
    for (i, c) in cases.iter().enumerate() {
        let fname = jv::s(c, "fn");
        let input = dec(c.get("input").unwrap_or(&Value::Null));
        let out = dec(c.get("out").unwrap_or(&Value::Null));
        // `{ ok: x }` is what the JS answered; `{ error }` is a throw (none expected: a case that throws is a refusal)
        let want = out.get("ok").cloned().unwrap_or_else(|| out.clone());
        let Some(got) = f(fname, &input) else {
            bad.push(format!("case {i} {fname}: not run"));
            continue;
        };
        seen += 1;
        let (mut got, mut want) = (got, want);
        tweak(fname, &mut got);
        tweak(fname, &mut want);
        close(
            &enc(&got),
            &enc(&want),
            false,
            &format!("case {i} {fname} {}", jv::stringify(c.get("input").unwrap_or(&Value::Null)).chars().take(80).collect::<String>()),
            &mut bad,
        );
    }
    (seen, bad)
}
