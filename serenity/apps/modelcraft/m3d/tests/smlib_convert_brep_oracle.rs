//! JS-oracle test for `cc_m3d::smlib_convert_brep` (kernel-smlib/convert.js of the 0.17.0 tree, run under Node with the cc-nurbs JS
//! modules as `N`): `cc_brep` and `exact_measure` over boxes, a cylinder and a sphere made by cc-nurbs and written back as the
//! kernel's topology, a bilinear NURBS face the library recognises as a plane (flipped, or not), a free-form face, fitted B-spline
//! edges (their distance from the faces measured), edges and vertices that are too far apart, a torus, and every refusal. Expected
//! values are the Node output (`data/smlib_convert_brep_oracle.json`):
//!   JSAPP=<app folder of the 0.17.0 JS> SMTOPO=tests/data/smlib_convert_oracle.json node g_ccbrep.mjs > tests/data/smlib_convert_brep_oracle.json
//! Numbers agree to 1e-9; the refusal and its variables exactly. A surface or curve record is compared by the keys the JS gives it.

mod nurbs_g3_util;

use cc_m3d::nurbs_analytic::ACurve;
use cc_m3d::nurbs_brep::{Rec, measurable, measure};
use cc_m3d::smlib_convert_brep as cv;
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/smlib_convert_brep_oracle.json");

fn surf_json(r: &Rec) -> Value {
    match r {
        Rec::Nurbs => json!({ "kind": "nurbs" }),
        Rec::Analytic(a) => match a.kind.name() {
            "plane" => json!({ "kind": "plane", "o": a.o, "x": a.x, "y": a.y, "n": a.n }),
            "cylinder" => json!({ "kind": "cylinder", "o": a.o, "x": a.x, "y": a.y, "z": a.z, "r": a.r }),
            "sphere" => json!({ "kind": "sphere", "o": a.o, "x": a.x, "y": a.y, "z": a.z, "r": a.r }),
            "cone" => json!({ "kind": "cone", "o": a.o, "x": a.x, "y": a.y, "z": a.z, "a": a.a }),
            k => json!({ "kind": k, "o": a.o, "x": a.x, "y": a.y, "z": a.z, "R": a.big_r, "r": a.r }),
        },
    }
}
fn curve_json(c: &ACurve) -> Value {
    match c {
        ACurve::Line { p, d } => json!({ "kind": "line", "p": p, "d": d }),
        ACurve::Circle { c, x, y, a, b } => json!({ "kind": "circle", "c": c, "x": x, "y": y, "a": a, "b": b }),
        ACurve::Ellipse { c, x, y, a, b } => json!({ "kind": "ellipse", "c": c, "x": x, "y": y, "a": a, "b": b }),
        ACurve::Bspline(q) => {
            json!({ "kind": "bspline", "dev": q.dev, "curve": { "deg": q.curve.deg, "knots": q.curve.knots, "cvs": q.curve.cvs, "w": q.curve.w }, "fitted": q.fitted })
        }
        other => json!({ "kind": other.kind() }),
    }
}

#[test]
fn cc_brep_matches_js() {
    let want = parse(ORACLE);
    let mut n = 0;
    for c in list(&want["cases"]) {
        let name = c["name"].as_str().unwrap_or("?");
        let o = &c["opts"];
        let join = o["join"].as_f64().unwrap_or(1e-9);
        let exact_only = o["exactOnly"].as_bool().unwrap_or(false);
        let got = cv::cc_brep(&c["topo"], join, exact_only);
        let r = &c["r"];
        match got {
            Err(e) => {
                assert_eq!(r["refused"].as_str(), Some(e.why.as_str()), "{name}: refusal");
                if !r["vars"].is_null() {
                    same(&format!("{name}: vars"), &e.vars, &r["vars"]);
                }
            }
            Ok(x) => {
                assert!(r["refused"].is_null(), "{name}: JS refused with {}", r["refused"]);
                let b = &x.brep;
                // each surface record is compared on the keys the JS record has
                for (i, w) in list(&r["surfaces"]).iter().enumerate() {
                    let g = surf_json(&b.surfaces[i]);
                    let mut gg = serde_json::Map::new();
                    for k in w.as_object().map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default() {
                        gg.insert(k.clone(), g.get(&k).cloned().unwrap_or(Value::Null));
                    }
                    same(&format!("{name}: surface {i}"), &Value::Object(gg), w);
                }
                assert_eq!(b.surfaces.len(), list(&r["surfaces"]).len(), "{name}: surfaces");
                same(&format!("{name}: vertices"), &json!(b.vertices), &r["vertices"]);
                let edges: Vec<Value> = b.edges.iter().map(|e| json!({ "c": curve_json(&e.c), "t": e.t, "v": e.v })).collect();
                same(&format!("{name}: edges"), &json!(edges), &r["edges"]);
                let faces: Vec<Value> = b.faces.iter().map(|f| json!({ "s": f.s, "out": f.out, "loops": f.loops })).collect();
                same(&format!("{name}: faces"), &json!(faces), &r["faces"]);
                let free: Vec<usize> = x.free.iter().map(|q| q.0).collect();
                same(&format!("{name}: free"), &json!(free), &r["free"]);
                same(&format!("{name}: fitted dev gap"), &json!([x.fitted, x.dev, x.gap]), &json!([r["fitted"], r["dev"], r["gap"]]));
                assert_eq!(measurable(b), r["measurable"].as_bool().unwrap_or(false), "{name}: measurable");
                if r["measure"]["volume"].is_number() {
                    let m = measure(b).unwrap_or_else(|e| panic!("{name}: measure refused: {}", e.why));
                    same(
                        &format!("{name}: measure"),
                        &json!({ "volume": m.volume, "area": m.area, "centroid": m.centroid, "faceArea": m.face_area }),
                        &r["measure"],
                    );
                } else {
                    assert!(!measurable(b) || measure(b).is_err(), "{name}: JS could not measure");
                }
            }
        }
        let ex = cv::exact_measure(&c["topo"]);
        match (&ex, &c["exact"]) {
            (None, Value::Null) => {}
            (Some(e), w) if !w.is_null() => {
                same(&format!("{name}: exact"), &json!({ "volume": e.volume, "area": e.area, "centroid": e.centroid }), w)
            }
            (g, w) => panic!("{name}: exact_measure {g:?} but JS {w}"),
        }
        n += 1;
    }
    assert_eq!(n, list(&want["cases"]).len());
}

#[test]
fn probes() {
    assert_eq!(cv::cc_surfaces(), vec!["plane", "cylinder", "cone", "sphere", "torus"]);
    assert!(cv::holds_freeform());
}
