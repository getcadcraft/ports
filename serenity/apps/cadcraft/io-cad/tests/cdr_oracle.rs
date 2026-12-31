//! cvt2d/cdr.js (0.17.0) against the JS: CorelDRAW 9 files built by `tests/oracle_js/cdr_oracle.mjs` (shapes, curves, fills, outlines,
//! transforms, layers, pages, the compressed form) and damaged ones (truncated, flipped bytes, bad blocks). The SVG text, the notes, the
//! stats and `empty` (or the error text) must be identical to what `readCdr` gave under node (`tests/data/cdr_oracle.json`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_io_cad::cvt_cdr::read_cdr;
use serde_json::Value;

const DATA: &str = include_str!("data/cdr_oracle.json");

fn b64(s: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some(u32::from(c - b'A')),
            b'a'..=b'z' => Some(u32::from(c - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(c - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    };
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0u32);
    for c in s.bytes() {
        if let Some(v) = val(c) {
            acc = (acc << 6) | v;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push(u8::try_from((acc >> bits) & 0xff).unwrap());
            }
        }
    }
    out
}

#[test]
fn read_cdr_matches_the_js_under_node() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap();
    assert!(cases.len() >= 130);
    let mut bad: Vec<String> = Vec::new();
    for c in &cases {
        let name = c["name"].as_str().unwrap();
        let bytes = b64(c["b64"].as_str().unwrap());
        let out = &c["out"];
        match read_cdr(&bytes) {
            Err(e) => {
                if out["error"].as_str() != Some(e.as_str()) {
                    bad.push(format!("{name}: error {e:?} vs {out}"));
                }
            }
            Ok(r) => {
                if out.get("error").is_some() {
                    bad.push(format!("{name}: no error vs {}", out["error"]));
                    continue;
                }
                if out["svg"].as_str() != Some(r.svg.as_str()) {
                    bad.push(format!("{name}: svg\n got  {}\n want {}", r.svg, out["svg"]));
                }
                let notes: Vec<&str> = out["notes"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
                if notes != r.notes.iter().map(String::as_str).collect::<Vec<_>>() {
                    bad.push(format!("{name}: notes {:?} vs {notes:?}", r.notes));
                }
                let s = &out["stats"];
                let want = [
                    ("pages", r.stats.pages),
                    ("layers", r.stats.layers),
                    ("curves", r.stats.curves),
                    ("rects", r.stats.rects),
                    ("ellipses", r.stats.ellipses),
                    ("skipped", r.stats.skipped),
                    ("gradients", r.stats.gradients),
                ];
                for (k, got) in want {
                    if s[k].as_u64() != Some(got) {
                        bad.push(format!("{name}: stats.{k} {got} vs {}", s[k]));
                    }
                }
                if out["empty"].as_bool() != Some(r.empty) {
                    bad.push(format!("{name}: empty {} vs {}", r.empty, out["empty"]));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} differences, first:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
}
