//! `readNc1` (the lenient 0.16 reader), `dataRow` and `slotOf` (nc1.js) against the JS run under node. Oracle data:
//! tests/data/nc1_read_oracle.json, made with `node nc.mjs` (a script that imports app/nc1.js and reads 23 files (clean, face stuck
//! to the number, no face, flags, text, short and 9-line headers, saw length, blank header field, after EN, no EN, no ST, comments,
//! LF only, trailing blanks, unknown face letter) and 21 single data lines; dataRow is not exported, so each line is read as a row
//! of a non-numeric block). Node has no language catalog: notes and refusals are compared by count / by being refusals. A number
//! JSON cannot hold (NaN) is null in the oracle and "$NaN" here.

use cc_io_detail::nc1_read::{data_row, read_nc1_lenient, slot_of};
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/nc1_read_oracle.json")).unwrap_or(Value::Null)
}
fn same(g: &Value, w: &Value) -> bool {
    match (g, w) {
        (Value::String(s), Value::Null) => s == "$NaN",
        (Value::Number(a), Value::Number(b)) => (a.as_f64().unwrap_or(f64::NAN) - b.as_f64().unwrap_or(f64::NAN)).abs() <= 1e-9,
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same(x, y)),
        (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same(v, w))),
        _ => g == w,
    }
}

#[test]
fn files_read_as_the_js_reads_them() {
    let o = oracle();
    let mut n = 0;
    for (k, r) in o.as_object().cloned().unwrap_or_default() {
        if k == "rows" || k == "slots" {
            continue;
        }
        n += 1;
        let got = read_nc1_lenient(r["text"].as_str().unwrap_or(""));
        if r["err"] == Value::Bool(true) {
            assert!(got.is_err(), "{k} should be refused");
            continue;
        }
        let g = got.unwrap_or_else(|e| panic!("{k}: refused: {e}"));
        let w = &r["v"];
        assert!(same(&g["header"], &w["header"]), "{k} header: {} vs {}", g["header"], w["header"]);
        assert!(same(&g["blocks"], &w["blocks"]), "{k} blocks: {} vs {}", g["blocks"], w["blocks"]);
        assert_eq!(g["notes"].as_array().map(Vec::len), w["notes"].as_array().map(Vec::len), "{k} notes");
    }
    assert_eq!(n, 23);
}

#[test]
fn single_lines_and_slots() {
    let o = oracle();
    let rows = o["rows"].as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 21);
    for r in &rows {
        let l = r["l"].as_str().unwrap_or("");
        if r["v"].is_null() {
            continue; // a blank line is no row
        }
        assert!(same(&data_row(l), &r["v"]), "line {l:?}: {} vs {}", data_row(l), r["v"]);
    }
    let slots = o["slots"].as_array().cloned().unwrap_or_default();
    assert_eq!(slots.len(), 8);
    for r in &slots {
        let got = slot_of(&data_row(r["l"].as_str().unwrap_or("")));
        match (&r["v"], got) {
            (Value::Null, None) => {}
            (w, Some((dx, dy, a))) if !w.is_null() => {
                let f = |k: &str| w[k].as_f64().unwrap_or(f64::NAN);
                assert_eq!((dx, dy, a), (f("dx"), f("dy"), f("angle")), "{}", r["l"]);
            }
            (w, g) => panic!("{}: JS {w}, Rust {g:?}", r["l"]),
        }
    }
}
