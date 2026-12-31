//! project.js `standInCorridors` (0.7.1 71.19): a corridor built on a flat stand-in ground when the project has no existing ground, drawn as
//! provisional; the stand-in's elevation is the mean of the design profile's PVIs (or level at 0 without one).
//! Oracle: `APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs si_oracle.mjs > ../data/project_standin_oracle.json` from
//! `tests/oracle_js_w5_v2`.
mod oracle_util;
use cc_civil::points::Pt;
use cc_civil::project::Project;
use cc_civil::rail::rail_defaults;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn pts_of(v: &Value) -> Value {
    let a = v.as_array().cloned().unwrap_or_default();
    let sum = |k: &str| a.iter().map(|q| q[k].as_f64().unwrap_or(0.0)).sum::<f64>();
    json!({ "n": a.len(), "sx": sum("x"), "sy": sum("y"), "sz": sum("z") })
}

fn project(units: &str) -> Project {
    let mut p = Project::new();
    let k = if units == "m" { 1.0 } else { 3.28084 };
    let mut rail = rail_defaults(units);
    rail["on"] = json!(true);
    let (sp, un) = if units == "m" { (120, "km/h") } else { (75, "mph") };
    p.state["units"] = json!(units);
    p.state["alignments"] = json!([
        { "id": "a1", "name": "Main line", "start": 0, "rail": rail, "design": { "speed": sp, "unit": un }, "corridor": { "on": true },
          "pis": [{ "x": 0, "y": 0 }, { "x": 300.0 * k, "y": 0 }, { "x": 500.0 * k, "y": 100.0 * k, "r": 400.0 * k }, { "x": 700.0 * k, "y": 300.0 * k }],
          "pvis": [{ "sta": 0, "z": 100 }, { "sta": 760.0 * k, "z": 104 }] },
        { "id": "a2", "name": "Road", "start": 0, "corridor": { "on": true },
          "corridors": [{ "id": "cr1", "on": true, "name": "Second", "lane": 4.0 * k }, { "id": "cr2", "on": false }],
          "pis": [{ "x": 0, "y": 200.0 * k }, { "x": 400.0 * k, "y": 200.0 * k }],
          "pvis": [{ "sta": 0, "z": 100 }, { "sta": 200.0 * k, "z": 103.337 }, { "sta": 400.0 * k, "z": 101 }] },
        { "id": "a3", "name": "No profile", "start": 0, "corridor": { "on": true, "shoulder": 2.0 * k },
          "pis": [{ "x": 0, "y": 400.0 * k }, { "x": 300.0 * k, "y": 400.0 * k }], "pvis": [] },
        { "id": "a4", "name": "Broken", "start": 0, "corridor": { "on": true }, "pis": [{ "x": 0, "y": 0 }], "pvis": [] },
        { "id": "a5", "name": "Off", "start": 0, "corridor": { "on": false },
          "pis": [{ "x": 0, "y": 600.0 * k }, { "x": 300.0 * k, "y": 600.0 * k }], "pvis": [{ "sta": 0, "z": 10 }, { "sta": 300.0 * k, "z": 12 }] }
    ]);
    p
}

#[test]
fn stand_in_corridors_match_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/project_standin_oracle.json")).unwrap_or(Value::Null);
    for units in ["m", "ft"] {
        let mut p = project(units);
        let got = p.stand_in_corridors();
        let want = o[units]["standIn"].as_array().cloned().unwrap_or_default();
        assert_eq!(got.len(), 4, "{units}: items");
        assert_eq!(got.len(), want.len(), "{units}: items");
        for (g, w) in got.iter().zip(&want) {
            let m = format!("{units} {}", w["id"]);
            for key in ["id", "alignment", "kind", "name", "problems", "standIn", "warnings", "from", "to"] {
                assert_same(&w[key], &g[key], &format!("{m} {key}"));
            }
            let secs: Vec<Value> = g["sections"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|s| {
                    let track = &s["track"];
                    json!({ "sta": s["sta"], "L": pts_of(&s["det"]["L"].as_array().map_or_else(|| s["L"].clone(), |_| s["det"]["L"].clone())),
                        "R": pts_of(&s["det"]["R"].as_array().map_or_else(|| s["R"].clone(), |_| s["det"]["R"].clone())),
                        "track": if track.is_object() { json!({ "E": track["E"], "hL": track["hL"], "hR": track["hR"], "z0": track["z0"] }) } else { Value::Null } })
                })
                .collect();
            assert_same(&w["sections"], &json!(secs), &format!("{m} sections"));
            let lines: Vec<Value> = g["lines"]
                .as_object()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|(k, v)| {
                    let mut r = pts_of(v);
                    r["k"] = json!(k);
                    r
                })
                .collect();
            let want_lines: Vec<Value> = w["lines"].as_array().cloned().unwrap_or_default();
            assert_eq!(lines.len(), want_lines.len(), "{m} lines");
            for (l, wl) in lines.iter().zip(&want_lines) {
                assert_same(
                    &json!({ "k": wl["k"], "n": wl["n"], "sx": wl["sx"], "sy": wl["sy"], "sz": wl["sz"] }),
                    l,
                    &format!("{m} line {}", wl["k"]),
                );
            }
            if w["rail"].is_object() {
                assert_same(&w["rail"]["quantities"], &g["rail"]["quantities"], &format!("{m} rail quantities"));
                assert_same(&w["rail"]["stations"], &g["rail"]["plan"]["stations"], &format!("{m} rail stations"));
            } else {
                assert!(g.get("rail").is_none_or(Value::is_null), "{m}: no rail");
            }
        }
        // with ground there is no stand-in
        let mut pts: Vec<Pt> = Vec::new();
        let mut n = 1;
        for x in (0..=400).step_by(50) {
            for y in (0..=400).step_by(50) {
                pts.push(Pt {
                    n: n.to_string(),
                    x: f64::from(x) * k_of(units),
                    y: f64::from(y) * k_of(units),
                    z: Some(99.0 + f64::from(x + y) / 100.0),
                    d: "G".into(),
                    blk: None,
                });
                n += 1;
            }
        }
        p.set_points(pts, "ground");
        assert_eq!(p.stand_in_corridors().len() as u64, o[units]["withGround"].as_u64().unwrap_or(99), "{units}: with ground");
    }
}

fn k_of(units: &str) -> f64 {
    if units == "m" { 1.0 } else { 3.28084 }
}
