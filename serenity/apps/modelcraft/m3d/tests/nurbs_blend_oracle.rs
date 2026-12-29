//! JS-oracle test for `cc_m3d::nurbs_blend` (nurbs/blend.js of the 0.17.0 tree, run under Node): `rolling_ball` (planes, a slanted plane,
//! a bicubic bump; both signs of each face and of the side; given and default (u, v); a ball too big; a parallel tangent), `arc_in`, the
//! conic, curvature and tangent sections at five stations, `norm_points` and `norm_points_closed` over 17 point sets and both laws (with
//! their refusals) and `law_at` / `law_slope_at` at eleven places each. Expected values are the Node output (`data/nurbs_blend_oracle.json`):
//!   JSAPP=<app folder of the 0.17.0 JS> node g_blend.mjs > tests/data/nurbs_blend_oracle.json
//! Numbers agree to 1e-9; error codes and their variables exactly.

mod nurbs_g3_util;

use cc_m3d::nurbs_blend as b;
use cc_m3d::nurbs_curve::Curve;
use cc_m3d::nurbs_trim::{Fail, FailVar};
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_blend_oracle.json");

fn cj(c: &Curve) -> Value {
    json!({ "deg": c.deg, "knots": c.knots, "cvs": c.cvs, "w": c.w })
}
fn opt(v: &Value) -> Option<[f64; 2]> {
    if v.is_null() { None } else { Some([num(&v[0]), num(&v[1])]) }
}
fn fail_json(e: &Fail) -> Value {
    let mut vars = serde_json::Map::new();
    for (k, v) in &e.vars {
        vars.insert(
            (*k).to_string(),
            match v {
                FailVar::Num(x) => json!(x),
                FailVar::Text(s) => json!(s),
            },
        );
    }
    json!({ "err": e.code, "vars": if vars.is_empty() { Value::Null } else { Value::Object(vars) } })
}
fn station(v: &Value) -> b::Station {
    b::Station {
        t: p3(&v["T"]),
        n_a: p3(&v["nA"]),
        n_b: p3(&v["nB"]),
        p_a: p3(&v["pA"]),
        p_b: p3(&v["pB"]),
        uv_a: opt(&v["uvA"]).unwrap_or([0.0; 2]),
        uv_b: opt(&v["uvB"]).unwrap_or([0.0; 2]),
    }
}
fn law_json(l: &b::Law) -> Value {
    json!({ "t": l.t, "r": l.r, "law": l.law, "slope": l.slope, "zeroStart": l.zero_start, "zeroEnd": l.zero_end, "closed": if l.closed { json!(true) } else { Value::Null } })
}

#[test]
fn rolling_ball_matches_js() {
    let want = parse(ORACLE);
    for c in list(&want["balls"]) {
        let name = c["name"].as_str().unwrap_or("?");
        let o = &c["o"];
        let bo = b::BallOpts {
            uv_a: opt(&o["uvA"]),
            uv_b: opt(&o["uvB"]),
            s_a: o["sA"].as_f64().unwrap_or(1.0),
            s_b: o["sB"].as_f64().unwrap_or(1.0),
            size: o["size"].as_f64().unwrap_or(100.0),
        };
        let got = b::rolling_ball(&surf(&c["A"]), &surf(&c["B"]), p3(&c["E"]), p3(&c["T"]), num(&c["r"]), num(&c["sigma"]), &bo);
        let g = &c["g"];
        match got {
            None => assert!(g.is_null(), "{name}: JS found a ball"),
            Some(x) => {
                let j = json!({ "c": x.c, "pA": x.p_a, "pB": x.p_b, "uvA": x.uv_a, "uvB": x.uv_b, "okA": x.ok_a, "okB": x.ok_b, "nA": x.n_a, "nB": x.n_b });
                same(name, &j, g);
            }
        }
    }
}

#[test]
fn arc_in_matches_js() {
    let want = parse(ORACLE);
    for c in list(&want["arcs"]) {
        let got = b::arc_in(p3(&c["c"]), p3(&c["x"]), p3(&c["y"]), num(&c["r"]), num(&c["th"]), c["n"].as_u64().unwrap_or(1) as usize);
        same("arcIn", &cj(&got), &c["g"]);
    }
}

