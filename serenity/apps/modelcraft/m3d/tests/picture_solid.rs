//! JS-oracle tests for `cc_m3d::picture_solid` (picture-solid.js at modelcraft-v0.16.0, Node): maxCols, pictureGrid
//! (area average, blur, gamma, 32-bit storage; eleven picture/option sets), pictureSolid (flat, curved, 360° tube,
//! frame, foot with a concatenating union, every refusal with its code and text) and boxTris.
//! Oracle: `node picture.mjs > data/picture_solid_oracle.json` (run in the sandbox).

mod m4common;
use cc_m3d::picture_solid::*;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/picture_solid_oracle.json");

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn tris_json(t: &[Tri]) -> Value {
    json!(t.iter().map(|x| x.iter().map(|p| p.to_vec()).collect::<Vec<_>>()).collect::<Vec<_>>())
}

#[test]
fn columns_and_grids() {
    let o = oracle(ORACLE);
    for r in list(&o["maxCols"]) {
        same(&json!(max_cols(f(&r[0]), r[1].as_str().unwrap_or(""), false, r[2].as_bool().unwrap_or(false))), &r[3], "maxCols");
    }
    for g in list(&o["grids"]) {
        let w = f(&g["w"]) as usize;
        let h = f(&g["h"]) as usize;
        let vals: Vec<f64> = list(&g["v"]).iter().map(f).collect();
        let op = &g["o"];
        let mut opts = GridOpts::default();
        if let Some(x) = op["cols"].as_f64() {
            opts.cols = x;
        }
        if let Some(x) = op["smooth"].as_f64() {
            opts.smooth = x;
        }
        if let Some(x) = op["deep"].as_str() {
            opts.deep = x.to_string();
        }
        if let Some(x) = op["gamma"].as_f64() {
            opts.gamma = x;
        }
        let got = match picture_grid(&vals, w, h, &opts) {
            Ok(g) => json!({"cols": g.cols, "rows": g.rows, "t": g.t.iter().map(|x| f64::from(*x)).collect::<Vec<_>>()}),
            Err(e) => json!({"code": e.code, "msg": e.msg}),
        };
        same(&got, &g["r"], &format!("grid {w}x{h} {op}"));
    }
    assert_eq!(picture_grid(&[0.5], 2, 2, &GridOpts::default()).err().map(|e| e.code), o["short"].as_str().map(|_| "grid"));
    same(&tris_json(&box_tris(0.0, 0.0, 0.0, 1.0, 2.0, 3.0)), &o["box"], "boxTris");
}

#[test]
fn solids() {
    let o = oracle(ORACLE);
    let cat = |l: &[Vec<Tri>]| l.concat();
    for s in list(&o["solids"]) {
        let g = &s["g"];
        let grid = Grid {
            cols: f(&g["cols"]) as usize,
            rows: f(&g["rows"]) as usize,
            t: list(&g["t"]).iter().map(|x| f(x) as f32).collect(),
            src_w: 0,
            src_h: 0,
        };
        let p = &s["o"];
        let opts = SolidOpts {
            width: f(&p["width"]),
            t_min: f(&p["tMin"]),
            t_max: f(&p["tMax"]),
            shape: p["shape"].as_str().unwrap_or("flat").to_string(),
            angle: p["angle"].as_f64(),
            frame: p["frame"].is_object().then(|| Frame { width: f(&p["frame"]["width"]), thickness: f(&p["frame"]["thickness"]) }),
            foot: p["foot"].is_object().then(|| Foot { depth: f(&p["foot"]["depth"]), length: f(&p["foot"]["length"]) }),
        };
        let u: Union<'_> = &cat;
        let got = match picture_solid(&grid, &opts, Some(u)) {
            Ok((t, skin, st)) => {
                json!({"tris": tris_json(&t), "skin": skin, "stats": {"width": st.width, "height": st.height, "depth": st.depth, "triangles": st.triangles, "cell": st.cell, "cols": st.cols, "rows": st.rows}})
            }
            Err(e) => json!({"code": e.code, "msg": e.msg}),
        };
        let mut want = s["r"].clone();
        if let Some(st) = want.get_mut("stats").and_then(Value::as_object_mut) {
            st.remove("tMin");
            st.remove("tMax");
        }
        same(&got, &want, &format!("solid {p}"));
    }
}
