//! `RadialDropper` / `radialDrop` of cam-multiaxis.js against the JS (`tests/cam_rotary_drop_a2_oracle.mjs`). 1e-9.

mod a2_common;
use a2_common::replay;
use cc_part::cam_rotary_drop::{RadialDropper, radial_drop};
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_rotary_drop_a2_oracle.json");

fn nums(v: Option<&Value>) -> Vec<f64> {
    jv::arr(v).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect()
}
fn n(v: &Value, k: &str) -> f64 {
    jv::as_num(v.get(k)).unwrap_or(f64::NAN)
}

fn answer(f: &str, i: &Value) -> Result<Value, String> {
    if f != "radialDrop" {
        return Err(format!("unknown fn {f}"));
    }
    let m = i.get("mesh").cloned().unwrap_or(Value::Null);
    let pos = nums(m.get("positions"));
    let idx: Vec<u32> = nums(m.get("indices")).iter().map(|x| *x as u32).collect();
    let (ay, az, rb) = (n(i, "ay"), n(i, "az"), n(i, "Rb"));
    let mut d = RadialDropper::new(&pos, &idx, ay, az, rb);
    let mut out = Vec::new();
    for th in [0.0, 0.4, std::f64::consts::PI / 2.0, 2.5, -1.2, std::f64::consts::PI] {
        for x in [-5.0, -0.5, 0.0, 1.3, 2.9, 5.0, 7.7, 10.0, 10.6, 25.0] {
            out.push(Value::Array(vec![
                jv::num(x),
                jv::num(th),
                jv::num(d.drop(x, th)),
                jv::num(radial_drop(&pos, &idx, ay, az, rb, x, th)),
            ]));
        }
    }
    Ok(Value::Array(out))
}

#[test]
fn rotary_drop_matches_the_js() {
    let (n, bad) = replay(DATA, &answer);
    assert!(n >= 24, "cases: {n}");
    assert!(bad.is_empty(), "{} differ, first: {:#?}", bad.len(), bad.iter().take(6).collect::<Vec<_>>());
}
