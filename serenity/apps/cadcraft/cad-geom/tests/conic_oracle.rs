//! conic.rs (conic.js; CadCraft 0.17.0) against the JavaScript. `tests/data/conic_oracle.json` was made by
//! running the reference under node: `node conic_oracle.mjs > conic_oracle.json` (the script calls each exported function
//! on the inputs recorded in the file).

use cc_cad::entity::Obj;
use cc_cad_geom::conic::*;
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
fn some(o: Option<Obj>) -> Value {
    o.map_or(Value::Null, Value::Object)
}

#[test]
fn conic_against_javascript() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/conic_oracle.json")).unwrap();
    assert!(cases.len() > 300);
    for (n, c) in cases.iter().enumerate() {
        let name = c["name"].as_str().unwrap();
        let want = &c["out"];
        let got: Value = match name {
            "rhoToW" => json!(rho_to_w(fl(&c["x"]))),
            "wToRho" => json!(w_to_rho(fl(&c["x"]))),
            "kindOfW" => json!(kind_of_w(fl(&c["x"]))),
            "wThrough" => {
                let (p0, ap, p2_) = match c.get("p") {
                    Some(p) => (p2(&p[0]), p2(&p[1]), p2(&p[2])),
                    None => (P2::new(0.0, 0.0), P2::new(4.0, 6.0), P2::new(10.0, 0.0)),
                };
                w_through(p0, ap, p2_, p2(&c["q"])).map_or(Value::Null, |w| json!(w))
            }
            "makeConic" => {
                let p = &c["p"];
                let s = &c["spec"];
                let spec = ConicSpec { rho: s.get("rho").map(fl), w: s.get("w").map(fl), through: s.get("through").map(p2) };
                match make_conic(p2(&p[0]), p2(&p[1]), p2(&p[2]), spec) {
                    Ok(sp) => json!({"spline": sp}),
                    Err(e) => json!({"error": e}),
                }
            }
            _ => {
                let e = &c["e"];
                // JS passes null / a non-spline too: those have no conic
                let eo = e.as_object().cloned().unwrap_or_default();
                match name {
                    "conicOf" => conic_of(&eo).map_or(Value::Null, |c| conic_json(&c)),
                    "conicGrips" => conic_grips(&eo)
                        .map_or(Value::Null, |g| Value::Array(g.iter().map(|(p, k)| json!({"x": p.x, "y": p.y, "key": k})).collect())),
                    "withRho" => Value::Object(with_rho(&eo, fl(&c["rho"]))),
                    "moveConicPoint" => Value::Object(move_conic_point(&eo, c["which"].as_str().unwrap(), p2(&c["to"]))),
                    "conicGripMove" => some(conic_grip_move(&eo, c["key"].as_str().unwrap(), p2(&c["to"]))),
                    other => panic!("unknown {other}"),
                }
            }
        };
        // JS hands a null object back as it is
        let got = if e_is_null(c) && got.as_object().is_some_and(serde_json::Map::is_empty) { Value::Null } else { got };
        same(&got, want, &format!("#{n} {name}"));
    }
}
fn e_is_null(c: &Value) -> bool {
    c.get("e").is_some_and(Value::is_null)
}
