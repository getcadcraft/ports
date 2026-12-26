//! JS-oracle tests for `cc_m3d::anim_physics` (anim/physics.js): `bodyFromPlacement`, `placementAt` and `simulate` on
//! drops, a tilted box, a bouncing sphere, a stack, spheres and a box on a passive box, an empty scene and an all-passive
//! one. Expected values are the Node output of the 0.16.0 JavaScript (`data/anim_physics_oracle.json`;
//! `node o_phys.mjs > anim_physics_oracle.json`, importing `anim/physics.js`). `NaN` (JSON null) must match `NaN`.

use cc_m3d::anim_math::{M16, Q4, V3};
use cc_m3d::anim_physics::*;
use serde_json::Value;

const ORACLE: &str = include_str!("data/anim_physics_oracle.json");

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn vecf(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(f).collect()
}
fn v3(v: &Value) -> V3 {
    let a = vecf(v);
    [a[0], a[1], a[2]]
}
fn near(a: &[f64], b: &[f64], tol: f64, what: &str) {
    assert_eq!(a.len(), b.len(), "{what}: length");
    for (i, (x, y)) in a.iter().zip(b).enumerate() {
        if x.is_nan() && y.is_nan() {
            continue;
        }
        assert!((x - y).abs() <= tol * (1.0 + y.abs()), "{what}[{i}]: {x} vs {y}");
    }
}

#[test]
fn body_from_placement_and_placement_at() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for (i, e) in o["body"].as_array().unwrap().iter().enumerate() {
        let w: M16 = vecf(&e["W"]).try_into().unwrap();
        let mut opts = BodyOpts::default();
        if let Some(k) = e["opts"]["kind"].as_str() {
            opts.kind = k.into();
        }
        if let Some(k) = e["opts"]["shape"].as_str() {
            opts.shape = k.into();
        }
        if let Some(k) = e["opts"]["mass"].as_f64() {
            opts.mass = k;
        }
        if let Some(k) = e["opts"]["friction"].as_f64() {
            opts.friction = k;
        }
        if let Some(k) = e["opts"]["bounce"].as_f64() {
            opts.bounce = k;
        }
        let b = body_from_placement(&format!("b{i}"), &w, v3(&e["bounds"]["min"]), v3(&e["bounds"]["max"]), &opts);
        let want = &e["body"];
        assert_eq!(b.kind, want["kind"].as_str().unwrap());
        assert_eq!(b.shape, want["shape"].as_str().unwrap());
        near(&b.half, &vecf(&want["half"]), 1e-9, "half");
        near(&[b.r], &[f(&want["r"])], 1e-9, "r");
        near(&b.x, &vecf(&want["x"]), 1e-9, "x");
        near(&b.q, &vecf(&want["q"]), 1e-9, "q");
        near(&b.place.as_ref().unwrap().scale, &vecf(&want["place"]["scale"]), 1e-9, "scale");
        near(&b.place.as_ref().unwrap().c, &vecf(&want["place"]["c"]), 1e-9, "c");
        let q: Q4 = [0.1, 0.2, 0.3, 0.9273618495495703];
        near(&placement_at(&b, [1.0, 2.0, 3.0], q), &vecf(&o["placementAt"][i]), 1e-9, "placement_at");
    }
}

#[test]
fn simulate_matches() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for (name, s) in o["sim"].as_object().unwrap() {
        let bodies: Vec<Body> = s["in"]["bodies"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| {
                let mut body = Body::new(
                    b["id"].as_str().unwrap(),
                    b["kind"].as_str().unwrap(),
                    b["shape"].as_str().unwrap(),
                    v3(&b["half"]),
                    v3(&b["x"]),
                    vecf(&b["q"]).try_into().unwrap(),
                    f(&b["mass"]),
                    f(&b["friction"]),
                    f(&b["bounce"]),
                );
                body.r = b["r"].as_f64().unwrap_or(0.0);
                if let Some(v) = b.get("v") {
                    body.v = v3(v);
                }
                if let Some(w) = b.get("w") {
                    body.w = v3(w);
                }
                body
            })
            .collect();
        let op = &s["in"]["opts"];
        let mut so = SimOpts::default();
        if let Some(x) = op["to"].as_f64() {
            so.to = x;
        }
        if let Some(x) = op["substeps"].as_f64() {
            so.substeps = x;
        }
        if let Some(g) = op.get("gravity") {
            so.gravity = v3(g);
        }
        if let Some(g) = op.get("ground") {
            so.ground = Some((g["on"].as_bool().unwrap(), f(&g["z"])));
        }
        let r = simulate(&bodies, &so);
        assert_eq!(r.frames.len() as f64, f(&s["frames"]), "{name}: frames");
        assert_eq!(r.steps, f(&s["steps"]), "{name}: steps");
        assert_eq!(r.settled, s["settled"].as_bool().unwrap(), "{name}: settled");
        for smp in s["sample"].as_array().unwrap() {
            let i = smp[0].as_u64().unwrap() as usize;
            let fr = &r.frames[i];
            let want = smp[1].as_array().unwrap();
            assert_eq!(fr.len(), want.len());
            for (g, w) in fr.iter().zip(want) {
                assert_eq!(g.0, w[0].as_str().unwrap());
                near(&g.1, &vecf(&w[1]), 1e-9, &format!("{name} frame {i} {} x", g.0));
                near(&g.2, &vecf(&w[2]), 1e-9, &format!("{name} frame {i} {} q", g.0));
            }
        }
    }
}

#[test]
fn small_helpers() {
    let q = [0.0, 0.0, 0.0, 2.0];
    assert_eq!(qnorm(q), [0.0, 0.0, 0.0, 1.0]);
    assert_eq!(qnorm([0.0; 4]), [0.0; 4]);
    assert_eq!(qconj([1.0, 2.0, 3.0, 4.0]), [-1.0, -2.0, -3.0, 4.0]);
    assert_eq!(add4([1.0, 2.0, 3.0, 4.0], [1.0; 4]), [2.0, 3.0, 4.0, 5.0]);
    assert_eq!(scl4([1.0, 2.0, 3.0, 4.0], 2.0), [2.0, 4.0, 6.0, 8.0]);
    let r = rot([0.0, 0.0, 0.7071067811865476, 0.7071067811865476], [1.0, 0.0, 0.0]);
    near(&r, &[0.0, 1.0, 0.0], 1e-12, "rot");
    near(&rot_inv([0.0, 0.0, 0.7071067811865476, 0.7071067811865476], [0.0, 1.0, 0.0]), &[1.0, 0.0, 0.0], 1e-12, "rot_inv");
    near(&qmul([0.0, 0.0, 0.0, 1.0], [0.1, 0.2, 0.3, 0.9]), &[0.1, 0.2, 0.3, 0.9], 1e-12, "qmul");
}
