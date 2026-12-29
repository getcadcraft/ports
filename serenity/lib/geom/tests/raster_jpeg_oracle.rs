//! raster/jpeg.js against the 0.17.0 JS: `tests/data/jpeg_oracle.txt` was written by `tests/data/jpeg_oracle.mjs` from the files of
//! `tests/data/jpeg_fixtures.py` (node, the JS as released). Pixels must be identical.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_geom::raster_jpeg::{is_jpeg, jpeg_size, read_jpeg};

const DATA: &str = include_str!("data/jpeg_oracle.txt");

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect()
}
fn show(r: Result<cc_geom::raster_jpeg::Jpeg, cc_geom::raster_util::RasterError>) -> String {
    match r {
        Ok(j) => {
            let mut s = format!("{} {} {}", j.w, j.h, j.channels);
            for v in &j.data {
                s.push(' ');
                s.push_str(&v.to_string());
            }
            s
        }
        Err(e) => format!("err {} {}", e.key, e.detail).trim().to_string(),
    }
}

#[test]
fn jpeg_matches_js() {
    let lines: Vec<&str> = DATA.lines().collect();
    let mut ok = 0;
    for c in lines.chunks(5) {
        let name = c[0].strip_prefix("case ").unwrap();
        let b = unhex(c[1].strip_prefix("h ").unwrap());
        let size = match jpeg_size(&b) {
            Some(i) => format!("{} {} {} {}", i.w, i.h, i.components, u8::from(i.progressive)),
            None => "null".to_string(),
        };
        assert_eq!(c[2].strip_prefix("s ").unwrap(), size, "{name}: size");
        assert_eq!(c[3].strip_prefix("o ").unwrap(), show(read_jpeg(&b, false)), "{name}: decode");
        assert_eq!(c[4].strip_prefix("r ").unwrap(), show(read_jpeg(&b, true)), "{name}: decode rgb");
        assert_eq!(is_jpeg(&b), b.len() > 4 && b[0] == 0xff && b[1] == 0xd8);
        ok += 1;
    }
    assert!(ok >= 30, "{ok} cases");
}
