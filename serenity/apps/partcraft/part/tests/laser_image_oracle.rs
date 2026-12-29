//! laser/laser-image.js against the 0.17.0 JS: `tests/data/laser_image_oracle.json` was written by
//! `tests/data/laser_image_oracle.mjs` (node, the JS as released). Float32 results are compared exactly.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_part::laser_image::*;
use serde_json::Value;

const DATA: &str = include_str!("data/laser_image_oracle.json");

fn f64s(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
}
fn u8s(v: &Value) -> Vec<u8> {
    v.as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u8).collect()
}
fn same(name: &str, want: &[f64], got: &[f64]) {
    assert_eq!(want.len(), got.len(), "{name}: length");
    for (i, (a, b)) in want.iter().zip(got).enumerate() {
        assert!(a == b || (a - b).abs() <= 1e-12, "{name}[{i}]: JS {a} vs Rust {b}");
    }
}
fn num(v: &Value, k: &str) -> Option<f64> {
    match v.get(k) {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) if s == "NaN" => Some(f64::NAN),
        _ => None,
    }
}

#[test]
fn laser_image_matches_js() {
    let d: Value = serde_json::from_str(DATA).unwrap();
    for s in d["spot"].as_array().unwrap() {
        let (spot, fu, fv, want) = (s[0].as_str().unwrap(), s[1].as_f64().unwrap(), s[2].as_f64().unwrap(), s[3].as_f64().unwrap());
        same(&format!("spot {spot} {fu} {fv}"), &[want], &[screen_spot(spot, fu, fv)]);
    }
    // the pictures the oracle used, rebuilt from the same recipe (the JS file lists them)
    let mut seed: i64 = 5;
    let mut rnd = || {
        seed = ((seed as i32).wrapping_mul(1103515245).wrapping_add(12345) & 0x7fffffff) as i64;
        seed as f64 / 2147483647.0
    };
    let pic = |w: usize, h: usize, f: &mut dyn FnMut(usize, usize) -> f64| -> Vec<f64> {
        (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| f(x, y)).collect::<Vec<_>>()
    };
    let ramp = pic(37, 23, &mut |x, _| (255.0 * x as f64 / 36.0 + 0.5).floor());
    let noise = pic(20, 15, &mut |_, _| (rnd() * 256.0).floor());
    let ring = pic(31, 31, &mut |x, y| if (x as f64 - 15.0).hypot(y as f64 - 15.0) < 10.0 { 30.0 } else { 230.0 });
    let pics: Vec<(&str, usize, usize, Vec<f64>)> =
        vec![("ramp", 37, 23, ramp.clone()), ("noise", 20, 15, noise), ("ring", 31, 31, ring.clone()), ("tiny", 1, 1, vec![90.0])];
    let find = |n: &str| pics.iter().find(|p| p.0 == n).unwrap();
    for r in d["resample"].as_array().unwrap() {
        let p = find(r["name"].as_str().unwrap());
        let (c, rw) = (r["cols"].as_u64().unwrap() as usize, r["rows"].as_u64().unwrap() as usize);
        let got: Vec<f64> = resample(&p.3, p.1, p.2, c, rw).iter().map(|x| f64::from(*x)).collect();
        same(&format!("resample {} {c}x{rw}", p.0), &f64s(&r["v"]), &got);
    }
    for (i, r) in d["dither"].as_array().unwrap().iter().enumerate() {
        let o = &r["opts"];
        let mut opts = DitherOpts::default();
        if let Some(m) = o.get("method").and_then(Value::as_str) {
            opts.method = m.to_string();
        }
        if let Some(v) = num(o, "threshold") {
            opts.threshold = v;
        }
        if let Some(v) = num(o, "gamma") {
            opts.gamma = v;
        }
        if let Some(v) = o.get("invert").and_then(Value::as_bool) {
            opts.invert = v;
        }
        if let Some(v) = num(o, "levels") {
            opts.levels = v;
        }
        if let Some(v) = num(o, "dx") {
            opts.dx = v;
        }
        if let Some(v) = num(o, "dy") {
            opts.dy = v;
        }
        opts.lpi = num(o, "lpi");
        if let Some(v) = num(o, "screenAngle") {
            opts.screen_angle = v;
        }
        if let Some(v) = o.get("spot").and_then(Value::as_str) {
            opts.spot = v.to_string();
        }
        let (cols, rows) = (r["cols"].as_u64().unwrap() as usize, r["rows"].as_u64().unwrap() as usize);
        let values = f64s(&r["values"]);
        // the resampled picture must be what resample gives
        let p = find(r["name"].as_str().unwrap());
        let rs: Vec<f64> = resample(&p.3, p.1, p.2, cols, rows).iter().map(|x| f64::from(*x)).collect();
        same(&format!("dither input {i}"), &values, &rs);
        let got = dither(&values, cols, rows, &opts);
        assert_eq!(got, u8s(&r["v"]), "dither {i} {} {:?}", r["name"], o);
    }
    for (i, r) in d["runs"].as_array().unwrap().iter().enumerate() {
        let lv = u8s(&r["levels"]);
        let cols = r.get("cols").and_then(Value::as_u64).map_or(31, |c| c as usize);
        let got: Vec<Value> =
            runs(&lv, cols, cols, r["row"].as_u64().unwrap() as usize).iter().map(|(a, b, c)| serde_json::json!([a, b, c])).collect();
        assert_eq!(Value::Array(got), r["v"], "runs {i}");
    }
    let b = Box4 { x0: 0.0, y0: 0.0, x1: 40.0, y1: 30.0 };
    for (i, c) in d["coverage"].as_array().unwrap().iter().enumerate() {
        let loops: Vec<Vec<(f64, f64)>> = c["loops"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l.as_array().unwrap().iter().map(|p| (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap())).collect())
            .collect();
        let side = c["o"].get("side").and_then(Value::as_str).unwrap_or("inside");
        let feather = c["o"].get("feather").and_then(Value::as_f64).unwrap_or(0.0);
        let (cols, rows) = (c["cols"].as_u64().unwrap() as usize, c["rows"].as_u64().unwrap() as usize);
        let got: Vec<f64> = coverage(&loops, b, cols, rows, side, feather).iter().map(|x| f64::from(*x)).collect();
        same(&format!("coverage {i}"), &f64s(&c["v"]), &got);
    }
    let m = &d["mask"];
    let cov: Vec<f32> = f64s(&m["cov"]).iter().map(|x| *x as f32).collect();
    assert_eq!(mask_levels(&u8s(&m["levels"]), 40, 30, &cov), u8s(&m["v"]), "mask");
    for (i, r) in d["depth"].as_array().unwrap().iter().enumerate() {
        let o = &r["o"];
        let steps = if o.get("steps").is_some() { num(o, "steps").unwrap() } else { 4.0 };
        let deep = o.get("deep").and_then(Value::as_str).unwrap_or("dark");
        let gamma = num(o, "gamma").unwrap_or(1.0);
        let invert = o.get("invert").and_then(Value::as_bool).unwrap_or(false);
        let got = depth_steps(&f64s(&r["values"]), 12, 6, steps, deep, gamma, invert);
        let want: Vec<Vec<u8>> = r["v"].as_array().unwrap().iter().map(u8s).collect();
        assert_eq!(got, want, "depth {i}");
    }
}
