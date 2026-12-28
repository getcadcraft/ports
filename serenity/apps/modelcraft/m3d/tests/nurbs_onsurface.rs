//! JS-oracle tests for `cc_m3d::nurbs_onsurface` (nurbs/onsurface.js of the 0.17.0 tree, run under Node): `traits`, `uv_at`,
//! `fit_on_surface` on a plane, a partial and a full cylinder, a full sphere (poles), a cone and a free-form Coons patch (two
//! points to a closed loop; seam, pole, off-patch, repeated, NaN, tolerance and count refusals), the G0 / G1 / G2 hand-over from
//! the end of an earlier curve at either end, `offset_on_surface` (both sides, a ring, a fold, running off, a corner) and
//! `clean_on` on untrusted records. Expected values are the Node output (`data/nurbs_onsurface_oracle.json`), made with
//!   node oracle_on.mjs > tests/data/nurbs_onsurface_oracle.json
//! (imports `app/nurbs/onsurface.js`, `construct.js`, `curve.js`, `fit.js`, `surface.js`). Floats to 1e-9.

mod nurbs_g3_util;

use cc_m3d::nurbs_json::curve_json;
use cc_m3d::nurbs_onsurface::*;
use cc_m3d::nurbs_trim::{Fail, FailVar};
use nurbs_g3_util::*;
use serde_json::{Map, Value, json};

const ORACLE: &str = include_str!("data/nurbs_onsurface_oracle.json");

fn pf(x: f64) -> Value {
    if x.is_nan() {
        json!("NaN")
    } else if x == f64::INFINITY {
        json!("Infinity")
    } else {
        json!(x)
    }
}
fn err_json(e: &Fail) -> Value {
    let mut vars = Map::new();
    for (k, v) in &e.vars {
        vars.insert(
            k.to_string(),
            match v {
                FailVar::Num(n) => pf(*n),
                FailVar::Text(t) => json!(t),
            },
        );
    }
    json!({ "err": e.code, "vars": Value::Object(vars) })
}
fn uvs(v: &Value) -> Vec<[f64; 2]> {
    list(v).iter().map(|q| [num(&q[0]), num(&q[1])]).collect()
}
fn fit_json(r: &OnSurfaceFit) -> Value {
    let mut m = Map::new();
    m.insert("curve".into(), curve_json(&r.curve));
    m.insert("uv".into(), Value::Array(r.uv.iter().map(|q| json!([q[0], q[1]])).collect()));
    m.insert("deviation".into(), json!(r.deviation));
    m.insert("closed".into(), json!(r.closed));
    m.insert("length".into(), json!(r.length));
    if !r.joints.is_empty() {
        m.insert(
            "joints".into(),
            Value::Array(
                r.joints
                    .iter()
                    .map(|j| json!({ "side": j.side, "k": j.k, "mine": j.mine, "percent": j.percent, "straight": j.straight }))
                    .collect(),
            ),
        );
    }
    json!({ "ok": Value::Object(m) })
}
fn on_json(o: &Option<On>) -> Value {
    match o {
        None => Value::Null,
        Some(o) => {
            let mut m = Map::new();
            m.insert("surface".into(), json!(o.surface));
            if let Some(uv) = &o.uv {
                m.insert("uv".into(), Value::Array(uv.iter().map(|q| json!([q[0], q[1]])).collect()));
                m.insert("closed".into(), json!(o.closed));
                m.insert("tol".into(), json!(o.tol));
                if let Some(t) = &o.start_to {
                    m.insert("startTo".into(), json!(t));
                    m.insert("startMatch".into(), json!(o.start_match));
                }
                if let Some(t) = &o.end_to {
                    m.insert("endTo".into(), json!(t));
                    m.insert("endMatch".into(), json!(o.end_match));
                }
            }
            Value::Object(m)
        }
    }
}

#[test]
fn traits_and_uv_at_match_the_js() {
    let o = parse(ORACLE);
    for t in list(&o["tr"]) {
        let n = t["n"].as_str().unwrap_or("");
        let tr = traits(&surf(&o["surfs"][n]));
        let got = json!({ "closedU": tr.closed_u, "closedV": tr.closed_v, "poles": tr.poles.iter().map(|p| json!([p[0], p[1], p[2]])).collect::<Vec<_>>(),
                          "size": tr.size, "ua": tr.ua, "ub": tr.ub, "va": tr.va, "vb": tr.vb });
        same(&format!("traits {n}"), &got, &t["r"]);
    }
    for u in list(&o["uvAts"]) {
        let sf = surf(&o["surfs"][u["n"].as_str().unwrap_or("")]);
        let got = match uv_at(&sf, p3(&u["p"]), num(&u["tol"])) {
            Ok(q) => json!({ "ok": [q[0], q[1]] }),
            Err(e) => err_json(&e),
        };
        same(&format!("uvAt {:?}", u["p"]), &got, &u["r"]);
    }
}

