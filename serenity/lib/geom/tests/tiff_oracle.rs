//! raster/tiff.js and raster/ccitt.js against the 0.17.0 JS: `tests/data/tiff_oracle.txt` was written by
//! `tests/data/tiff_oracle.mjs` (node, the JS as released), which builds the TIFF files (every kind the reader takes, damaged
//! ones, byte-flipped ones) and records what the JS made of each. Pictures are compared by length and a hash.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_geom::raster_ccitt::decode_g4;
use cc_geom::raster_tiff::{BytesSource, OpenTiff, is_tiff, read_tiff, tiff_info, tiff_layout};
use cc_geom::raster_util::RasterError;

const DATA: &str = include_str!("data/tiff_oracle.txt");

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap()).collect()
}
fn sum(u: &[u8]) -> String {
    let (mut a, mut b) = (0x811c9dc5u32, 0x12345678u32);
    for &v in u {
        a = (a ^ u32::from(v)).wrapping_mul(16777619);
        b = (b ^ u32::from(v)).wrapping_mul(0x01000195);
        b = b.wrapping_add(a);
    }
    format!("{}:{a:x}-{b:x}", u.len())
}
fn dp(d: Option<(f64, f64)>) -> String {
    d.map_or("- -".to_string(), |(x, y)| format!("{x} {y}"))
}
fn err(e: &RasterError) -> String {
    format!("ERR {}", e.message())
}
fn same(case: &str, want: &str, got: &str) {
    let ok = if let Some(i) = want.find("ERR ") {
        let (wp, ws) = want.split_at(i);
        let gi = got.find("ERR ");
        gi.is_some_and(|g| &got[..g] == wp && (ws == "ERR *" || &got[g..] == ws))
    } else {
        want == got
    };
    assert!(ok, "{case}:\n want {want}\n got  {got}");
}

fn expected_for(case: &str, bytes: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    out.push(format!("istiff {}", i32::from(is_tiff(bytes))));
    let info = tiff_info(bytes);
    match &info {
        Ok(p) => {
            out.push(format!("INFO {}", p.len()));
            for d in p {
                let bits = if d.bits.is_nan() { "undefined".to_string() } else { d.bits.to_string() };
                out.push(format!("i {} {} {} {} {} {} {}", d.w, d.h, bits, d.samples, d.compression, d.photometric, dp(d.dpi)));
            }
        }
        Err(e) => out.push(err(e)),
    }
    let line = |p: &cc_geom::raster_tiff::PageInfo| {
        format!(
            "{} {} {} {} {} {} {} {} {}",
            p.w,
            p.h,
            p.tile_w,
            p.tile_h,
            i32::from(p.tiled),
            p.bits,
            p.kind,
            dp(p.dpi),
            p.levels.iter().map(|v| format!("{}x{}", v.0, v.1)).collect::<Vec<_>>().join(",")
        )
    };
    match tiff_layout(bytes) {
        Ok(l) => {
            out.push(format!("LAYOUT {}", l.len()));
            for p in &l {
                out.push(format!("l {}", line(p)));
            }
        }
        Err(e) => out.push(err(&e)),
    }
    let np = info.as_ref().map_or(1, |p| p.len().min(3));
    for pg in 0..np + usize::from(info.is_ok()) {
        match read_tiff(bytes, pg) {
            Ok(r) => out.push(format!("IMG {pg} {} {} {} {} {} {}", r.w, r.h, r.channels, i32::from(r.bilevel), dp(r.dpi), sum(&r.data))),
            Err(e) => out.push(format!("IMG {pg} {}", err(&e))),
        }
    }
    for (name, cb) in [("default", 48 * 1024 * 1024usize), ("300", 300)] {
        match OpenTiff::open(BytesSource::new(bytes), cb) {
            Err(e) => out.push(format!("OPEN {name} {}", err(&e))),
            Ok(mut f) => {
                out.push(format!("OPEN {name} {}", f.pages().len()));
                for (k, p) in f.pages().iter().enumerate() {
                    out.push(match p {
                        Some(p) => format!("p {k} {}", line(p)),
                        None => format!("p {k} none"),
                    });
                }
                let p0 = f.pages()[0].clone().unwrap();
                let (w, h) = (p0.w as f64, p0.h as f64);
                let wins = [
                    (0.0, 0.0, w, h),
                    ((w / 3.0).floor(), (h / 4.0).floor(), (w / 2.0).floor(), (h / 2.0).floor()),
                    (w - 3.0, h - 2.0, 50.0, 50.0),
                    (-5.0, -5.0, 4.0, 4.0),
                    (2.0, 2.0, 0.0, 3.0),
                ];
                for (x, y, ww, hh) in wins {
                    out.push(match f.read_region(0, 0, x, y, ww, hh) {
                        Ok(r) => format!(
                            "REG {x} {y} {ww} {hh} -> {} {} {} {}",
                            r.w,
                            r.h,
                            sum(&r.rgb),
                            r.alpha.as_ref().map_or("-".to_string(), |a| sum(a))
                        ),
                        Err(e) => format!("REG {x} {y} {ww} {hh} {}", err(&e)),
                    });
                }
                if p0.levels.len() > 1 {
                    let lv = p0.levels[1];
                    out.push(match f.read_region(0, 1, 0.0, 0.0, lv.0 as f64, lv.1 as f64) {
                        Ok(r) => format!("REG L1 {} {} {} {}", r.w, r.h, sum(&r.rgb), r.alpha.as_ref().map_or("-".to_string(), |a| sum(a))),
                        Err(e) => format!("REG L1 {}", err(&e)),
                    });
                }
                if f.pages().len() > 1 {
                    out.push(match f.read_region(1, 0, 0.0, 0.0, 100.0, 100.0) {
                        Ok(r) => format!("REG P1 {} {} {}", r.w, r.h, sum(&r.rgb)),
                        Err(e) => format!("REG P1 {}", err(&e)),
                    });
                }
                if let Err(e) = f.read_region(9, 0, 0.0, 0.0, 1.0, 1.0) {
                    out.push(format!("REG P9 {}", err(&e)));
                }
                out.push(format!(
                    "STATS {} {} {} {} {} {}",
                    f.stats.reads,
                    f.stats.bytes,
                    f.stats.tiles,
                    f.cached(),
                    f.source().reads,
                    f.source().bytes_read
                ));
            }
        }
    }
    let _ = case;
    out
}

