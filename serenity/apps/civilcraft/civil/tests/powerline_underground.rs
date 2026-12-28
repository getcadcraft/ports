//! powerline/underground.js (0.17.0) against the module run under Node. Expected values are the JavaScript's own:
//!   node ug_oracle.mjs > tests/data/powerline_underground_oracle.json
//! (routes with bad points, trenches with and without cover, ducts and width, a pipe network with a text id, a
//! structure that is not a number, pipes with missing inverts; crossings of pipes, routes and overhead lines; joints
//! from the drum length; quantities; in metres and in feet; a route of a million units sampled every 0.001, which the
//! JS caps at 5001 samples, is summarised as count, sum, first and last).

mod oracle_util;
use cc_civil::powerline_underground as ug;
use oracle_util::assert_same;
use serde_json::{Value, json};
use std::collections::HashMap;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/powerline_underground_oracle.json")).expect("oracle")
}
fn lib() -> HashMap<String, Value> {
    let mut m = HashMap::new();
    for (k, v) in [
        ("cab1", json!({"diameter_mm":40,"drum_m":250})),
        ("cab2", json!({"diameter_mm":60})),
        ("cab3", json!({"drum_m":0})),
        ("tr1", json!({"depth_m":1.0,"width_m":0.5,"cover_m":0.8,"bedding_m":0.1,"ducts":0,"clearance_m":0.3})),
        ("tr2", json!({"depth_m":1.2,"width_m":0.6,"bedding_m":0.1,"ducts":2,"ductDiam_mm":160})),
        ("tr3", json!({"depth_m":0.9})),
        ("tr4", json!({"width_m":1})),
        ("tr5", json!({"depth_m":"x","cover_m":0.5,"width_m":0.4,"ducts":3})),
    ] {
        m.insert(k.to_string(), v);
    }
    m
}
fn route() -> Value {
    json!({"id":"e1","name":"R1","pts":[{"x":0,"y":0},{"x":100,"y":0},{"x":100,"y":100},{"x":5,"y":null},{"x":200,"y":100}],"cable":"cab1","trench":"tr1","count":2,"slack_pct":5})
}
fn route2() -> Value {
    json!({"id":"e2","name":"R2","pts":[{"x":50,"y":-50},{"x":50,"y":50}],"cable":"cab2","trench":"tr2","clearance":"c1"})
}
fn route3() -> Value {
    json!({"id":"e3","pts":[{"x":100,"y":20},{"x":150,"y":20},{"x":150,"y":-10}],"cable":"cab2","trench":"tr3"})
}
fn state() -> Value {
    json!({"rules":{"clearances":[{"id":"c1","min_m":0.5},{"id":"ug","min_m":0.4},{"id":"bad","min_m":"x"}],"ugCross":"ug","coverMin_m":0.9},
        "routes":[route(), route2(), route3(), null, {"id":"e9","pts":[{"x":0,"y":50},{"x":10,"y":50}]}],
        "lines":[{"id":"e10","supports":[{"x":25,"y":-20},{"x":25,"y":20},{"x":120,"y":120}]},{"id":"e11","supports":[{"x":1,"y":1}]},null]})
}
fn net() -> Value {
    json!({"structures":[{"id":"s1","x":70,"y":-30},{"id":"s2","x":70,"y":30},{"id":"s3","x":10,"y":"a"},{"id":2,"x":0,"y":90}],
        "pipes":[{"id":"p1","from":"s1","to":"s2","dia":300,"invUp":98,"invDn":97.5},{"id":"p2","from":"s1","to":"s3"},{"id":"p3","from":2,"to":"s2","dia":12,"invUp":98,"invDn":96,"name":"Storm"},{"id":"p4","from":"s1","to":"s2","dia":"x","invUp":1,"invDn":2}]})
}
fn gnd(x: f64, y: f64) -> Option<f64> {
    if x > 150.0 {
        None
    } else if y < 0.0 {
        Some(f64::NAN)
    } else {
        Some(100.0 + 0.01 * x)
    }
}
fn summarise(mut r: Value) -> Value {
    let samples = r["samples"].as_array().cloned().unwrap_or_default();
    if samples.len() > 40 {
        let sum: f64 = samples.iter().map(|s| s["ch"].as_f64().unwrap_or(0.0)).sum();
        r["samples"] = json!({ "n": samples.len(), "first": samples[0], "last": samples[samples.len() - 1], "sum": sum });
    }
    r
}

