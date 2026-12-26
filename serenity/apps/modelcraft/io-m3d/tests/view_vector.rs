//! io/view-dxf.js (drawingDxf) and io/view-pdf.js (drawingPdf) against the JavaScript's own results.
//!
//! The oracle: `tests/data/view_vector_oracle.json`, written by `node gen-vec.mjs`: a script that imports both files from
//! `modelcraft-0.16.0/app` and runs them over 15 drawings (no lines, lines of every kind, a solid fill, fills with holes and
//! loops that wind the other way, hatched fills, hatch without a colour, a fill without loops, a pen style that is no style,
//! odd pens, NaN and 1e21 numbers, 100 segments) with 7 unit settings for the DXF and 4 captions (none, empty, with brackets
//! and a backslash, with Latin-1 and other characters) for the PDF. Texts and bytes are compared whole when short, else by
//! length, a hash and the tail.

use cc_io_m3d::view_dxf::drawing_dxf;
use cc_io_m3d::view_pdf::drawing_pdf;
use serde_json::Value;

mod common;

const ORACLE: &str = include_str!("data/view_vector_oracle.json");

fn fnv(b: &[u8]) -> u32 {
    let mut h: u32 = 2_166_136_261;
    for v in b {
        h ^= u32::from(*v);
        h = h.wrapping_mul(16_777_619);
    }
    h
}

#[test]
fn drawing_dxf_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let mut n = 0;
    for c in o.as_array().expect("cases") {
        let dw = common::drawing_from(&c["dw"]);
        for (key, want) in c["dxf"].as_object().expect("dxf") {
            let units = if key == "undef" { "" } else { key.as_str() };
            let name = format!("{} {key}", c["name"]);
            match (want.get("err"), drawing_dxf(&dw, units)) {
                (Some(e), Err(g)) => assert_eq!(e.as_str(), Some(g.as_str()), "{name}"),
                (None, Ok(t)) => {
                    let w = &want["ok"];
                    assert_eq!(w["len"].as_u64(), Some(t.chars().count() as u64), "{name}");
                    if let Some(full) = w["full"].as_str() {
                        assert_eq!(full, t, "{name}");
                    }
                    assert_eq!(w["fnv"].as_u64(), Some(u64::from(fnv(t.as_bytes()))), "{name}");
                    assert_eq!(
                        w["tail"].as_str(),
                        Some(t.chars().rev().take(200).collect::<Vec<_>>().into_iter().rev().collect::<String>().as_str()),
                        "{name}"
                    );
                }
                (w, g) => panic!("{name}: {w:?} vs {g:?}"),
            }
            n += 1;
        }
    }
    assert_eq!(n, 15 * 7);
}

#[test]
fn drawing_pdf_oracle() {
    let o: Value = serde_json::from_str(ORACLE).expect("oracle");
    let mut n = 0;
    for c in o.as_array().expect("cases") {
        let dw = common::drawing_from(&c["dw"]);
        for (key, want) in c["pdf"].as_object().expect("pdf") {
            let caption = if key == "undef" { "" } else { key.as_str() };
            let name = format!("{} {key:?}", c["name"]);
            match (want.get("err"), drawing_pdf(&dw, caption)) {
                (Some(e), Err(g)) => assert_eq!(e.as_str(), Some(g.as_str()), "{name}"),
                (None, Ok(b)) => {
                    let w = &want["ok"];
                    assert_eq!(w["len"].as_u64(), Some(b.len() as u64), "{name}");
                    let latin: String = b.iter().map(|x| char::from(*x)).collect();
                    if let Some(full) = w["full"].as_str() {
                        assert_eq!(full, latin, "{name}");
                    }
                    assert_eq!(
                        w["tail"].as_str(),
                        Some(latin.chars().rev().take(150).collect::<Vec<_>>().into_iter().rev().collect::<String>().as_str()),
                        "{name}"
                    );
                }
                (w, g) => panic!("{name}: {w:?} vs {:?}", g.map(|b| b.len())),
            }
            n += 1;
        }
    }
    assert_eq!(n, 15 * 4);
}