#[test]
fn sections_match_js() {
    let want = parse(ORACLE);
    let sts: Vec<b::Station> = list(&want["stations"]).iter().map(station).collect();
    let floor = surf(
        &json!({ "degU": 1, "degV": 1, "knotsU": [0, 0, 20, 20], "knotsV": [0, 0, 20, 20], "cvs": [[[0, 0, 0], [0, 20, 0]], [[20, 0, 0], [20, 20, 0]]], "w": null }),
    );
    let wall = surf(
        &json!({ "degU": 1, "degV": 1, "knotsU": [0, 0, 20, 20], "knotsV": [0, 0, 20, 20], "cvs": [[[0, 0, 0], [0, 0, 20]], [[0, 20, 0], [0, 20, 20]]], "w": null }),
    );
    let bump = {
        let mut cvs = Vec::new();
        for i in 0..4 {
            let mut row = Vec::new();
            for j in 0..4 {
                row.push(json!([i as f64 * 6.0, j as f64 * 6.0, (i as f64 * 0.9 + 0.3).sin() * (j as f64 * 0.7).cos() * 1.5]));
            }
            cvs.push(row);
        }
        surf(
            &json!({ "degU": 3, "degV": 3, "knotsU": [0, 0, 0, 0, 1, 1, 1, 1], "knotsV": [0, 0, 0, 0, 1, 1, 1, 1], "cvs": cvs, "w": null }),
        )
    };
    let wall_b = surf(
        &json!({ "degU": 1, "degV": 1, "knotsU": [0, 0, 18, 18], "knotsV": [0, 0, 18, 18], "cvs": [[[-1.0, 0.0, 1.0], [-1.0 + 0.18, 18.0, 1.0]], [[-1.0, 0.0, 19.0], [-1.0 + 0.18, 18.0, 19.0]]], "w": null }),
    );
    for s in list(&want["secs"]) {
        let (i, k) = (s["i"].as_u64().unwrap_or(0) as usize, s["k"].as_str().unwrap_or(""));
        let st = &sts[i];
        let g = &s["g"];
        let got: Option<Value> = match k {
            "conic" => b::conic_section(st, 0.5).map(|c| cj(&c)),
            "conic2" => b::conic_section(st, 0.2).map(|c| cj(&c)),
            "curv" => b::curvature_section(st, &floor, 1.0, &wall, 1.0).map(|c| cj(&c)),
            "curv-bump" => {
                let st2 = b::Station { uv_a: [0.3, 0.4], uv_b: [0.2, 0.7], ..*st };
                b::curvature_section(&st2, &bump, 1.0, &wall_b, -1.0).map(|c| cj(&c))
            }
            "tan1" => b::tangent_section(st, 1.0, None).map(tj),
            "tan2" => b::tangent_section(st, 2.5, None).map(tj),
            "tan-sharp" => b::tangent_section(st, 1.0, Some(true)).map(tj),
            "tan-notsharp" => b::tangent_section(st, 1.0, Some(false)).map(tj),
            _ => b::tangent_section(st, 1.0, None).map(tj),
        };
        match got {
            None => assert!(g.is_null(), "{k} at {i}: JS made a section"),
            Some(j) => same(&format!("{k} at {i}"), &j, g),
        }
    }
}
fn tj(t: b::Tangent) -> Value {
    let mut m = cj(&t.curve);
    m["maxWeight"] = json!(t.max_weight);
    m["sharp"] = json!(t.sharp);
    m
}

