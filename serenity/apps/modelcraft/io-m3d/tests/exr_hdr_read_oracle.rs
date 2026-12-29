//! JS-oracle test for `cc_io_m3d::exr_read::{read_hdr, read_hdr_image}` (exr/hdr.js and exr/index.js of the 0.17.0 tree, run
//! under Node): Radiance .hdr files from the JS writer (flat and new-RLE rows, several sizes), all eight orientations, EXPOSURE
//! lines, xyze, CRLF, the old run-length form, a damaged new-RLE row at many places, cuts, limits, and an EXR / rubbish file sent
//! through `readHdrImage`. Expected values are Node output (`data/exr_hdr_read_oracle.json`), made with
//!   JSAPP=<app folder of the 0.17.0 JS> node g_hdr.mjs > tests/data/exr_hdr_read_oracle.json
//! A sample array is compared by its count, an FNV-1a hash of its f32 bit patterns and its first and last three samples.

use cc_io_m3d::exr_read::{Limits, ReadOpts, read_hdr, read_hdr_image};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/exr_hdr_read_oracle.json");

fn unb64(s: &str) -> Vec<u8> {
    let val = |c: u8| -> u32 {
        match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a') as u32 + 26,
            b'0'..=b'9' => (c - b'0') as u32 + 52,
            b'+' => 62,
            b'/' => 63,
            _ => 0,
        }
    };
    let mut out = Vec::new();
    let b: Vec<u8> = s.bytes().filter(|c| *c != b'=').collect();
    for ch in b.chunks(4) {
        let mut v = 0u32;
        for (i, c) in ch.iter().enumerate() {
            v |= val(*c) << (18 - 6 * i);
        }
        out.push((v >> 16) as u8);
        if ch.len() > 2 {
            out.push((v >> 8) as u8);
        }
        if ch.len() > 3 {
            out.push(v as u8);
        }
    }
    out
}

fn sum(d: &[f32]) -> Value {
    let u: Vec<u32> = d.iter().map(|x| x.to_bits()).collect();
    let mut h: u32 = 2166136261;
    for x in &u {
        for k in [0, 8, 16, 24] {
            h ^= (x >> k) & 255;
            h = h.wrapping_mul(16777619);
        }
    }
    json!({ "n": u.len(), "fnv": h, "head": u.iter().take(3).collect::<Vec<_>>(), "tail": u[u.len().saturating_sub(3)..].to_vec() })
}

fn veq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(a, b)| veq(a, b)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| veq(v, w))),
        _ => a == b,
    }
}

#[test]
fn hdr_like_js() {
    let w: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let cases = w["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() >= 50);
    let mut bad = Vec::new();
    let mut refused = 0;
    for c in &cases {
        let bytes = unb64(c["b64"].as_str().unwrap_or(""));
        let limits = c["opts"]["limits"]["pixels"].as_f64().map(|pixels| Limits { pixels, ..Default::default() });
        let got = match read_hdr(&bytes, limits) {
            Err(e) => json!({ "err": { "code": e.code, "message": e.message } }),
            Ok(h) => json!({ "width": h.width, "height": h.height, "exposure": h.exposure, "xyz": h.xyz,
                "header": h.header.iter().map(|(k, v)| (k.clone(), json!(v))).collect::<serde_json::Map<_, _>>(), "data": sum(&h.data) }),
        };
        if got.get("err").is_some() {
            refused += 1;
        }
        if !veq(&got, &c["r"]) {
            bad.push(format!("{}: got {got} want {}", c["label"], c["r"]));
        }
        let opts = ReadOpts { limits, ..Default::default() };
        let img = match read_hdr_image(&bytes, &opts, None) {
            Err(e) => json!({ "err": { "code": e.code, "message": e.message } }),
            Ok(q) => json!({ "width": q.width, "height": q.height, "format": q.format, "exposure": q.exposure, "notes": q.notes,
                "incomplete": q.incomplete, "data": sum(&q.data) }),
        };
        if !veq(&img, &c["img"]) {
            bad.push(format!("{} (readHdrImage): got {img} want {}", c["label"], c["img"]));
        }
    }
    assert!(refused >= 15, "only {refused} refused");
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(6).cloned().collect::<Vec<_>>().join("\n"));
}
