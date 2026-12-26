//! `noteFromData` (pdf-read.js) against the JS run under node: `node nf.mjs` imports app/pdf-read.js and reads 12 untrusted
//! note payloads (foreign / unknown / unusable types, bad replies, a one-point line, a v:2 payload with a stale `ar`).
//! Dates are not compared (the JS reads the clock); `readNotesStream` is checked on a hand-built file.

use cc_io_markup::libdoc::{LibDoc, deflate};
use cc_io_markup::obj::{Dict, Obj, Stream};
use cc_io_markup::read::{NOTES_KEY, note_from_data, read_notes_stream};
use cc_markup::model::Env;
use serde_json::{Value, json};

#[test]
fn notes_from_data_match_js() {
    let o: Value = serde_json::from_str(include_str!("data/notes_oracle.json")).unwrap_or(Value::Null);
    let cases = o["cases"].as_array().cloned().unwrap_or_default();
    let outs = o["out"].as_array().cloned().unwrap_or_default();
    assert_eq!(cases.len(), 12);
    let mut env = Env::default();
    for (d, w) in cases.iter().zip(&outs) {
        let got = note_from_data(&mut env, d, "sheetK", "private");
        match (&w["v"], got) {
            (Value::Null, None) => {}
            (v, Some(m)) if !v.is_null() => {
                assert_eq!(
                    (m.id.as_str(), m.sheet.as_deref(), m.kind.as_str(), m.scope.as_deref()),
                    (v["id"].as_str().unwrap_or("?"), Some("sheetK"), v["type"].as_str().unwrap_or("?"), Some("private")),
                    "{d}"
                );
                assert_eq!(
                    (m.text.as_str(), m.comment.as_str(), m.status.as_str(), m.author.as_str()),
                    (
                        v["text"].as_str().unwrap_or("?"),
                        v["comment"].as_str().unwrap_or("?"),
                        v["status"].as_str().unwrap_or("?"),
                        v["author"].as_str().unwrap_or("?")
                    ),
                    "{d}"
                );
                assert_eq!(m.rect.is_some(), !v["rect"].is_null(), "{d}");
                assert_eq!(m.pts.as_ref().map(Vec::len), v["pts"].as_array().map(Vec::len), "{d}");
                let rs = v["replies"].as_array().cloned().unwrap_or_default();
                assert_eq!(m.replies.len(), rs.len(), "{d}");
                for (r, w) in m.replies.iter().zip(&rs) {
                    assert_eq!(
                        (r.id.as_str(), r.text.as_str(), r.kind.as_str(), r.status.as_str(), r.author.as_str()),
                        (
                            w["id"].as_str().unwrap_or("?"),
                            w["text"].as_str().unwrap_or("?"),
                            w["kind"].as_str().unwrap_or("?"),
                            w["status"].as_str().unwrap_or("?"),
                            w["author"].as_str().unwrap_or("?")
                        ),
                        "{d}"
                    );
                }
            }
            (w, g) => panic!("{d}: JS {w}, Rust {g:?}"),
        }
    }
}

#[test]
fn a_notes_stream_is_read_and_capped() {
    let mut doc = LibDoc::default();
    doc.header = (1, 7);
    let body = json!({ "v": 1, "notes": (0..5100).map(|i| json!({ "i": i })).collect::<Vec<_>>(), "sealed": ["a", "b"], "uid": "0123456789abcdef0123456789abcdef" });
    let data = deflate(body.to_string().as_bytes());
    let st = Stream { dict: Dict::new().with("Filter", Obj::name("FlateDecode")), data };
    doc.objects.insert((5, 0), Obj::Stream(Box::new(st)));
    doc.objects.insert((1, 0), Obj::Dict(Dict::new().with("Type", Obj::name("Catalog")).with(NOTES_KEY, Obj::Ref(5, 0))));
    doc.largest = 5;
    doc.root = Some(Obj::Ref(1, 0));
    let n = read_notes_stream(&doc);
    assert_eq!((n.notes.len(), n.sealed.len(), n.uid.as_deref()), (5000, 2, Some("0123456789abcdef0123456789abcdef")));
    doc.objects.insert((1, 0), Obj::Dict(Dict::new().with("Type", Obj::name("Catalog"))));
    assert_eq!(read_notes_stream(&doc), Default::default());
}
