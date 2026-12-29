//! `cc_m3d::anim_model` (anim/cns-model.js objectPoses, anim/bake.js bakePhysics and clearBaked, anim/deform.js modelReadVar,
//! of 0.17.0) against the JS under Node: `node bk.mjs` builds a model of a crate, a shed holding a crate and a lamp, an
//! animation with keys, two constraints and rigid bodies, and writes `data/anim_model_oracle.json`. Numbers compare to 1e-9
//! (relative); the simulation is deterministic and run in the same order of operations, so the baked keys agree.

use cc_m3d::anim_doc::{poses_at, props_at};
use cc_m3d::anim_model::{bake_physics, clear_baked, model_read_var, object_poses};
use cc_m3d::vec::M4;
use cc_m3d::{Model, model::place};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/anim_model_oracle.json");

fn t(x: f64, y: f64, z: f64) -> M4 {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0]
}

fn model() -> (Model, f64) {
    let mut m = Model::new();
    let cube = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 1.0, 1.0],
        [0.0, 1.0, 1.0],
    ];
    let bx = m.new_def("component", Some("Crate"));
    if let Some(d) = m.defs.get_mut(&bx) {
        for (i, p) in cube.iter().enumerate() {
            d.verts.set(i as f64 + 1.0, *p);
        }
    }
    let gp = m.new_def("group", Some("Shed"));
    if let Some(d) = m.defs.get_mut("root") {
        place(d, &bx, &t(0.0, 0.0, 5.0));
        place(d, &gp, &t(10.0, 0.0, 0.0));
    }
    if let Some(d) = m.defs.get_mut(&gp) {
        place(d, &bx, &t(1.0, 1.0, 1.0));
    }
    if let Some(d) = m.defs.get_mut("root") {
        place(d, &bx, &t(3.0, 0.0, 0.0));
    }
    let light = m.add_light(&json!({ "kind": "point", "p": [0, 0, 3], "lumens": 800, "angle": 40 })).unwrap_or(f64::NAN);
    (m, light)
}

/// Equal JSON: numbers to 1e-9 relative, null = a number that was not finite.
fn same(a: &Value, b: &Value, at: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{at}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{at}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{at}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let (mut kx, mut ky): (Vec<_>, Vec<_>) = (x.keys().collect(), y.keys().collect());
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{at}: keys");
            for k in kx {
                same(&x[k], &y[k], &format!("{at}.{k}"));
            }
        }
        // a number the JS could not write (NaN) is null on one side
        (Value::Null, Value::Number(n)) | (Value::Number(n), Value::Null) => {
            assert!(n.as_f64().is_none_or(|v| !v.is_finite()), "{at}: null vs {n}");
        }
        _ => assert_eq!(a, b, "{at}"),
    }
}

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap_or(Value::Null)
}

#[test]
fn constrained_poses_match_the_javascript() {
    let (m, _) = model();
    let o = oracle();
    let anim = &o["anim"];
    for e in o["poses"].as_array().cloned().unwrap_or_default() {
        let at = e["t"].as_f64().unwrap_or(0.0);
        let got: Vec<Value> = object_poses(&m, anim, at, Some(&Default::default()), None)
            .into_iter()
            .map(|p| json!({ "key": p.key, "path": p.path, "m": p.m }))
            .collect();
        same(&Value::Array(got), &e["poses"], &format!("poses at {at}"));
    }
    // the constrained copy must differ from the plain keys (the constraint ran)
    let plain = poses_at(anim, 1.0);
    let con = object_poses(&m, anim, 1.0, Some(&Default::default()), None);
    assert!(con.len() > plain.len());
}

#[test]
fn drivers_read_the_model_like_the_javascript() {
    let (m, light) = model();
    assert_eq!(light, 3.0);
    for r in oracle()["read"].as_array().cloned().unwrap_or_default() {
        let (tg, p) = (r["t"].as_str().unwrap_or(""), r["p"].as_str().unwrap_or(""));
        let got = model_read_var(&m, tg, p).map_or(Value::Null, |v| json!(v));
        same(&got, &r["v"], &format!("{tg} {p}"));
    }
}

#[test]
fn baked_bodies_match_the_javascript() {
    let (m, _) = model();
    let o = oracle();
    let b = bake_physics(&m, &o["physics"], None, None);
    let w = &o["bake"];
    assert_eq!(b.frames as u64, w["frames"].as_u64().unwrap_or(u64::MAX));
    assert_eq!(b.bodies as u64, w["bodies"].as_u64().unwrap_or(u64::MAX));
    assert_eq!(b.missing as u64, w["missing"].as_u64().unwrap_or(u64::MAX));
    assert_eq!(b.settled, w["settled"].as_bool().unwrap_or(!b.settled));
    same(&b.anim, &w["anim"], "baked anim");
    // nothing to bake: the animation as it is
    let n = bake_physics(&m, &o["anim"], None, None);
    assert_eq!((n.frames, n.bodies, n.missing, n.settled), (0, 0, 0, true));
    same(&n.anim, &o["nobake"]["anim"], "nobake");
    // the baked keys go again
    same(&clear_baked(&b.anim), &o["cleared"], "cleared");
    same(&clear_baked(&o["anim"]), &o["clearedNone"], "cleared none");
    let _ = props_at(&o["anim"], 0.0, None, None);
}
