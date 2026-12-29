//! dyn_eval_read.rs (dyn-eval.js readDynModel; CadCraft 0.17.0) against the JavaScript. `tests/data/dyn_eval_read_oracle.json`:
//! `node der_oracle.mjs` (builds raw objects with the app's BitWriter, R2007 to R2018 layouts of every parameter and action kind
//! the reader knows, plus damaged ones: wrong counts, cut data, duplicate node ids, no graph; expected values from readDynModel).
mod h3common;
use cc_io_cad::dyn_eval_read::{model_to_value, read_dyn_model};
use cc_io_cad::jsv::from_json;
use h3common::same;
use serde_json::Value;

#[test]
fn read_dyn_model_against_js() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/dyn_eval_read_oracle.json")).unwrap();
    assert!(cases.len() >= 18);
    let mut some = 0;
    for c in &cases {
        let name = c["name"].as_str().unwrap();
        let objects: Vec<_> = c["objects"].as_array().unwrap().iter().map(|o| from_json(o).as_obj().cloned().unwrap()).collect();
        let ext = from_json(&c["ext"]);
        let got = read_dyn_model(&objects, Some(&ext));
        match (&got, &c["out"]) {
            (None, Value::Null) => {}
            (Some(m), want) => {
                some += 1;
                let mut g = model_to_value(m);
                // JS prints a Map: undefined keys are absent; nulls stand for NaN here
                if let Some(o) = g.as_object_mut() {
                    o.retain(|_, _| true);
                }
                same(&g, want, name);
            }
            (None, w) => panic!("{name}: Rust None, JS {w}"),
        }
    }
    assert!(some >= 12, "{some}");
}
