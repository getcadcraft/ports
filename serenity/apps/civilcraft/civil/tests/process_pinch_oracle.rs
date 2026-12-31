//! process/pinch.js against the 0.17.0 JS: `tests/data/process_pinch_oracle.json` was written by `tests/oracle_js/process_pinch_oracle.mjs`
//! (node, the JS as released) from 15 stream sets × 7 ΔTmin (problem table, composite curves, area target with the default and a given
//! film coefficient, minimum units), the ΔTmin trade-off, and `segmentsFromEnthalpy` with a stub flash. Numbers are compared to 1e-9
//! (relative); the JS's `NaN` (JSON null) is the Rust `"$NaN"`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_civil::process_pinch::*;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/process_pinch_oracle.json");

fn deq(path: &str, js: &Value, rs: &Value) {
    match (js, rs) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: JS {x} vs Rust {y}");
        }
        (Value::Null, Value::String(s)) if s == "$NaN" => {}
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                deq(&format!("{path}[{i}]"), p, q);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys");
            for k in kx {
                deq(&format!("{path}.{k}"), &x[k], &y[k]);
            }
        }
        _ => assert_eq!(js, rs, "{path}"),
    }
}
fn nv(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn streams(v: &Value) -> Vec<Stream> {
    v.as_array().unwrap().iter().map(|s| Stream { ts: nv(&s["Ts"]), tt: nv(&s["Tt"]), cp: nv(&s["CP"]), h: s.get("h").map(nv) }).collect()
}

#[test]
fn problem_table_composites_area_units_match_the_js() {
    let d: Value = serde_json::from_str(DATA).unwrap();
    let cases = d["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 15 * 7);
    for c in cases {
        let tag = format!("{} dT{}", c["name"], c["dTmin"]);
        let (s, dt) = (streams(&c["streams"]), nv(&c["dTmin"]));
        deq(&format!("{tag} problemTable"), &c["problemTable"], &problem_table(&s, dt).to_json());
        deq(&format!("{tag} composite"), &c["composite"], &composite_curves(&s, dt).to_json());
        deq(&format!("{tag} area"), &c["area"], &jn(area_target(&s, dt, 1000.0)));
        deq(&format!("{tag} area500"), &c["area500"], &jn(area_target(&s, dt, 500.0)));
        let u = min_units(&s, dt);
        deq(&format!("{tag} units"), &c["units"], &json!({ "above": u.above, "below": u.below, "total": u.total }));
    }
}

fn jn(x: f64) -> Value {
    if x.is_nan() { json!("$NaN") } else { json!(x) }
}

#[test]
fn tradeoff_matches_the_js() {
    let d: Value = serde_json::from_str(DATA).unwrap();
    let trade = d["trade"].as_array().unwrap();
    assert_eq!(trade.len(), 30);
    for c in trade {
        let s = streams(&c["streams"]);
        let dts: Vec<f64> = c["dTs"].as_array().unwrap().iter().map(nv).collect();
        let h = c.get("h").map_or(1000.0, nv);
        let rows: Vec<Value> = tradeoff(&s, &dts, h)
            .iter()
            .map(|r| json!({ "dTmin": r.d_tmin, "QHmin": jn(r.qh_min), "QCmin": jn(r.qc_min), "pinchHot": jn(r.pinch_hot), "area": jn(r.area) }))
            .collect();
        deq(&format!("tradeoff {} {:?}", c["name"], dts), &c["out"], &Value::Array(rows));
    }
}

#[test]
fn segments_from_enthalpy_match_the_js() {
    let d: Value = serde_json::from_str(DATA).unwrap();
    let seg = d["seg"].as_array().unwrap();
    assert_eq!(seg.len(), 7);
    // the stub flash of the oracle: H = 30 T + 40000 (T > 100) + 0.01 P + z.length
    let mut flash = |t: f64, p: f64, z: &Value| {
        30.0 * t + if t > 100.0 { 40000.0 } else { 0.0 } + p * 0.01 + z.as_array().map_or(0.0, |a| a.len() as f64)
    };
    for c in seg {
        let st = |v: &Value| State { f: nv(&v["F"]), t: nv(&v["T"]), p: nv(&v["P"]), z: v["z"].clone(), h: nv(&v["H"]) };
        let (s_in, s_out) = (st(&c["sIn"]), State { f: f64::NAN, t: nv(&c["sOut"]["T"]), p: f64::NAN, z: Value::Null, h: f64::NAN });
        let n = c["n"].as_u64().map_or(12, |n| n as usize);
        let rows: Vec<Value> = segments_from_enthalpy(&mut flash, &s_in, &s_out, n)
            .iter()
            .map(|r| json!({ "Ts": r.ts, "Tt": r.tt, "CP": jn(r.cp), "duty": jn(r.duty) }))
            .collect();
        deq(&format!("segments {}", c["n"]), &c["out"], &Value::Array(rows));
    }
}