fn sets() -> Vec<(&'static str, Vec<b::RadiusPoint>)> {
    let p = |t: f64, radius: f64| b::RadiusPoint { t, radius, slope: None };
    let ps = |t: f64, radius: f64, s: f64| b::RadiusPoint { t, radius, slope: Some(s) };
    vec![
        ("one", vec![p(0.5, 3.0)]),
        ("two", vec![p(0.0, 2.0), p(1.0, 4.0)]),
        ("three", vec![p(0.0, 2.0), p(0.5, 6.0), p(1.0, 3.0)]),
        ("mono", vec![p(0.0, 1.0), p(0.3, 2.0), p(0.6, 5.0), p(1.0, 9.0)]),
        ("flat", vec![p(0.0, 3.0), p(0.5, 3.0), p(1.0, 3.0)]),
        ("zeros", vec![p(0.0, 0.0), p(1.0, 5.0)]),
        ("zeroEnds", vec![p(0.0, 0.0), p(0.5, 4.0), p(1.0, 0.0)]),
        ("allzero", vec![p(0.0, 0.0), p(1.0, 0.0)]),
        ("midzero", vec![p(0.5, 0.0)]),
        ("twice", vec![p(0.5, 1.0), p(0.5, 2.0)]),
        ("order", vec![p(0.6, 1.0), p(0.4, 2.0)]),
        ("neg", vec![p(0.5, -1.0)]),
        ("bigT", vec![p(1.5, 1.0)]),
        ("nan", vec![p(f64::NAN, 1.0)]),
        ("slope", vec![ps(0.0, 2.0, 0.0), ps(0.5, 5.0, 3.0), ps(1.0, 2.0, -1.0)]),
        ("badslope", vec![ps(0.0, 2.0, f64::NAN)]),
        ("zig", vec![p(0.0, 1.0), p(0.25, 5.0), p(0.5, 1.0), p(0.75, 5.0), p(1.0, 1.0)]),
        ("many", (0..33).map(|i| p(i as f64 / 33.0, 1.0 + i as f64)).collect()),
        ("max", (0..32).map(|i| p(i as f64 / 32.0, 1.0 + (i % 5) as f64)).collect()),
        ("empty", vec![]),
    ]
}

fn run_law(k: &str, closed: bool, lw: &str) -> Result<b::Law, Fail> {
    let all = sets();
    let pts = all.iter().find(|s| s.0 == k).map(|s| s.1.clone()).unwrap_or_default();
    if closed { b::norm_points_closed(&pts, 2.0, lw) } else { b::norm_points(&pts, 2.0, 3.0, lw) }
}

#[test]
fn laws_match_js() {
    let want = parse(ORACLE);
    let mut n = 0;
    for c in list(&want["laws"]) {
        let name = c["name"].as_str().unwrap_or("?");
        let parts: Vec<&str> = name.split(' ').collect();
        let got = if parts[1] == "badlaw" {
            if parts[0] == "n" {
                b::norm_points(
                    &[b::RadiusPoint { t: 0.0, radius: 2.0, slope: None }, b::RadiusPoint { t: 1.0, radius: 4.0, slope: None }],
                    2.0,
                    3.0,
                    "cubic",
                )
            } else {
                b::norm_points_closed(&[b::RadiusPoint { t: 0.0, radius: 2.0, slope: None }], 2.0, "cubic")
            }
        } else {
            run_law(parts[1], parts[0] == "c", parts[2])
        };
        match got {
            Ok(l) => {
                assert!(c["g"]["err"].is_null(), "{name}: JS refused with {}", c["g"]["err"]);
                let mut j = law_json(&l);
                if !l.closed {
                    j["closed"] = Value::Null;
                }
                let mut w = c["g"].clone();
                if w.get("closed").is_none() {
                    w["closed"] = Value::Null;
                }
                same(name, &j, &w);
            }
            Err(e) => same(name, &fail_json(&e), &c["g"]),
        }
        n += 1;
    }
    assert_eq!(n, 82);
}

#[test]
fn law_values_match_js() {
    let want = parse(ORACLE);
    for c in list(&want["at"]) {
        let (k, lw, closed) = (c["k"].as_str().unwrap_or(""), c["lw"].as_str().unwrap_or(""), c["closed"].as_bool().unwrap_or(false));
        let Ok(l) = run_law(k, closed, lw) else { panic!("{k} {lw} {closed}: Rust refused a law JS accepted") };
        let xs: Vec<f64> = list(&c["xs"]).iter().map(num).collect();
        let r: Vec<f64> = xs.iter().map(|x| b::law_at(&l, *x)).collect();
        let s: Vec<f64> = xs.iter().map(|x| b::law_slope_at(&l, *x)).collect();
        same(&format!("{k} {lw} {closed} lawAt"), &json!(r), &c["r"]);
        same(&format!("{k} {lw} {closed} lawSlopeAt"), &json!(s), &c["s"]);
    }
}
