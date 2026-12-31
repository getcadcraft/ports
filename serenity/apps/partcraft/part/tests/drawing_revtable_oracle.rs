//! drawing-revtable.js (0.17.0) against the JS: `node tests/oracle_js/drawing_revtable.mjs <partcraft-0.17.0>/app > tests/data/drawing_revtable_oracle.json`.

mod p1common;

use cc_part::drawing_revtable as r;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/drawing_revtable_oracle.json");

#[test]
fn drawing_revtable_against_js() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad = Vec::new();
    for (i, c) in root["read"].as_array().unwrap().iter().enumerate() {
        let raw = if c["undef"].as_bool() == Some(true) { None } else { Some(&c["raw"]) };
        same(&c["r"], &r::read_rev_table(raw).unwrap_or(Value::Null), &format!("read[{i}] {}", c["raw"]), &mut bad);
    }
    for (i, c) in root["cols"].as_array().unwrap().iter().enumerate() {
        let t = if c["undef"].as_bool() == Some(true) { None } else { Some(&c["t"]) };
        let got = r::rev_columns(t, c["W"].as_f64().unwrap(), c["m"].as_f64().unwrap());
        let cols: Vec<Value> = got.cols.iter().map(|k| json!({"k": k.k, "head": k.head, "w": k.w})).collect();
        same(
            &c["r"],
            &json!({"cols": cols, "width": got.width, "cramped": got.cramped}),
            &format!("cols[{i}] {} {} {}", c["t"], c["W"], c["m"]),
            &mut bad,
        );
    }
    same(&root["consts"]["keys"], &json!(r::REV_KEYS), "keys", &mut bad);
    same(
        &root["consts"]["widths"],
        &json!({"rev": r::rev_width("rev"), "date": r::rev_width("date"), "by": r::rev_width("by")}),
        "widths",
        &mut bad,
    );
    same(&root["consts"]["head"], &json!(r::REV_HEAD_MAX), "head max", &mut bad);
    same(&root["consts"]["wmin"], &json!(r::REV_W_MIN), "w min", &mut bad);
    same(&root["consts"]["wmax"], &json!(r::REV_W_MAX), "w max", &mut bad);
    report("drawing_revtable", &bad);
}
