//! massopt-agent.js (0.17.0) `massOptTools(app)`: the definitions and a scripted session on a Project (m and ft): reading an options file, placing
//! options on parcels, the envelope for BimCraft, every refusal with its code, text and hints.
//! Oracle: `APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs mo_oracle.mjs > ../data/massopt_agent_oracle.json` from
//! `tests/oracle_js_w5_v2` (the definitions are `src/massopt_agent_tools.json`, the same script's `defs`).
mod oracle_util;
use cc_civil::massopt_agent::{massopt_tool_defs, run};
use cc_civil::project::Project;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn rect(x: f64, y: f64, w: f64, h: f64) -> Value {
    json!([{ "x": x, "y": y }, { "x": x + w, "y": y }, { "x": x + w, "y": y + h }, { "x": x, "y": y + h }])
}
fn file(masses: Value) -> String {
    json!({ "format": "cadcraft-massing-options", "version": 1, "units": "mm",
        "program": [{ "name": "Bedroom", "count": 3, "area_m2": 12, "ground": false }, { "name": "", "count": 1 }, { "name": "Hall", "count": "x", "area_m2": 1e9, "ground": true }],
        "masses": masses })
    .to_string()
}

#[test]
fn the_definitions_are_the_three_tools() {
    let defs = massopt_tool_defs();
    let names: Vec<&str> = defs.iter().filter_map(|d| d["name"].as_str()).collect();
    assert_eq!(names, ["massing_options_read", "massing_options_place", "massing_envelope"]);
}

#[test]
fn a_session_matches_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/massopt_agent_oracle.json")).unwrap_or(Value::Null);
    let good = file(json!([
        { "key": "bar", "name": "Bar", "pts": rect(500000.0, -90000.0, 40000.0, 12000.0), "floors": 3, "floorHeight": 3000, "use": "Apartments" },
        { "key": "tower", "name": "Tower", "pts": rect(0.0, 0.0, 16000.0, 16000.0), "floors": 12, "floorHeight": 3000 },
        { "key": "big", "name": "Too big", "pts": rect(0.0, 0.0, 95000.0, 50000.0), "floors": 2, "floorHeight": 3000 },
        { "key": "bow", "name": "Bow", "pts": [{ "x": 0, "y": 0 }, { "x": 10000, "y": 10000 }, { "x": 10000, "y": 0 }, { "x": 0, "y": 10000 }], "floors": 2, "floorHeight": 3000 }
    ]));
    for units in ["m", "ft"] {
        let k = if units == "m" { 1.0 } else { 3.28084 };
        let mut p = Project::new();
        p.state["units"] = json!(units);
        p.state["parcels"] = json!([
            { "id": "r1", "name": "North lot", "pts": rect(1000.0 * k, 2000.0 * k, 100.0 * k, 60.0 * k) },
            { "id": "r2", "name": "Free lot", "pts": rect(0.0, 0.0, 80.0 * k, 50.0 * k) },
            { "id": "r3", "name": "Thin", "pts": rect(0.0, 500.0 * k, 8.0 * k, 8.0 * k) },
            { "id": "bad id", "pts": rect(0.0, 0.0, 1.0, 1.0) }
        ]);
        p.state["zoning"] = json!([
            { "parcel": "r1", "front": 5.0 * k, "side": 5.0 * k, "rear": 5.0 * k, "coverage": 0.6, "far": 2 },
            { "parcel": "r3", "front": 6.0 * k, "side": 6.0 * k, "rear": 6.0 * k }
        ]);
        let steps = o["sessions"][units].as_array().cloned().unwrap_or_default();
        assert_eq!(steps.len(), 17);
        for (i, st) in steps.iter().enumerate() {
            let name = st["name"].as_str().unwrap_or("");
            let m = format!("{units} step {i} {name}");
            let mut args = st["args"].clone();
            match args["text"].as_str() {
                Some("$GOOD") => args["text"] = json!(good),
                Some("$EMPTY") => args["text"] = json!(file(json!([]))),
                Some("$INCH") => {
                    args["text"] = json!(
                        json!({ "format": "cadcraft-massing-options", "version": 1, "units": "in", "program": [{ "name": "Bedroom", "count": 3, "area_m2": 12, "ground": false }, { "name": "", "count": 1 }, { "name": "Hall", "count": "x", "area_m2": 1e9, "ground": true }],
                            "masses": [{ "key": "a", "name": "A", "pts": rect(0.0, 0.0, 10.0, 10.0), "floors": 1, "floorHeight": 3000 }] })
                        .to_string()
                    )
                }
                _ => {}
            }
            match (run(name, &mut p, &args), st["ok"].as_bool()) {
                (Ok(r), Some(true)) => assert_same(&st["r"], &r, &m),
                (Err(e), Some(false)) => {
                    assert_eq!(e.message, st["error"].as_str().unwrap_or(""), "{m}");
                    assert_eq!(e.code.map_or(Value::Null, |c| json!(c)), st["code"], "{m}: code");
                    if e.code.is_some() {
                        assert_eq!(json!(e.next), st["next"], "{m}: next");
                        assert_eq!(json!(e.retry), st["retry"], "{m}: retry");
                    }
                }
                (g, w) => panic!("{m}: {g:?} vs ok={w:?}"),
            }
            assert_same(&st["masses"], &p.state.get("masses").cloned().unwrap_or(Value::Null), &format!("{m}: masses"));
        }
    }
}
