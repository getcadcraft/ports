//! sketch-round.js (0.17.0) against the JS: `node tests/sketch_round_oracle.mjs <partcraft-0.17.0>/app > tests/data/sketch_round_oracle.json`
//! measured, fitted, framed, mapped and outlined cylinders and cones (full and part turns, any axis) under node.

mod common;

use cc_part::sketch_round as sr;
use common::close;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/sketch_round_oracle.json");

fn v3(x: &Value) -> [f64; 3] {
    [x[0].as_f64().unwrap_or(f64::NAN), x[1].as_f64().unwrap_or(f64::NAN), x[2].as_f64().unwrap_or(f64::NAN)]
}
fn tris_of(x: &Value) -> Vec<[[f64; 3]; 3]> {
    x.as_array().map(|a| a.iter().map(|t| [v3(&t[0]), v3(&t[1]), v3(&t[2])]).collect()).unwrap_or_default()
}
fn measured_of(m: &Value) -> sr::Measured {
    let arc = m
        .get("arc")
        .filter(|a| !a.is_null())
        .map(|a| sr::Arc { start: a["start"].as_f64().unwrap_or(f64::NAN), span: a["span"].as_f64().unwrap_or(f64::NAN) });
    sr::Measured {
        ty: m["type"].as_str().unwrap_or("").to_string(),
        o: v3(&m["o"]),
        d: v3(&m["d"]),
        r: m["r"].as_f64(),
        k: m["k"].as_f64(),
        sn: m["sn"].as_f64().unwrap_or(f64::NAN),
        sigma: m["sigma"].as_f64().unwrap_or(f64::NAN),
        h0: m["h0"].as_f64().unwrap_or(f64::NAN),
        h1: m["h1"].as_f64().unwrap_or(f64::NAN),
        s_a: m["sA"].as_f64().unwrap_or(f64::NAN),
        s_b: m["sB"].as_f64().unwrap_or(f64::NAN),
        arc,
    }
}
fn pts2(x: &[[f64; 2]]) -> Vec<Value> {
    x.iter().map(|p| json!(p)).collect()
}

fn run(c: &Value) -> Value {
    let a = &c["args"];
    match c["op"].as_str().unwrap_or("") {
        "measure" => {
            let tris = tris_of(&a["tris"]);
            let idx: Vec<usize> = (0..tris.len()).collect();
            let vert = |t: usize, k: usize| tris[t][k];
            sr::measure_round(&a["fc"], &idx, &vert).map_or(Value::Null, |m| m.to_json())
        }
        "fit" => {
            let tris = tris_of(&a["tris"]);
            let idx: Vec<usize> = (0..tris.len()).collect();
            let vert = |t: usize, k: usize| tris[t][k];
            sr::fit_round(a["type"].as_str().unwrap_or(""), &a["axis"], &idx, &vert).unwrap_or(Value::Null)
        }
        "steady" => sr::steady(&measured_of(a)).to_json(),
        "frame" => {
            let f = sr::round_frame(&measured_of(&a["m"]), &a["pl"], "f1.face");
            let mp = sr::round_map(&f.round);
            let o = sr::round_outline(&f.round);
            let pts = [[0.0, 0.0], [1.0, 2.0], [-3.0, 0.5], [4.0, -4.0]];
            let wp = |v: Vec<[f64; 3]>| Value::Array(v.iter().map(|p| json!(p)).collect());
            json!({"f": f.to_json(), "o": o.to_json(), "flat": pts.iter().map(|p| json!(mp.to_flat(mp.at(p[0], p[1], 0.0)))).collect::<Vec<_>>(),
                "at": pts.iter().map(|p| json!([mp.at(p[0], p[1], 0.5), mp.normal(p[0], p[1]), mp.angle_of(p[0], p[1])])).collect::<Vec<_>>(),
                "poly": wp(sr::wrap_polyline(&mp, &[[0.0, 0.0], [8.0, 3.0], [-5.0, 6.0]], 0.05)), "poly2": wp(sr::wrap_polyline(&mp, &[[0.0, 0.0], [40.0, 0.0]], 0.5)),
                "polyE": wp(sr::wrap_polyline(&mp, &[], sr::CHORD / 2.0)), "polyOne": wp(sr::wrap_polyline(&mp, &[[1.0, 1.0]], sr::CHORD / 2.0))})
        }
        "mirror" => {
            let mut r = sr::round_frame(&measured_of(&a["m"]), &a["pl"], "").round;
            r.mirrored = true;
            let mp = sr::round_map(&r);
            json!({"a": mp.at(1.0, 2.0, 0.0), "n": mp.normal(1.0, 2.0), "t": mp.to_flat(mp.at(1.0, 2.0, 0.0)), "o": sr::round_outline(&r).to_json()})
        }
        "steps" => json!([
            sr::arc_steps(a["r"].as_f64().unwrap_or(0.0), a["s"].as_f64().unwrap_or(0.0)),
            sr::arc_steps(a["r"].as_f64().unwrap_or(0.0), 2.0 * std::f64::consts::PI)
        ]),
        "is" => json!([
            sr::is_round_sketch(&json!({"type": "sketch", "plane": {"kind": "round"}})),
            sr::is_round_sketch(&json!({"type": "sketch", "plane": {"kind": "base"}})),
            sr::is_round_sketch(&json!({"type": "sketch"})),
            sr::is_round_sketch(&Value::Null),
            sr::uses_round_sketch(&json!({"features": [{"type": "box"}, {"type": "sketch", "plane": {"kind": "round"}}]})),
            sr::uses_round_sketch(&json!({"features": []}))
        ]),
        other => json!(format!("unknown op {other}")),
    }
}

#[test]
fn sketch_round_matches_the_js() {
    let _ = pts2(&[]);
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let name = format!("#{i} {} {}", c["op"], c["name"]);
        let Some(want) = c["out"].get("ok") else { continue };
        close(want, &run(c), &name, &mut bad);
    }
    assert!(cases.len() > 80, "{} cases", cases.len());
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
}
