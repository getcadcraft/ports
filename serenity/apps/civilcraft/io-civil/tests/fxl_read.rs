//! fxl-read.js (0.17.0) against the module run under Node: feature code libraries (point / line / polygon definitions in their several
//! spellings, layers by id and by name, control codes in the long and short forms, what is skipped and why, the refusals) and
//! `mergeLibrary` over project keys and line codes. The text of each library is in the oracle.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs fxl_oracle.mjs > tests/data/fxl_read_oracle.json`.
use cc_io_civil::fxl_read::*;
use serde_json::{Value, json};

fn same(a: &Value, b: &Value, path: &str, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if (x - y).abs() > 1e-9 * (1.0 + x.abs().max(y.abs())) {
                out.push(format!("{path}: {x} vs {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                out.push(format!("{path}: length {} vs {}: {a} vs {b}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"), out);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                match y.get(k) {
                    Some(w) => same(v, w, &format!("{path}.{k}"), out),
                    None => out.push(format!("{path}.{k}: missing in the Rust result")),
                }
            }
            for k in y.keys() {
                if !x.contains_key(k) {
                    out.push(format!("{path}.{k}: only in the Rust result"));
                }
            }
        }
        _ => {
            if a != b {
                out.push(format!("{path}: {a} vs {b}"));
            }
        }
    }
}
fn assert_same(want: &Value, got: &Value, what: &str) {
    let mut d = Vec::new();
    same(want, got, what, &mut d);
    assert!(d.is_empty(), "{} differences, first: {:?}", d.len(), &d[..d.len().min(8)]);
}
fn oracle() -> Value {
    serde_json::from_str(include_str!("data/fxl_read_oracle.json")).unwrap_or(Value::Null)
}
fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn lib_of(v: &Value) -> Fxl {
    Fxl { keys: list(&v["keys"]), line_codes: v.get("lineCodes").cloned().unwrap_or_else(|| json!({})), skipped: list(&v["skipped"]) }
}

#[test]
fn meanings_of_control_code_words() {
    for w in list(&oracle()["meaning"]) {
        assert_eq!(w[1].as_str().unwrap_or("?"), meaning_of(w[0].as_str().unwrap_or("")), "meaningOf {}", w[0]);
    }
}

#[test]
fn libraries_are_read_as_the_javascript_does() {
    let o = oracle();
    assert!(list(&o["read"]).len() >= 19);
    for w in list(&o["read"]) {
        let k = w["k"].as_str().unwrap_or("");
        let text = w["text"].as_str().unwrap_or("");
        let r = &w["r"];
        match (read_fxl(text), r.get("err").and_then(Value::as_str)) {
            (Err(e), Some(want)) => {
                assert_eq!(e.code, want, "{k}: refusal");
                if want == "xml" {
                    assert_eq!(r["msg"].as_str(), Some(e.message.as_str()), "{k}: where");
                }
            }
            (Err(e), None) => panic!("{k}: refused with {}, the JavaScript read it", e.code),
            (Ok(_), Some(want)) => panic!("{k}: read, the JavaScript refused with {want}"),
            (Ok(f), None) => {
                let got = json!({ "keys": f.keys, "lineCodes": f.line_codes, "skipped": f.skipped });
                assert_same(&r["ok"], &got, k);
            }
        }
    }
}

#[test]
fn merging_a_library_over_project_keys_matches_the_javascript() {
    let o = oracle();
    let cases = list(&o["merge"]);
    assert!(cases.len() > 60);
    for w in cases {
        let lib = lib_of(&w["lib"]);
        let take_file = w.get("take").and_then(Value::as_str) != Some("mine");
        let ok = (!w["oldKeys"].is_null()).then(|| w["oldKeys"].clone());
        let olc = (!w["oldLC"].is_null()).then(|| w["oldLC"].clone());
        let m = merge_library(ok.as_ref(), olc.as_ref(), &lib, take_file);
        let got =
            json!({ "keys": m.keys, "lineCodes": m.line_codes, "added": m.added, "replaced": m.replaced, "kept": m.kept, "over": m.over });
        assert_same(&w["r"], &got, &format!("mergeLibrary {} {} {} {}", w["k"], w["take"], w["ok"], w["okk"]));
    }
}
