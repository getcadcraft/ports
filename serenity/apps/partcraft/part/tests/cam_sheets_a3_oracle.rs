//! The nest DXF reader (`readOutlines` of nest/nest.js) and the sheet path of cam-sheets.js (`sheetsFromDxf`, `sheetPrograms`,
//! `sheetsGcode`, 0.17.0) against the JS: `tests/cam_sheets_a3_oracle.mjs` ran them under node on hand-written DXF files and
//! saved what they answered (`tests/data/cam_sheets_a3_oracle.json`). Numbers at 1e-9 (relative); the G-code text by length,
//! FNV-1a-64 hash and its first lines.
//!   node tests/cam_sheets_a3_oracle.mjs <app dir of PartCraft 0.17.0> tests/data/cam_sheets_a3_oracle.json

use cc_part::cam_sheets::{sheets_from_dxf, sheets_gcode};
use cc_part::jv;
use cc_part::nest::read_outlines;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_sheets_a3_oracle.json");

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if x != y && (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} != {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            if kx != ky {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            for (k, v) in x {
                if let Some(w) = y.get(k) {
                    close(v, w, &format!("{path}.{k}"), bad);
                }
            }
        }
        _ => {
            if a != b {
                bad.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:x}")
}

fn rust_opts(o: &Value) -> Value {
    o.clone()
}

#[test]
fn sheets_match_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap_or_default();
    assert!(cases.len() > 100, "oracle data missing");
    let store = cases.iter().find(|c| jv::s(c, "fn") == "$texts").cloned().unwrap_or(Value::Null);
    let texts = &store["input"];
    let optsets = &store["out"]["ok"];
    let mut bad: Vec<String> = Vec::new();
    let mut counts = std::collections::BTreeMap::new();
    for (n, c) in cases.iter().enumerate() {
        let f = jv::s(c, "fn").to_string();
        let inp = &c["input"];
        let want = &c["out"];
        let name = jv::s(inp, "name").to_string();
        // the custom-post case runs on the "basic" drawing
        let text = jv::s(texts, if name == "custom_ok" { "basic" } else { &name }).to_string();
        let got: Value = match f.as_str() {
            "readOutlines" => {
                let skip: Vec<&str> = jv::arr(inp.get("skip")).iter().filter_map(Value::as_str).collect();
                let r = read_outlines(&text, &skip);
                let parts: Vec<Value> = r
                    .parts
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        jv::obj(vec![
                            ("name", format!("Part {}", i + 1).into()),
                            ("loops", Value::Array(p.iter().map(|l| Value::Array(l.clone())).collect())),
                        ])
                    })
                    .collect();
                jv::obj(vec![(
                    "ok",
                    jv::obj(vec![
                        ("parts", Value::Array(parts)),
                        ("units", r.units.into()),
                        ("notes", Value::Array(r.notes.into_iter().map(Value::String).collect())),
                    ]),
                )])
            }
            "sheetsFromDxf" => {
                let scale = inp.get("scale").and_then(Value::as_f64);
                let r = sheets_from_dxf(&text, scale);
                jv::obj(vec![(
                    "ok",
                    jv::obj(vec![("sheets", Value::Array(r.sheets)), ("units", r.units.into()), ("notes", Value::Array(r.notes))]),
                )])
            }
            "sheetsGcode" => {
                let opts = rust_opts(&optsets[jv::s(inp, "opts")]);
                let opts = if jv::s(inp, "opts") == "custom" {
                    jv::obj(vec![
                        ("thickness", jv::num(12.0)),
                        ("post", "custom:mine".into()),
                        ("posts", Value::Array(vec![jv::obj(vec![("id", "mine".into()), ("text", "".into())])])),
                    ])
                } else {
                    opts
                };
                match sheets_gcode(&text, &opts) {
                    Ok((files, notes)) => {
                        let fs: Vec<Value> = files
                            .iter()
                            .map(|f| {
                                jv::obj(vec![
                                    ("sheet", jv::unum(f.sheet)),
                                    ("name", f.name.clone().into()),
                                    ("ext", f.ext.clone().into()),
                                    ("info", f.info.clone()),
                                    ("len", jv::unum(f.text.encode_utf16().count())),
                                    ("hash", fnv(&f.text).into()),
                                    ("head", Value::Array(f.text.split('\n').take(16).map(|l| Value::String(l.to_string())).collect())),
                                ])
                            })
                            .collect();
                        jv::obj(vec![("ok", jv::obj(vec![("files", Value::Array(fs)), ("notes", Value::Array(notes))]))])
                    }
                    Err(e) => jv::obj(vec![("error", e.into())]),
                }
            }
            _ => continue,
        };
        *counts.entry(f.clone()).or_insert(0) += 1;
        let mut b = Vec::new();
        close(want, &got, &format!("{f}#{n} {}", inp.to_string().chars().take(80).collect::<String>()), &mut b);
        bad.extend(b);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(20)]);
    assert!(counts.len() == 3, "all functions ran: {counts:?}");
}
