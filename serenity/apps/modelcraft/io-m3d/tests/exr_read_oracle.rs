//! JS-oracle test for `cc_io_m3d::exr_read` (exr/exr.js of the 0.17.0 tree, run under Node): 130 files — the JS writer's own
//! output (none, RLE, ZIPS, ZIP, PIZ; scanline and tiled; origins, layers, long names, a dozen attribute types), hand-built
//! PXR24, B44 and B44A files, subsampled channels, mipmap / ripmap tile levels, a multi-part file with a tiled part and an
//! unreadable one, and damage (cut at many places, bytes flipped or scrambled, a zeroed offset table, strict mode, limits).
//! Expected values are Node output (`data/exr_read_oracle.json`), made with
//!   JSAPP=<app folder of the 0.17.0 JS> node g_exr.mjs > tests/data/exr_read_oracle.json
//! Every channel is compared by its sample count, an FNV-1a hash of its f32 / u32 bit patterns and its first and last three
//! samples; headers and notes exactly (numbers as numbers); errors by code and sentence.

use cc_io_m3d::exr_read::{Channel, PartOut, ReadOpts, Samples, read_exr, rgba_of};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/exr_read_oracle.json");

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

fn fnv(a: &[u32]) -> u64 {
    let mut h: u32 = 2166136261;
    for x in a {
        for k in [0, 8, 16, 24] {
            h ^= (x >> k) & 255;
            h = h.wrapping_mul(16777619);
        }
    }
    h as u64
}

fn bits(s: &Samples) -> Vec<u32> {
    match s {
        Samples::F32(v) => v.iter().map(|x| x.to_bits()).collect(),
        Samples::U32(v) => v.clone(),
    }
}

fn chan_sum(c: &Channel) -> Value {
    let Some(d) = &c.data else { return json!({ "name": c.name, "data": null }) };
    let u = bits(d);
    json!({ "name": c.name, "type": c.ty.name(), "xSampling": c.x_sampling, "ySampling": c.y_sampling, "pLinear": c.p_linear,
        "width": c.width, "height": c.height, "n": u.len(), "fnv": fnv(&u),
        "head": u.iter().take(3).collect::<Vec<_>>(), "tail": u[u.len().saturating_sub(3)..].to_vec() })
}

fn part_sum(p: &PartOut) -> Value {
    match p {
        PartOut::Err(e) => json!({ "error": e.error, "code": e.code, "index": e.index, "name": e.name }),
        PartOut::Ok(p) => {
            let w = p.data_window;
            json!({ "index": p.index, "name": p.name, "type": p.ty, "width": p.width, "height": p.height,
                "dataWindow": { "xMin": w.x_min, "yMin": w.y_min, "xMax": w.x_max, "yMax": w.y_max },
                "displayWindow": p.display_window, "compression": p.compression, "lineOrder": p.line_order,
                "tiles": p.tiles.clone().unwrap_or(Value::Null), "header": Value::Object(p.header.clone()),
                "types": p.types.iter().map(|(k, v)| (k.clone(), json!(v))).collect::<serde_json::Map<_, _>>(),
                "missing": p.missing, "channels": p.channels.iter().map(chan_sum).collect::<Vec<_>>() })
        }
    }
}

/// Deep equality with numbers compared as numbers (1 and 1.0 are the same).
fn veq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(a, b)| veq(a, b)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| veq(v, w))),
        _ => a == b,
    }
}

/// The first place two values differ, as a path.
fn first_diff(a: &Value, b: &Value, path: &str) -> String {
    match (a, b) {
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                if !veq(p, q) {
                    return first_diff(p, q, &format!("{path}[{i}]"));
                }
            }
            path.to_string()
        }
        (Value::Object(x), Value::Object(y)) => {
            for (k, p) in x {
                match y.get(k) {
                    Some(q) if veq(p, q) => {}
                    Some(q) => return first_diff(p, q, &format!("{path}.{k}")),
                    None => return format!("{path}.{k} (only in Rust)"),
                }
            }
            for k in y.keys() {
                if !x.contains_key(k) {
                    return format!("{path}.{k} (only in JS)");
                }
            }
            path.to_string()
        }
        _ => format!("{path}: got {a} want {b}"),
    }
}

fn run(bytes: &[u8], o: &Value) -> Value {
    let limits = o["limits"]["pixels"].as_f64().map(|pixels| cc_io_m3d::exr_read::Limits { pixels, ..Default::default() });
    let opts = ReadOpts {
        part: o["part"].as_u64().map(|x| x as usize),
        all_parts: o["allParts"].as_bool(),
        strict: o["strict"].as_bool().unwrap_or(false),
        limits,
    };
    match read_exr(bytes, &opts) {
        Err(e) => json!({ "err": { "code": e.code, "message": e.message } }),
        Ok(img) => {
            let pick = img.main.index;
            let first = img.parts.iter().find_map(|p| match p {
                PartOut::Ok(p) if p.channels.first().is_some_and(|c| c.data.is_some()) => Some(&**p),
                _ => None,
            });
            let rgba = match rgba_of(first.unwrap_or(&img.main), None) {
                Err(_) => json!({ "err": true }),
                Ok(None) => Value::Null,
                Ok(Some(q)) => {
                    let u: Vec<u32> = q.data.iter().map(|x| x.to_bits()).collect();
                    json!({ "w": q.width, "h": q.height, "layer": q.layer, "fnv": fnv(&u), "head": u.iter().take(4).collect::<Vec<_>>() })
                }
            };
            json!({ "version": img.version, "multipart": img.multipart, "notes": img.notes, "incomplete": img.incomplete, "main": pick,
                "parts": img.parts.iter().map(part_sum).collect::<Vec<_>>(), "rgba": rgba })
        }
    }
}

#[test]
fn read_exr_like_js() {
    let w: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let cases = w["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() >= 120);
    let (mut bad, mut ok_n, mut err_n, mut incomplete) = (Vec::new(), 0, 0, 0);
    for c in &cases {
        let bytes = unb64(c["b64"].as_str().unwrap_or(""));
        let got = run(&bytes, &c["opts"]);
        let want = &c["r"];
        if want.get("err").is_some() {
            err_n += 1;
        } else {
            ok_n += 1;
            if want["incomplete"].as_bool() == Some(true) {
                incomplete += 1;
            }
        }
        if !veq(&got, want) {
            bad.push(format!("{}: {}", c["label"], first_diff(&got, want, "")));
        }
    }
    assert!(ok_n >= 85 && err_n >= 20 && incomplete >= 8, "oracle mix: {ok_n} read, {err_n} refused, {incomplete} incomplete");
    assert!(
        bad.is_empty(),
        "{} of {} files differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(6).cloned().collect::<Vec<_>>().join("\n")
    );
}
