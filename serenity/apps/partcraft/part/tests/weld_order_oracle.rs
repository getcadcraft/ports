//! weld-order.js (0.17.0) against the JS: `node tests/oracle_js/weld_order.mjs <partcraft-0.17.0>/app > tests/data/weld_order_oracle.json`.

mod p1common;

use cc_part::weld_order as w;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/weld_order_oracle.json");

fn opt(c: &Value) -> Option<&Value> {
    if c["undef"].as_bool() == Some(true) { None } else { Some(&c["order"]) }
}

#[test]
fn weld_order_against_js() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad = Vec::new();
    for (i, c) in root["order"].as_array().unwrap().iter().enumerate() {
        let joints = c["joints"].as_array().unwrap();
        same(&c["r"], &Value::Array(w::order_joints(joints, opt(c))), &format!("order[{i}]"), &mut bad);
    }
    for (i, c) in root["move"].as_array().unwrap().iter().enumerate() {
        let joints = c["joints"].as_array().unwrap();
        let most = c["most"].as_f64().unwrap_or(1000.0);
        let got = w::move_joint(opt(c), joints, &c["key"], c["by"].as_f64().unwrap(), most);
        same(&c["r"]["r"], &got.map_or(Value::Null, Value::Array), &format!("move[{i}] {} {} {}", c["key"], c["by"], c["most"]), &mut bad);
    }
    for (i, c) in root["csv"].as_array().unwrap().iter().enumerate() {
        let rows = c["rows"].as_array().unwrap();
        same(&c["r"], &json!(w::order_csv(rows, &c["words"])), &format!("csv[{i}]"), &mut bad);
    }
    report("weld_order", &bad);
}
