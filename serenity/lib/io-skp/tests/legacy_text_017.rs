//! `cc_io_skp::legacy_text` (move, insidePoint, textAnchor of skp/legacy.js of ModelCraft 0.17.0) against the JS under node: three matrices, eight polygons (with
//! holes, standing, tilted, degenerate), twelve text records of 122 to 127 bytes. Oracle: `MC_APP=<0.17.0 app folder> node --import ./reg.mjs o_skp_text.mjs
//! data/legacy_text_017_oracle.txt` (the file is copied with its imports made absolute and the three names exported; the data are plain text, a record a line:
//! `M` matrix point moved, `P` name loops (count, points)… `=` the point or none, `R` name pos end pos-after size bytes… `=` none or ok kind ok ref p lead).
//! Numbers to 1e-9.

use cc_io_skp::legacy_text::{inside_point, move_pt, text_anchor};
use cc_io_skp::util::Reader;

const DATA: &str = include_str!("data/legacy_text_017_oracle.txt");

fn same(a: f64, b: f64, what: &str) {
    assert!((a.is_nan() && b.is_nan()) || (a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{what}: {a} vs {b}");
}
fn nums(s: &[&str]) -> Vec<f64> {
    s.iter().map(|t| t.parse::<f64>().unwrap_or(f64::NAN)).collect()
}

#[test]
fn points_moved_and_found_inside() {
    let (mut moves, mut found) = (0, 0);
    for line in DATA.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        match w.first() {
            Some(&"M") => {
                let n = nums(&w[1..]);
                let m: [f64; 16] = n[..16].try_into().expect("16");
                let g = move_pt(&m, [n[16], n[17], n[18]]);
                for k in 0..3 {
                    same(g[k], n[19 + k], "move");
                }
                moves += 1;
            }
            Some(&"P") => {
                let name = w[1];
                let eq = w.iter().position(|t| *t == "=").expect("=");
                let n = nums(&w[3..eq]);
                let mut at = 0;
                let mut loops: Vec<Vec<[f64; 3]>> = Vec::new();
                for _ in 0..w[2].parse::<usize>().expect("loops") {
                    let k = n[at] as usize;
                    at += 1;
                    loops.push((0..k).map(|i| [n[at + 3 * i], n[at + 3 * i + 1], n[at + 3 * i + 2]]).collect());
                    at += 3 * k;
                }
                let g = inside_point(&loops);
                if w[eq + 1] == "none" {
                    assert!(g.is_none(), "{name}");
                } else {
                    let want = nums(&w[eq + 1..]);
                    let g = g.expect(name);
                    for k in 0..3 {
                        same(g[k], want[k], name);
                    }
                    found += 1;
                }
            }
            _ => {}
        }
    }
    assert_eq!((moves, found), (3, 6));
}

#[test]
fn text_records_fit_or_do_not() {
    let mut fit = 0;
    let mut all = 0;
    for line in DATA.lines().filter(|l| l.starts_with("R ")) {
        let w: Vec<&str> = line.split_whitespace().collect();
        let name = w[1];
        let (pos, end, after, size) = (
            w[2].parse::<usize>().expect("pos"),
            w[3].parse::<usize>().expect("end"),
            w[4].parse::<usize>().expect("after"),
            w[5].parse::<usize>().expect("size"),
        );
        let bytes: Vec<u8> = w[6..6 + size].iter().map(|b| b.parse::<u8>().unwrap_or(0)).collect();
        let r = Reader::new(&bytes, pos);
        let got = text_anchor(&r, end);
        assert_eq!(r.pos, after, "{name}: the reader does not move");
        all += 1;
        let rest = &w[6 + size + 1..];
        if rest == ["none"] {
            assert!(got.is_none(), "{name}");
            continue;
        }
        // ok kind ok ref p(3) lead(3)
        let g = got.unwrap_or_else(|| panic!("{name}: a record"));
        fit += 1;
        assert_eq!(g.kind.to_string(), rest[1], "{name}");
        assert_eq!(u8::from(g.ok).to_string(), rest[2], "{name}");
        assert_eq!(g.r#ref.map_or("none".to_string(), |r| r.to_string()), rest[3], "{name}");
        let n = nums(&rest[4..10]);
        for k in 0..3 {
            same(g.p[k], n[k], name);
            same(g.lead[k], n[3 + k], name);
        }
    }
    assert_eq!((all, fit), (12, 5));
}
