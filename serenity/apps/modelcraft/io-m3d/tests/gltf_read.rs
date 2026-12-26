//! JS-oracle tests for `cc_io_m3d::gltf_read` (io/gltf-read.js at tag modelcraft-v0.16.0, run under Node). Expected values
//! are the Node output (`data/gltf_read_oracle.json`, numbers to 13 significant digits), made with
//!   node oracle_gltf.mjs > apps/modelcraft/io-m3d/tests/data/gltf_read_oracle.json
//! The script runs a copy of `app/io/gltf-read.js` in which the one line `import { t } from '../i18n.js'` is replaced by a
//! `t` that returns `JSON.stringify([key, fills])` (so an error or a note is compared by its key and fills, not by the
//! words of a language) and `dataUri` is exported. Inputs: one .glb with every feature (all attribute kinds, normalised and
//! padded-matrix accessors, sparse accessors, strides, morph targets, instancing, skins, animations, cameras, lights,
//! every material extension, textures and images in every format, notes), the same as .gltf text with data-URI and
//! resolved buffers, container faults, meshopt and Draco through stub decoders (fixed formulas, the same in both
//! languages), small limits, and 90 hostile variants of the rich file (a value or a key changed at random). Floats are
//! compared to 1e-9 (relative to the value, at least 1).

use std::collections::HashMap;
use std::sync::OnceLock;

use cc_io_m3d::gltf_read::*;
use cc_io_m3d::jsx::base64_node;
use serde_json::Value;

const ORACLE: &str = include_str!("data/gltf_read_oracle.json");
const TOL: f64 = 1e-9;

fn oracle() -> &'static Value {
    static PARSED: OnceLock<Value> = OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(ORACLE).unwrap_or(Value::Null))
}

/// Compare two JSON values, numbers to TOL; the path of the first difference.
fn diff(a: &Value, b: &Value, path: &str) -> Option<String> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() <= TOL * y.abs().max(1.0) { None } else { Some(format!("{path}: {x} vs {y}")) }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                return Some(format!("{path}: length {} vs {}", x.len(), y.len()));
            }
            x.iter().zip(y).enumerate().find_map(|(i, (p, q))| diff(p, q, &format!("{path}[{i}]")))
        }
        (Value::Object(x), Value::Object(y)) => {
            // (key order is not compared: JSON objects are unordered)
            let (mut kx, mut ky): (Vec<&String>, Vec<&String>) = (x.keys().collect(), y.keys().collect());
            kx.sort();
            ky.sort();
            if kx != ky {
                return Some(format!("{path}: keys {kx:?} vs {ky:?}"));
            }
            x.iter().find_map(|(k, v)| y.get(k).and_then(|w| diff(v, w, &format!("{path}.{k}"))))
        }
        _ if a == b => None,
        _ => Some(format!("{path}: {a} vs {b}")),
    }
}

fn draco(bytes: &[u8], list: &[(String, i64, DracoKind)]) -> Result<DracoOut, String> {
    if bytes.is_empty() {
        return Err("boom".to_string());
    }
    let mut attrs = HashMap::new();
    for (k, _, kind) in list {
        let nc = if k == "POSITION" || k == "NORMAL" {
            3
        } else if k.starts_with("TEXCOORD") {
            2
        } else {
            4
        };
        let n = 3 * nc;
        let data = if *kind == DracoKind::U16 {
            Data::U32((0..n).map(|i| (i % 2) as u32).collect())
        } else {
            Data::F32((0..n).map(|i| ((k.len() + i) as f32) * 0.5).collect())
        };
        attrs.insert(k.clone(), DracoAttr { data, nc });
    }
    Ok(DracoOut { indices: vec![0, 1, 2], points: 3, attrs })
}

fn meshopt(out: &mut [u8], _count: usize, _stride: usize, src: &[u8], mode: &str, filter: &str) -> Result<(), String> {
    if src.is_empty() {
        return Err("empty".to_string());
    }
    let m = ["ATTRIBUTES", "TRIANGLES", "INDICES"].iter().position(|x| *x == mode).unwrap_or(0);
    for (i, o) in out.iter_mut().enumerate() {
        *o = ((usize::from(src[i % src.len()]) + i + m + filter.len()) & 255) as u8;
    }
    Ok(())
}

fn limits_of(v: &Value) -> Option<Limits> {
    let o = v.as_object()?;
    let mut l = Limits::default();
    for (k, x) in o {
        let x = x.as_f64()?;
        match k.as_str() {
            "numbers" => l.numbers = x,
            "accessor" => l.accessor = x,
            "nodes" => l.nodes = x,
            "meshes" => l.meshes = x,
            "primitives" => l.primitives = x,
            "materials" => l.materials = x,
            "images" => l.images = x,
            "imageBytes" => l.image_bytes = x,
            "animations" => l.animations = x,
            "depth" => l.depth = x,
            _ => {}
        }
    }
    Some(l)
}

