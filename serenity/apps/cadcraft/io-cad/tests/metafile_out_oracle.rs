//! metafile_out.rs (metafile-out.js contourPts; CadCraft 0.17.0) against the JavaScript. `tests/data/metafile_out_oracle.json` was made by
//! `CC_APP=<0.17.0 app folder> node metafile_out_oracle.mjs > metafile_out_oracle.json` (13 contours, three maps).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use cc_io_cad::metafile_out::contour_pts;
use serde_json::Value;

const ORACLE: &str = include_str!("data/metafile_out_oracle.json");

#[test]
fn contours_match() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    for w in o["rows"].as_array().unwrap() {
        let c: Vec<[f64; 3]> =
            w["c"].as_array().unwrap().iter().map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap(), p[2].as_f64().unwrap()]).collect();
        let t = |x: f64, y: f64| match w["name"].as_str().unwrap() {
            "scale" => [x * 0.002 + 3.0, 10.0 - y * 0.002],
            "tiny" => [x * 1e-6, y * 1e-6],
            _ => [x, y],
        };
        let got = contour_pts(&c, &t);
        let want: Vec<f64> = w["r"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
        assert_eq!(got.len(), want.len(), "{w}");
        for (a, b) in got.iter().zip(&want) {
            assert!((a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{w}: {a} vs {b}");
        }
    }
}
