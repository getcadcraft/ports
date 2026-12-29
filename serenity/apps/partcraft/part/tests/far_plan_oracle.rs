//! kernel.js `farPlan` (0.17.0) against the JS: `tests/far_plan_oracle.mjs` cut the function out of kernel.js and ran it on the real
//! manifold-3d wasm over boxes, frames and hole kinds:
//! `node tests/far_plan_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/far_plan_oracle.json`.

mod common;

use cc_manifold::Manifold;
use cc_part::kernel::Ctx;
use cc_part::kernel_edge::far_plan;
use cc_part::vec::Frame;
use common::compare;
use serde_json::{Value, json};
use std::rc::Rc;

const DATA: &str = include_str!("data/far_plan_oracle.json");

fn v3(v: &Value) -> [f64; 3] {
    let g = |i: usize| v.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

fn answer(a: &Value) -> Result<Value, String> {
    let part = json!({"features": []});
    let mut ctx = Ctx::new(&part);
    if a.get("noBody").is_none_or(|x| x.is_null()) {
        let at = a.get("at").filter(|x| !x.is_null()).map_or([0.0; 3], v3);
        ctx.body = Some(Rc::new(Manifold::cube(v3(&a["size"]), false).translate(at)));
    }
    let fr = &a["frame"];
    let frame = Frame { o: v3(&fr["o"]), x: v3(&fr["x"]), y: v3(&fr["y"]), n: v3(&fr["n"]) };
    let pts: Vec<(String, f64, f64)> = a["pts"]
        .as_array()
        .map(|l| {
            l.iter()
                .map(|p| {
                    (p["id"].as_str().unwrap_or("").to_string(), p["x"].as_f64().unwrap_or(f64::NAN), p["y"].as_f64().unwrap_or(f64::NAN))
                })
                .collect()
        })
        .unwrap_or_default();
    let plan = far_plan(
        &a["f"],
        &ctx,
        &frame,
        a["sign"].as_f64().unwrap_or(1.0),
        &pts,
        a["hd"].as_f64().unwrap_or(f64::NAN),
        a["depth"].as_f64().unwrap_or(f64::NAN),
    )?;
    Ok(Value::Array(
        plan.into_iter().map(|(id, e)| json!([id, {"axis": e.axis, "ref": e.reference, "hi": e.hi, "entry": e.entry}])).collect(),
    ))
}

#[test]
fn far_plan_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    let mut missing = 0usize;
    for (i, c) in cases.iter().enumerate() {
        compare(i, c["name"].as_str().unwrap_or(""), &c["out"], answer(&c["args"]), &mut bad, &mut missing);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(15)]);
    assert!(cases.len() >= 18, "{} cases", cases.len());
}
