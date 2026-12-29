//! `io/3dm/zlib.js` `inflateRawSized` (and `inflateZlib`, already in `inflate.rs`) against the JavaScript on streams its own
//! `deflateRaw` / `deflateZlib` wrote. Expected values from `modelcraft-0.16.0/app/io/3dm/zlib.js` under node (`node zl.mjs`).

use cc_io_m3d::inflate::{inflate_raw_sized, inflate_zlib};
use serde_json::Value;

fn b64(s: &str) -> Vec<u8> {
    let t = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let (mut acc, mut n) = (0u32, 0);
    for c in s.bytes() {
        if let Some(i) = t.iter().position(|x| *x == c) {
            acc = (acc << 6) | i as u32;
            n += 6;
            if n >= 8 {
                n -= 8;
                out.push((acc >> n) as u8);
                acc &= (1 << n) - 1;
            }
        }
    }
    out
}

fn show(r: Result<Vec<u8>, String>) -> String {
    match r {
        Ok(v) => v.iter().map(|b| format!("{b:02x}")).collect(),
        Err(_) => "ERR".into(),
    }
}
fn hexof(s: &str) -> String {
    if s.starts_with("ERR:") { "ERR".into() } else { b64(s).iter().map(|b| format!("{b:02x}")).collect() }
}

#[test]
fn inflate_raw_sized_matches_the_javascript() {
    let t = std::fs::read_to_string(format!("{}/tests/data/dm3_zlib_oracle.json", env!("CARGO_MANIFEST_DIR"))).unwrap_or_default();
    let o: Value = serde_json::from_str(&t).unwrap_or(Value::Null);
    let cases = o.as_object().cloned().unwrap_or_default();
    assert_eq!(cases.len(), 5);
    for (k, c) in cases {
        let s = |f: &str| c[f].as_str().unwrap_or("").to_string();
        let size = c["size"].as_u64().unwrap_or(0) as usize;
        let raw = b64(&s("raw"));
        assert_eq!(show(inflate_raw_sized(&raw, size)), hexof(&s("rawOk")), "{k} ok");
        assert_eq!(show(inflate_raw_sized(&raw, size + 1)), hexof(&s("rawWrongSize")), "{k} wrong size");
        assert_eq!(show(inflate_raw_sized(&raw, size.saturating_sub(1))), hexof(&s("rawSmall")), "{k} small");
        assert_eq!(show(inflate_raw_sized(&raw[..raw.len().saturating_sub(2)], size)), hexof(&s("rawCut")), "{k} cut");
        assert_eq!(show(inflate_zlib(&b64(&s("z")), size)), hexof(&s("zOk")), "{k} zlib");
        assert_eq!(b64(&s("rawOk")), b64(&s("data")), "{k}: oracle self-check");
    }
}
