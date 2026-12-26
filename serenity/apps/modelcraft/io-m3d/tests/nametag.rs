//! JS-oracle tests for `cc_io_m3d::nametag` (shapes-shelf-nametag.js and raster/{image,png,jpeg}.js at
//! modelcraft-v0.16.0, Node): `sniffLogo` on PNG, JPEG and nine SVG / non-SVG heads, `isWhite`, `tagLayout` on every
//! pair of boxes and side, `darkRuns` (with `toGrey` and `otsu`) on ten pictures, and the size readers.
//! Oracle: `node nametag.mjs > data/nametag_oracle.json` (run in the sandbox).

use cc_io_m3d::nametag::*;
use serde_json::{Value, json};

type Px = Box<dyn Fn(usize, usize, usize) -> u8>;
const ORACLE: &str = include_str!("data/nametag_oracle.json");

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap_or(Value::Null)
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs()))
}

#[test]
fn sniff_and_white() {
    let o = oracle();
    for r in list(&o["sniff"]) {
        let bytes: Vec<u8> = list(&r[1]).iter().map(|b| f(b) as u8).collect();
        // the oracle keeps the first 64 bytes, which is all these heads have
        let got = sniff_logo(&bytes).map_or(Value::Null, |s| json!(s));
        assert_eq!(got, r[2], "{}", r[0]);
    }
    for r in list(&o["white"]) {
        assert_eq!(json!(is_white(r[0].as_str().unwrap_or(""))), r[1], "{}", r[0]);
    }
}

#[test]
fn layout() {
    let bx = |v: &Value| if v.is_null() { None } else { Some((f(&v["w"]), f(&v["h"]))) };
    for r in list(&oracle()["layout"]) {
        let side = r[2].as_str().unwrap_or("left");
        let l = tag_layout(bx(&r[0]), bx(&r[1]), side);
        let w = &r[3];
        for (a, b) in [
            (l.w, &w["w"]),
            (l.h, &w["h"]),
            (l.name[0], &w["name"][0]),
            (l.name[1], &w["name"][1]),
            (l.logo[0], &w["logo"][0]),
            (l.logo[1], &w["logo"][1]),
        ] {
            assert!(close(a, f(b)), "{r:?}: {a} vs {b}");
        }
    }
}

fn img(name: &str) -> Image {
    let (w, h, ch, f): (usize, usize, usize, Px) = match name {
        "block" => (40, 30, 1, Box::new(|x, y, _| if x > 10 && x < 30 && y > 5 && y < 20 { 0 } else { 255 })),
        "rgb ring" => (
            60,
            60,
            3,
            Box::new(|x, y, c| {
                let r = ((x as f64 - 30.0).powi(2) + (y as f64 - 30.0).powi(2)).sqrt();
                if r < 25.0 && r > 12.0 { (20 + c * 10) as u8 } else { 240 }
            }),
        ),
        "noise" => {
            // the oracle's LCG: seed = (seed * 1103515245 + 12345) & 0x7fffffff, the value / 0x7fffffff < 0.4
            let mut seed: u64 = 12345;
            let mut vals = Vec::new();
            for _ in 0..50 * 40 {
                // JS multiplies in doubles: the product stays under 2^53 only while seed < 2^22, so replay the doubles
                let prod = (seed as f64) * 1103515245.0 + 12345.0;
                seed = js_and_7fffffff(prod);
                vals.push(if (seed as f64) / 2147483647.0 < 0.4 { 0u8 } else { 255u8 });
            }
            return Image { w: 50, h: 40, channels: 1, data: vals };
        }
        "flat dark" => (10, 10, 1, Box::new(|_, _, _| 30)),
        "flat light" => (10, 10, 1, Box::new(|_, _, _| 200)),
        "big" => (1000, 800, 1, Box::new(|x, y, _| if ((x >> 5) + (y >> 5)) % 2 == 1 { 0 } else { 255 })),
        "grey ramp" => (256, 4, 1, Box::new(|x, _, _| x as u8)),
        "1px" => (1, 1, 1, Box::new(|_, _, _| 0)),
        "checker" => (33, 33, 3, Box::new(|x, y, _| if (x + y) % 2 == 1 { 0 } else { 255 })),
        _ => (400, 400, 1, Box::new(|x, y, _| if (x + y) % 2 == 1 { 0 } else { 255 })),
    };
    let mut data = vec![0u8; w * h * ch];
    for y in 0..h {
        for x in 0..w {
            for c in 0..ch {
                data[(y * w + x) * ch + c] = f(x, y, c);
            }
        }
    }
    Image { w, h, channels: ch, data }
}

