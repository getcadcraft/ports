//! ifc-native.js `productHashes`, `readNative`, `gzip` / `gunzip` and `prettyJson` against the module run under Node (0.17.0).
//! Oracle: `APP=<app> node --import ./loader.mjs tests/oracle_js_w5_v2/in_oracle.mjs > tests/data/ifc_native_io_oracle.json`
//! (the loader and its vendored packages: see `civil/tests/oracle_js_w5_v1/README.md`). Seven small IFC files; the one with a native set
//! carries an `Embedded` gzip made by the JS itself.
use cc_io_civil::ifc_native_io::{b64_dec, b64_enc, gunzip, gzip, pretty_json, product_hashes, read_native};
use cc_io_ifc::model::IfcFile;
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/ifc_native_io_oracle.json")).unwrap_or(Value::Null)
}

#[test]
fn product_hashes_match_the_javascript_in_both_walks() {
    let o = oracle();
    let files = o["files"].as_object().cloned().unwrap_or_default();
    assert_eq!(files.len(), 7);
    for (name, text) in &files {
        let bytes = text.as_str().unwrap_or("").as_bytes();
        let f = IfcFile::open(bytes).map_err(|e| e.to_string());
        let Ok(f) = f else { panic!("{name}: {f:?}") };
        let want = &o["cases"][name]["hashes"];
        let got = product_hashes(&f, None).unwrap_or(Value::Null);
        assert_eq!(&got, want, "{name}: parsed lists");
        // the walk off the bytes (every entity counts as big)
        let big = product_hashes(&f, Some(1)).unwrap_or(Value::Null);
        assert_eq!(&big, want, "{name}: off the bytes");
    }
}

#[test]
fn read_native_matches_the_javascript() {
    let o = oracle();
    for (name, text) in o["files"].as_object().cloned().unwrap_or_default() {
        let got = read_native(text.as_str().unwrap_or("").as_bytes()).unwrap_or(Value::Null);
        assert_eq!(got, o["cases"][&name]["native"], "{name}");
    }
}

#[test]
fn gzip_and_base64_round_trip_and_read_the_javascripts() {
    let o = oracle();
    let text = o["gzip"]["text"].as_str().unwrap_or("");
    assert_eq!(gunzip(&gzip(text)).unwrap_or_default(), text);
    // what the JS made (CompressionStream) reads back to the JSON it compressed
    let raw = b64_dec(o["gzip"]["blobBase64"].as_str().unwrap_or("")).unwrap_or_default();
    assert_eq!(gunzip(&raw).unwrap_or_default(), o["gzip"]["blobJson"].as_str().unwrap_or("x"));
    assert_eq!(b64_enc(&raw), o["gzip"]["blobBase64"].as_str().unwrap_or("x"));
    // damaged streams are refused
    let mut bad = raw.clone();
    let n = bad.len();
    if let Some(b) = bad.get_mut(n - 6) {
        *b ^= 0xff;
    }
    assert!(gunzip(&bad).is_err());
    assert!(gunzip(&raw[..raw.len() - 3]).is_err());
    assert!(gunzip(b"not gzip at all, not at all").is_err());
    assert!(b64_dec("A").is_err());
    assert!(b64_dec("AB$=").is_err());
    assert_eq!(b64_dec("QQ").unwrap_or_default(), b"A");
}

#[test]
fn pretty_json_matches_the_javascript() {
    let o = oracle();
    let ins = o["pretty"]["inputs"].as_array().cloned().unwrap_or_default();
    let outs = o["pretty"]["outputs"].as_array().cloned().unwrap_or_default();
    assert_eq!(ins.len(), 5);
    for (i, (a, b)) in ins.iter().zip(&outs).enumerate() {
        assert_eq!(pretty_json(a), b.as_str().unwrap_or("x"), "input {i}");
    }
}
