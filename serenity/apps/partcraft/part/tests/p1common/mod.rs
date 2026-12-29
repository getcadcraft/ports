//! Shared by the FP21 slice p1 oracle tests: a Rust answer against what the 0.17.0 JS answered (floats to 1e-9; a JS NaN/Infinity is the
//! string "NaN"/"Inf"/"-Inf" in the saved JSON; a Rust non-finite mark is spelled the same way before comparing).
#![allow(dead_code)]

use cc_part::jv;
use serde_json::Value;

pub fn norm(v: &Value) -> Value {
    match v {
        Value::String(_) => match jv::nonfinite(v) {
            Some(x) if x.is_nan() => Value::String("NaN".into()),
            Some(x) if x > 0.0 => Value::String("Inf".into()),
            Some(_) => Value::String("-Inf".into()),
            None => v.clone(),
        },
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), norm(x))).collect()),
        other => other.clone(),
    }
}

/// Compare `want` (the JS) with `got` (the Rust, any non-finite marks allowed).
pub fn same(want: &Value, got: &Value, path: &str, bad: &mut Vec<String>) {
    cmp(want, &norm(got), path, bad);
}

fn cmp(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) {
                bad.push(format!("{path}: JS {x} != Rust {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length JS {} != Rust {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                cmp(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                match y.get(k) {
                    Some(w) => cmp(v, w, &format!("{path}.{k}"), bad),
                    None if v.is_null() => {}
                    None => bad.push(format!("{path}.{k}: missing in the Rust answer")),
                }
            }
            for (k, v) in y {
                if !x.contains_key(k) && !v.is_null() {
                    bad.push(format!("{path}.{k}: extra in the Rust answer"));
                }
            }
        }
        // a JS `undefined` (saved as null) meets a Rust NaN (a missing number)
        (Value::Null, Value::String(t)) if t == "NaN" => {}
        _ => {
            if a != b {
                bad.push(format!("{path}: JS {a} != Rust {b}"));
            }
        }
    }
}

pub fn report(name: &str, bad: &[String]) {
    assert!(bad.is_empty(), "{name}: {} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
}

/// What the solid oracles save of a Manifold: volume, triangle and vertex counts, the box of its vertices and its surface area (from the f32 mesh).
pub fn solid_summary(m: &cc_manifold::Manifold) -> Value {
    let g = m.get_mesh();
    let np = g.num_prop as usize;
    let (p, ix) = (&g.vert_properties, &g.tri_verts);
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut i = 0;
    while i + 2 < p.len() {
        for k in 0..3 {
            lo[k] = lo[k].min(f64::from(p[i + k]));
            hi[k] = hi[k].max(f64::from(p[i + k]));
        }
        i += np;
    }
    let mut area = 0.0;
    for t in (0..ix.len()).step_by(3) {
        let (a, b, c) = (ix[t] as usize * np, ix[t + 1] as usize * np, ix[t + 2] as usize * np);
        let q = |o: usize, k: usize| f64::from(p[o + k]);
        let u = [q(b, 0) - q(a, 0), q(b, 1) - q(a, 1), q(b, 2) - q(a, 2)];
        let v = [q(c, 0) - q(a, 0), q(c, 1) - q(a, 1), q(c, 2) - q(a, 2)];
        area += ((u[1] * v[2] - u[2] * v[1]).hypot(u[2] * v[0] - u[0] * v[2]).hypot(u[0] * v[1] - u[1] * v[0])) / 2.0;
    }
    let nj = |x: f64| if x.is_finite() { serde_json::json!(x) } else { Value::Null };
    serde_json::json!({"volume": nj(m.volume()), "numTri": m.num_tri(), "numVert": if np == 0 { 0 } else { p.len() / np }, "lo": lo.map(nj), "hi": hi.map(nj), "area": nj(area)})
}