/// JS `(a) & 0x7fffffff` on a double: ToInt32 (modulo 2^32) then the mask.
fn js_and_7fffffff(a: f64) -> u64 {
    let m = a.rem_euclid(4294967296.0);
    (m as u64) & 0x7fffffff
}

#[test]
fn dark_pixels_as_runs() {
    for r in list(&oracle()["runs"]) {
        let name = r[0].as_str().unwrap_or("");
        let im = img(name);
        let got = dark_runs(&im);
        if let Some(e) = r[1]["error"].as_str() {
            assert_eq!(got.err().as_deref(), Some(e), "{name}");
            continue;
        }
        let rects = got.unwrap_or_default();
        let w = &r[1];
        assert_eq!(rects.len() as f64, f(&w["count"]), "{name} count");
        let flat: f64 = rects.iter().flat_map(|q| q.iter().flat_map(|p| p.iter())).sum();
        assert!(close(flat, f(&w["flat"])), "{name} flat");
        let hash = rects.iter().enumerate().fold(0.0f64, |h, (k, q)| {
            (h * 31.0 + (k as f64 + 1.0) * (q[0][0] + 3.0 * q[0][1] + 7.0 * q[2][0] + 11.0 * q[2][1])) % 1000003.0
        });
        assert!(close(hash, f(&w["hash"])), "{name} hash");
        if let Some(fr) = rects.first() {
            for (k, p) in fr.iter().enumerate() {
                assert!(close(p[0], f(&w["first"][k][0])) && close(p[1], f(&w["first"][k][1])), "{name} first");
            }
        }
        let grey = to_grey(&im);
        let head: Vec<Value> = grey.iter().take(20).map(|v| json!(v)).collect();
        assert_eq!(Value::Array(head), r[2]["grey"], "{name} grey");
        assert_eq!(json!(otsu(&grey)), r[2]["otsu"], "{name} otsu");
    }
}

#[test]
fn size_readers() {
    let mut png = vec![0u8; 40];
    png[..8].copy_from_slice(&[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
    png[16..20].copy_from_slice(&300u32.to_be_bytes());
    png[20..24].copy_from_slice(&200u32.to_be_bytes());
    let mut png0 = png.clone();
    png0[16..20].copy_from_slice(&0u32.to_be_bytes());
    let jpg: Vec<u8> = vec![
        0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xc0, 0, 17, 8, 0x01, 0x2c, 0x02, 0x58, 3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1, 0xff, 0xda,
    ];
    let mut jpg_p = jpg.clone();
    jpg_p[9] = 0xff;
    jpg_p[10] = 0xc2;
    let bad = vec![0u8; 30];
    let o = oracle();
    for (r, b) in list(&o["sizes"]).iter().zip([&png, &png0, &jpg, &jpg_p, &bad]) {
        assert_eq!(json!(is_png(b)), r[1], "{}", r[0]);
        assert_eq!(json!(is_jpeg(b)), r[2], "{}", r[0]);
        assert_eq!(png_size(b).map_or(Value::Null, |(w, h)| json!({"w": w, "h": h})), r[3], "{}", r[0]);
        assert_eq!(
            jpeg_size(b).map_or(Value::Null, |j| json!({"h": j.h, "w": j.w, "components": j.components, "progressive": j.progressive})),
            r[4],
            "{}",
            r[0]
        );
    }
}
