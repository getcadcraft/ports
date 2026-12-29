//! pdfimport_curves.rs (pdfimport-curves.js; CadCraft 0.17.0) against the JavaScript. `tests/data/pdfimport_curves_oracle.json` was
//! made by `CC_APP=<0.17.0 app folder> node pdfimport_curves_oracle.mjs > pdfimport_curves_oracle.json` (pathGeometry on 49 paths
//! in two page-to-drawing maps and two tolerances, fitEllipse, flattenPoly, bezier, smallestEigen, sameCircle, inDir, outDir).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use cc_cad_geom::pdfimport_curves::*;
use cc_cad_geom::splarcs::PlinePt;
use cc_geom::P2;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/pdfimport_curves_oracle.json");

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length\n got  {a}\n want {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys\n got  {a}\n want {b}");
            for (k, p) in x {
                same(p, &y[k], &format!("{path}.{k}"));
            }
        }
        (Value::Null, Value::String(y)) if y == "NaN" || y == "Infinity" || y == "-Infinity" => {}
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}
fn f(v: &Value) -> f64 {
    match v {
        Value::Null => f64::NAN,
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        v => v.as_f64().unwrap(),
    }
}
fn ops_of(v: &Value) -> Vec<PathOp> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|o| {
            let a = o.as_array().unwrap();
            let n = |i: usize| f(&a[i]);
            match a[0].as_str().unwrap() {
                "M" => PathOp::M(n(1), n(2)),
                "L" => PathOp::L(n(1), n(2)),
                _ => PathOp::C(n(1), n(2), n(3), n(4), n(5), n(6)),
            }
        })
        .collect()
}
fn p2(v: &Value) -> P2 {
    P2::new(f(&v["x"]), f(&v["y"]))
}
fn bez(v: &Value) -> Bez {
    Bez { a: p2(&v["a"]), c1: p2(&v["c1"]), c2: p2(&v["c2"]), b: p2(&v["b"]) }
}
fn ent_json(e: &PathEnt) -> Value {
    match e {
        PathEnt::Line { x1, y1, x2, y2 } => json!({ "type": "line", "x1": x1, "y1": y1, "x2": x2, "y2": y2 }),
        PathEnt::Arc { cx, cy, r, a0, a1 } => json!({ "type": "arc", "cx": cx, "cy": cy, "r": r, "a0": a0, "a1": a1 }),
        PathEnt::Circle { cx, cy, r } => json!({ "type": "circle", "cx": cx, "cy": cy, "r": r }),
        PathEnt::Poly { pts, closed } => {
            json!({ "type": "poly", "pts": pts.iter().map(|p| json!({ "x": p.x, "y": p.y, "b": p.b })).collect::<Vec<_>>(), "closed": closed })
        }
        PathEnt::Ellipse(e) => {
            json!({ "type": "ellipse", "cx": e.cx, "cy": e.cy, "mx": e.mx, "my": e.my, "ratio": e.ratio, "t0": e.t0, "t1": e.t1 })
        }
        PathEnt::Spline { ctrl, knots } => {
            json!({ "type": "spline", "degree": 3, "closed": false, "ctrl": ctrl.iter().map(|p| json!({ "x": p.x, "y": p.y })).collect::<Vec<_>>(), "knots": knots })
        }
    }
}

#[test]
fn path_geometry_matches() {
    let o = oracle();
    let mut kinds = std::collections::BTreeSet::new();
    for w in o["paths"].as_array().unwrap() {
        let pd = &w["P"];
        let (sx, sy, ox, oy) = (f(&pd["sx"]), f(&pd["sy"]), f(&pd["ox"]), f(&pd["oy"]));
        let p = move |x: f64, y: f64| P2::new(ox + sx * x, oy + sy * y);
        let got: Vec<Value> =
            path_geometry(&ops_of(&w["ops"]), w["closed"].as_bool().unwrap(), &p, f(&w["tol"])).iter().map(ent_json).collect();
        for g in &got {
            kinds.insert(g["type"].as_str().unwrap().to_string());
        }
        same(&Value::Array(got), &w["r"], &format!("{} {} tol {}", w["name"], pd, w["tol"]));
    }
    // every kind of result was met, so the comparison covered them
    for k in ["line", "arc", "circle", "poly", "ellipse", "spline"] {
        assert!(kinds.contains(k), "no {k} in the oracle");
    }
}

#[test]
fn fit_ellipse_matches() {
    let o = oracle();
    for w in o["fit"].as_array().unwrap() {
        let cs: Vec<Bez> = w["cs"].as_array().unwrap().iter().map(bez).collect();
        let got = fit_ellipse(&cs, f(&w["tol"]), w.get("closed").and_then(Value::as_bool).unwrap_or(false));
        let gj = got
            .map_or(Value::Null, |e| json!({ "cx": e.cx, "cy": e.cy, "mx": e.mx, "my": e.my, "ratio": e.ratio, "t0": e.t0, "t1": e.t1 }));
        same(&gj, &w["r"], &format!("{} closed {} tol {}", w["name"], w["closed"], w["tol"]));
    }
}

#[test]
fn small_functions_match() {
    let o = oracle();
    for w in o["bezier"].as_array().unwrap() {
        let p = bezier(&bez(&w["p"]), f(&w["t"]));
        same(&json!({ "x": p.x, "y": p.y }), &w["r"], "bezier");
    }
    for w in o["eigen"].as_array().unwrap() {
        let m: Vec<Vec<f64>> = w["M"].as_array().unwrap().iter().map(|r| r.as_array().unwrap().iter().map(f).collect()).collect();
        same(&json!(smallest_eigen(&m)), &w["r"], &format!("eigen {}", w["M"]));
    }
    for w in o["same"].as_array().unwrap() {
        let c = |v: &Value| Circ { cx: f(&v["cx"]), cy: f(&v["cy"]), r: f(&v["r"]), sweep: 0.0 };
        assert_eq!(same_circle(&c(&w["p"]), &c(&w["q"])), w["r"].as_bool().unwrap());
    }
    for w in o["dirs"].as_array().unwrap() {
        let b = bez(&w["p"]);
        same(&json!(in_dir(&b)), &w["inDir"], "inDir");
        same(&json!(out_dir(&b)), &w["outDir"], "outDir");
    }
    for w in o["flat"].as_array().unwrap() {
        let pts: Vec<PlinePt> =
            w["pts"].as_array().unwrap().iter().map(|p| PlinePt { x: f(&p["x"]), y: f(&p["y"]), b: p.get("b").map_or(0.0, f) }).collect();
        let got: Vec<Value> = flatten_poly(&pts, w["closed"].as_bool().unwrap()).iter().map(|p| json!({ "x": p.x, "y": p.y })).collect();
        same(&Value::Array(got), &w["r"], &format!("flatten {}", w["pts"]));
    }
}
