//! `mitrePreview` (mitre-preview.js) against the JS run under node. Oracle data: tests/data/mitre_preview_oracle.json, made with
//! `node mp.mjs` (a script that imports app/mitre-preview.js and model.js, builds four pairs of beams (a rafter, a knee, two that do
//! not meet, two unequal sections) and previews each with five parameter sets, as a new mitre and as the stored `c1`). Node has no
//! language catalog: the problem texts are keys there, so problems are compared by number and by `hard`.

use cc_detail::mitre_preview::{MitreEnds, mitre_preview};
use cc_detail::store::State;
use serde_json::Value;

fn same(g: &Value, w: &Value) -> bool {
    match (g, w) {
        (Value::String(a), Value::String(b)) if a == "$NaN" => b == "@NaN",
        (Value::Number(a), Value::Number(b)) => {
            let (x, y) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            (x - y).abs() <= 1e-7 * (1.0 + y.abs())
        }
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same(x, y)),
        (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w))),
        _ => g == w,
    }
}

#[test]
fn previews_match() {
    let o: Value = serde_json::from_str(include_str!("data/mitre_preview_oracle.json")).unwrap_or(Value::Null);
    let rows = o["rows"].as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 40);
    let mut ok = 0;
    for r in &rows {
        let state = State::from_value(o["states"][r["setup"].as_str().unwrap_or("")].clone());
        let j = &r["joint"];
        let ends = MitreEnds {
            a: j["a"].as_str().unwrap_or(""),
            a_end: j["aEnd"].as_str().unwrap_or(""),
            b: j["b"].as_str().unwrap_or(""),
            b_end: j["bEnd"].as_str().unwrap_or(""),
        };
        let params = if r["params"].is_null() { None } else { Some(&r["params"]) };
        let got = mitre_preview(&state, &ends, params, r["id"].as_str()).unwrap_or_else(|e| panic!("{}: {e}", r["setup"]));
        let w = &r["v"];
        let tag = format!("{} params {} id {}", r["setup"], r["pi"], r["id"]);
        assert_eq!(got["ok"], w["ok"], "{tag}");
        let (gp, wp) = (got["problems"].as_array().cloned().unwrap_or_default(), w["problems"].as_array().cloned().unwrap_or_default());
        assert_eq!(gp.len(), wp.len(), "{tag}: problems {gp:?}");
        for (a, b) in gp.iter().zip(&wp) {
            assert_eq!(a["hard"], b["hard"], "{tag}");
        }
        if w["ok"] == Value::Bool(true) {
            ok += 1;
            for k in ["angle", "cut", "shapes", "bolts", "callouts", "box"] {
                assert!(same(&got[k], &w[k]), "{tag}: {k}: {} vs {}", got[k], w[k]);
            }
        }
    }
    assert_eq!(ok, 30);
}
