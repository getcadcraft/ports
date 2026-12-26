//! JS-oracle tests for `cc_m3d::basemap_grid` (basemap.js `lonLatToMerc`, `mercToLonLat`, `tileAt`, `pickMatrix`,
//! `gridTiles`, `clean`, `checkImageData`, `xyzUrl`; map-under.js `planSquare`, `cornerLonLats` at modelcraft-v0.16.0,
//! Node), with hostile inputs: poles, the date line, NaN, a bounding box turned inside out, a cap of one tile, control
//! characters and a 40 MB picture. Oracle: `node bm.mjs > data/basemap_grid_oracle.json`.

mod m4common;
use cc_m3d::basemap_grid::*;
use m4common::{oracle, same};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/basemap_grid_oracle.json");

fn n(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        other => other.as_f64().unwrap_or(f64::NAN),
    }
}
fn nan_null(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "NaN" => Value::Null,
        Value::Array(a) => Value::Array(a.iter().map(nan_null).collect()),
        other => other.clone(),
    }
}
fn l(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn matrix(m: &Matrix) -> Value {
    json!({"id": m.id, "res": m.res, "tw": m.tw, "th": m.th, "mw": m.mw, "mh": m.mh})
}

#[test]
fn merc_and_tiles() {
    let o = oracle(ORACLE);
    for r in l(&o["merc"]) {
        let m = lon_lat_to_merc(n(&r[0]), n(&r[1]));
        same(&json!(m), &nan_null(&r[2]), &format!("lonLatToMerc {} {}", r[0], r[1]));
        same(&json!(merc_to_lon_lat(m[0], m[1])), &nan_null(&r[3]), "mercToLonLat");
    }
    for r in l(&o["tileAt"]) {
        same(&json!(tile_at(n(&r[0]), n(&r[1]), n(&r[2]) as usize)), &r[3], &format!("tileAt {r:?}"));
    }
    let g = xyz_grid();
    for r in l(&o["pick"]) {
        same(&matrix(&pick_matrix(&g, n(&r[0])).expect("matrix")), &r[1], &format!("pickMatrix {}", r[0]));
    }
    for r in l(&o["grid"]) {
        let bb: Vec<f64> = l(&r[0]).iter().map(n).collect();
        let (m, tiles) = grid_tiles(&g, [bb[0], bb[1], bb[2], bb[3]], n(&r[1]), n(&r[2]) as usize).expect("grid");
        let t: Vec<Value> = tiles.iter().map(|t| json!({"col": t.col, "row": t.row, "bounds": t.bounds})).collect();
        same(&json!({"matrix": matrix(&m), "tiles": t}), &r[3], &format!("gridTiles {} {} {}", r[0], r[1], r[2]));
    }
}

#[test]
fn text() {
    let o = oracle(ORACLE);
    for r in l(&o["clean"]) {
        assert_eq!(json!(clean(r[0].as_str().unwrap_or(""), n(&r[1]) as usize)), r[2], "clean {:?} {}", r[0], r[1]);
    }
    for r in l(&o["img"]) {
        let s = r[0].as_str().unwrap_or("");
        let v = if let Some(len) = s.strip_prefix("LONG:") {
            format!("data:image/png;base64,{}", "A".repeat(len.parse::<usize>().unwrap_or(0) - 22))
        } else {
            s.to_string()
        };
        assert_eq!(json!(check_image_data(&v)), r[1], "checkImageData {s}");
    }
    for r in l(&o["xyz"]) {
        let sd = r[4].as_str().unwrap_or("abc");
        assert_eq!(json!(xyz_url(r[0].as_str().unwrap_or(""), n(&r[1]), n(&r[2]), n(&r[3]), sd)), r[5], "xyzUrl {r:?}");
    }
}

#[test]
fn plans() {
    let o = oracle(ORACLE);
    for r in l(&o["plan"]) {
        let opt = |k: &str| r[3].get(k).map(n);
        let p = plan_square(n(&r[0]), n(&r[1]), n(&r[2]), opt("maxPx"), opt("maxZoom")).expect("plan");
        let tiles: Vec<Value> = p.tiles.iter().map(|t| json!({"x": t.x, "y": t.y, "u": t.u, "v": t.v, "w": t.w, "h": t.h})).collect();
        same(
            &json!({"z": p.z, "px": p.px, "box": p.bbox, "metresPerPixel": p.metres_per_pixel, "tiles": tiles}),
            &r[4],
            &format!("planSquare {} {} {}", r[0], r[1], r[2]),
        );
        same(&json!(corner_lon_lats(&p)), &r[5], "cornerLonLats");
    }
}
