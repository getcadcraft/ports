//! meshimport.js (0.17.0) read3mf: the slicer `Metadata/` keep (MW.1359) against the JS: `node tests/read3mf_keep_oracle.mjs
//! <partcraft-0.17.0>/app > tests/data/read3mf_keep_oracle.json` built 3MF files (stored and deflated) and read them under node.

mod common;

use cc_part::mesh_import::read_3mf;
use common::close;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/read3mf_keep_oracle.json");

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap_or(0)).collect()
}

fn run(c: &Value) -> Value {
    let bytes = unhex(c["input"]["hex"].as_str().unwrap_or(""));
    let r = match read_3mf(&bytes) {
        Ok(r) => r,
        Err(e) => return json!({"__err": e.key}),
    };
    let notes: Vec<Value> = r
        .notes
        .iter()
        .map(|n| {
            let mut vars = serde_json::Map::new();
            for (k, v) in &n.vars {
                vars.insert((*k).to_string(), json!(v));
            }
            if n.key == "mesh.note.3mf_left" {
                let list = r.left.iter().take(8).cloned().collect::<Vec<_>>().join(", ") + if r.left.len() > 8 { " \u{2026}" } else { "" };
                vars.insert("list".to_string(), json!(list));
            }
            json!({"key": n.key, "vars": vars})
        })
        .collect();
    let kept = if r.kept.is_empty() {
        Value::Null
    } else {
        Value::Array(
            r.kept
                .iter()
                .map(|(n, t)| {
                    let u: Vec<u16> = t.encode_utf16().collect();
                    let head = String::from_utf16_lossy(&u[..u.len().min(60)]);
                    let tail = String::from_utf16_lossy(&u[u.len().saturating_sub(20)..]);
                    json!({"name": n, "len": u.len(), "head": head, "tail": tail})
                })
                .collect(),
        )
    };
    json!({"positions": r.positions.len(), "indices": r.indices.len(), "objects": r.objects, "notes": notes, "kept": kept})
}

#[test]
fn read_3mf_keeps_slicer_metadata_like_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = root["cases"].as_array().expect("cases");
    let mut bad = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let name = format!("#{i} {}", c["name"]);
        let Some(want) = c["out"].get("ok") else {
            bad.push(format!("{name}: the JS threw {}", c["out"]["err"]));
            continue;
        };
        close(want, &run(c), &name, &mut bad);
    }
    assert!(cases.len() >= 11, "{} cases", cases.len());
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(12)]);
}