#[test]
fn fit_on_surface_matches_the_js() {
    let o = parse(ORACLE);
    let mut made = 0;
    for f in list(&o["fits"]) {
        let sf = surf(&o["surfs"][f["n"].as_str().unwrap_or("")]);
        let tol = f["o"]["tol"].as_f64().unwrap_or(0.01);
        let closed = f["o"]["closed"] == json!(true);
        let got = match fit_on_surface(&sf, &uvs(&f["uv"]), tol, closed, None, None) {
            Ok(r) => {
                made += 1;
                fit_json(&r)
            }
            Err(e) => err_json(&e),
        };
        same(&format!("fit {} {:?}", f["n"], f["o"]), &got, &f["r"]);
    }
    assert!(made >= 15);
}

#[test]
fn matched_ends_match_the_js() {
    let o = parse(ORACLE);
    let mut made = 0;
    for m in list(&o["matches"]) {
        let sf = surf(&o["surfs"][m["sn"].as_str().unwrap_or("")]);
        let base = curve(
            &o[match m["bn"].as_str().unwrap_or("") {
                "plane" => "base1",
                "cyl" => "base2",
                "free" => "base3",
                _ => "base4",
            }],
        );
        let cont = m["cont"].as_str().unwrap_or("G1");
        let em = EndMatch { curve: &base, end: m["end"].as_str().unwrap_or("end"), cont };
        let (s0, e0) = if m["where"] == json!("start") { (Some(&em), None) } else { (None, Some(&em)) };
        let got = match fit_on_surface(&sf, &uvs(&m["uv"]), 0.01, false, s0, e0) {
            Ok(r) => {
                made += 1;
                fit_json(&r)
            }
            Err(e) => err_json(&e),
        };
        same(&format!("match {} {} {}", m["bn"], cont, m["where"]), &got, &m["r"]);
    }
    assert!(made >= 20);
    // both ends, and a closed curve with a match
    let sf = surf(&o["surfs"]["plane"]);
    let base = curve(&o["base1"]);
    let a = EndMatch { curve: &base, end: "end", cont: "G1" };
    let b = EndMatch { curve: &base, end: "start", cont: "G0" };
    let got = match fit_on_surface(&sf, &[[0.6, 0.7]], 0.01, false, Some(&a), Some(&b)) {
        Ok(r) => fit_json(&r),
        Err(e) => err_json(&e),
    };
    same("both", &got, &o["both"]);
    let c = EndMatch { curve: &base, end: "end", cont: "G0" };
    let got = match fit_on_surface(&sf, &[[0.2, 0.2], [0.8, 0.2], [0.8, 0.8]], 0.01, true, Some(&c), None) {
        Ok(r) => fit_json(&r),
        Err(e) => err_json(&e),
    };
    same("closed match", &got, &o["closedm"]);
}

#[test]
fn offsets_match_the_js() {
    let o = parse(ORACLE);
    let mut made = 0;
    for f in list(&o["offs"]) {
        let n = f["n"].as_str().unwrap_or("");
        let sf = surf(&o["surfs"][n]);
        let cv = if f["ring"] == json!(true) {
            curve(&o["ring"])
        } else if f["corner"] == json!(true) {
            cc_m3d::nurbs_curve::polyline(&[[10.0, 10.0, 0.0], [50.0, 10.0, 0.0], [50.0, 50.0, 0.0]]).unwrap_or_else(|e| panic!("{e}"))
        } else if f["off"] == json!(true) {
            curve(&o["base1"])
        } else {
            curve(
                &o[match n {
                    "plane" => "base1",
                    "cyl" => "base2",
                    "free" => "base3",
                    _ => "base4",
                }],
            )
        };
        let tol = if f["tolX"] == json!(true) {
            0.1
        } else if f["tolBad"] == json!(true) {
            0.0
        } else {
            0.01
        };
        let got = match offset_on_surface(&sf, &cv, num(&f["d"]), tol) {
            Ok(r) => {
                made += 1;
                json!({ "ok": { "curve": curve_json(&r.curve), "deviation": r.deviation, "closed": r.closed, "length": r.length } })
            }
            Err(e) => err_json(&e),
        };
        same(&format!("offset {n} {}", f["d"]), &got, &f["r"]);
    }
    assert!(made >= 10);
}

#[test]
fn clean_on_matches_the_js() {
    let o = parse(ORACLE);
    for c in list(&o["cleanOns"]) {
        // the two long ones are summarised by the JS (their uv is not stored); the others go in as they are
        if c["x"]["big"].is_number() {
            continue;
        }
        same(&format!("cleanOn {:?}", c["x"]), &on_json(&clean_on(&c["x"])), &c["r"]);
    }
    for (i, n) in [(15usize, 1001usize), (16, 1000)] {
        let uv: Vec<Value> = (0..n).map(|k| json!([k, k])).collect();
        let x = if i == 16 { json!({ "surface": "s1", "uv": uv, "tol": 1000 }) } else { json!({ "surface": "s1", "uv": uv }) };
        let got = clean_on(&x);
        let want = &o["cleanOns"][i]["r"];
        if i == 15 {
            same(
                "big15",
                &json!({ "surface": got.as_ref().map(|g| g.surface.clone()), "hasUv": got.as_ref().map(|g| g.uv.is_some()) }),
                want,
            );
        } else {
            same(
                "big16",
                &json!({ "surface": got.as_ref().map(|g| g.surface.clone()), "n": got.as_ref().and_then(|g| g.uv.as_ref().map(|u| u.len())), "tol": got.as_ref().map(|g| g.tol) }),
                want,
            );
        }
    }
}
