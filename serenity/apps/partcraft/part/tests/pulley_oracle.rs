//! pulley.js (0.17.0) against the JS: `node tests/pulley_oracle.mjs <partcraft-0.17.0>/app > tests/data/pulley_oracle.json`.

mod p1common;

use cc_part::hardware::{KNOB_SCREWS, PULLEY_SHAFTS, screw};
use cc_part::jv;
use cc_part::pulley as p;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/pulley_oracle.json");

fn tap(name: &str) -> Option<f64> {
    screw(name).map(|s| s.tap)
}

#[test]
fn pulley_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let mut compared = 0;
    for c in root["cases"].as_array().expect("cases") {
        let f = &c["f"];
        let i = c["i"].as_i64().unwrap_or(-1);
        macro_rules! chk {
            ($k:expr, $got:expr) => {
                if c[$k].get("threw").is_none() {
                    compared += 1;
                    same(&c[$k], &$got, &format!("#{i} {}", $k), &mut bad);
                }
            };
        }
        chk!("problem", p::pulley_problem(f, &tap, &PULLEY_SHAFTS, &KNOB_SCREWS).unwrap_or(Value::Null));
        chk!("geometry", p::pulley_geometry(f, &tap));
        chk!("facts", p::pulley_facts(f, &tap));
        chk!("tooth", p::tooth_groove(f).value());
        chk!("belt", p::belt_facts(f));
        chk!("drive", p::drive_facts(f));
        chk!("mate", p::mate_pulley(f));
        chk!("profile", json!(p::profile_of(f)));
        let mut g = f.clone();
        jv::set(&mut g, "type", json!("hardware"));
        jv::set(&mut g, "kind", json!("pulley"));
        chk!("turn", json!([jv::num(p::pulley_turn_of(&g)), p::pulley_turned(&g)]));
        let mut keys: Vec<&str> = p::PULLEY_FIELDS.to_vec();
        keys.extend(["ropeD", "toothR", "other"]);
        chk!("shows", Value::Array(keys.iter().map(|k| json!(p::pulley_shows(f, k))).collect()));
        if c.get("range").is_some() {
            chk!("range", p::curve_depth_range(f).map_or(Value::Null, |(a, b)| json!({"min": a, "max": b})));
            let ro = (jv::n(f, "beltTeeth") * jv::n(f, "beltPitch") / std::f64::consts::PI) / 2.0 - jv::n(f, "pitchOffset");
            chk!("chain", p::curve_chain_value(ro, f, None));
            chk!("chain2", p::curve_chain_value(ro, f, Some(1.1)));
        }
    }
    for c in root["switches"].as_array().expect("switches") {
        let mut g = c["f"].clone();
        let v = c["v"].as_str().unwrap_or("");
        match c["op"].as_str().unwrap_or("") {
            "groove" => p::pulley_groove_switch(&mut g, v),
            "form" => p::pulley_form_switch(&mut g, v),
            _ => p::pulley_profile_set(&mut g, v),
        }
        compared += 1;
        same(&c["out"], &g, &format!("switch {} {v}", c["op"]), &mut bad);
    }
    for c in root["parts"].as_array().expect("parts") {
        let got = json!([p::uses_pulley(&c["p"]), p::uses_belt_drive(&c["p"]), p::uses_pulley_teeth(&c["p"])]);
        same(&c["out"], &got, "parts", &mut bad);
    }
    for c in root["bl"].as_array().expect("bl") {
        let got = p::belt_length(jv::n(c, "a"), jv::n(c, "b"), jv::n(c, "c"));
        same(&c["out"], &jv::num(got), "belt_length", &mut bad);
    }
    same(&root["defaults"], &p::pulley_defaults(), "defaults", &mut bad);
    same(&root["curve"], &p::pulley_curve_defaults(), "curve", &mut bad);
    same(&root["profiles"], &json!({"c2": p::pulley_profile("c2"), "c3": p::pulley_profile("c3")}), "profiles", &mut bad);
    let k = &root["consts"];
    same(&k["G"], &json!(p::PULLEY_GROOVES), "G", &mut bad);
    same(&k["F"], &json!(p::PULLEY_FORMS), "F", &mut bad);
    same(&k["T"], &p::pulley_teeth(), "T", &mut bad);
    same(&k["C"], &json!(p::PULLEY_CENTRES), "C", &mut bad);
    same(&k["CO"], &json!(p::PULLEY_COLLARS), "CO", &mut bad);
    same(&k["N"], &json!(p::PULLEY_NUMBERS), "N", &mut bad);
    same(&k["DF"], &json!(p::PULLEY_DRIVE_FITS), "DF", &mut bad);
    same(&k["BF"], &json!(p::PULLEY_BELT_FORMS), "BF", &mut bad);
    same(&k["FI"], &json!(&p::PULLEY_FIELDS[..]), "FI", &mut bad);
    same(&k["K"], &json!(p::PULLEY_PROFILE_KEYS), "K", &mut bad);
    same(&k["J"], &json!(p::CURVE_JOIN), "J", &mut bad);
    assert!(compared > 800, "compared {compared}");
    report("pulley", &bad);
}
