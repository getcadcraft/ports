//! tube-profile.js (0.17.0) against the JS: `node tests/tube_profile_oracle.mjs <partcraft-0.17.0>/app > tests/data/tube_profile_oracle.json`.

mod p1common;

use cc_part::tube_profile as t;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/tube_profile_oracle.json");

#[test]
fn tube_profile_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad = Vec::new();
    let mut compared = 0;
    for c in root["cases"].as_array().expect("cases") {
        let f = &c["f"];
        let i = c["i"].as_i64().unwrap_or(-1);
        let tag = |s: &str| format!("#{i} {s}");
        macro_rules! chk {
            ($k:expr, $got:expr) => {
                if c[$k].get("threw").is_none() {
                    compared += 1;
                    same(&c[$k], &$got, &tag($k), &mut bad);
                }
            };
        }
        let p = &c["preds"];
        let preds = json!({"outer": t::tube_outer(f), "inner": t::tube_inner(f), "oval": t::tube_oval(f), "profiled": t::tube_profiled(f),
            "ends": t::tube_ends_allowed(f), "rounded": t::tube_rounded(f), "poly": t::tube_polygonal(f), "exact": t::tube_exact(f), "size": cc_part::jv::num(t::tube_outer_size(f))});
        let _ = 0;
        same(p, &preds, &tag("preds"), &mut bad);
        // a JS throw (an inside missing from a spec) is not compared
        let thrown = c["specs"].get("threw").is_some() || c["wall"].get("threw").is_some();
        chk!("specs", t::tube_specs(f));
        chk!("problem", t::tube_problem(f).map_or(Value::Null, |s| json!(s)));
        chk!("wall", cc_part::jv::num(t::tube_wall(f)));
        let sweep = f.get("sweep").and_then(Value::as_f64).unwrap_or(360.0);
        let start = f.get("start").and_then(Value::as_f64).unwrap_or(0.0);
        chk!("volume", cc_part::jv::num(t::tube_volume(f, sweep, start)));
        chk!("wallmax", cc_part::jv::num(t::ellipse_wall_max(f)));
        let mut g = f.clone();
        if g.get("wall").is_none() {
            g["wall"] = json!(2);
        }
        chk!("fit", cc_part::jv::num(t::tube_fit_bore(&g)));
        if !thrown {
            chk!("loop", Value::Array(t::tube_loop(f, None, None)));
            let specs = t::tube_specs(f);
            let r = |s: &Value, tag: &str| {
                let p = t::tube_points(&t::tube_outline(s, tag), 24.0);
                match (p.first(), p.last()) {
                    (Some(a), Some(z)) => {
                        json!({"n": p.len(), "first": [cc_part::jv::num(a[0]), cc_part::jv::num(a[1])], "last": [cc_part::jv::num(z[0]), cc_part::jv::num(z[1])], "sum": cc_part::jv::num(p.iter().fold(0.0, |s, q| s + q[0] * 3.0 + q[1]))})
                    }
                    _ => json!({"n": 0, "sum": 0}),
                }
            };
            chk!(
                "points",
                json!({"outer": r(&specs["outer"], "side"), "inner": if specs["inner"].is_null() { Value::Null } else { r(&specs["inner"], "inner") }})
            );
            chk!(
                "outline",
                json!({"outer": Value::Array(t::tube_outline(&specs["outer"], "side")),
                "inner": if specs["inner"].is_null() { Value::Null } else { Value::Array(t::tube_outline(&specs["inner"], "inner")) }})
            );
            chk!("sides", Value::Array(t::tube_sides(f, [1.0, 2.0, 3.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0], -1.0)));
        }
    }
    for q in root["per"].as_array().expect("per") {
        let got = t::ellipse_perimeter(q["a"].as_f64().unwrap_or(f64::NAN), q["b"].as_f64().unwrap_or(f64::NAN));
        same(&q["p"], &cc_part::jv::num(got), "perimeter", &mut bad);
    }
    let k = &root["consts"];
    same(&k["TUBE_OUTERS"], &json!(t::TUBE_OUTERS), "outers", &mut bad);
    same(&k["TUBE_INNERS"], &json!(t::TUBE_INNERS), "inners", &mut bad);
    same(&k["TUBE_OVALS"], &json!(t::TUBE_OVALS), "ovals", &mut bad);
    same(&k["LEAST"], &json!(t::TUBE_LEAST_WALL), "least", &mut bad);
    assert!(compared > 300, "compared {compared}");
    report("tube_profile", &bad);
}
