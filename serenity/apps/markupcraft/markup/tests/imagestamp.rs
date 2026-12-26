//! The rest of `imagestamp.js` (pictureKind, clearPaper, inkBox, cleanSignatures, b64bytes) against the JS run under node.
//! Oracle data: tests/data/imagestamp_oracle.json, made with `node is.mjs > imagestamp_oracle.json` (a script that imports
//! app/imagestamp.js and runs it on file names and types, hostile data URLs, a list of saved signatures with duplicates, bad ids
//! and control characters, random RGBA pixels at several paper levels, and alpha masks for inkBox).

use cc_markup::imagestamp::*;
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/imagestamp_oracle.json")).unwrap_or(Value::Null)
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn bytes(v: &Value) -> Vec<u8> {
    list(v).iter().map(|x| x.as_f64().unwrap_or(0.0) as u8).collect()
}

#[test]
fn what_a_file_is() {
    let o = oracle();
    let rows = list(&o["kind"]);
    assert!(rows.len() >= 14);
    for r in &rows {
        let got = picture_kind(r["n"].as_str().unwrap_or(""), r["t"].as_str().unwrap_or(""));
        assert_eq!(got, r["v"].as_str(), "{} / {}", r["n"], r["t"]);
    }
}

#[test]
fn images_and_the_saved_signatures() {
    let o = oracle();
    for r in &list(&o["clean"]) {
        let s = if r["s"] == "@big" {
            format!("data:image/png;base64,{}", "A".repeat(5 * 1024 * 1024))
        } else {
            r["s"].as_str().unwrap_or("").to_string()
        };
        let as_value = Value::String(s.clone());
        let arg = if r["s"].is_string() { Some(&as_value) } else { None };
        assert_eq!(clean_image_value(arg), r["v"].as_str().unwrap_or(""), "{}", r["s"]);
        let info = image_info(&s).map(|i| (i.mime.to_string(), f64::from(i.width), f64::from(i.height), i.bytes.len() as f64));
        match r["info"].as_array() {
            Some(w) => {
                let want = (
                    w[0].as_str().unwrap_or("").to_string(),
                    w[1].as_f64().unwrap_or(-1.0),
                    w[2].as_f64().unwrap_or(-1.0),
                    w[3].as_f64().unwrap_or(-1.0),
                );
                assert_eq!(info, Some(want), "{}", r["s"]);
            }
            None => assert_eq!(info, None, "{}", r["s"]),
        }
    }
    assert_eq!(b64bytes("AQID"), vec![1, 2, 3]);
    for c in &list(&o["sig"]) {
        assert_eq!(Value::Array(clean_signatures(&c["list"])), c["v"]);
    }
}

#[test]
fn paper_and_ink() {
    let o = oracle();
    let rows = list(&o["paper"]);
    assert_eq!(rows.len(), 7);
    for r in &rows {
        let mut px = bytes(&r["px"]);
        clear_paper(&mut px, r["paper"].as_f64().unwrap_or(235.0));
        assert_eq!(px, bytes(&r["v"]), "paper {}", r["paper"]);
    }
    for r in &list(&o["ink"]) {
        let (w, h) = (r["w"].as_u64().unwrap_or(0) as usize, r["h"].as_u64().unwrap_or(0) as usize);
        let got = ink_box(&bytes(&r["px"]), w, h).map(|b| b.map(|v| v as u64).to_vec());
        let want = r["v"].as_array().map(|l| l.iter().map(|x| x.as_u64().unwrap_or(0)).collect::<Vec<_>>());
        assert_eq!(got, want, "ink {w}x{h}");
    }
}
