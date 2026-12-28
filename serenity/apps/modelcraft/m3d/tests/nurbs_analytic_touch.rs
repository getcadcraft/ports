//! JS-oracle test for the 0.17 `intersectSS` deltas of `cc_m3d::nurbs_analytic` (nurbs/analytic.js of the 0.17.0 tree): a TOUCH
//! (`{ curves: [], touch: 1 }`: a plane on a cylinder's ruling or on a torus's top circle, two parallel cylinders tangent along a
//! ruling) and a plane clear of a torus. Expected values are Node output (`data/nurbs_analytic_touch_oracle.json`), made with
//!   node oracle_touch.mjs tests/data/nurbs_analytic_oracle.json > tests/data/nurbs_analytic_touch_oracle.json
//! which re-runs every `iss` input of the 0.16 oracle through the 0.17 JS and keeps the answers that changed, plus extra planes
//! on a torus. Floats to 1e-9.

use cc_m3d::nurbs_analytic::{ACurve, ASurf, SsOut, intersect_ss};
use serde_json::Value;

const ORACLE: &str = include_str!("data/nurbs_analytic_touch_oracle.json");

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn p3(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn surf_rec(v: &Value) -> ASurf {
    let (o, x, y, z) = (p3(&v["o"]), p3(&v["x"]), p3(&v["y"]), p3(&v["z"]));
    match v["kind"].as_str().unwrap_or("") {
        "plane" => ASurf::plane(o, x, y, p3(&v["n"])),
        "cylinder" => ASurf::cylinder(o, x, y, z, num(&v["r"])),
        "cone" => ASurf::cone(o, x, y, z, num(&v["a"])),
        "sphere" => ASurf::sphere(o, x, y, z, num(&v["r"])),
        _ => ASurf::torus(o, x, y, z, num(&v["R"]), num(&v["r"]), v["pc"].as_f64().unwrap_or(0.0)),
    }
}
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1.0)
}
fn close3(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|k| close(a[k], b[k]))
}

#[test]
fn touch_and_clear_torus_match_js() {
    let want: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let cases = list(&want["cases"]);
    assert!(cases.len() >= 14);
    let mut touches = 0;
    for (i, c) in cases.iter().enumerate() {
        let got = intersect_ss(&surf_rec(&c["in"]["s1"]), &surf_rec(&c["in"]["s2"]), num(&c["in"]["eps"]));
        let w = &c["out"];
        match got {
            Ok(SsOut::Touch) => {
                touches += 1;
                assert_eq!(w["touch"].as_i64(), Some(1), "#{i}");
                assert!(list(&w["curves"]).is_empty(), "#{i}");
            }
            Ok(SsOut::Same(s)) => assert_eq!(w["same"].as_i64(), Some(i64::from(s)), "#{i}"),
            Ok(SsOut::Curves(cs)) => {
                assert_eq!(w["touch"].as_i64().unwrap_or(0), 0, "#{i}");
                let wc = list(&w["curves"]);
                assert_eq!(cs.len(), wc.len(), "#{i}: curves");
                for (g, x) in cs.iter().zip(&wc) {
                    assert_eq!(g.kind(), x["kind"].as_str().unwrap_or(""), "#{i}");
                    match g {
                        ACurve::Line { p, d } => assert!(close3(*p, p3(&x["p"])) && close3(*d, p3(&x["d"])), "#{i}: line"),
                        ACurve::Circle { c, x: cx, y, a, b } | ACurve::Ellipse { c, x: cx, y, a, b } => {
                            assert!(close3(*c, p3(&x["c"])) && close3(*cx, p3(&x["x"])) && close3(*y, p3(&x["y"])), "#{i}: conic");
                            assert!(close(*a, num(&x["a"])) && close(*b, num(&x["b"])), "#{i}: radii");
                        }
                        _ => {}
                    }
                }
            }
            Err(e) => assert_eq!(w["refuse"].as_str(), Some(e.why.as_str()), "#{i}"),
        }
    }
    assert!(touches >= 8, "touches: {touches}");
}
