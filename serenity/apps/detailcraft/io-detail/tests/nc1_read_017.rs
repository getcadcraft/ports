//! `readNc1` of nc1.js as 0.17.0 reads it (byte-order mark, CR-only files, header numbers that are not numbers, a length that must be above zero, saw length
//! notes, header end by known block codes, slot flags with no run, KA rows with no face) against the JS run under node. Oracle data:
//! tests/data/nc1_read_017_oracle.json, made with `node --import ./reg.mjs o_ncread.mjs nc1_read_017_oracle.json` (o_ncread.mjs imports nc1.js of
//! DetailCraft 0.17.0 and reads 42 files; the i18n stub gives each note and refusal as `key#[[name, value]]`, here said in the Rust catalogs again; a number
//! JSON cannot hold is "@nan" there and null or "$NaN" here).

use cc_detail::i18n::{F, t};
use cc_io_detail::nc1_read::{header_num, read_nc1_017, rtrim};
use serde_json::Value;

fn render(s: &str) -> String {
    match s.split_once('#') {
        Some((k, f)) if !k.contains(' ') && s.contains("#[[") => {
            let fills: Vec<(String, String)> = serde_json::from_str(f).unwrap_or_default();
            let fs: Vec<(&str, F)> = fills
                .iter()
                .map(|(a, b)| {
                    (
                        a.as_str(),
                        if a == "line" || a == "value" || a == "block" {
                            F::from(b.as_str())
                        } else {
                            b.parse::<f64>().map_or_else(|_| F::from(b.as_str()), F::N)
                        },
                    )
                })
                .collect();
            t(k, &fs)
        }
        _ if s.starts_with("nc.") && s.chars().all(|c| c.is_ascii_lowercase() || ".-".contains(c)) => t(s, &[]),
        _ => s.to_string(),
    }
}
fn same(g: &Value, w: &Value, what: &str) {
    let nan = |v: &Value| matches!(v, Value::Null) || v.as_str().is_some_and(|s| s == "$NaN" || s == "@nan");
    match (g, w) {
        _ if nan(g) && nan(w) => {}
        (Value::Number(a), Value::Number(b)) => {
            assert!((a.as_f64().unwrap_or(f64::NAN) - b.as_f64().unwrap_or(f64::NAN)).abs() <= 1e-9, "{what}: {a} vs {b}")
        }
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{what}: length");
            for (i, (x, y)) in a.iter().zip(b).enumerate() {
                same(x, y, &format!("{what}[{i}]"));
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            assert_eq!(a.len(), b.len(), "{what}: keys {:?} vs {:?}", a.keys().collect::<Vec<_>>(), b.keys().collect::<Vec<_>>());
            for (k, v) in a {
                same(v, b.get(k).unwrap_or(&Value::Null), &format!("{what}.{k}"));
            }
        }
        _ => assert_eq!(g, w, "{what}"),
    }
}

#[test]
fn files_read_as_the_js_reads_them() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("data/nc1_read_017_oracle.json")).unwrap_or_default();
    assert!(cases.len() >= 40);
    let (mut errors, mut notes) = (0, 0);
    for c in &cases {
        let name = c["name"].as_str().unwrap_or("");
        let got = read_nc1_017(c["text"].as_str().unwrap_or(""));
        if let Some(e) = c["error"].as_str() {
            assert_eq!(got, Err(render(e)), "{name}");
            errors += 1;
            continue;
        }
        let Ok(mut g) = got else { panic!("{name}: refused: {got:?}") };
        let mut w = c["ok"].clone();
        if let Some(a) = w.get_mut("notes").and_then(Value::as_array_mut) {
            for n in a.iter_mut() {
                *n = Value::from(render(n.as_str().unwrap_or("")));
            }
            notes += 1;
        }
        if g.get("notes").is_none() {
            assert!(w.get("notes").is_none(), "{name}: notes");
        }
        let _ = g.as_object_mut();
        same(&g, &w, name);
    }
    assert!(errors >= 10 && notes >= 15, "{errors} {notes}");
}

#[test]
fn rtrim_and_header_num_as_the_js() {
    assert_eq!(rtrim("ab \t\r "), "ab");
    assert_eq!(rtrim(" ab"), " ab");
    assert_eq!(rtrim("   "), "");
    for (s, w) in [("12.5", 12.5), (" 7 ", 7.0), ("-3", -3.0), (".5", 0.5), ("4.", 4.0)] {
        assert!((header_num(s) - w).abs() < 1e-12, "{s}");
    }
    for s in ["", " ", "0x10", "1e999", "abc", "3x", "1e3", "--1"] {
        assert!(header_num(s).is_nan(), "{s}");
    }
}
