//! sketch-grid.js (0.17.0) against the JS: `node tests/oracle_js/sketch_grid.mjs <partcraft-0.17.0>/app > tests/data/sketch_grid_oracle.json`.

mod p1common;

use cc_part::jv;
use cc_part::sketch_grid as g;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/sketch_grid_oracle.json");

fn units(v: &Value) -> Option<&Value> {
    if v.is_null() { None } else { Some(v) }
}
fn px(v: &Value) -> f64 {
    match v {
        Value::Null => f64::NAN,
        Value::String(_) => f64::NAN,
        x => x.as_f64().unwrap(),
    }
}

#[test]
fn sketch_grid_against_js() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad = Vec::new();
    for (i, c) in root["steps"].as_array().unwrap().iter().enumerate() {
        same(&c["r"], &json!(g::steps_for(units(&c["u"]))), &format!("steps[{i}]"), &mut bad);
    }
    for (i, c) in root["stepFor"].as_array().unwrap().iter().enumerate() {
        same(&c["r"], &jv::num(g::step_for(units(&c["u"]), px(&c["px"]))), &format!("stepFor[{i}] {} {}", c["u"], c["px"]), &mut bad);
    }
    for (i, c) in root["words"].as_array().unwrap().iter().enumerate() {
        same(
            &c["r"],
            &json!(g::step_words(c["mm"].as_f64().unwrap(), units(&c["u"]))),
            &format!("words[{i}] {} {}", c["u"], c["mm"]),
            &mut bad,
        );
    }
    for (i, c) in root["floor"].as_array().unwrap().iter().enumerate() {
        let own = c["own"].as_object().map(|o| (o["step"].as_f64().unwrap(), o["every"].as_f64().unwrap()));
        let (s, e) = g::floor_for(units(&c["u"]), own);
        same(&c["r"], &json!({"step": s, "every": e}), &format!("floor[{i}]"), &mut bad);
    }
    for (i, c) in root["lines"].as_array().unwrap().iter().enumerate() {
        let every = c["every"].as_f64().unwrap_or(5.0);
        let every = if c["every"].is_string() { f64::NAN } else { every };
        let got: Vec<Value> = g::lines(c["step"].as_f64().unwrap(), c["lo"].as_f64().unwrap(), c["hi"].as_f64().unwrap(), every)
            .iter()
            .map(|(v, m)| json!({"v": v, "major": m}))
            .collect();
        same(&c["r"], &Value::Array(got), &format!("lines[{i}] {} {} {} {}", c["step"], c["lo"], c["hi"], c["every"]), &mut bad);
    }
    for (i, c) in root["grid"].as_array().unwrap().iter().enumerate() {
        let v = if c["v"].is_null() { None } else { Some(&c["v"]) };
        same(&c["r"], &g::read_grid(v).unwrap_or(Value::Null), &format!("grid[{i}] {}", c["v"]), &mut bad);
    }
    for (i, c) in root["draw"].as_array().unwrap().iter().enumerate() {
        let p = if c["px"].is_null() { f64::NAN } else { c["px"].as_f64().unwrap() };
        same(
            &c["r"],
            &jv::num(g::draw_step(c["own"]["step"].as_f64().unwrap(), c["own"]["every"].as_f64().unwrap(), p)),
            &format!("draw[{i}]"),
            &mut bad,
        );
    }
    for (i, c) in root["snap"].as_array().unwrap().iter().enumerate() {
        same(
            &c["r"],
            &jv::num(g::snap_to(c["v"].as_f64().unwrap(), c["step"].as_f64().unwrap())),
            &format!("snap[{i}] {} {}", c["v"], c["step"]),
            &mut bad,
        );
    }
    same(&root["consts"]["MIN_PX"], &json!(g::MIN_PX), "MIN_PX", &mut bad);
    same(&root["consts"]["GRID_MM"], &json!(g::GRID_MM), "GRID_MM", &mut bad);
    report("sketch_grid", &bad);
}
