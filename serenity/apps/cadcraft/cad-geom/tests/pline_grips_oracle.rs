//! pline_grips.rs (pline-grips.js; CadCraft 0.17.0) against the JavaScript. `tests/data/pline_grips_oracle.json` was made by
//! `node pline_grips_oracle.mjs > pline_grips_oracle.json` (13 polylines, every grip, every mode, typed values, lengthen, bulgeThrough).
//! Where the JavaScript throws (a key that is no vertex or segment) the Rust refuses with `why: "key"`; those cases are only counted.

use cc_cad::entity::Entity;
use cc_cad_geom::pline_grips::*;
use cc_geom::P2;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/pline_grips_oracle.json");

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
            assert_eq!(kx, ky, "{path}: keys\n{a}\n{b}");
            for k in kx {
                same(&x[k], &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}
fn p2(v: &Value) -> P2 {
    P2::new(v["x"].as_f64().unwrap(), v["y"].as_f64().unwrap())
}
fn ent(o: &Value, n: &str) -> Entity {
    Entity::from_value(&o["polys"][n])
}
/// The JavaScript's `slim(result)`.
fn slim(e: &Entity) -> Value {
    let v = e.to_value();
    json!({"pts": v["pts"], "closed": v["closed"]})
}
fn res(r: &GripResult) -> Value {
    match r {
        GripResult::E(e) => {
            let v = e.to_value();
            json!({"pts": v["pts"], "closed": v["closed"]})
        }
        GripResult::Why { why, min } => match min {
            Some(m) => json!({"why": why, "min": m}),
            None => json!({"why": why}),
        },
    }
}
fn check(got: Value, want: &Value, w: &str, threw: &mut usize) {
    if want.get("threw").is_some() {
        *threw += 1;
        return;
    }
    same(&got, want, w);
}

#[test]
fn grips_and_modes_match() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for (n, want) in o["grips"].as_object().unwrap() {
        if let Some(name) = n.strip_suffix("#segs") {
            let e = ent(&o, name);
            let mut got = Vec::new();
            for i in 0..e.to_value()["pts"].as_array().unwrap().len() {
                let mid = seg_middle(&e, i).map_or(Value::Null, |m| json!({"x": m.x, "y": m.y}));
                got.push(json!({"i": i, "arc": is_arc_seg(&e, i), "mid": mid, "rad": seg_radius(&e, i)}));
            }
            same(&Value::Array(got), want, &format!("{n} segs"));
            continue;
        }
        let e = ent(&o, n);
        let got: Vec<Value> = pline_grips(&e)
            .iter()
            .map(|g| {
                let mut v = json!({"x": g.x, "y": g.y, "key": g.key, "pl": 1});
                if let Some(b) = g.bar {
                    v["bar"] = json!(b);
                }
                v
            })
            .collect();
        same(&Value::Array(got), want, &format!("{n} grips"));
    }
    let mut threw = 0;
    for c in o["apply"].as_array().unwrap() {
        let e = ent(&o, c["n"].as_str().unwrap());
        let key = c["key"].as_str().unwrap();
        check(json!(grip_modes(&e, key)), &c["modes"], &format!("modes {} {key}", c["n"]), &mut threw);
    }
    // the keys that name nothing: the JavaScript throws for `v99` and `x1` (or gives []); never a panic here
    assert!(threw < 40);
}

#[test]
fn drags_and_modes_match() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let mut threw = 0;
    let mut n = 0;
    for c in o["move"].as_array().unwrap() {
        let e = ent(&o, c["n"].as_str().unwrap());
        let key = c["key"].as_str().unwrap();
        let got = slim(&pline_grip_move(&e, key, p2(&c["to"])));
        check(got, &c["r"], &format!("move {} {key}", c["n"]), &mut threw);
        n += 1;
    }
    for c in o["typed"].as_array().unwrap() {
        let e = ent(&o, c["n"].as_str().unwrap());
        let (key, mode) = (c["key"].as_str().unwrap(), c["mode"].as_str().unwrap());
        let got = res(&apply_grip(&e, key, mode, p2(&c["p"])));
        check(got, &c["r"], &format!("applyGrip {} {key} {mode} {}", c["n"], c["p"]), &mut threw);
        n += 1;
    }
    for c in o["tv"].as_array().unwrap() {
        let e = ent(&o, c["n"].as_str().unwrap());
        let (key, mode) = (c["key"].as_str().unwrap(), c["mode"].as_str().unwrap());
        check(json!(typed_value(&e, key, mode)), &c["r"], &format!("typedValue {} {key} {mode}", c["n"]), &mut threw);
        n += 1;
    }
    for c in o["single"].as_array().unwrap() {
        let e = ent(&o, c["n"].as_str().unwrap());
        let (key, mode) = (c["key"].as_str().unwrap(), c["mode"].as_str().unwrap());
        let got = res(&apply_typed(&e, key, mode, c["v"].as_f64().unwrap(), Some(p2(&c["p"]))));
        check(got, &c["r"], &format!("applyTyped {} {key} {mode} {}", c["n"], c["v"]), &mut threw);
        n += 1;
    }
    assert!(n > 2000 && threw < n / 4, "{n} {threw}");
}

#[test]
fn lengthen_and_bulge_match() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for c in o["bt"].as_array().unwrap() {
        same(&json!(bulge_through(p2(&c["a"]), p2(&c["b"]), p2(&c["p"]))), &c["r"], &format!("bulgeThrough {c}"));
    }
    let mut threw = 0;
    for c in o["lengthen"].as_array().unwrap() {
        let e = ent(&o, c["n"].as_str().unwrap());
        let i = c["i"].as_u64().unwrap() as usize;
        let how = if c["how"].get("by").is_some() { How::By(c["how"]["by"].as_f64().unwrap()) } else { How::To(p2(&c["how"]["to"])) };
        check(res(&lengthen_end(&e, i, how)), &c["r"], &format!("lengthenEnd {} {i} {}", c["n"], c["how"]), &mut threw);
    }
}
