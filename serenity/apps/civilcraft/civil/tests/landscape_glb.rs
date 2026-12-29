//! landscape/glb.js (0.17.0) against the module run under Node, on binary glTF files built by the oracle script (every refusal, the
//! node transforms, modes, strides, images and limits); each file is in the oracle as base64.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs glb_oracle.mjs > tests/data/landscape_glb_oracle.json`.
use cc_civil::landscape_glb::*;
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/landscape_glb_oracle.json")).unwrap_or(Value::Null)
}
fn unb64(s: &str) -> Vec<u8> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0u32);
    for c in s.bytes() {
        if let Some(v) = val(c) {
            acc = (acc << 6) | u32::from(v);
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push(((acc >> bits) & 0xff) as u8);
            }
        }
    }
    out
}
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * (1.0 + a.abs().max(b.abs()))
}

#[test]
fn glb_models_read_and_refuse_as_the_javascript_does() {
    let o = oracle();
    let cases = o["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() >= 90);
    for c in &cases {
        let name = c["name"].as_str().unwrap_or("");
        let mut l = GlbLimits::default();
        if let Some(m) = c["limits"].as_object() {
            for (k, v) in m {
                let v = v.as_f64().unwrap_or(0.0);
                match k.as_str() {
                    "bytes" => l.bytes = v,
                    "json" => l.json = v,
                    "tris" => l.tris = v,
                    "nodes" => l.nodes = v,
                    "depth" => l.depth = v,
                    "images" => l.images = v,
                    "imageBytes" => l.image_bytes = v,
                    "textureSide" => l.texture_side = v,
                    _ => {}
                }
            }
        }
        // a value that is not bytes is refused by the JavaScript as 'bad-glb': an empty slice is the same refusal here
        let bytes = c["b64"].as_str().map(unb64).unwrap_or_default();
        let got = read_glb_model(&bytes, &l);
        match (got, c["r"].get("err").and_then(Value::as_str)) {
            (Err(e), Some(want)) => assert_eq!(e, want, "{name}"),
            (Err(e), None) => panic!("{name}: refused with {e}, the JavaScript read it"),
            (Ok(_), Some(want)) => panic!("{name}: read, the JavaScript refused with {want}"),
            (Ok(m), None) => {
                let w = &c["r"]["ok"];
                let wp: Vec<f64> =
                    w["positions"].as_array().map(|a| a.iter().map(|v| v.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default();
                assert_eq!(m.positions.len(), wp.len(), "{name}: positions");
                for (i, (g, e)) in m.positions.iter().zip(&wp).enumerate() {
                    assert!(near(f64::from(*g), *e), "{name}: position {i}: {g} vs {e}");
                }
                let wi: Vec<u32> =
                    w["indices"].as_array().map(|a| a.iter().map(|v| v.as_u64().unwrap_or(0) as u32).collect()).unwrap_or_default();
                assert_eq!(m.indices, wi, "{name}: indices");
                let wn: Vec<&str> = w["notes"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
                assert_eq!(m.notes, wn, "{name}: notes");
            }
        }
    }
}

#[test]
fn image_headers_give_their_size() {
    let o = oracle();
    for c in o["imageSizes"].as_array().cloned().unwrap_or_default() {
        let name = c["name"].as_str().unwrap_or("");
        let got = c["b64"].as_str().and_then(|b| image_size(&unb64(b)));
        let want = c["r"].as_object().map(|m| (m["w"].as_u64().unwrap_or(0) as u32, m["h"].as_u64().unwrap_or(0) as u32));
        assert_eq!(got, want, "imageSize {name}");
    }
    let l = &o["limits"];
    let d = GlbLimits::default();
    assert_eq!(l["bytes"].as_f64(), Some(d.bytes));
    assert_eq!(l["json"].as_f64(), Some(d.json));
    assert_eq!(l["tris"].as_f64(), Some(d.tris));
    assert_eq!(l["nodes"].as_f64(), Some(d.nodes));
    assert_eq!(l["depth"].as_f64(), Some(d.depth));
    assert_eq!(l["images"].as_f64(), Some(d.images));
    assert_eq!(l["imageBytes"].as_f64(), Some(d.image_bytes));
    assert_eq!(l["textureSide"].as_f64(), Some(d.texture_side));
}
