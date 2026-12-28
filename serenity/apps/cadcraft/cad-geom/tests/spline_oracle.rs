//! spline.rs (spline.js, dwg/spline-fit.js; CadCraft 0.17.0) against the JavaScript. `tests/data/spline_oracle.json` was made by
//! running the reference under node: `node spline_oracle.mjs > spline_oracle.json` (the script calls each exported function
//! on the inputs recorded in the file; long point lists are summarised: count, first, last, sums).

use cc_cad::entity::{Obj, pt};
use cc_cad_geom::spline::*;
use cc_geom::P2;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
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
        // the port writes NaN as "$NaN" (entity::num); the oracle's replacer wrote "NaN"
        (Value::String(x), Value::String(y))
            if (x == "$NaN" && y == "NaN") || (x == "$Inf" && y == "Infinity") || (x == "$-Inf" && y == "-Infinity") => {}
        (Value::Null, Value::String(y)) if y == "NaN" || y == "Infinity" || y == "-Infinity" => {}
        _ => assert_eq!(a, b, "{path}"),
    }
}

/// A number the oracle's replacer wrote ("NaN", "Infinity" as strings).
fn fl(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        _ => v.as_f64().unwrap(),
    }
}
fn p2(v: &Value) -> P2 {
    P2::new(fl(&v["x"]), fl(&v["y"]))
}
fn pts(v: &Value) -> Vec<P2> {
    v.as_array().unwrap().iter().map(p2).collect()
}
fn obj(v: &Value) -> Obj {
    v.as_object().unwrap().clone()
}
fn some(o: Option<Obj>) -> Value {
    o.map_or(Value::Null, Value::Object)
}
fn arr_p(p: &[P2]) -> Value {
    let f = |q: Option<&P2>| q.map_or(Value::Null, |q| pt(*q));
    json!({"n": p.len(), "first": f(p.first()), "last": f(p.last()), "sx": p.iter().map(|q| q.x).sum::<f64>(), "sy": p.iter().map(|q| q.y).sum::<f64>()})
}
#[test]
fn spline_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/spline_oracle.json")).unwrap();
    assert!(cases.len() > 300);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let want = &c["out"];
        let got: Value = match name {
            "clampedKnots" => json!(clamped_knots(fl(&c["args"][0]) as usize, fl(&c["args"][1]) as usize)),
            "cvSpline" => {
                let o = &c["args"][1];
                let w: Option<Vec<f64>> = o.get("weights").map(|w| w.as_array().unwrap().iter().map(fl).collect());
                some(cv_spline(&pts(&c["args"][0]), o.get("degree").map_or(3.0, fl), o["closed"].as_bool().unwrap_or(false), w.as_deref()))
            }
            "fitSpline" => {
                let o = &c["args"][1];
                some(fit_spline(
                    &pts(&c["args"][0]),
                    o["closed"].as_bool().unwrap_or(false),
                    o.get("st").map(p2),
                    o.get("et").map(p2),
                    o.get("degree").map_or(3.0, fl),
                ))
            }
            "fromPolylinePts" => some(from_polyline_pts(&pts(&c["args"][0]), c["args"][1].as_bool().unwrap())),
            "fromFile" => some(from_file(&obj(&c["d"]))),
            _ => {
                let e = obj(&c["e"]);
                match name {
                    "points" => arr_p(&points(&e, fl(&c["tol"]))),
                    "sampled" => {
                        let (p, us) = sampled(&e);
                        json!({"pts": arr_p(&p), "n": us.len(), "us0": us.first(), "usN": us.last(), "sum": us.iter().sum::<f64>()})
                    }
                    "polyline" => arr_p(&polyline(&e, fl(&c["prec"]))),
                    "domain" => {
                        let (a, b) = domain(&e);
                        json!([a, b])
                    }
                    "valid" => json!(valid(&e)),
                    "pointAt" => pt(point_at(&e, fl(&c["u"]))),
                    "splineEnds" => {
                        let (a, b) = spline_ends(&e);
                        json!({"start": pt(a), "end": pt(b)})
                    }
                    "rebuild" => Value::Object(rebuild(&e)),
                    "reverse" => Value::Object(reverse(&e)),
                    "toModel" => Value::Object(to_model(&e)),
                    "setClosed" => Value::Object(set_closed(&e, c["on"].as_bool().unwrap())),
                    "toFit" => some(to_fit(&e, fl(&c["n"]))),
                    "insertKnot" => Value::Object(insert_knot(&e, fl(&c["u"]), c["ends"].as_bool().unwrap())),
                    "editFit" => Value::Object(edit_fit(&e, fl(&c["i"]), p2(&c["pt"]))),
                    "deleteFit" => Value::Object(delete_fit(&e, fl(&c["i"]))),
                    "moveCtrl" => Value::Object(move_ctrl(&e, fl(&c["i"]), p2(&c["pt"]))),
                    "setWeight" => Value::Object(set_weight(&e, fl(&c["i"]), fl(&c["w"]))),
                    "addFit" => Value::Object(add_fit(&e, p2(&c["pt"]), c["at"].as_f64())),
                    other => panic!("unknown {other}"),
                }
            }
        };
        // a JS undefined / null result of a NaN point: both sides write NaN as a string
        same(&got, want, &format!("#{n} {name} {}", c.get("tag").unwrap_or(&Value::Null)));
    }
}
