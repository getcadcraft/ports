//! cvt2d/gerber.js (0.17.0) against the JS: Gerber and Excellon programs (formats, apertures, macros, tracks, arcs, regions, step and
//! repeat, polarity, attributes, drill files, hostile text). `tests/oracle_js/gerber_oracle.mjs` ran them under node
//! (`tests/data/gerber_oracle.json`); the SVG text (a long one: its length and FNV-1a), the notes, the stats and `empty` (or the error)
//! must be identical. The cases run in order on one thread: the JS module keeps the segment count of a round track end between calls.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_io_cad::cvt_gerber::read_gerber;
use serde_json::Value;

const DATA: &str = include_str!("data/gerber_oracle.json");

fn fnv(s: &str) -> u64 {
    let mut h: u32 = 0x811c_9dc5;
    for u in s.encode_utf16() {
        h ^= u32::from(u);
        h = h.wrapping_mul(0x0100_0193);
    }
    u64::from(h)
}

#[test]
fn read_gerber_matches_the_js_under_node() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap();
    assert!(cases.len() >= 170);
    let mut bad: Vec<String> = Vec::new();
    for c in &cases {
        let name = c["name"].as_str().unwrap();
        let bytes: Vec<u8> = c["src"].as_str().unwrap().chars().map(|ch| u8::try_from(u32::from(ch)).unwrap()).collect();
        let out = &c["out"];
        match read_gerber(&bytes, c["file"].as_str().unwrap()) {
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
                if out["svg"].is_null() {
                    if out["svgLen"].as_u64() != u64::try_from(r.svg.encode_utf16().count()).ok()
                        || out["svgFnv"].as_u64() != Some(fnv(&r.svg))
                    {
                        bad.push(format!("{name}: long svg differs ({} units)", r.svg.encode_utf16().count()));
                    }
                } else if out["svg"].as_str() != Some(r.svg.as_str()) {
                    bad.push(format!("{name}: svg\n got  {}\n want {}", r.svg, out["svg"]));
                }
                let notes: Vec<&str> = out["notes"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
                if notes != r.notes.iter().map(String::as_str).collect::<Vec<_>>() {
                    bad.push(format!("{name}: notes {:?} vs {notes:?}", r.notes));
                }
                let s = &out["stats"];
                let want = [
                    ("tracks", r.stats.tracks),
                    ("flashes", r.stats.flashes),
                    ("regions", r.stats.regions),
                    ("arcs", r.stats.arcs),
                    ("clearDropped", r.stats.clear_dropped),
                    ("holes", r.stats.holes),
                    ("slots", r.stats.slots),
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
