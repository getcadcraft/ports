//! solar-agent.js (0.17.0) `solarTools(app)`: the definitions and a scripted session on a Project (m and ft) — every tool run, the refusals with
//! their code, text and hints, and the saved arrays after each step; the ground points go in at the step marked `ground`.
//! Oracle: `APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs sa_oracle.mjs > ../data/solar_agent_oracle.json` from
//! `tests/oracle_js_w5_v3` (the definitions are `src/solar_agent_tools.json`, the same script's `defs`).
mod oracle_util;
use cc_civil::points::Pt;
use cc_civil::project::Project;
use cc_civil::solar_agent::{run, solar_tool_defs};
use oracle_util::assert_same;
use serde_json::{Value, json};

#[test]
fn the_definitions_are_the_four_tools() {
    let defs = solar_tool_defs();
    let names: Vec<&str> = defs.iter().filter_map(|d| d["name"].as_str()).collect();
    assert_eq!(names, ["solar_list", "solar_plan", "solar_yield", "solar_save"]);
    assert_eq!(defs[3]["group"], json!("edit"));
}

#[test]
fn a_session_matches_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/solar_agent_oracle.json")).unwrap_or(Value::Null);
    for units in ["m", "ft"] {
        let k = if units == "m" { 1.0 } else { 3.28084 };
        let mut p = Project::new();
        p.state["units"] = json!(units);
        p.state["parcels"] = json!([{ "id": "r1", "name": "Lot", "pts": [{ "x": 10.0 * k, "y": 10.0 * k }, { "x": 90.0 * k, "y": 10.0 * k }, { "x": 90.0 * k, "y": 70.0 * k }, { "x": 10.0 * k, "y": 70.0 * k }] }]);
        let steps = o["sessions"][units].as_array().cloned().unwrap_or_default();
        assert!(steps.len() > 25);
        let mut changed = 0;
        for (i, st) in steps.iter().enumerate() {
            if st.get("ground").is_some() {
                let mut pts: Vec<Pt> = Vec::new();
                let mut n = 1;
                for xi in 0..=10 {
                    for yi in 0..=8 {
                        let (x, y) = (f64::from(xi) * 10.0, f64::from(yi) * 10.0);
                        pts.push(Pt {
                            n: n.to_string(),
                            x: x * k,
                            y: y * k,
                            z: Some(100.0 + (0.08 * x + 0.03 * y + 1.5 * (x / 15.0).sin()) * k),
                            d: "G".into(),
                            blk: None,
                        });
                        n += 1;
                    }
                }
                p.set_points(pts, "ground");
                continue;
            }
            let name = st["name"].as_str().unwrap_or("");
            let m = format!("{units} step {i} {name}");
            let got = run(name, &mut p, &st["args"]);
            match (&got, st["ok"].as_bool()) {
                (Ok(r), Some(true)) => assert_same(&st["r"], r, &m),
                (Err(e), Some(false)) => {
                    assert_eq!(e.message, st["error"].as_str().unwrap_or(""), "{m}");
                    assert_eq!(e.code.map_or(Value::Null, |c| json!(c)), st["code"], "{m}: code");
                    assert_eq!(json!(e.next), st["next"], "{m}: next");
                    assert_eq!(json!(e.retry), st["retry"], "{m}: retry");
                }
                (g, w) => panic!("{m}: {g:?} vs ok={w:?}"),
            }
            if name == "solar_save" && got.is_ok() {
                changed += 1;
            }
            assert_eq!(changed, st["changed"].as_i64().unwrap_or(-1), "{m}: edits");
            assert_same(&st["solar"], &p.state.get("solar").cloned().unwrap_or(Value::Null), &format!("{m}: solar"));
            assert_eq!(p.state["seq"].as_f64(), st["seq"].as_f64(), "{m}: seq");
        }
    }
}
