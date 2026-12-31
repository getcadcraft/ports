//! geo-agent.js (0.17.0) `geoTools(app)`: the definitions and a scripted session on a Project that holds every kind of geo item (m and ft) —
//! each tool run with its refusals (code, text, hints), `geo_save` with the geo state after it. The tools whose engines are not in this crate (`collector_read`,
//! `rail_line`) are checked only to refuse plainly.
//! Oracle: `APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs ga_oracle.mjs > ../data/geo_agent_oracle.json` from
//! `tests/oracle_js_w5_v3` (the definitions are `src/geo_agent_tools.json`, the same script's `defs`; the items are its `geo`).
mod oracle_util;
use cc_civil::geo_agent::{geo_tool_defs, run};
use cc_civil::points::Pt;
use cc_civil::project::Project;
use oracle_util::assert_same;
use serde_json::{Value, json};

#[test]
fn the_definitions_are_the_seventeen_tools() {
    let defs = geo_tool_defs();
    let names: Vec<&str> = defs.iter().filter_map(|d| d["name"].as_str()).collect();
    assert_eq!(names.len(), 17);
    assert_eq!(names.first(), Some(&"geo_list"));
    assert_eq!(names.last(), Some(&"geo_drawing"));
}

#[test]
fn a_session_matches_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/geo_agent_oracle.json")).unwrap_or(Value::Null);
    for units in ["m", "ft"] {
        let k = if units == "m" { 1.0 } else { 3.28084 };
        let mut p = Project::new();
        p.state["units"] = json!(units);
        p.state["alignments"] = json!([{ "id": "a1", "name": "Road", "pis": [{ "x": 0.0, "y": 0.0, "r": 0.0 }, { "x": 100.0 * k, "y": 0.0, "r": 0.0 },
            { "x": 200.0 * k, "y": 60.0 * k, "r": 50.0 * k }, { "x": 300.0 * k, "y": 60.0 * k, "r": 0.0 }], "start": 0 }]);
        p.state["geo"] = o["geo"][units].clone();
        let mut pts: Vec<Pt> = Vec::new();
        let mut n = 1;
        let mut x = -20;
        while x <= 1100 {
            let mut y = -20;
            while y <= 700 {
                let (xf, yf) = (f64::from(x), f64::from(y));
                let z = 100.0
                    + 0.02 * xf
                    + 0.01 * yf
                    + 25.0 * (-(((xf - 500.0) / 150.0).powi(2) + ((yf - 300.0) / 150.0).powi(2))).exp()
                    + 3.0 * (xf / 40.0).sin();
                pts.push(Pt { n: n.to_string(), x: xf * k, y: yf * k, z: Some(z * k), d: "G".into(), blk: None });
                n += 1;
                y += 25;
            }
            x += 25;
        }
        p.set_points(pts, "ground");
        let steps = o["sessions"][units].as_array().cloned().unwrap_or_default();
        assert!(steps.len() > 70);
        let mut changed = 0;
        for (i, st) in steps.iter().enumerate() {
            let name = st["name"].as_str().unwrap_or("");
            let m = format!("{units} step {i} {name} {}", st["args"]);
            match (run(name, &mut p, &st["args"]), st["ok"].as_bool()) {
                (Ok(r), Some(true)) => assert_same(&st["r"], &r, &m),
                (Err(e), Some(false)) => {
                    assert_eq!(e.message, st["error"].as_str().unwrap_or(""), "{m}");
                    assert_eq!(e.code.map_or(Value::Null, |c| json!(c)), st["code"], "{m}: code");
                    assert_eq!(json!(e.next), st["next"], "{m}: next");
                    assert_eq!(json!(e.retry), st["retry"], "{m}: retry");
                }
                (g, w) => panic!("{m}: {g:?} vs ok={w:?}"),
            }
            if name == "geo_save" {
                if st["ok"].as_bool() == Some(true) {
                    changed += 1;
                }
                let coll = st["args"]["collection"].as_str().unwrap_or("");
                assert_same(&st["geo"], p.state.get("geo").and_then(|g| g.get(coll)).unwrap_or(&Value::Null), &format!("{m}: geo.{coll}"));
                assert_eq!(changed, st["changed"].as_i64().unwrap_or(-1), "{m}: edits");
                assert_eq!(p.state["seq"].as_f64(), st["seq"].as_f64(), "{m}: seq");
            }
        }
    }
}

#[test]
fn the_tools_that_need_missing_engines_refuse_plainly() {
    let mut p = Project::new();
    for name in ["collector_read", "rail_line"] {
        let e = run(name, &mut p, &json!({})).err();
        assert!(e.is_some_and(|e| e.message.contains("not ported")), "{name}");
    }
    assert!(run("nope", &mut p, &json!({})).is_err());
}