#[test]
fn lengths_and_profiles() {
    let o = oracle();
    let l = lib();
    assert_same(
        &o["len"],
        &json!([
            ug::route_length(&route()),
            ug::route_length(&Value::Null),
            ug::route_length(&json!({"pts":"x"})),
            ug::route_length(&json!({"pts":[{"x":0,"y":0}]}))
        ]),
        "len",
    );
    let g: ug::GroundAt = &gnd;
    for u in ["m", "ft"] {
        let one = json!({"pts":[{"x":0,"y":0},{"x":0,"y":0}],"trench":"tr1"});
        let long = json!({"pts":[{"x":0,"y":0},{"x":1e6,"y":0}],"trench":"tr1"});
        let flat = |_: f64, _: f64| Some(100.0);
        let one_g = |_: f64, _: f64| Some(1.0);
        let five = |_: f64, _: f64| Some(5.0);
        let st = state();
        let got = Value::Array(
            [
                ug::route_profile(&route(), Some(g), &l, u, Some(25.0), None),
                ug::route_profile(&route(), Some(g), &l, u, None, st.get("rules")),
                ug::route_profile(&route2(), Some(&flat), &l, u, None, None),
                ug::route_profile(&route3(), None, &l, u, None, None),
                ug::route_profile(&one, Some(&one_g), &l, u, None, None),
                ug::route_profile(&Value::Null, None, &l, u, None, None),
                ug::route_profile(&route(), Some(g), &l, u, Some(-1.0), None),
                ug::route_profile(&long, Some(&five), &l, u, Some(0.001), None),
            ]
            .into_iter()
            .map(summarise)
            .collect(),
        );
        assert_same(&o[format!("prof_{u}")], &got, &format!("prof_{u}"));
    }
}

#[test]
fn crossings_joints_and_quantities() {
    let o = oracle();
    let l = lib();
    let (st, nt) = (state(), net());
    let g: ug::GroundAt = &gnd;
    let flat = |_: f64, _: f64| Some(100.0);
    let fifty = |_: f64, _: f64| Some(50.0);
    for u in ["m", "ft"] {
        let multi = json!([nt.clone(), null, {"structures":"x"}]);
        let cross = json!([
            ug::route_crossings(&route(), &st, Some(&nt), Some(g), &l, u),
            ug::route_crossings(&route2(), &st, Some(&multi), Some(&flat), &l, u),
            ug::route_crossings(&route3(), &st, None, None, &l, u),
            ug::route_crossings(&Value::Null, &st, Some(&nt), None, &l, u),
            ug::route_crossings(&json!({"pts":[{"x":0,"y":0}]}), &st, Some(&nt), None, &l, u),
        ]);
        assert_same(&o[format!("cross_{u}")], &cross, &format!("cross_{u}"));
        let lines = st["lines"].clone();
        let lu = json!([
            ug::line_underground(&lines[0], &st, Some(&nt), Some(g), &l, u),
            ug::line_underground(&lines[1], &st, Some(&nt), None, &l, u),
            ug::line_underground(&Value::Null, &st, None, None, &l, u),
            ug::line_underground(&json!({"supports":[{"x":0,"y":-100},{"x":200,"y":-100}]}), &st, Some(&nt), Some(&fifty), &l, u),
        ]);
        assert_same(&o[format!("lineug_{u}")], &lu, &format!("lineug_{u}"));
        let mut r3 = route();
        r3["cable"] = json!("cab3");
        let j = json!([
            ug::joints(&route(), &l, u),
            ug::joints(&route2(), &l, u),
            ug::joints(&r3, &l, u),
            ug::joints(&json!({"pts":[{"x":0,"y":0},{"x":5000,"y":0}],"cable":"cab1","slack_pct":"x","count":0}), &l, u),
            ug::joints(&json!({}), &HashMap::new(), "ft"),
        ]);
        let want = o[format!("joints_{u}")].clone();
        // the last case is `joints({}, {})` in feet (no units): compare it in feet whatever `u` is
        assert_same(
            &Value::Array(want.as_array().map(|a| a[..4].to_vec()).unwrap_or_default()),
            &Value::Array(j.as_array().map(|a| a[..4].to_vec()).unwrap_or_default()),
            &format!("joints_{u}"),
        );
        assert_same(&want[4], &j[4], "joints_empty");
        let two = json!({"pts":[{"x":0,"y":0},{"x":10,"y":0}],"trench":"tr4"});
        let five = json!({"pts":[{"x":0,"y":0},{"x":10,"y":0}],"trench":"tr5","cable":"cab1","count":3});
        let q = json!([
            ug::trench_quantities(&route(), &l, u),
            ug::trench_quantities(&route2(), &l, u),
            ug::trench_quantities(&route3(), &l, u),
            ug::trench_quantities(&two, &l, u),
            ug::trench_quantities(&five, &l, u),
            ug::trench_quantities(&json!({}), &HashMap::new(), "ft"),
        ]);
        let want = o[format!("qty_{u}")].clone();
        assert_same(
            &Value::Array(want.as_array().map(|a| a[..5].to_vec()).unwrap_or_default()),
            &Value::Array(q.as_array().map(|a| a[..5].to_vec()).unwrap_or_default()),
            &format!("qty_{u}"),
        );
        assert_same(&want[5], &q[5], "qty_empty");
    }
}
