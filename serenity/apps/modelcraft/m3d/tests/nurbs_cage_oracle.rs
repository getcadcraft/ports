//! JS-oracle test for `cc_m3d::nurbs_cage` (nurbs/cage.js of the 0.17.0 tree, run under Node): `grid_to_surface` (open and clamped
//! ends, 4 × 4 to 8 × 5), `catmull_clark_grid`, `limit_point`, `quad_mesh_to_surfaces` (open grid, a closed torus-like grid, a
//! cube, a flipped quad, a lone quad, empty and bad meshes) and the refusals. Expected values are Node output
//! (`data/nurbs_cage_oracle.json`), made with
//!   node oracle_cage.mjs > tests/data/nurbs_cage_oracle.json
//! Floats to 1e-9 (relative to the value, at least 1).

mod nurbs_g3_util;

use cc_m3d::nurbs_cage::*;
use cc_m3d::nurbs_json::surface_json;
use cc_m3d::nurbs_surface::Surface;
use cc_m3d::nurbs_trim::{Fail, FailVar};
use nurbs_g3_util::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/nurbs_cage_oracle.json");

fn grid_of(v: &Value) -> Vec<Vec<[f64; 3]>> {
    list(v).iter().map(|r| list(r).iter().map(p3).collect()).collect()
}
fn vars_json(f: &Fail) -> Value {
    let mut m = serde_json::Map::new();
    for (k, v) in &f.vars {
        m.insert(
            (*k).to_string(),
            match v {
                FailVar::Num(x) => json!(x),
                FailVar::Text(t) => json!(t),
            },
        );
    }
    Value::Object(m)
}
fn res<T>(r: Result<T, Fail>, f: impl FnOnce(&T) -> Value) -> Value {
    match r {
        Ok(x) => json!({ "ok": f(&x) }),
        Err(e) => json!({ "err": e.code, "vars": vars_json(&e) }),
    }
}
fn sj(s: &Surface) -> Value {
    surface_json(s)
}
fn grid_json(g: &[Vec<[f64; 3]>]) -> Value {
    Value::Array(g.iter().map(|r| Value::Array(r.iter().map(|p| json!([p[0], p[1], p[2]])).collect())).collect())
}

#[test]
fn grids_become_surfaces_like_js() {
    let w = parse(ORACLE);
    let cases = list(&w["grids"]);
    assert!(cases.len() >= 16);
    for (n, c) in cases.iter().enumerate() {
        let ends = match c["ends"].as_str() {
            Some("clamped") => Ends::Clamped,
            _ => Ends::Open,
        };
        let got = res(grid_to_surface(&grid_of(&c["grid"]), ends), sj);
        same(&format!("grid {n}"), &got, &c["res"]);
    }
}

#[test]
fn catmull_clark_and_limit_points_like_js() {
    let w = parse(ORACLE);
    for (n, c) in list(&w["cc"]).iter().enumerate() {
        same(&format!("cc {n}"), &res(catmull_clark_grid(&grid_of(&c["grid"])), |g| grid_json(g)), &c["res"]);
    }
    for (n, c) in list(&w["limit"]).iter().enumerate() {
        let g = grid_of(&c["grid"]);
        let (i, j) = (c["i"].as_u64().unwrap_or(0) as usize, c["j"].as_u64().unwrap_or(0) as usize);
        match (limit_point(&g, i, j), c["res"].get("ok")) {
            (Some(p), Some(want)) => same(&format!("limit {n}"), &json!([p[0], p[1], p[2]]), want),
            (None, None) => assert!(c["res"]["err"].is_string()),
            (a, b) => panic!("limit {n}: {a:?} vs {b:?}"),
        }
    }
}

#[test]
fn bad_grids_are_refused_like_js() {
    let w = parse(ORACLE);
    for (n, c) in list(&w["errs"]).iter().enumerate() {
        let g = grid_of(&c["grid"]);
        let want = list(&c["res"]);
        same(&format!("err {n} surface"), &res(grid_to_surface(&g, Ends::Open), sj), &want[0]);
        same(&format!("err {n} cc"), &res(catmull_clark_grid(&g), |g| grid_json(g)), &want[1]);
    }
}

#[test]
fn quad_meshes_become_patches_like_js() {
    let w = parse(ORACLE);
    let cases = list(&w["meshes"]);
    assert!(cases.len() >= 10);
    for (n, c) in cases.iter().enumerate() {
        let m = &c["mesh"];
        let mesh = QuadMesh {
            verts: list(&m["verts"]).iter().map(p3).collect(),
            quads: list(&m["quads"]).iter().map(|q| list(q).iter().map(|x| x.as_i64().unwrap_or(-1)).collect()).collect(),
        };
        let got = res(quad_mesh_to_surfaces(&mesh), |r| {
            json!({
                "patches": r.patches.iter().map(|(q, s)| json!({ "quad": q, "surface": sj(s) })).collect::<Vec<_>>(),
                "pending": r.pending.iter().map(|(q, why)| json!({ "quad": q, "why": why.name() })).collect::<Vec<_>>(),
                "interior": r.interior,
            })
        });
        same(&format!("mesh {n}"), &got, &c["res"]);
    }
}
