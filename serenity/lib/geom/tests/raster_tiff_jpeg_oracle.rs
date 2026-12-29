//! JPEG inside a TIFF (compression 7) of raster/tiff.js against the 0.17.0 JS: `tests/data/tiff_jpeg_oracle.txt` was written by
//! `tests/data/tiff_jpeg_oracle.mjs` from the files of `tests/data/tiff_jpeg_fixtures.py` (node, the JS as released).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_geom::raster_tiff::read_tiff;

const DATA: &str = include_str!("data/tiff_jpeg_oracle.txt");

#[test]
fn jpeg_in_tiff_matches_js() {
    let lines: Vec<&str> = DATA.lines().collect();
    let mut n = 0;
    for c in lines.chunks(3) {
        let name = c[0].strip_prefix("case ").unwrap();
        let hex = c[1].strip_prefix("h ").unwrap();
        let b: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap()).collect();
        let got = match read_tiff(&b, 0) {
            Ok(r) => {
                let mut s = format!("{} {} {}", r.w, r.h, r.channels);
                for v in &r.data {
                    s.push(' ');
                    s.push_str(&v.to_string());
                }
                s
            }
            Err(e) => format!("err {} {}", e.key, e.detail).trim().to_string(),
        };
        assert_eq!(c[2].strip_prefix("o ").unwrap(), got, "{name}");
        n += 1;
    }
    assert_eq!(n, 6);
}
