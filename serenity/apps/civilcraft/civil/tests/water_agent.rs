//! water-agent.js (0.17.0) `waterTools(app)`: the definitions and a scripted session on a Project (ft and m) — every tool run, the refusals with
//! their texts, and the project's water network after each step.
//! Oracle: `APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs wa_oracle.mjs > ../data/water_agent_oracle.json` from
//! `tests/oracle_js_w5_v2` (the definitions are `src/water_agent_tools.json`, the same script's `defs`).
mod oracle_util;
use cc_civil::project::Project;
use cc_civil::water_agent::{run, water_tool_defs};
use oracle_util::assert_same;
use serde_json::{Value, json};

#[test]
fn the_definitions_are_the_seven_tools() {
    let defs = water_tool_defs();
    let names: Vec<&str> = defs.iter().filter_map(|d| d["name"].as_str()).collect();
    assert_eq!(
        names,
        ["water_describe", "water_build", "water_solve", "water_fire_flow", "water_inp", "water_fittings", "water_fitting_add"]
    );
    assert_eq!(defs[1]["group"], json!("edit"));
    assert_eq!(defs[1]["rollbackPreview"], json!(true));
}

#[test]
fn a_session_matches_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/water_agent_oracle.json")).unwrap_or(Value::Null);
    for units in ["ft", "m"] {
        let mut p = Project::new();
        p.state["units"] = json!(units);
        let k = if units == "m" { 1.0 } else { 3.28084 };
        let ground = move |x: f64, y: f64| if x > 1500.0 * k { None } else { Some(100.0 + 0.01 * x + 0.005 * y) };
        let steps = o["sessions"][units].as_array().cloned().unwrap_or_default();
        assert!(steps.len() > 25);
        let mut changed = 0;
        for (i, st) in steps.iter().enumerate() {
            let name = st["name"].as_str().unwrap_or("");
            let m = format!("{units} step {i} {name}");
            let got = run(name, &mut p, &st["args"], Some(&ground));
            match (&got, st["ok"].as_bool()) {
                (Ok(r), Some(true)) => assert_same(&st["r"], r, &m),
                (Err(e), Some(false)) => assert_eq!(e, st["error"].as_str().unwrap_or(""), "{m}"),
                (g, w) => panic!("{m}: {g:?} vs ok={w:?}"),
            }
            if matches!(name, "water_build" | "water_fitting_add" | "water_inp")
                && got.is_ok()
                && !(name == "water_inp" && st["args"].get("text").is_none())
            {
                changed += 1;
            }
            assert_eq!(changed, st["changed"].as_i64().unwrap_or(-1), "{m}: edits");
            assert_same(&st["water"], &p.state.get("water").cloned().unwrap_or(Value::Null), &format!("{m}: water"));
            assert_eq!(p.state["seq"].as_f64(), st["seq"].as_f64(), "{m}: seq");
        }
    }
}
