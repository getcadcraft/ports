//! office.js of 0.17.0 (cleanFields, withField, officeWords, officeTyped, officeFill, officeBox) against the JS run under node. Oracle data:
//! tests/data/office_oracle.json, made with `node --import ./reg.mjs o_office.mjs office_oracle.json` (o_office.mjs imports office.js of DetailCraft 0.17.0
//! and runs it on field lists with bad keys, doubled keys, control marks, long values and more than 24 fields, and on offices drawn in boxes of five sizes,
//! the P and T calls recorded; numbers are rounded to nine decimals in the file).

use cc_detail::office::{Field, Office, clean_fields, office_box, office_fill, office_typed, office_words, with_field};
use serde_json::Value;

type Text = (String, f64, f64, f64, bool);
fn fields(v: &Value) -> Vec<Field> {
    v.as_array()
        .into_iter()
        .flatten()
        .map(|f| Field {
            key: f["key"].as_str().unwrap_or("").into(),
            label: f["label"].as_str().unwrap_or("").into(),
            value: f["value"].as_str().unwrap_or("").into(),
        })
        .collect()
}
fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn strs(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().map(|s| s.as_str().unwrap_or("").to_string()).collect()
}

#[test]
fn fields_and_words_read_as_the_js_reads_them() {
    let o: Value = serde_json::from_str(include_str!("data/office_oracle.json")).unwrap_or_default();
    let mut count = 0;
    for c in o["clean"].as_array().into_iter().flatten() {
        assert_eq!(clean_fields(&c["in"]), fields(&c["out"]), "clean {}", c["in"]);
        count += 1;
    }
    for c in o["words"].as_array().into_iter().flatten() {
        let w = &c["out"];
        let want = Office {
            name: w["name"].as_str().unwrap_or("").into(),
            address: strs(&w["address"]),
            drawn_by: w["drawnBy"].as_str().unwrap_or("").into(),
        };
        assert_eq!(office_words(&c["in"]), want, "words {}", c["in"]);
        count += 1;
    }
    for c in o["with"].as_array().into_iter().flatten() {
        let got = with_field(&c["in"], c["key"].as_str().unwrap_or(""), c["label"].as_str().unwrap_or(""), &c["value"]);
        assert_eq!(got, fields(&c["out"]), "with {} {} {}", c["in"], c["key"], c["value"]);
        count += 1;
    }
    for c in o["typed"].as_array().into_iter().flatten() {
        let t = |k: &str, p: Option<f64>| match p {
            Some(x) => format!("{k}#{x}"),
            None => k.to_string(),
        };
        let got = office_typed(&c["in"], c["box"].as_str().unwrap_or(""), &c["value"], &t).unwrap_or_default();
        assert_eq!(got, fields(&c["out"]), "typed {} {}", c["in"], c["box"]);
        count += 1;
    }
    assert!(office_typed(&Value::Null, "nope", &Value::Null, &|k, _| k.to_string()).is_none());
    for c in o["fill"].as_array().into_iter().flatten() {
        let present = strs(&c["present"]);
        let got = office_fill(&clean_fields(&c["in"]), &|n| present.iter().any(|p| p == n), c["active"].as_str());
        let want = c["out"].as_object().cloned().unwrap_or_default();
        assert_eq!(got.len(), want.len(), "fill {}", c["in"]);
        for (k, v) in got {
            assert_eq!(Some(v.as_str()), want.get(k).and_then(Value::as_str), "fill {k}");
        }
        count += 1;
    }
    assert!(count >= 150);
}

#[test]
fn the_box_is_drawn_as_the_js_draws_it() {
    let o: Value = serde_json::from_str(include_str!("data/office_oracle.json")).unwrap_or_default();
    let mut texts = 0;
    for c in o["box"].as_array().into_iter().flatten() {
        let w = &c["office"];
        let office = Office { name: w["name"].as_str().unwrap_or("").into(), address: strs(&w["address"]), drawn_by: String::new() };
        let b = [n(&c["box"][0]), n(&c["box"][1]), n(&c["box"][2]), n(&c["box"][3])];
        let mut p: Vec<(Vec<[f64; 2]>, f64)> = vec![];
        let mut t: Vec<Text> = vec![];
        office_box(&mut |pts, w| p.push((pts.to_vec(), w)), &mut |s, x, y, h, bold| t.push((s.to_string(), x, y, h, bold)), b, &office);
        let (wp, wt) = (c["P"].as_array().cloned().unwrap_or_default(), c["T"].as_array().cloned().unwrap_or_default());
        assert_eq!(p.len(), wp.len(), "{c}");
        for ((pts, width), e) in p.iter().zip(&wp) {
            assert!((width - n(&e[1]["w"])).abs() < 1e-9);
            for (q, r) in pts.iter().zip(e[0].as_array().into_iter().flatten()) {
                assert!((q[0] - n(&r[0])).abs() < 1e-9 && (q[1] - n(&r[1])).abs() < 1e-9);
            }
        }
        assert_eq!(t.len(), wt.len(), "text lines of {c}");
        for ((s, x, y, h, bold), e) in t.iter().zip(&wt) {
            assert_eq!(s, e[0].as_str().unwrap_or(""));
            assert!((x - n(&e[1])).abs() < 1e-9 && (y - n(&e[2])).abs() < 1e-9 && (h - n(&e[3])).abs() < 1e-9, "{s}");
            assert_eq!(*bold, e[4]["bold"].as_bool().unwrap_or(false), "{s}");
        }
        texts += t.len();
    }
    assert!(texts >= 60, "{texts}");
}
