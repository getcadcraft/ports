//! cvt2d/hpgl.js with cvt2d/svg.js (0.17.0) against the JS: 283 HP-GL / HP-GL/2 plots (moves, scaling, arcs, circles, rectangles,
//! wedges, polygon mode, pens and palettes, labels, PCL / PJL wrappers, PE encoding, hostile text and numbers, 160 seeded random
//! programs). `tests/oracle_js/hpgl_oracle.mjs` ran them under node (`tests/data/hpgl_oracle.json`; the command is in the script);
//! the SVG text, the notes, the stats and `empty` (or the error) must be identical.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_io_cad::cvt_hpgl::read_hpgl;
use serde_json::Value;

const DATA: &str = include_str!("data/hpgl_oracle.json");

#[test]
fn read_hpgl_matches_the_js_under_node() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap();
    assert!(cases.len() >= 280);
    let mut bad: Vec<String> = Vec::new();
    for c in &cases {
        let name = c["name"].as_str().unwrap();
        // the plot is Latin-1 text: one byte per character
        let bytes: Vec<u8> = c["src"].as_str().unwrap().chars().map(|ch| u8::try_from(u32::from(ch)).unwrap()).collect();
        let out = &c["out"];
        match read_hpgl(&bytes) {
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
                    ("pens", r.stats.pens),
                    ("lines", r.stats.lines),
                    ("arcs", r.stats.arcs),
                    ("fills", r.stats.fills),
                    ("text", r.stats.text),
                ];
                for (k, got) in want {
                    if s[k].as_u64() != Some(got as u64) {
                        bad.push(format!("{name}: stats.{k} {got} vs {}", s[k]));
                    }
                }
                if out["empty"].as_bool() != Some(r.empty) {
                    bad.push(format!("{name}: empty {} vs {}", r.empty, out["empty"]));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} of {} differ:\n{}", bad.len(), cases.len(), bad.iter().take(6).cloned().collect::<Vec<_>>().join("\n"));
}
