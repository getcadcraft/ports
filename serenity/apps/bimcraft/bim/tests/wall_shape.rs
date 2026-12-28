//! wall-shape.js groundBottom (draw/wall_shape.rs). Expected values come from the JavaScript (BimCraft 0.17.0), recorded in
//! data/wall_shape_oracle.json by:
//!   node tests/wall_shape_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::draw::wall_shape::{GROUND_STEP, ground_bottom};
use common_e::{close, f, load};
use serde_json::json;

/// The same ground formulas as the oracle's
fn ground(name: &str) -> Box<dyn Fn(f64, f64) -> Option<f64>> {
    match name {
        "flat" => Box::new(|_, _| Some(0.0)),
        "plane" => Box::new(|x, y| Some(100.0 + 0.05 * x - 0.02 * y)),
        "steep" => Box::new(|x, _| Some(-300.0 + 0.3 * x)),
        "none" => Box::new(|_, _| None),
        "hole" => Box::new(|x, _| if x > 2000.0 && x < 3000.0 { None } else { Some(50.0 + 0.1 * x) }),
        "stairs" => Box::new(|x, _| Some(40.0 * (x / 450.0).floor())),
        "valley" => Box::new(|x, _| Some(0.0001 * (x - 2500.0) * (x - 2500.0) - 200.0)),
        "noisy" => Box::new(|x, y| Some(25.0 * (x / 130.0).sin() + 0.03 * y)),
        "late" => Box::new(|x, _| if x < 800.0 { None } else { Some(300.0) }),
        other => panic!("{other}"),
    }
}

#[test]
fn ground_bottom_matches_the_javascript() {
    let d = load("wall_shape_oracle.json");
    let mut lines = 0;
    for e in d["cases"].as_array().unwrap() {
        let w = &e["wall"];
        let (a, b) = ([f(&w["a"][0]), f(&w["a"][1])], [f(&w["b"][0]), f(&w["b"][1])]);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let step = if e["step"].is_null() { GROUND_STEP } else { f(&e["step"]) };
        let g = ground(e["ground"].as_str().unwrap());
        let got = ground_bottom(a, b, len, f(&w["baseOffset"]), &*g, step);
        lines += usize::from(got.is_some());
        close(&json!({ "ok": got }), &e["out"], &format!("{} {:?}", e["ground"], w));
    }
    assert!(lines > 250);
}
