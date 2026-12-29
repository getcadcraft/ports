//! tween.rs (tween.js over nurbs/tween.js, CadCraft 0.17.0) against the JavaScript. `tests/data/tween_oracle.json`:
//! `node tw_oracle.mjs` runs `tweenObjects`, `curveOf` and `splineOf` on lines, arcs, circles, polylines with bulges (open and
//! closed), clamped, rational and periodic splines of degree 1 to 6, bad objects, and counts of 1, 3, 0, 4.5 and 501 with both
//! matching rules and refit. Expected values are the JavaScript's, written to 12 significant digits (the test allows 1e-9).
use cc_cad::entity::Entity;
use cc_engine::tween::*;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length");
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
        _ => assert_eq!(a, b, "{path}"),
    }
}

#[test]
fn tween_against_javascript() {
    let d: Value = serde_json::from_str(include_str!("data/tween_oracle.json")).unwrap();
    let ent = |k: &str| Entity::from_value(&d["objs"][k]);
    // curveOf / splineOf
    for c in d["curves"].as_array().unwrap() {
        let k = c["k"].as_str().unwrap();
        let got = curve_of(&ent(k)).unwrap_or_else(|e| panic!("{k}: {e}"));
        match (&got, &c["c"]) {
            (None, Value::Null) => {}
            (Some(g), want) => {
                let gv = json!({"deg": g.deg, "knots": g.knots, "cvs": g.cvs, "w": g.w});
                same(&gv, want, &format!("curveOf {k}"));
                let sp = spline_of(g).map(Value::Object).unwrap_or(Value::Null);
                same(&sp, &c["sp"], &format!("splineOf {k}"));
            }
            (None, want) => panic!("curveOf {k}: none, want {want}"),
        }
    }
    let cases = d["cases"].as_array().unwrap();
    assert!(cases.len() > 100);
    for (n, c) in cases.iter().enumerate() {
        let (a, b) = (c["a"].as_str().unwrap(), c["b"].as_str().unwrap());
        let o = &c["opt"];
        let opts = TweenOpts {
            match_: o["match"].as_str().unwrap_or("param").to_string(),
            refit: o["refit"].as_bool().unwrap_or(false),
            tol: o["tol"].as_f64().unwrap_or(0.0),
            align: true,
        };
        let r = tween_objects(&ent(a), &ent(b), c["count"].as_f64().unwrap(), &opts);
        let want = &c["r"];
        let tag = format!("case {n} {a}/{b} {c}", c = json!({"count": c["count"], "opt": o}));
        match (r, want.get("error")) {
            (Err(e), Some(w)) => assert_eq!(json!(e), *w, "{tag}"),
            (Ok(r), None) => {
                let got = json!({"splines": r.splines, "reversed": r.reversed, "deviation": r.deviation, "match": r.match_, "tol": r.tol});
                let mut w = want.clone();
                if let Some(m) = w.as_object_mut() {
                    m.retain(|k, _| ["splines", "reversed", "deviation", "match", "tol"].contains(&k.as_str()));
                }
                same(&got, &w, &tag);
            }
            (r, w) => panic!("{tag}: got {r:?}, want {want} {w:?}"),
        }
    }
}
