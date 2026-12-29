//! geo-run.js (0.17.0): junctions, striping, turnouts, structure gauges, the investigation plan and the whole drawing, against the module
//! run under Node. Oracle: `node --import <loader> scratch/gr_oracle.mjs > tests/data/geo_run_oracle.json` (junctions of three and four
//! legs, with and without blocking obstacles, in both units, hostile leg lists; stripes with signs and breaks; turnouts and crossovers
//! including refusals; gauges on curves; every kind of investigation point; drawings with missing alignments and hidden items).
mod oracle_util;
use cc_civil::geo_run::*;
use cc_civil::intersection::P;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
/// What `JSON.stringify` makes of the result: a NaN or an infinity is `null`.
fn js(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "$NaN" || s == "$Inf" || s == "$-Inf" => Value::Null,
        Value::Array(a) => Value::Array(a.iter().map(js).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), js(x))).collect()),
        x => x.clone(),
    }
}
fn line_of(o: &Value) -> Vec<P> {
    line_from_json(Some(&o["line"]))
}

#[test]
fn junctions_stripes_turnouts_and_gauges_match_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/geo_run_oracle.json")).unwrap_or(Value::Null);
    assert_same(&o["toM"], &json!([to_m("ft"), to_m("m"), to_m("x"), FT]), "toM");
    let line = line_of(&o);
    for r in list(&o["junction"]) {
        let got = run_junction(&r[1], r[0].as_str().unwrap_or("m"), &r[2]);
        assert_same(&r[3], &js(&got), &format!("runJunction {}", r[1]));
    }
    for r in list(&o["stripe"]) {
        assert_same(&r[2], &js(&run_stripe(&r[1], &line, r[0].as_str().unwrap_or("m"))), &format!("runStripe {}", r[1]));
    }
    for r in list(&o["turnout"]) {
        assert_same(&r[1], &js(&run_turnout(&r[0])), &format!("runTurnout {}", r[0]));
    }
    for r in list(&o["clearance"]) {
        assert_same(&r[1], &js(&run_clearance(&r[0])), &format!("runClearance {}", r[0]));
    }
    for r in list(&o["plan"]) {
        let pts = list(&o["geo"]["borings"]);
        assert_same(&r[1], &js(&Value::Array(plan_entities(&pts, r[0].as_str().unwrap_or("m")))), "planEntities");
    }
    assert_same(&o["layers"], &json!(DRAWING_LAYERS.iter().map(|(n, c)| json!({ "name": n, "color": c })).collect::<Vec<_>>()), "layers");
}

#[test]
fn the_drawing_matches_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/geo_run_oracle.json")).unwrap_or(Value::Null);
    let line = line_of(&o);
    let lookup = |id: &str| match id {
        "al1" => Some(line.clone()),
        "short" => Some(vec![P { x: 0.0, y: 0.0 }]),
        _ => None,
    };
    for r in list(&o["drawing"]) {
        let got = run_drawing(&r[1], r[0].as_str().unwrap_or("m"), &lookup);
        assert_same(&r[2], &js(&got), &format!("runDrawing {}", r[0]));
    }
}
