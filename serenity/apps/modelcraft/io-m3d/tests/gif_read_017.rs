//! `readGif` of gif-read.js (0.17.0) against the JS run under Node on GIFs the oracle script writes itself: one frame; five frames with a loop count, delays of 0, 1 and 5
//! hundredths, a local palette, transparency and the three disposals; an interlaced picture; frames thinned and scaled (maxFrames, maxSide); frames outside the canvas; a
//! picture random enough to fill the LZW table (with and without clear codes); the other loop block name; the callback form; and sixteen files that must be refused.
//! Oracle: `MC_APP=<ModelCraft 0.17.0 app folder> node tests/oracle_js/o_gif_read.mjs tests/data/gif_read_017_oracle.json`.

use cc_io_m3d::gif_read::{GifNote, interlace_rows, read_gif};
use serde_json::Value;

/// Standard base64 (the data holds each file in it).
fn unb64(s: &str) -> Vec<u8> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let (mut out, mut acc, mut n) = (Vec::new(), 0_u32, 0);
    for c in s.bytes() {
        let Some(v) = val(c) else { continue };
        acc = (acc << 6) | u32::from(v);
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push(((acc >> n) & 255) as u8);
        }
    }
    out
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn bytes(v: &Value) -> Vec<u8> {
    list(v).iter().map(|x| x.as_u64().unwrap_or(0) as u8).collect()
}
fn dig(a: &[u8]) -> Value {
    let (mut h, mut sum) = (0_u64, 0_u64);
    for v in a {
        h = (h * 31 + u64::from(*v) + 1) % 1_000_003;
        sum += u64::from(*v);
    }
    serde_json::json!({"len": a.len(), "sum": sum, "hash": h})
}
fn note(n: &GifNote) -> Value {
    match n {
        GifNote::Thinned { from, to } => serde_json::json!({"code": "thinned", "from": from, "to": to}),
        GifNote::Scaled { from_w, from_h, to_w, to_h } => {
            serde_json::json!({"code": "scaled", "fromW": from_w, "fromH": from_h, "toW": to_w, "toH": to_h})
        }
        GifNote::Single => serde_json::json!({"code": "single"}),
    }
}

#[test]
fn gifs_as_the_js_reads_them() {
    let o: Vec<Value> = serde_json::from_str(include_str!("data/gif_read_017_oracle.json")).expect("oracle");
    let (mut read, mut refused, mut called) = (0, 0, 0);
    for c in &o {
        let name = c["name"].as_str().unwrap_or("");
        let b = unb64(c["b64"].as_str().unwrap_or(""));
        let (maxf, maxs) = (c["opt"]["maxFrames"].as_f64().unwrap_or(240.0), c["opt"]["maxSide"].as_f64().unwrap_or(1024.0));
        let with_cb = c["opt"]["onFrame"] == true;
        let mut calls: Vec<Value> = Vec::new();
        let mut cb = |rgba: &[u8], d: u32, i: usize, n: usize, w: usize, h: usize| calls.push(serde_json::json!([rgba, d, i, n, w, h]));
        let got = if with_cb { read_gif(&b, maxf, maxs, Some(&mut cb)) } else { read_gif(&b, maxf, maxs, None) };
        match (got, c.get("error")) {
            (Err(e), Some(w)) => {
                assert_eq!(e.code(), w.as_str().unwrap_or(""), "{name}");
                refused += 1;
            }
            (Ok(g), None) => {
                let w = &c["r"];
                assert_eq!(
                    (g.width as u64, g.height as u64),
                    (w["width"].as_u64().unwrap_or(0), w["height"].as_u64().unwrap_or(0)),
                    "{name}: size"
                );
                assert_eq!(
                    (g.source_width as u64, g.source_height as u64),
                    (w["sourceWidth"].as_u64().unwrap_or(0), w["sourceHeight"].as_u64().unwrap_or(0)),
                    "{name}: source"
                );
                assert_eq!(g.loop_count.map(u64::from), w["loop"].as_u64(), "{name}: loop");
                assert_eq!(g.total as u64, w["total"].as_u64().unwrap_or(0), "{name}: total");
                assert_eq!(Value::Array(g.notes.iter().map(note).collect()), w["notes"], "{name}: notes");
                let wf = list(&w["frames"]);
                assert_eq!(g.frames.len(), wf.len(), "{name}: frames");
                let digest = w["frames"][0]["rgba"].get("hash").is_some();
                for (i, (f, x)) in g.frames.iter().zip(&wf).enumerate() {
                    assert_eq!(u64::from(f.delay_ms), x["delayMs"].as_u64().unwrap_or(0), "{name}: delay {i}");
                    match (&f.rgba, &x["rgba"]) {
                        (None, Value::Null) => {}
                        (Some(a), want) if digest => assert_eq!(&dig(a), want, "{name}: pixels {i}"),
                        (Some(a), want) => assert_eq!(a, &bytes(want), "{name}: pixels {i}"),
                        _ => panic!("{name}: rgba kept or not"),
                    }
                }
                let wc = list(&c["calls"]);
                assert_eq!(calls.len(), wc.len(), "{name}: calls");
                for (i, (a, x)) in calls.iter().zip(&wc).enumerate() {
                    assert_eq!(a[0], x[0], "{name}: call {i} pixels");
                    assert_eq!(list(a)[1..], list(x)[1..], "{name}: call {i}");
                    called += 1;
                }
                read += 1;
            }
            (g, w) => panic!("{name}: {:?} vs {w:?}", g.map(|g| g.total)),
        }
    }
    assert_eq!((read, refused), (24, 16));
    assert!(called >= 4, "{called}");
    assert_eq!(interlace_rows(9), vec![0, 8, 4, 2, 6, 1, 3, 5, 7]);
}