#[test]
fn tiff_matches_js() {
    let mut n = 0;
    let mut cur: Option<(String, Vec<u8>, Vec<&str>)> = None;
    let mut done: Vec<(String, Vec<u8>, Vec<&str>)> = Vec::new();
    for l in DATA.lines() {
        if let Some(name) = l.strip_prefix("case ") {
            if let Some(c) = cur.take() {
                done.push(c);
            }
            cur = Some((name.to_string(), Vec::new(), Vec::new()));
        } else if let Some(h) = l.strip_prefix("bytes ") {
            if let Some(c) = cur.as_mut() {
                c.1 = unhex(h);
            }
        } else if l.starts_with("G4 ") {
            // handled below
        } else if let Some(c) = cur.as_mut() {
            c.2.push(l);
        }
    }
    if let Some(c) = cur.take() {
        done.push(c);
    }
    for (name, bytes, want) in &done {
        let got = expected_for(name, bytes);
        assert_eq!(want.len(), got.len(), "{name}: {} lines expected, {} made\n want {:?}\n got {:?}", want.len(), got.len(), want, got);
        for (w, g) in want.iter().zip(&got) {
            same(name, w, g);
        }
        n += 1;
    }
    assert!(n >= 130, "cases: {n}");
}

#[test]
fn ccitt_g4_matches_js() {
    let mut n = 0;
    for l in DATA.lines().filter(|l| l.starts_with("G4 ")) {
        let t: Vec<&str> = l.split(' ').collect();
        let (black, w, h) = (t[3] == "1", t[4].parse::<usize>().unwrap(), t[5].parse::<usize>().unwrap());
        let r = decode_g4(&unhex(t[6]), w, h, black);
        assert_eq!(format!("{} {}", r.rows, sum(&r.data)), format!("{} {}", t[7], t[8]), "{l}");
        n += 1;
    }
    assert_eq!(n, 72);
}
