//! spring.js and spring-mesh.js (0.17.0) against the JS: `node tests/spring_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/spring_oracle.json`.
//! The solids were built under node on the real manifold-3d wasm and are compared by volume, triangle and vertex counts, bounds and surface area.
//! The oracle runs without a catalog, so a material's name is its key `study.mat.<id>`, which is what `spring_modulus_with` is given here.

mod p1common;

use cc_part::jv;
use cc_part::spring as s;
use p1common::{report, same, solid_summary};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/spring_oracle.json");

fn un(v: &Value) -> Value {
    match v {
        Value::String(t) if t == "NaN" => jv::num(f64::NAN),
        Value::String(t) if t == "Inf" => jv::num(f64::INFINITY),
        Value::String(t) if t == "-Inf" => jv::num(f64::NEG_INFINITY),
        Value::Array(a) => Value::Array(a.iter().map(un).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), un(x))).collect()),
        other => other.clone(),
    }
}
fn pts(v: &[[f64; 2]]) -> Value {
    json!(v.iter().map(|q| q.map(jv::num)).collect::<Vec<_>>())
}
fn pts_in(v: &Value) -> Vec<[f64; 2]> {
    jv::arr(Some(v)).iter().map(|p| [p[0].as_f64().unwrap_or(f64::NAN), p[1].as_f64().unwrap_or(f64::NAN)]).collect()
}

#[test]
fn spring_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let c = &root["consts"];
    same(&c["SPRING_KINDS"], &json!(s::SPRING_KINDS), "SPRING_KINDS", &mut bad);
    same(&c["SPRING_FORMS"], &json!(s::SPRING_FORMS), "SPRING_FORMS", &mut bad);
    same(&c["SPRING_FIELDS"], &json!(s::SPRING_FIELDS), "SPRING_FIELDS", &mut bad);
    same(&c["SPRING_DEFAULTS"], &s::spring_defaults(), "SPRING_DEFAULTS", &mut bad);
    same(
        &c["SPRING_MAX"],
        &json!({"turns": s::SPRING_MAX_TURNS, "bends": s::SPRING_MAX_BENDS, "arms": s::SPRING_MAX_ARMS, "size": s::SPRING_MAX_SIZE}),
        "SPRING_MAX",
        &mut bad,
    );
    let feats = root["feats"].as_array().expect("feats");
    let mut done = 0;
    for (n, call) in root["calls"].as_array().expect("calls").iter().enumerate() {
        if call["out"].get("threw").is_some() {
            continue;
        }
        let f = un(&feats[call["i"].as_u64().unwrap_or(0) as usize]);
        let arg = &call["arg"];
        let name = call["fn"].as_str().unwrap_or("");
        let num = arg.as_f64().unwrap_or(f64::NAN);
        let got: Value = match name {
            "springProblem" => s::spring_problem(&f).unwrap_or(Value::Null),
            "springGap" => s::spring_gap(&f).map_or(Value::Null, jv::num),
            "springWarnings" => s::spring_warnings(&f),
            "springShape" => s::spring_shape(&f).to_json(),
            "springStiffness" => s::spring_stiffness(&f, num),
            "armClearances" => {
                let (a, r) = s::arm_clearances(&f);
                json!({"arms": jv::num(a), "ring": jv::num(r)})
            }
            "serpentineLength" => json!(jv::num(s::serpentine_length(&f))),
            "spiralPitch" => json!(jv::num(s::spiral_pitch(&f))),
            "spiralStart" => json!(jv::num(s::spiral_start(&f))),
            "springShows" => json!(s::spring_shows(&f, arg.as_str().unwrap_or(""))),
            "springWords" => json!(s::spring_warning_parts(&f).iter().map(|x| x.0).collect::<Vec<_>>()),
            "usesSpring" => json!(s::uses_spring(&f)),
            "spiralLine" => pts(&s::spiral_line(&f, num)),
            "serpentineLine" => pts(&s::serpentine_line(&f)),
            "leafLine" => pts(&s::leaf_line(&f, num as usize)),
            "armLine" => pts(&s::arm_line(&f, num as usize)),
            "springModulus" => s::spring_modulus_with(&f, &|id| format!("study.mat.{id}")).to_json(),
            other => {
                bad.push(format!("call {n}: unknown function {other}"));
                continue;
            }
        };
        // springWords answers the texts: the oracle has no catalog, so it answers the keys, as asked for above
        done += 1;
        same(&call["out"], &got, &format!("#{n} {name} {arg} {f}"), &mut bad);
    }
    assert!(done > 800, "only {done} calls compared");
    let mut solids = 0;
    for sd in root["solids"].as_array().expect("solids") {
        if sd["out"].get("threw").is_some() {
            continue;
        }
        let f = un(&sd["f"]);
        let res = sd["res"].as_u64().unwrap_or(16) as usize;
        solids += 1;
        same(&sd["out"], &solid_summary(&s::spring_solid(&f, res)), &format!("solid res {res} {f}"), &mut bad);
    }
    assert!(solids >= 40, "only {solids} solids compared");
    for st in root["strips"].as_array().expect("strips") {
        if st["out"].get("threw").is_some() {
            continue;
        }
        let got = s::strip_outline(&pts_in(&st["pts"]), st["w"].as_f64().unwrap_or(f64::NAN));
        same(&st["out"], &pts(&got), &format!("stripOutline {}", st["pts"]), &mut bad);
    }
    report("spring", &bad);
}
