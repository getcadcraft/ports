//! plan-cad.js (BimCraft 0.17.0): grayRgb, rgbInt, hexInt, endVars, endBlocks. Expected values come from the JavaScript, recorded in
//! data/fp20_b2_plan_cad_oracle.json by:
//!   node tests/fp20_b2_plan_cad_oracle.mjs tests/data <scratch dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::plan_cad_pure as pc;
use common_e::{close, load};
use serde_json::json;

fn num(s: &str) -> f64 {
    match s {
        "Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        "NaN" => f64::NAN,
        _ => s.parse().unwrap(),
    }
}

#[test]
fn colours_become_integers_as_in_the_javascript() {
    let d = load("fp20_b2_plan_cad_oracle.json");
    for r in d["gray"].as_array().unwrap() {
        assert_eq!(i64::from(pc::gray_rgb(num(r["g"].as_str().unwrap()))), r["v"].as_i64().unwrap(), "grayRgb {}", r["g"]);
    }
    for r in d["rgb"].as_array().unwrap() {
        let c: Vec<f64> = r["c"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
        assert_eq!(i64::from(pc::rgb_int([c[0], c[1], c[2]])), r["v"].as_i64().unwrap(), "rgbInt {}", r["c"]);
    }
    let mut some = 0;
    for r in d["hex"].as_array().unwrap() {
        let got = pc::hex_int(r["s"].as_str().unwrap());
        some += usize::from(got.is_some());
        assert_eq!(got.map(i64::from), r["v"].as_i64(), "hexInt {}", r["s"]);
    }
    assert_eq!(some, 7);
}

#[test]
fn dimension_ends_become_style_variables_and_blocks_as_in_the_javascript() {
    let d = load("fp20_b2_plan_cad_oracle.json");
    for r in d["vars"].as_array().unwrap() {
        close(
            &pc::end_vars(r["kind"].as_str().unwrap(), r["size"].as_f64().unwrap()),
            &r["v"],
            &format!("endVars {} {}", r["kind"], r["size"]),
        );
    }
    let mut named = 0;
    for r in d["blocks"].as_array().unwrap() {
        let got = pc::end_blocks(r["kind"].as_str().unwrap());
        named += usize::from(got.as_array().is_some_and(|a| !a.is_empty()));
        close(&got, &r["v"], &format!("endBlocks {}", r["kind"]));
    }
    assert_eq!(named, 6);
    assert_eq!(pc::end_blocks("tick"), json!([]));
}
