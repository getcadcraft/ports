//! `cc_io_m3d::print_supports::support_preview` against print-supports.js (0.16.0). Expected values are the Node output
//! (`node o_sup.mjs`, six hand-built box meshes × ten option sets; arrays over 300 numbers are summarised by count, sum of
//! magnitudes, first and last twelve). Tolerance 1e-9 relative.

use cc_io_m3d::print_supports::*;
use cc_io_m3d::print3d::Mesh;
use serde_json::Value;

const ORACLE: &str = include_str!("data/print_supports_oracle.json");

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

#[test]
fn support_previews_match_js() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let mut with_supports = 0;
    for run in o["runs"].as_array().unwrap() {
        let name = run["k"].as_str().unwrap();
        let m = &o["meshes"][name];
        let mesh = Mesh {
            positions: arr(&m["positions"]),
            indices: arr(&m["indices"]).iter().map(|x| *x as u32).collect(),
            colors: None,
            degenerate: 0.0,
        };
        let mut so = SupportOpts::default();
        let g = &run["o"];
        if let Some(x) = g["angle"].as_f64() {
            so.angle = x;
        }
        if let Some(x) = g["spacing"].as_f64() {
            so.spacing = x;
        }
        if let Some(x) = g["style"].as_str() {
            so.style = x.to_string();
        }
        if let Some(x) = g["density"].as_f64() {
            so.density = x;
        }
        if let Some(x) = g["tip"].as_f64() {
            so.tip = x;
        }
        if let Some(x) = g["branch"].as_f64() {
            so.branch = x;
        }
        if let Some(x) = g["bedZ"].as_f64() {
            so.bed_z = Some(x);
        }
        if let Some(x) = g["maxPoints"].as_f64() {
            so.max_points = x;
        }
        let got = support_preview(&mesh, &so);
        let w = &run["r"];
        let what = format!("{name} {g}");
        let over: Vec<f64> = got.overhang.iter().map(|x| f64::from(*x)).collect();
        check(&over, &w["overhang"], &format!("{what} overhang"));
        close(got.overhang_area, w["overhangArea"].as_f64().unwrap(), &format!("{what} area"));
        assert_eq!(got.points as f64, w["points"].as_f64().unwrap(), "{what} points");
        assert_eq!(got.columns, w["columns"].as_f64().unwrap(), "{what} columns");
        assert_eq!(got.branches, w["branches"].as_f64().unwrap(), "{what} branches");
        assert_eq!(got.to_model, w["toModel"].as_f64().unwrap(), "{what} toModel");
        check(&got.segs, &w["segs"], &format!("{what} segs"));
        check(&got.radii, &w["radii"], &format!("{what} radii"));
        close(got.volume, w["volume"].as_f64().unwrap(), &format!("{what} volume"));
        close(got.bed_z, w["bedZ"].as_f64().unwrap(), &format!("{what} bedZ"));
        assert_eq!(got.style, w["style"].as_str().unwrap());
        close(got.angle, w["angle"].as_f64().unwrap(), "angle");
        close(got.spacing, w["spacing"].as_f64().unwrap(), "spacing");
        if got.columns > 0.0 {
            with_supports += 1;
        }
    }
    assert!(with_supports > 20, "the cases must include real supports");
}
