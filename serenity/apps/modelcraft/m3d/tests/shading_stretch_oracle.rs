//! The 0.17 output node's stretch parameters (MW.1585) against the JS: `stretch_x`, `stretch_y`, `stretch_z` (float, default 1, 0.1 …
//! 10) and `stretch_link` (bool, default false) after `height`, in the node's definition, its default params, `cleanNode` with
//! hostile values, and `newGraph`. `tests/data/shading_stretch_oracle.mjs` ran them under node on 0.17.0
//! (`tests/data/shading_stretch_oracle.json`). The older tests/shading_graph.rs and tests/shading_nodes.rs oracles (0.14.0 JS) do not
//! have these parameters and compare without them. Not kept: the JS's editor hints on these parameters (`group`, `off`, `link`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_m3d::shading_graph as G;
use cc_m3d::shading_nodes as N;
use serde_json::{Value, json};

fn want() -> Value {
    serde_json::from_str(include_str!("data/shading_stretch_oracle.json")).unwrap()
}
fn plain(v: &Value) -> Value {
    match v {
        Value::String(s) if s.starts_with('\u{F8FF}') => Value::Null,
        Value::Array(a) => Value::Array(a.iter().map(plain).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), plain(x))).collect()),
        _ => v.clone(),
    }
}

/// JSON equality with numbers by value (1 and 1.0 are the same number).
fn same(a: &Value, b: &Value, at: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => assert_eq!(x.as_f64(), y.as_f64(), "{at}"),
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{at}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{at}/{i}"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(x.keys().collect::<Vec<_>>(), y.keys().collect::<Vec<_>>(), "{at}: keys");
            for (k, p) in x {
                same(p, &y[k], &format!("{at}/{k}"));
            }
        }
        _ => assert_eq!(a, b, "{at}"),
    }
}

#[test]
fn output_node_params_match_the_js() {
    let w = want();
    same(&plain(&N::default_params("output")), &w["defaultParams"], "defaultParams");
    let def = N::node_type("output").unwrap();
    let got: Vec<Value> = def
        .params
        .iter()
        .map(|p| json!({"id": p.id, "kind": p.kind, "def": p.def, "min": p.min, "max": p.max, "options": if p.options.is_empty() { Value::Null } else { json!(p.options) }}))
        .collect();
    let want_params = w["params"].as_array().unwrap();
    assert_eq!(got.len(), want_params.len());
    for (g, e) in got.iter().zip(want_params) {
        assert_eq!(g["id"], e["id"]);
        assert_eq!(g["kind"], e["kind"], "{}", e["id"]);
        assert_eq!(g["def"].as_f64().map(|x| x.to_bits()), e["def"].as_f64().map(|x| x.to_bits()), "{}", e["id"]);
        assert_eq!(g["def"].as_str(), e["def"].as_str());
        assert_eq!(g["min"].as_f64(), e["min"].as_f64(), "{}", e["id"]);
        assert_eq!(g["max"].as_f64(), e["max"].as_f64(), "{}", e["id"]);
        assert_eq!(g["options"], e["options"], "{}", e["id"]);
    }
}

#[test]
fn clean_node_and_new_graph_match_the_js() {
    let w = want();
    for c in w["clean"].as_array().unwrap() {
        let k = c["k"].as_str().unwrap();
        let v = &c["v"];
        let mut params = serde_json::Map::new();
        match v {
            Value::String(s) if s == "$undef" => {}
            // a document cannot hold NaN or Infinity (JSON has neither, and null reads as 0): these two JS cases are not repeated
            Value::String(s) if s == "$NaN" || s == "$Inf" => continue,
            _ => {
                params.insert(k.into(), v.clone());
            }
        }
        let got = G::clean_node(&json!({"id": 1, "type": "output", "params": Value::Object(params)}));
        let got = plain(&got.unwrap_or(Value::Null));
        same(&got["params"], &c["out"]["params"], &format!("{k} {v}"));
    }
    same(&plain(&G::new_graph("m")), &w["newGraph"], "newGraph");
}
