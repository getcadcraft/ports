//! thumbnail.rs (thumbnail.js; CadCraft 0.17.0) against the JavaScript. `tests/data/thumbnail_oracle.json` was made by
//! `CC_APP=<0.17.0 app folder> node thumbnail_oracle.mjs > thumbnail_oracle.json` (fitSize, dibFromRGBA, pngFromRGBA, the DXF section
//! written, replaced and read on hostile text, readDwgPreview on 25 built files, toImage, previewOfFile).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use cc_io_cad::thumbnail::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/thumbnail_oracle.json");

fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect()
}
fn summ(b: &[u8]) -> Value {
    if b.len() <= 400 {
        return json!({ "hex": hex(b) });
    }
    let mut s: u64 = 0;
    for (i, x) in b.iter().enumerate() {
        s = (s + u64::from(*x) * ((i as u64 % 251) + 1)) % 4_294_967_296;
    }
    json!({ "n": b.len(), "sum": s, "head": hex(&b[..64]), "tail": hex(&b[b.len() - 32..]) })
}
fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Infinity" => f64::INFINITY,
        v => v.as_f64().unwrap(),
    }
}
fn img(r: Option<(&str, Vec<u8>)>) -> Value {
    r.map_or(Value::Null, |(t, b)| json!({ "type": t, "bytes": hex(&b) }))
}

#[test]
fn sizes_and_pictures() {
    let o = oracle();
    for w in o["fit"].as_array().unwrap() {
        let max = if w["max"].is_null() { 256.0 } else { num(&w["max"]) };
        let (a, b) = fit_size(num(&w["w"]), num(&w["h"]), max);
        assert_eq!((a, b), (num(&w["r"]["w"]), num(&w["r"]["h"])), "{w}");
    }
    for w in o["pics"].as_array().unwrap() {
        let (pw, ph) = (w["w"].as_i64().unwrap() as i32, w["h"].as_i64().unwrap() as i32);
        let n = w["n"].as_u64().unwrap() as usize;
        let rgba: Vec<u8> = match w["rgba"].as_str() {
            Some(h) => unhex(h),
            // the big pictures are made by a formula in the oracle script: (i * 7 + (i >> 8)) & 255
            None => (0..n).map(|i| ((i * 7 + (i >> 8)) & 255) as u8).collect(),
        };
        if w.get("dibThrows").is_some() {
            assert!(dib_from_rgba(&[], pw, ph).is_none());
            continue;
        }
        let dib = dib_from_rgba(&rgba, pw, ph).unwrap();
        assert_eq!(summ(&dib), w["dib"], "dib {w}");
        if pw >= 0 && ph >= 0 && w.get("png").is_some() {
            let png = png_from_rgba(&rgba, pw as u32, ph as u32).unwrap();
            assert_eq!(summ(&png), w["png"], "png {w}");
            let p = preview_of(&rgba, pw as u32, ph as u32).unwrap();
            assert_eq!((summ(&p.bmp), summ(&p.png)), (w["dib"].clone(), w["png"].clone()));
        }
    }
}

#[test]
fn dxf_section() {
    let o = oracle();
    for w in o["dxfLines"].as_array().unwrap() {
        assert_eq!(json!(dxf_thumbnail_lines(&unhex(w["dib"].as_str().unwrap()))), w["r"], "{w}");
    }
    for w in o["dxf"].as_array().unwrap() {
        let dib = unhex(w["dib"].as_str().unwrap());
        let r = add_thumbnail_to_dxf(w["text"].as_str().unwrap(), &dib);
        assert_eq!(r, w["r"].as_str().unwrap(), "{} {}", w["name"], w["dib"]);
        let back = read_dxf_thumbnail(&r).map(|b| hex(&b));
        assert_eq!(json!(back), w["back"], "back {} {}", w["name"], w["dib"]);
    }
    for w in o["read"].as_array().unwrap() {
        let r = read_dxf_thumbnail(w["t"].as_str().unwrap()).map(|b| hex(&b));
        assert_eq!(json!(r), w["r"], "{}", w["t"]);
    }
}

#[test]
fn dwg_previews_and_images() {
    let o = oracle();
    for w in o["dwg"].as_array().unwrap() {
        let b = unhex(w["bytes"].as_str().unwrap());
        let pv = read_dwg_preview(&b);
        let pj = pv.as_ref().map_or(Value::Null, |p| json!({ "kind": p.kind, "bytes": hex(&p.bytes) }));
        assert_eq!(pj, w["pv"], "{}", w["name"]);
        assert_eq!(img(to_image(pv.as_ref())), w["img"], "img {}", w["name"]);
    }
    for w in o["image"].as_array().unwrap() {
        let pv = if w["pv"].is_null() {
            None
        } else {
            let kind = match w["pv"]["kind"].as_str() {
                Some("png") => "png",
                Some("wmf") => "wmf",
                Some("bmp") => "bmp",
                _ => "none",
            };
            Some(DwgPreview { kind, bytes: unhex(w["pv"]["bytes"].as_str().unwrap_or("")) })
        };
        assert_eq!(img(to_image(pv.as_ref())), w["r"], "{w}");
    }
    for w in o["file"].as_array().unwrap() {
        let b = w["bytes"].as_str().map(unhex).unwrap_or_default();
        assert_eq!(img(preview_of_file(&b, w["n"].as_str().unwrap())), w["r"], "{}", w["name"]);
    }
}
