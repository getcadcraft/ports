//! `cc_io_m3d::print_hollow` (hollowMesh, offset and field cavities, drainHole) against print-hollow.js (0.16.0). Expected
//! values are the Node output (`node o_hol.mjs`; five closed meshes × six option sets; six drain holes). Arrays over 400
//! numbers are summarised by count, sum of magnitudes, first and last twelve. Tolerance 1e-9 relative.

use cc_io_m3d::print_geom::tri_mesh;
use cc_io_m3d::print_hollow::*;
use cc_io_m3d::print3d::Mesh;
use serde_json::Value;

const ORACLE: &str = include_str!("data/print_hollow_oracle.json");

fn arr(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
fn close(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{what}: {a} vs {b}");
}
fn check(got: &[f64], w: &Value, what: &str) {
    assert_eq!(got.len() as f64, w["n"].as_f64().unwrap_or(-1.0), "{what}: length");
    if w["all"].is_array() {
        for (k, (a, b)) in got.iter().zip(arr(&w["all"])).enumerate() {
            close(*a, b, &format!("{what}[{k}]"));
        }
    } else {
        close(got.iter().map(|x| x.abs()).sum(), w["sum"].as_f64().unwrap_or(f64::NAN), &format!("{what} sum"));
        for (k, b) in arr(&w["first"]).iter().enumerate() {
            close(got[k], *b, &format!("{what} first[{k}]"));
        }
        let last = arr(&w["last"]);
        for (k, b) in last.iter().enumerate() {
            close(got[got.len() - last.len() + k], *b, &format!("{what} last[{k}]"));
        }
    }
}
fn mesh_of(o: &Value, name: &str) -> Mesh {
    let m = &o["meshes"][name];
    Mesh { positions: arr(&m["positions"]), indices: arr(&m["indices"]).iter().map(|x| *x as u32).collect(), colors: None, degenerate: 0.0 }
}
fn u32s(v: &[u32]) -> Vec<f64> {
    v.iter().map(|x| f64::from(*x)).collect()
}

#[test]
fn hollow_meshes_match_js() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let (mut offsets, mut fields, mut nones) = (0, 0, 0);
    for run in o["runs"].as_array().unwrap() {
        let name = run["k"].as_str().unwrap();
        let g = &run["o"];
        let mut ho = HollowOpts::default();
        if let Some(x) = g["wall"].as_f64() {
            ho.wall = x;
        }
        if let Some(x) = g["method"].as_str() {
            ho.method = x.to_string();
        }
        if let Some(x) = g["maxCells"].as_f64() {
            ho.max_cells = x;
        }
        let got = hollow_mesh(&mesh_of(&o, name), &ho);
        let w = &run["r"];
        let what = format!("{name} {g}");
        assert_eq!(got.method, w["method"].as_str().unwrap(), "{what} method");
        assert_eq!(got.why.map(|x| x.name()), w["why"].as_str(), "{what} why");
        check(&got.positions, &w["positions"], &format!("{what} positions"));
        check(&u32s(&got.indices), &w["indices"], &format!("{what} indices"));
        match (&got.cavity, w["cavity"].is_null()) {
            (None, true) => {}
            (Some(c), false) => {
                check(&c.positions, &w["cavity"]["positions"], &format!("{what} cavity positions"));
                check(&u32s(&c.indices), &w["cavity"]["indices"], &format!("{what} cavity indices"));
            }
            _ => panic!("{what}: cavity presence"),
        }
        close(got.cavity_volume, w["cavityVolume"].as_f64().unwrap(), &format!("{what} cavityVolume"));
        close(got.volume, w["volume"].as_f64().unwrap(), &format!("{what} volume"));
        close(got.cell, w["cell"].as_f64().unwrap(), &format!("{what} cell"));
        match got.method {
            "offset" => offsets += 1,
            "field" => fields += 1,
            _ => nones += 1,
        }
    }
    assert!(offsets > 8 && fields >= 8 && nones > 3, "the cases must reach every path: {offsets} {fields} {nones}");
}

#[test]
fn drain_holes_match_js() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for d in o["drains"].as_array().unwrap() {
        let name = d["k"].as_str().unwrap();
        let t = tri_mesh(&mesh_of(&o, name));
        let p = arr(&d["p"]);
        let g = &d["o"];
        let got = drain_hole(
            &t,
            &At { tri: d["tri"].as_u64().unwrap() as usize, p: [p[0], p[1], p[2]] },
            g["d"].as_f64().unwrap_or(3.0),
            g["extra"].as_f64().unwrap_or(1.0),
            g["wall"].as_f64().unwrap_or(2.0),
        );
        match (got, d["r"].is_null()) {
            (None, true) => {}
            (Some(tris), false) => {
                let flat: Vec<f64> = tris.iter().flatten().flatten().copied().collect();
                let want = arr(&d["r"]);
                assert_eq!(flat.len(), want.len(), "{name} {g}");
                for (k, (a, b)) in flat.iter().zip(&want).enumerate() {
                    close(*a, *b, &format!("{name} {g} [{k}]"));
                }
            }
            _ => panic!("{name} {g}: presence"),
        }
    }
}

#[test]
fn move_for_cases() {
    // one, two, three (a box corner) and a coplanar ridge of four directions
    assert_eq!(move_for(&[]), None);
    assert_eq!(move_for(&[[0.0, 0.0, 1.0]]), Some([0.0, 0.0, 1.0]));
    let m = move_for(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]).unwrap();
    for (a, b) in m.iter().zip([1.0, 1.0, 1.0]) {
        close(*a, b, "corner");
    }
    let m2 = move_for(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]).unwrap();
    close(m2[0], 1.0, "edge x");
    assert_eq!(move_for(&[[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, -1.0, 0.0]]), None);
}
