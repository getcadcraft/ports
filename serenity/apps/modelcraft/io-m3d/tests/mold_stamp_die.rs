//! mold-solid.js (0.17.0) `stampAndDie` on the manifold kernel, against the JS run under node on the real manifold-3d 3.5.4 wasm:
//!   MC_APP=<modelcraft-0.17.0>/app node o_stamp2.mjs tests/data/mold_stamp_die_oracle.json <manifold-3d>/manifold.js
//! (a cube, a plate, a sphere, a mushroom, a bowl, a slanted block, an open box, a lone triangle and an empty list; cone/round/no keys, both layouts,
//! the grip bar, four pull directions, hostile options). Counts equal, floats to 1e-6 (the kernel's meshes are f32).
//! Triangle counts, distinct corners and sums equal: the pegs are evaluated before the die is unioned with them (see stamp_and_die).

use cc_io_m3d::mold_solid::{StampOpts, StampResult, stamp_and_die};
use serde_json::Value;

type Tri = [[f64; 3]; 3];

fn f(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) if s == "@inf" => f64::INFINITY,
        Value::String(s) if s == "@-inf" => f64::NEG_INFINITY,
        _ => f64::NAN,
    }
}
fn near(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() <= 1e-6 * (1.0 + b.abs()) || (a.is_nan() && b.is_nan()) || a == b, "{what}: rust {a} js {b}");
}
fn tris(v: &Value) -> Vec<Tri> {
    let p = |v: &Value| [f(&v[0]), f(&v[1]), f(&v[2])];
    v.as_array().map(|a| a.iter().map(|t| [p(&t[0]), p(&t[1]), p(&t[2])]).collect()).unwrap_or_default()
}
fn opts(o: &Value) -> StampOpts {
    let mut d = StampOpts { step: 0.0025, ..StampOpts::default() };
    let g = |k: &str, x: &mut f64| {
        if let Some(v) = o.get(k).filter(|v| v.is_number()) {
            *x = f(v);
        }
    };
    g("sheet", &mut d.sheet);
    g("wall", &mut d.wall);
    g("base", &mut d.base);
    g("step", &mut d.step);
    g("keyR", &mut d.key_r);
    g("keyH", &mut d.key_h);
    g("gap", &mut d.gap);
    g("maxTris", &mut d.max_tris);
    if let Some(s) = o.get("key").and_then(Value::as_str) {
        d.key = s.into();
    }
    if let Some(s) = o.get("grip").and_then(Value::as_str) {
        d.grip = s.into();
    }
    if let Some(s) = o.get("layout").and_then(Value::as_str) {
        d.layout = s.into();
    }
    if let Some(a) = o.get("dir").and_then(Value::as_array) {
        d.dir = [f(&a[0]), f(&a[1]), f(&a[2])];
    }
    d
}
fn digest(t: &[Tri], w: &Value, tag: &str) {
    assert_eq!(t.len() as f64, f(&w["tris"]), "{tag}: triangles");
    let (mut vol, mut area) = (0.0, 0.0);
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let mut seen = std::collections::BTreeMap::<[i64; 3], [f64; 3]>::new();
    for [a, b, c] in t {
        vol += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        area += (u[1] * v[2] - u[2] * v[1]).hypot(u[2] * v[0] - u[0] * v[2]).hypot(u[0] * v[1] - u[1] * v[0]) / 2.0;
        for p in [a, b, c] {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
            seen.insert([0, 1, 2].map(|k| (p[k] * 1e8).round() as i64), *p);
        }
    }
    near(vol, f(&w["vol"]), &format!("{tag} volume"));
    near(area, f(&w["area"]), &format!("{tag} area"));
    assert_eq!(seen.len() as f64, f(&w["uv"]), "{tag}: distinct corners");
    for k in 0..3 {
        near(seen.values().map(|p| p[k]).sum::<f64>(), f(&w["us"][k]), &format!("{tag} corner sum"));
        near(lo[k], f(&w["lo"][k]), &format!("{tag} lo"));
        near(hi[k], f(&w["hi"][k]), &format!("{tag} hi"));
    }
}
fn arr(a: &[f64], w: &Value, tag: &str) {
    assert_eq!(a.len() as f64, f(&w["n"]), "{tag} n");
    let (mut s, mut ws) = (0.0, 0.0);
    for (i, x) in a.iter().enumerate() {
        s += x;
        ws += x * ((i % 13) as f64 + 1.0);
    }
    near(s, f(&w["s"]), tag);
    near(ws, f(&w["w"]), tag);
}

