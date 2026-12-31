//! `extrasOf` of pdf-read.js (0.17.0): the keys read back for each annotation, and for a FreeText one its DS, RC and APText (apLook).
//! Oracle: `MP_APP=<MarkupCraft 0.17.0 app folder> PDFLIB=<a pdf-lib 1.17.1 pdf-lib.esm.js> node tests/oracle_js/o_extras_of.mjs tests/data/extras_of_017_oracle.json`
//! (a PDF built with pdf-lib: FreeText with a plain appearance, none, states with and without /AS, a form drawn with Do, a missing form, a stream that does not
//! inflate, an appearance that is not a dictionary; and a Square, a Line and an Ink annotation).

use cc_io_markup::libdoc::LibDoc;
use cc_io_markup::read::extras_of;
use serde_json::Value;

#[test]
fn extras_as_the_page_reads_them() {
    let o: Value = serde_json::from_str(include_str!("data/extras_of_017_oracle.json")).expect("oracle");
    let b64 = o["pdf"].as_str().expect("pdf");
    let pdf = decode64(b64);
    let lib = LibDoc::parse(&pdf).expect("pdf");
    let cases = o["cases"].as_array().expect("cases");
    assert_eq!(cases.len(), 13);
    let mut ap = 0;
    for c in cases {
        let id = c["id"].as_str().expect("id");
        let got = Value::Object(extras_of(&lib, id));
        assert!(same(&got, &c["extras"]), "{}: {got} against {}", c["name"], c["extras"]);
        if c["extras"]["APText"].is_object() {
            ap += 1;
        }
    }
    assert_eq!(ap, 4);
}

/// JSON equality with numbers compared as doubles (node writes 14, this reads 14.0).
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => (x.as_f64().unwrap_or(f64::NAN) - y.as_f64().unwrap_or(f64::NAN)).abs() < 1e-12,
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        _ => a == b,
    }
}

fn decode64(s: &str) -> Vec<u8> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0u32);
    for c in s.bytes().filter_map(val) {
        acc = (acc << 6) | u32::from(c);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    out
}