#[test]
fn read_gltf_matches_the_javascript() {
    let o = oracle();
    let cases = o["cases"].as_array().cloned().unwrap_or_default();
    assert!(cases.len() >= 150);
    let mut bad: Vec<String> = Vec::new();
    let (mut oks, mut errs) = (0, 0);
    for c in &cases {
        let label = c["label"].as_str().unwrap_or("?");
        let input = base64_node(c["input"].as_str().unwrap_or(""));
        let files: Option<HashMap<String, Vec<u8>>> = c["files"].as_object().map(|m| {
            m.iter()
                .map(|(k, v)| {
                    (k.clone(), v.as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u8).collect()).unwrap_or_default())
                })
                .collect()
        });
        let resolve = |uri: &str| -> Option<Vec<u8>> { files.as_ref().and_then(|f| f.get(uri).cloned()) };
        let draco_fn: DracoFn = &draco;
        let meshopt_fn: MeshoptFn = &meshopt;
        let resolve_fn: ResolveFn = &resolve;
        let opts = Opts {
            resolve: files.as_ref().map(|_| resolve_fn),
            draco: if c["draco"] == Value::Bool(true) { Some(draco_fn) } else { None },
            meshopt: if c["meshopt"] == Value::Bool(true) { Some(meshopt_fn) } else { None },
            limits: limits_of(&c["limits"]),
        };
        let got = read_gltf(&input, &opts);
        let want = &c["out"];
        match (got, want["ok"].as_str()) {
            (Ok(s), Some(text)) => {
                oks += 1;
                let w: Value = serde_json::from_str(text).unwrap_or(Value::Null);
                if let Some(d) = diff(&s.to_json(), &w, "scene") {
                    bad.push(format!("{label}: {d}"));
                }
            }
            (Err(e), None) => {
                errs += 1;
                let (code, msg) = (want["err"]["code"].as_str(), want["err"]["msg"].as_str().unwrap_or(""));
                let same = match code {
                    Some(code) => e.code == code && e.key_json() == msg,
                    None => e.code == "uri_error" && msg == "URIError",
                };
                if !same {
                    bad.push(format!("{label}: error {} {} vs {code:?} {msg}", e.code, e.key_json()));
                }
            }
            (Ok(_), None) => bad.push(format!("{label}: JS refused ({}), port read it", want["err"])),
            (Err(e), Some(_)) => bad.push(format!("{label}: port refused ({} {}), JS read it", e.code, e.key_json())),
        }
    }
    assert!(oks > 40 && errs > 40, "ok {oks} err {errs}");
    assert!(bad.is_empty(), "{} mismatches, first: {:#?}", bad.len(), &bad[..bad.len().min(25)]);
}

#[test]
fn helpers_match_the_javascript() {
    let f = &oracle()["fns"];
    let mut bad = Vec::new();
    for c in f["trs"].as_array().cloned().unwrap_or_default() {
        let g = |i: usize| -> Vec<f64> {
            c["a"][i].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
        };
        let (t, r, s) = (g(0), g(1), g(2));
        let got = trs([t[0], t[1], t[2]], [r[0], r[1], r[2], r[3]], [s[0], s[1], s[2]]);
        let want: Vec<f64> = c["out"].as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default();
        if want.len() != 16 || got.iter().zip(&want).any(|(a, b)| (a - b).abs() > TOL * b.abs().max(1.0)) {
            bad.push(format!("trs {}", c["a"]));
        }
    }
    for c in f["safeUri"].as_array().cloned().unwrap_or_default() {
        if safe_uri(c["a"].as_str().unwrap_or("")) != c["out"].as_str().unwrap_or("?") {
            bad.push(format!("safeUri {}", c["a"]));
        }
    }
    for c in f["sniff"].as_array().cloned().unwrap_or_default() {
        let bytes: Option<Vec<u8>> = c["a"].as_array().map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u8).collect());
        let got = bytes.as_deref().and_then(sniff_image);
        if got != c["out"].as_str() {
            bad.push(format!("sniff {}", c["a"]));
        }
    }
    for c in f["dataUri"].as_array().cloned().unwrap_or_default() {
        let got = data_uri(c["a"].as_str().unwrap_or(""));
        let ok = match (got, c["err"] == Value::Bool(true)) {
            (Err(e), true) => e.code == "uri_error",
            (Ok(None), false) => c["out"].is_null(),
            (Ok(Some(b)), false) => {
                c["out"].as_array().is_some_and(|a| a.iter().map(|x| x.as_u64().unwrap_or(999)).eq(b.iter().map(|x| u64::from(*x))))
            }
            _ => false,
        };
        if !ok {
            bad.push(format!("dataUri {}", c["a"]));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
