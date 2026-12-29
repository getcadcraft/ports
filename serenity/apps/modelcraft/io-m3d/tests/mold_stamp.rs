//! mold-solid.js, the pure half of a stamp and its die (0.16 MW.1172): `stampStep`, `stampGrid`, `gridCount`, `stampUndercuts`, `heightField`,
//! `rollBall`, `fieldBlock`, against the JS run under node. Oracle data: tests/data/mold_stamp_oracle.json, made with
//! `MC_APP=<ModelCraft 0.17.0 app folder> node o_stamp.mjs mold_stamp_oracle.json` (o_stamp.mjs imports a copy of mold-solid.js of ModelCraft 0.17.0 with its
//! private maths exported, and runs them on a cube, a flat plate, a sphere, a mushroom, a bowl, a slanted block, a tiny block and a lone triangle,
//! along six directions, with several walls, steps and triangle limits). `stampAndDie` needs manifold-3d, which is not available under node: not tested.

use cc_io_m3d::mold_solid::{STAMP_DEFAULTS, field_block, grid_count, height_field, roll_ball, stamp_grid, stamp_step, stamp_undercuts};
use serde_json::Value;

type P3 = [f64; 3];
type Tri = [P3; 3];

fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "@inf" => f64::INFINITY,
        Value::String(s) if s == "@-inf" => f64::NEG_INFINITY,
        Value::String(_) => f64::NAN,
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}
fn eq(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn p3(v: &Value) -> P3 {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn tris(v: &Value) -> Vec<Tri> {
    v.as_array().map(|a| a.iter().map(|t| [p3(&t[0]), p3(&t[1]), p3(&t[2])]).collect()).unwrap_or_default()
}
fn oracle() -> Value {
    serde_json::from_str(include_str!("data/mold_stamp_oracle.json")).expect("oracle")
}
/// The oracle's `sum(a)`: count, sum, weighted sum, first and last five.
fn same_sum(a: &[f64], w: &Value, tag: &str) {
    assert_eq!(a.len() as i64, w["n"].as_i64().unwrap_or(-1), "{tag}: n");
    let (mut s, mut ws) = (0.0, 0.0);
    for (i, x) in a.iter().enumerate() {
        s += x;
        ws += x * ((i % 13) as f64 + 1.0);
    }
    assert!(eq(s, num(&w["s"])), "{tag}: sum {s} {}", w["s"]);
    assert!(eq(ws, num(&w["w"])), "{tag}: weighted {ws} {}", w["w"]);
    let first: Vec<f64> = a.iter().take(5).copied().collect();
    let last: Vec<f64> = a.iter().skip(a.len().saturating_sub(5)).copied().collect();
    for (name, g) in [("f", first), ("l", last)] {
        let ws: Vec<f64> = w[name].as_array().map(|x| x.iter().map(num).collect()).unwrap_or_default();
        assert_eq!(g.len(), ws.len(), "{tag}: {name}");
        for (x, y) in g.iter().zip(&ws) {
            assert!(eq(*x, *y), "{tag}: {name} {x} {y}");
        }
    }
}

#[test]
fn defaults_steps_and_grids() {
    let o = oracle();
    let d = &o["defaults"];
    assert_eq!(STAMP_DEFAULTS.dir, p3(&d["dir"]));
    for (a, k) in [
        (STAMP_DEFAULTS.sheet, "sheet"),
        (STAMP_DEFAULTS.wall, "wall"),
        (STAMP_DEFAULTS.base, "base"),
        (STAMP_DEFAULTS.step, "step"),
        (STAMP_DEFAULTS.key_r, "keyR"),
        (STAMP_DEFAULTS.key_h, "keyH"),
        (STAMP_DEFAULTS.gap, "gap"),
        (STAMP_DEFAULTS.max_tris, "maxTris"),
    ] {
        assert!(eq(a, num(&d[k])), "{k}");
    }
    assert_eq!(
        (STAMP_DEFAULTS.key, STAMP_DEFAULTS.grip, STAMP_DEFAULTS.layout),
        (d["key"].as_str().unwrap_or(""), d["grip"].as_str().unwrap_or(""), d["layout"].as_str().unwrap_or(""))
    );
    let solids = &o["solids"];
    for r in o["steps"].as_array().cloned().unwrap_or_default() {
        let k = r[0].as_str().unwrap_or("");
        assert!(eq(stamp_step(&tris(&solids[k])), num(&r[1])), "step {k}");
    }
    for r in o["counts"].as_array().cloned().unwrap_or_default() {
        let g = grid_count(num(&r[0]), num(&r[1]), num(&r[2]));
        assert!(eq(g.nx, num(&r[3]["nx"])) && eq(g.ny, num(&r[3]["ny"])) && eq(g.triangles, num(&r[3]["triangles"])), "count {r}");
    }
    let grids = o["grids"].as_array().cloned().unwrap_or_default();
    assert_eq!(grids.len(), 144);
    let mut fits = 0;
    for r in &grids {
        let k = r["k"].as_str().unwrap_or("");
        let g = stamp_grid(&tris(&solids[k]), p3(&r["dir"]), num(&r["wall"]), num(&r["step"]), num(&r["maxTris"]));
        let w = &r["g"];
        let tag = format!("grid {k} {} {} {}", r["wall"], r["step"], r["maxTris"]);
        assert!(eq(g.nx, num(&w["nx"])) && eq(g.ny, num(&w["ny"])) && eq(g.triangles, num(&w["triangles"])), "{tag}");
        assert_eq!(g.fit.is_some(), !w["fit"].is_null(), "{tag}: fit");
        if let Some(f) = g.fit {
            assert!(eq(f, num(&w["fit"])), "{tag}: fit {f} {}", w["fit"]);
            fits += 1;
        }
    }
    assert!(fits >= 10, "{fits}");
}

#[test]
fn the_faces_a_press_cannot_reach() {
    let o = oracle();
    let rows = o["under"].as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 48);
    let mut reds = 0;
    for r in &rows {
        let k = r["k"].as_str().unwrap_or("");
        let u = stamp_undercuts(&tris(&o["solids"][k]), p3(&r["dir"]));
        let tag = format!("under {k} {}", r["dir"]);
        assert!(
            eq(u.area, num(&r["area"])) && eq(u.total, num(&r["total"])) && eq(u.share, num(&r["share"])),
            "{tag}: {} {} {}",
            u.area,
            u.total,
            u.share
        );
        assert_eq!(u.pieces.len() as i64, r["n"].as_i64().unwrap_or(-1), "{tag}: pieces");
        let flags: String = u.pieces.iter().map(|p| if p.red { '1' } else { '0' }).collect();
        assert_eq!(flags, r["flags"].as_str().unwrap_or(""), "{tag}: flags");
        let flat: Vec<f64> = u.pieces.iter().flat_map(|p| p.tri.iter().flatten().copied()).collect();
        same_sum(&flat, &r["tris"], &tag);
        reds += u.pieces.iter().filter(|p| p.red).count();
    }
    assert!(reds >= 50, "{reds}");
}

#[test]
fn height_fields_balls_and_blocks() {
    let o = oracle();
    let rows = o["fields"].as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 24);
    let mut rolled = 0;
    for r in &rows {
        let k = r["k"].as_str().unwrap_or("");
        let (nx, ny) = (r["nx"].as_u64().unwrap_or(0) as usize, r["ny"].as_u64().unwrap_or(0) as usize);
        let (x0, y0, dx, dy, rim) = (num(&r["x0"]), num(&r["y0"]), num(&r["dx"]), num(&r["dy"]), num(&r["rim"]));
        let tag = format!("field {k} {nx}x{ny}");
        let h = height_field(&tris(&o["solids"][k]), nx, ny, x0, y0, dx, dy, rim);
        same_sum(&h, &r["h"], &tag);
        for s in r["rolls"].as_array().cloned().unwrap_or_default() {
            let g = num(&s["g"]);
            same_sum(&roll_ball(&h, nx, ny, dx, dy, g), &s["s"], &format!("{tag} roll {g}"));
            rolled += 1;
        }
        let diag: Vec<bool> = (0..nx * ny).map(|i| (i * 7) % 3 == 0).collect();
        let back = {
            let b = tris(&o["solids"][k]);
            b.iter().flatten().map(|p| p[2]).fold(f64::INFINITY, f64::min) - 0.01
        };
        for (over, key) in [(false, "blockfalse"), (true, "blocktrue")] {
            let t = field_block(&h, nx, ny, x0, y0, dx, dy, back, &diag, over);
            let w = &r[key];
            assert_eq!(t.len() as i64, w["n"].as_i64().unwrap_or(-1), "{tag} {key}");
            let flat: Vec<f64> = t.iter().flatten().flatten().copied().collect();
            same_sum(&flat, &w["tris"], &format!("{tag} {key}"));
            let tri = |v: &Value| -> Tri { [p3(&v[0]), p3(&v[1]), p3(&v[2])] };
            for (a, b) in [(t[0], tri(&w["first"])), (t[t.len() - 1], tri(&w["last"]))] {
                for q in 0..3 {
                    for c in 0..3 {
                        assert!(eq(a[q][c], b[q][c]), "{tag} {key}: end triangle");
                    }
                }
            }
        }
    }
    assert!(rolled >= 80, "{rolled}");
}
