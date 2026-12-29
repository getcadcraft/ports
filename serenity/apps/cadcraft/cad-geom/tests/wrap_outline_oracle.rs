//! wrap_outline.rs (wrap-outline.js; CadCraft 0.17.0) against the JavaScript. `tests/data/wrap_outline_oracle.json` was made by
//! `node wrap_outline_oracle.mjs > wrap_outline_oracle.json` (outlines in four modes over 26 drawings, convexOutline, sides).

use cc_cad::Doc;
use cc_cad::entity::Entity;
use cc_cad_geom::geom::Prim;
use cc_cad_geom::wrap_outline::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/wrap_outline_oracle.json");

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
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
            assert_eq!(kx, ky, "{path}: keys");
            for k in kx {
                same(&x[k], &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}

#[test]
fn outlines_match_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let mut d = Doc::new();
    d.load(&json!({"layers": [{"name": "0"}], "entities": [], "blocks": o["blocks"]}));
    let mut ok = 0;
    for c in o["cases"].as_array().unwrap() {
        let set = c["set"].as_str().unwrap();
        let ents: Vec<Entity> = o["sets"][set].as_array().unwrap().iter().filter(|e| e.is_object()).map(Entity::from_value).collect();
        let mode = c["mode"].as_str().unwrap();
        let dist = match &c["dist"] {
            Value::String(s) if s == "NaN" => f64::NAN,
            Value::String(s) if s == "Infinity" => f64::INFINITY,
            v => v.as_f64().unwrap(),
        };
        let w = format!("{set} {mode} {dist}");
        let got = outlines(&ents, mode, dist, Some(&d.blocks));
        let want = &c["r"];
        match got {
            Err(e) => assert_eq!(want["error"].as_str(), Some(e.code()), "{w}"),
            Ok(r) => {
                assert!(want.get("error").is_none(), "{w}: the JavaScript gave an error {want}");
                same(&Value::Array(r.polys), &want["polys"], &format!("{w} polys"));
                same(&json!(r.nothing), &want["nothing"], &format!("{w} nothing"));
                ok += 1;
            }
        }
    }
    assert!(ok > 100);
}

#[test]
fn convex_outline_matches_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for (i, c) in o["hull"].as_array().unwrap().iter().enumerate() {
        let pts: Vec<[f64; 2]> = c["pts"].as_array().unwrap().iter().map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]).collect();
        let got = convex_outline(&pts).map_or(Value::Null, |h| json!(h));
        same(&got, &c["r"], &format!("convexOutline {i}"));
    }
}

#[test]
fn sides_match_the_javascript() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let src: Vec<Prim> = o["src"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            let f = |k: &str| p[k].as_f64().unwrap_or(0.0);
            if p["k"] == "L" { Prim::l(f("x1"), f("y1"), f("x2"), f("y2")) } else { Prim::a(f("cx"), f("cy"), f("r"), f("a0"), f("a1")) }
        })
        .collect();
    for c in o["sides"].as_array().unwrap() {
        let got: Vec<Value> = sides(&src, c["d"].as_f64().unwrap())
            .iter()
            .map(|p| {
                if p.is_l() {
                    json!({"k": "L", "x1": p.x1, "y1": p.y1, "x2": p.x2, "y2": p.y2})
                } else {
                    json!({"k": "A", "cx": p.cx, "cy": p.cy, "r": p.r, "a0": p.a0, "a1": p.a1})
                }
            })
            .collect();
        same(&Value::Array(got), &c["r"], &format!("sides d={}", c["d"]));
    }
}
