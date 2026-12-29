//! boardpanel.js and boardopenings.js (0.17.0) against the JS: `node tests/boardpanel_oracle.mjs <partcraft-0.17.0>/app > tests/data/boardpanel_oracle.json`.
//! A long list of openings is saved as a summary (count, corners, sums of coordinates and areas, first and last polygon), which is summed the same way here.

mod p1common;

use cc_part::boardopenings as o;
use cc_part::boardpanel as b;
use cc_part::jv;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/boardpanel_oracle.json");

fn un(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "NaN" => jv::num(f64::NAN),
        Value::String(s) if s == "Inf" => jv::num(f64::INFINITY),
        Value::String(s) if s == "-Inf" => jv::num(f64::NEG_INFINITY),
        Value::Array(a) => Value::Array(a.iter().map(un).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), un(x))).collect()),
        other => other.clone(),
    }
}
fn pts(v: &Value) -> Vec<[f64; 2]> {
    jv::arr(Some(v)).iter().map(|p| [jv::as_num(p.get(0)).unwrap_or(f64::NAN), jv::as_num(p.get(1)).unwrap_or(f64::NAN)]).collect()
}
fn poly_json(p: &[[f64; 2]]) -> Value {
    json!(p.iter().map(|q| json!([q[0], q[1]])).collect::<Vec<_>>())
}
fn summary(list: &[Vec<[f64; 2]>]) -> Value {
    let (mut verts, mut sx, mut sy, mut sxx, mut sa) = (0usize, 0.0, 0.0, 0.0, 0.0);
    for p in list {
        verts += p.len();
        for q in p {
            sx += q[0];
            sy += q[1];
            sxx += q[0] * q[0] + 2.0 * q[1] * q[1];
        }
        sa += o::poly_area(p);
    }
    json!({"n": list.len(), "verts": verts, "sx": sx, "sy": sy, "sxx": sxx, "sa": sa,
        "first": list.first().map_or(Value::Null, |p| poly_json(p)), "last": list.last().map_or(Value::Null, |p| poly_json(p))})
}

#[test]
fn boardpanel_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let mut plans_ok = 0;
    let mut plans_err = 0;
    for (n, c) in root["plans"].as_array().expect("plans").iter().enumerate() {
        if c["out"].get("threw").is_some() {
            continue;
        }
        let f = un(&c["f"]);
        let sides = c["sides"].as_f64().unwrap_or_else(|| b::board_sides(64.0));
        let want = &c["out"];
        match b::board_plan(&f, sides) {
            Err(e) => {
                plans_err += 1;
                same(&want["err"], &e, &format!("#{n} err {f}"), &mut bad);
            }
            Ok(plan) => {
                plans_ok += 1;
                let mut got = plan.to_json();
                // a summarised opening list is summarised the same way
                if want["openings"].is_object() {
                    jv::set(&mut got, "openings", summary(&plan.openings));
                }
                same(want, &got, &format!("#{n} plan {f}"), &mut bad);
            }
        }
    }
    assert!(plans_ok > 250 && plans_err > 100, "{plans_ok} plans, {plans_err} refusals");
    for c in root["problems"].as_array().expect("problems") {
        let got = o::openings_problem(&un(&c["o"])).unwrap_or(Value::Null);
        same(&c["out"], &got, &format!("openingsProblem {}", c["o"]), &mut bad);
    }
    for c in root["polys"].as_array().expect("polys") {
        let p = pts(&c["p"]);
        same(&c["area"], &json!(o::poly_area(&p)), &format!("polyArea {}", c["p"]), &mut bad);
        same(&c["width"], &json!(o::poly_width(&p)), &format!("polyWidth {}", c["p"]), &mut bad);
    }
    for c in root["seg"].as_array().expect("seg") {
        let p = pts(&c["p"]);
        let (a, bb) = (pts(&json!([c["a"]]))[0], pts(&json!([c["b"]]))[0]);
        same(&c["out"], &json!(o::poly_seg_dist(&p, a, bb)), &format!("polySegDist {} {} {}", c["p"], c["a"], c["b"]), &mut bad);
    }
    for c in root["uses"].as_array().expect("uses") {
        if !c["out"].is_null() {
            same(&c["out"], &json!(b::uses_board_openings(&c["p"])), &format!("usesBoardOpenings {}", c["p"]), &mut bad);
        }
    }
    for c in root["sides"].as_array().expect("sides") {
        let r = c["r"].as_f64().unwrap_or(64.0);
        same(&c["out"], &json!(b::board_sides(r)), &format!("boardSides {r}"), &mut bad);
    }
    for c in root["outl"].as_array().expect("outl") {
        let a: Vec<f64> = jv::arr(Some(&c["a"])).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
        same(&c["out"], &json!(b::inside_outline(a[0], a[1], a[2], a[3], a[4])), &format!("insideOutline {}", c["a"]), &mut bad);
    }
    for c in root["idx"].as_array().expect("idx") {
        let a: Vec<f64> = jv::arr(Some(&c["a"])).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
        same(&c["out"], &json!(b::screw_indices(a[0], a[1], a[2])), &format!("screwIndices {}", c["a"]), &mut bad);
    }
    report("boardpanel", &bad);
}
