//! shapes-shelf-egg.js (0.17.0) against the JS under node. Oracle data: tests/data/egg_oracle.json, made with
//! `JSAPP=<ModelCraft 0.17.0 app folder> node egg_oracle.mjs > egg_oracle.json` (35 sets of sizes: plain, whole, hollow, base, hole,
//! halves with the three joints, cracked edges, slits, refused sizes). Per case: `eggPlain`, `eggPlan` (problem and every measure,
//! the cavity function at three heights) and `eggSolid` (counts, a hash of all faces, weighted sums of all points, the first and
//! last points); `crackLine` for five inputs. Every expected value is what the JS returned.

use cc_m3d::shelf_egg::{EGG_SIDES, EGG_WHOLE_SIDES, EggMesh, EggSizes, crack_line, egg_plain, egg_plan, egg_solid};
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/egg_oracle.json")).unwrap_or(Value::Null)
}
fn num(v: &Value) -> f64 {
    match v {
        Value::Null => f64::NAN,
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        Value::String(s) if s == "-Infinity" => f64::NEG_INFINITY,
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}
fn close(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn same(got: f64, want: &Value, at: &str) {
    assert!(close(got, num(want)), "{at}: {got} vs {want}");
}
fn sizes(case: &str, o: &Value) -> EggSizes {
    let mut p = EggSizes::default();
    // the overrides of the oracle script's `cases` table, by name (inputs, not expected values)
    let set = |p: &mut EggSizes, kv: &[(&str, f64)]| {
        for (k, v) in kv {
            match *k {
                "radius" => p.radius = *v,
                "height" => p.height = *v,
                "make" => p.make = *v,
                "hollow" => p.hollow = *v,
                "wall" => p.wall = *v,
                "split" => p.split = *v,
                "joint" => p.joint = *v,
                "clearance" => p.clearance = *v,
                "edge" => p.edge = *v,
                "teeth" => p.teeth = *v,
                "toothd" => p.toothd = *v,
                "base" => p.base = *v,
                "basew" => p.basew = *v,
                "hole" => p.hole = *v,
                "holed" => p.holed = *v,
                _ => {}
            }
        }
    };
    if let Some(m) = o["cases"][case].as_object() {
        for (k, v) in m {
            set(&mut p, &[(k.as_str(), num(v))]);
        }
    }
    p
}

fn mesh_check(m: &EggMesh, w: &Value, at: &str) {
    assert_eq!(json!(m.pts.len()), w["np"], "{at}: points");
    assert_eq!(json!(m.faces.len()), w["nf"], "{at}: faces");
    assert_eq!(json!(m.sharp), w["sharp"], "{at}: sharp");
    let mut h: u32 = 2166136261;
    for f in &m.faces {
        h = (h ^ f.len() as u32).wrapping_mul(16777619);
        for i in f {
            h = (h ^ *i as u32).wrapping_mul(16777619);
        }
    }
    assert_eq!(json!(h), w["fnv"], "{at}: face hash");
    let mut s = [0.0_f64; 4];
    for (i, [x, y, z]) in m.pts.iter().enumerate() {
        s[0] += x * (1 + i % 5) as f64;
        s[1] += y * (1 + i % 7) as f64;
        s[2] += z * (1 + i % 3) as f64;
        s[3] += x.abs() + y.abs() + z.abs();
    }
    for k in 0..4 {
        same(s[k], &w["sums"][k], &format!("{at}: sum {k}"));
    }
    let mut hist = std::collections::BTreeMap::new();
    for f in &m.faces {
        *hist.entry(f.len().to_string()).or_insert(0u64) += 1;
    }
    assert_eq!(json!(hist), w["hist"], "{at}: face sizes");
    for (i, pt) in m.pts.iter().take(3).enumerate() {
        for c in 0..3 {
            same(pt[c], &w["first"][i][c], &format!("{at}: first {i}"));
        }
    }
    let n = m.pts.len();
    for i in 0..3 {
        for c in 0..3 {
            same(m.pts[n - 3 + i][c], &w["last"][i][c], &format!("{at}: last {i}"));
        }
    }
}

#[test]
fn egg_agrees_with_the_js() {
    let o = oracle();
    let names: Vec<String> = o["plan"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
    assert_eq!(names.len(), 41);
    let mut solids = 0;
    for k in &names {
        let p = sizes(k, &o);
        assert_eq!(json!(egg_plain(&p)), o["plain"][k], "{k}: plain");
        let q = egg_plan(&p);
        let w = &o["plan"][k];
        match (&q.problem, &w["problem"]) {
            (None, Value::Null) => {}
            (None, Value::String(s)) if s == "undef" => {}
            (Some(pr), wp) => {
                assert_eq!(json!(pr.code), wp["code"], "{k}: problem code");
                for (got, key) in [(pr.size, "size"), (pr.low, "low"), (pr.high, "high")] {
                    match got {
                        Some(g) => same(g, &wp[key], &format!("{k}: problem {key}")),
                        None => assert!(wp[key].is_null(), "{k}: problem {key} missing"),
                    }
                }
            }
            (g, wp) => panic!("{k}: problem {g:?} vs {wp}"),
        }
        if !egg_plain(&p) {
            let fields: [(&str, f64); 27] = [
                ("R", q.r),
                ("H", q.h),
                ("w", q.w),
                ("hr", q.hr),
                ("joint", q.joint),
                ("zBase", q.z_base),
                ("zi0", q.zi0),
                ("zi1", q.zi1),
                ("split", q.split),
                ("amp", q.amp),
                ("zLo", q.z_lo),
                ("zHi", q.z_hi),
                ("c", q.c),
                ("pitch", q.pitch),
                ("depth", q.depth),
                ("bead", q.bead),
                ("collarH", q.collar_h),
                ("top", q.top),
                ("ledge", q.ledge),
                ("tc", q.tc),
                ("ro", q.ro),
                ("rci", q.rci),
                ("zCh", q.z_ch),
                ("halves", f64::from(u8::from(q.halves))),
                ("hollow", f64::from(u8::from(q.hollow))),
                ("cracked", f64::from(u8::from(q.cracked))),
                ("slits", f64::from(u8::from(q.slits))),
            ];
            for (name, got) in fields {
                let want = &w[name];
                let want = match want {
                    Value::Bool(b) => json!(u8::from(*b)),
                    x => x.clone(),
                };
                // an undefined measure is absent from the JSON (→ null → NaN here); an undefined flag is false here
                if want.is_null() && matches!(name, "halves" | "hollow" | "cracked" | "slits") {
                    assert!(got == 0.0, "{k}: {name}");
                } else {
                    same(got, &want, &format!("{k}: {name}"));
                }
            }
            match &q.rin {
                Some(r) => {
                    for (i, z) in [0.3, 0.5, 0.9].iter().enumerate() {
                        same(r.at(*z), &w["rin"][i], &format!("{k}: rin({z})"));
                    }
                }
                None => assert!(w["rin"].is_null(), "{k}: rin"),
            }
            let want = &o["solid"][k];
            // sizes the plan refuses: the JS meshes a half-made plan (or throws); the Rust says None
            if q.problem.is_some() {
                assert!(egg_solid(&p).is_none(), "{k}: refused sizes give no mesh");
                continue;
            }
            match egg_solid(&p) {
                Some(m) => {
                    solids += 1;
                    mesh_check(&m, want, &format!("{k}: solid"));
                }
                None => assert!(want["threw"].is_string(), "{k}: Rust gave no mesh, JS did"),
            }
        }
    }
    assert!(solids >= 30, "{solids} meshes compared");
    for (key, want) in o["crack"].as_object().cloned().unwrap_or_default() {
        let (t, d) = key
            .split_once(',')
            .map(|(a, b)| (a.parse::<f64>().unwrap_or(f64::NAN), b.parse::<f64>().unwrap_or(f64::NAN)))
            .unwrap_or((f64::NAN, f64::NAN));
        let got = crack_line(t, d);
        let wl = want.as_array().cloned().unwrap_or_default();
        assert_eq!(got.len(), wl.len(), "crackLine({key})");
        for (i, (g, w)) in got.iter().zip(wl.iter()).enumerate() {
            same(g[0], &w[0], &format!("crackLine({key}) {i}"));
            same(g[1], &w[1], &format!("crackLine({key}) {i}"));
        }
    }
    assert_eq!(
        (EGG_SIDES, EGG_WHOLE_SIDES),
        (o["consts"][0].as_u64().unwrap_or(0) as usize, o["consts"][1].as_u64().unwrap_or(0) as usize)
    );
}