#[test]
fn stamp_and_die_matches() {
    let o: Value = serde_json::from_str(include_str!("data/mold_stamp_die_oracle.json")).unwrap_or(Value::Null);
    let mut codes = std::collections::BTreeMap::<String, usize>::new();
    let mut with_keys = 0;
    for c in o["cases"].as_array().cloned().unwrap_or_default() {
        let t = tris(&o["solids"][c["s"].as_str().unwrap_or("")]);
        let tag = format!("{}#{}", c["s"], c["oi"]);
        let got = stamp_and_die(&t, &opts(&c["o"]));
        let w = &c["out"];
        match got {
            StampResult::Err { code, step, triangles } => {
                *codes.entry(code.into()).or_default() += 1;
                assert_eq!(w["ok"], Value::Bool(false), "{tag}: rust refused with {code}");
                assert_eq!(Some(code), w["code"].as_str(), "{tag}");
                assert_eq!(step.is_some(), w.get("step").is_some_and(|x| !x.is_null()), "{tag} step");
                if let (Some(a), Some(b)) = (step, w.get("step")) {
                    near(a, f(b), "detail step");
                }
                if let (Some(a), Some(b)) = (triangles, w.get("triangles")) {
                    near(a, f(b), "detail triangles");
                }
            }
            StampResult::Ok(m) => {
                *codes.entry("ok".into()).or_default() += 1;
                assert_eq!(w["ok"], Value::Bool(true), "{tag}: rust made it, JS {w}");
                let notes: Vec<&str> = w["notes"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
                assert_eq!(m.notes, notes, "{tag} notes");
                let st = &w["stats"];
                near(m.stats.step, f(&st["step"]), "step");
                assert_eq!(m.stats.nx as f64, f(&st["nx"]), "{tag} nx");
                assert_eq!(m.stats.ny as f64, f(&st["ny"]), "{tag} ny");
                assert_eq!(m.stats.triangles as f64, f(&st["triangles"]), "{tag} triangles");
                near(m.stats.undercut_share, f(&st["undercutShare"]), "undercutShare");
                near(m.stats.gap, f(&st["gap"]), "gap");
                assert_eq!(m.stats.keys as f64, f(&st["keys"]), "{tag} keys");
                assert_eq!(m.stats.keys_wanted as f64, f(&st["keysWanted"]), "{tag} keysWanted");
                near(m.stats.die_back, f(&st["dieBack"]), "dieBack");
                near(m.stats.stamp_back, f(&st["stampBack"]), "stampBack");
                near(m.stats.size[0], f(&st["size"][0]), "size x");
                near(m.stats.size[1], f(&st["size"][1]), "size y");
                digest(&m.die_frame, &w["dieFrame"], &format!("{tag} dieFrame"));
                digest(&m.stamp_frame, &w["stampFrame"], &format!("{tag} stampFrame"));
                digest(&m.die, &w["die"], &format!("{tag} die"));
                digest(&m.stamp, &w["stamp"], &format!("{tag} stamp"));
                arr(&m.field.h, &w["h"], &format!("{tag} h"));
                arr(&m.field.s, &w["sf"], &format!("{tag} s"));
                for k in 0..3 {
                    near(m.frame.u[k], f(&w["frame"]["u"][k]), "frame u");
                    near(m.frame.w[k], f(&w["frame"]["w"][k]), "frame w");
                    near(m.frame.c[k], f(&w["frame"]["c"][k]), "frame c");
                }
                if m.stats.keys > 0 {
                    with_keys += 1;
                }
            }
        }
    }
    for k in ["ok", "bad", "detail", "open", "pegs"] {
        assert!(codes.contains_key(k), "no case ends in {k}: {codes:?}");
    }
    assert!(with_keys >= 20, "{with_keys} cases with keys");
}
