//! JS-oracle test for `cc_m3d::psd_read` (cvt2d/psd-read.js of the 0.17.0 tree, run under Node). Expected values are in
//! `data/psd_read_oracle.json`, made with `CC_APP=<app folder> node tests/oracle_js/o_psd_read.mjs > tests/data/psd_read_oracle.json`.
//! Each file is stored as base64 with the answer of `readPsd` (pixels summarised by length, sum, head and tail).

use cc_m3d::acis_dxf::b64_to_bytes;
use cc_m3d::psd_read::*;
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/psd_read_oracle.json");

fn sum_of(a: &[u8]) -> Value {
    let s: u64 = a.iter().map(|x| u64::from(*x)).sum();
    let first: Vec<u8> = a.iter().take(16).copied().collect();
    let last: Vec<u8> = a.iter().skip(a.len().saturating_sub(8)).copied().collect();
    json!({ "n": a.len(), "sum": s, "first": first, "last": last })
}
fn sum_opt(a: &Option<Vec<u8>>) -> Value {
    a.as_deref().map_or(Value::Null, sum_of)
}
fn pairs(l: &[(String, u32)]) -> Value {
    let mut m = serde_json::Map::new();
    for (k, v) in l {
        m.insert(k.clone(), json!(v));
    }
    Value::Object(m)
}
fn summary(r: &Psd) -> Value {
    let layers: Vec<Value> = r
        .layers
        .iter()
        .map(|l| {
            json!({ "name": l.name, "left": l.left, "top": l.top, "width": l.width, "height": l.height, "opacity": l.opacity,
                "blend": l.blend, "visible": l.visible, "groupPath": l.group_path, "rgba": sum_opt(&l.rgba) })
        })
        .collect();
    let merged = r.merged.as_ref().map_or(Value::Null, |m| json!({ "width": m.width, "height": m.height, "rgba": sum_of(&m.rgba) }));
    let rp = &r.report;
    json!({ "version": r.version, "width": r.width, "height": r.height, "depth": r.depth, "mode": r.mode, "dpi": r.dpi,
        "layers": layers, "merged": merged,
        "report": { "adjustments": pairs(&rp.adjustments), "effects": pairs(&rp.effects), "empty": rp.empty, "masks": rp.masks,
            "clipped": rp.clipped, "groupSettings": rp.group_settings, "noMerged": rp.no_merged } })
}

#[test]
fn files() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let files = o["files"].as_object().unwrap();
    assert!(files.len() > 60);
    let mut bad = Vec::new();
    for (name, f) in files {
        let bytes = b64_to_bytes(f["b64"].as_str().unwrap());
        let mut opts = PsdOpts::default();
        if let Some(b) = f["opts"]["budget"].as_f64() {
            opts.budget = b;
        }
        if f["opts"]["merged"] == json!(false) {
            opts.merged = false;
        }
        if f["opts"]["layers"] == json!(false) {
            opts.layers = false;
        }
        match read_psd(&bytes, &opts) {
            Ok(r) => {
                let got = summary(&r);
                if f.get("r").is_none() || !same(&f["r"], &got) {
                    bad.push(format!(
                        "{name}: expected {} got {}",
                        f.get("r").map_or("error".to_string(), |x| x.to_string().chars().take(600).collect()),
                        got.to_string().chars().take(600).collect::<String>()
                    ));
                }
            }
            Err(e) => {
                let want = (f["err"].as_str().unwrap_or(""), f["detail"].as_str().unwrap_or(""));
                if f.get("err").is_none() || want != (e.code.as_str(), e.detail.as_str()) {
                    bad.push(format!("{name}: expected {:?} / {:?} got {} / {}", f.get("err"), f.get("detail"), e.code, e.detail));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), files.len(), bad.join("\n"));
}

/// Same values; floats to 1e-9; numbers compared as numbers.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => (x.as_f64().unwrap_or(f64::NAN) - y.as_f64().unwrap_or(f64::NAN)).abs() <= 1e-9,
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

#[test]
fn blend_keys_and_packbits() {
    let o: Value = serde_json::from_str(ORACLE).unwrap();
    let blend = o["blend"].as_object().unwrap();
    assert_eq!(blend.len(), BLEND_KEYS.len());
    for (k, v) in BLEND_KEYS {
        assert_eq!(blend.get(k).and_then(Value::as_str), Some(v), "{k}");
    }
    for c in o["unpack"].as_array().unwrap() {
        let src: Vec<u8> = c["src"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u8).collect();
        let mut out = vec![0u8; c["n"].as_u64().unwrap() as usize];
        match unpack_bits(&src, &mut out) {
            Ok(()) => {
                let want: Vec<u8> = c["r"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as u8).collect();
                assert_eq!(out, want, "{c}");
            }
            Err(e) => assert_eq!((c["err"].as_str().unwrap(), c["detail"].as_str().unwrap()), (e.code.as_str(), e.detail.as_str()), "{c}"),
        }
    }
}
