//! dims_solid.rs (dims-solid.js, CadCraft 0.17.0) against the JavaScript. `tests/data/dims_solid_oracle.json` was made by
//! `node dims_solid_oracle.mjs <0.17.0 app dir> > data/dims_solid_oracle.json`: the model is the JavaScript's own snapshot, restored
//! here; inputs and expected results both come from the JSON.
use cc_engine::dims_solid::*;
use cc_m3d::Model;
use cc_m3d::model::SnapRef;
use serde_json::{Map, Value, json};
use std::rc::Rc;

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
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
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn opt_f(v: &Value) -> Option<f64> {
    v.as_f64()
}

#[test]
fn dims_solid_against_javascript() {
    let all: Value = serde_json::from_str(include_str!("data/dims_solid_oracle.json")).unwrap();
    let k = all["k"].as_f64().unwrap();
    let mut m3 = Model::new();
    m3.restore(&SnapRef::Str(Rc::from(all["snapshot"].as_str().unwrap()))).unwrap();
    for c in all["snaps"].as_array().unwrap() {
        let kinds: Vec<&str> = c["kinds"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
        let got = solid_snaps(&m3, k, c["x"].as_f64().unwrap(), c["y"].as_f64().unwrap(), c["r"].as_f64().unwrap(), &kinds);
        let g: Vec<Value> = got.iter().map(|s| json!({"kind": s.kind, "x": s.x, "y": s.y, "z": s.z, "pr": s.pr})).collect();
        same(&Value::Array(g), &c["out"], &format!("solidSnaps {c}"));
    }
    for c in all["at"].as_array().unwrap() {
        let got = feature_at(&m3, k, c["x"].as_f64().unwrap(), c["y"].as_f64().unwrap(), opt_f(&c["z"])).unwrap_or(Value::Null);
        same(&got, &c["out"], &format!("featureAt {} {} {}", c["x"], c["y"], c["z"]));
    }
    for c in all["rim"].as_array().unwrap() {
        let got = rim_at(&m3, k, c["x"].as_f64().unwrap(), c["y"].as_f64().unwrap(), c["tol"].as_f64().unwrap(), opt_f(&c["z"]))
            .map_or(Value::Null, |r| json!({"link": r.link, "c": {"x": r.cx, "y": r.cy}, "r": r.r}));
        same(&got, &c["out"], &format!("rimAt {c}"));
    }
    for c in all["resolve"].as_array().unwrap() {
        let got = resolve(&m3, k, &c["link"]).map_or(Value::Null, |r| {
            let mut o = Map::new();
            o.insert("pt".into(), json!({"x": r.x, "y": r.y}));
            if let Some(rr) = r.r {
                o.insert("r".into(), json!(rr));
            }
            o.insert("link".into(), r.link);
            Value::Object(o)
        });
        same(&got, &c["out"], &format!("resolve {}", c["link"]));
    }
    for c in all["move"].as_array().unwrap() {
        let got = movement(k, &c["was"], &c["now"]);
        if c.get("none").is_some() || c["out"].is_null() {
            assert!(got.is_none(), "movement none {c}");
            continue;
        }
        let f = got.expect("a movement");
        assert_eq!(f.key, c["out"]["key"].as_str().unwrap());
        for (p, want) in c["pts"].as_array().unwrap().iter().zip(c["out"]["pts"].as_array().unwrap()) {
            let (x, y) = f.apply(p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
            same(&json!({"x": x, "y": y}), want, "movement point");
        }
    }
    for c in all["tie"].as_array().unwrap() {
        let pt = |v: &Value| v.get("x").map(|x| (x.as_f64().unwrap(), v["y"].as_f64().unwrap()));
        let zs: Vec<Option<f64>> = c.get("zs").and_then(Value::as_array).map_or_else(Vec::new, |l| l.iter().map(opt_f).collect());
        let (a, b) = tie_new(&m3, k, c.get("p1").and_then(pt), c.get("p2").and_then(pt), &zs);
        let mut o = Map::new();
        if let Some(a) = a {
            o.insert("p1".into(), a);
        }
        if let Some(b) = b {
            o.insert("p2".into(), b);
        }
        same(&Value::Object(o), &c["out"], &format!("tieNew {c}"));
    }
    for c in all["links"].as_array().unwrap() {
        if let Some(g) = c.get("solidLink") {
            assert_eq!(solid_link(g.as_str().unwrap_or(&g.to_string())), c["out"].as_bool().unwrap(), "solidLink {g}");
        }
    }
    let blocks = all["blocks"].as_object().unwrap();
    let block_of = |n: &str| blocks.get(n);
    let bodies = |_: &Value| None;
    for c in all["block"].as_array().unwrap() {
        let got: Vec<Value> =
            block_solid_points(&c["e"], &block_of, &bodies).iter().map(|p| json!({"x": p.x, "y": p.y, "p": p.p})).collect();
        same(&Value::Array(got), &c["pts"], &format!("blockSolidPoints {}", c["e"]));
    }
    for c in all["blockPoint"].as_array().unwrap() {
        let Some(p) = c["p"].as_array() else { continue };
        let got = block_point(&c["e"], [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()], &block_of, &bodies, false)
            .map_or(Value::Null, |(x, y)| json!({"x": x, "y": y}));
        same(&got, &c["out"], &format!("blockPoint {}", c["e"]));
    }
}
