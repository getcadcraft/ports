//! foundation.js helpers of 0.17.0 against the JS run under node. Oracle data: tests/data/foundation_017_oracle.json, made with
//! `node --import ./reg.mjs o_found.mjs foundation_017_oracle.json` (o_found.mjs imports foundation.js of DetailCraft 0.17.0 with its private
//! `hogging`, `lowLoad`, `noStrength` and `leastSteel` exported, and runs them and `columnOnFooting` on columns at every angle, loads that tilt the
//! footing more or less than the service ones, sections of every size and bars that are and are not in the table).

use cc_detail::foundation::{column_on_footing, hogging, least_steel, low_load, no_strength};
use serde_json::Value;

fn data() -> Value {
    serde_json::from_str(include_str!("data/foundation_017_oracle.json")).unwrap_or(Value::Null)
}
fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "@inf" => f64::INFINITY,
        Value::String(s) if s == "@-inf" => f64::NEG_INFINITY,
        Value::String(s) if s == "@nan" => f64::NAN,
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(v, w)| same(v, w)),
        (Value::Number(_) | Value::String(_), _) if a.is_number() || b.is_number() || num(a).is_infinite() || num(b).is_infinite() => {
            let (p, q) = (num(a), num(b));
            p == q || (p - q).abs() <= 1e-9 * (1.0 + q.abs())
        }
        _ => a == b,
    }
}

#[test]
fn the_column_on_the_footing() {
    let all = arr(&data()["col"]);
    assert_eq!(all.len(), 196);
    for x in &all {
        let g = column_on_footing([num(&x["size"][0]), num(&x["size"][1])], [num(&x["way"][0]), num(&x["way"][1])], num(&x["rot"]));
        assert!(same(&serde_json::json!([g[0], g[1]]), &x["r"]), "{x}: {g:?}");
    }
}

#[test]
fn hogging_and_low_loads_and_least_steel() {
    let d = data();
    let mut some = 0;
    for x in arr(&d["hog"]) {
        let (h, f, l) = (num(&x["H"]), num(&x["fc"]), num(&x["lam"]));
        let got = hogging("hogging-x", "x", num(&x["hog"]), num(&x["pos"]), h, f, l, serde_json::json!({ "at": 1.234 }));
        assert!(same(&Value::Array(got.clone()), &x["r"]), "{x}: {got:?}");
        let got0 = hogging("hogging-y", "y", num(&x["hog"]), num(&x["pos"]), h, f, l, serde_json::json!({}));
        assert!(same(&Value::Array(got0), &x["r0"]), "{x}");
        some += got.len();
    }
    assert!(some >= 15, "{some}");
    for x in arr(&d["low"]) {
        let a: Vec<f64> = arr(&x["a"]).iter().map(num).collect();
        let got = low_load(a[0], a[1], a[2], a[3], a[4], a[5], a[6], a[7]);
        assert!(same(&Value::Array(got), &x["r"]), "{x}");
    }
    for x in arr(&d["nos"]) {
        assert!(same(&no_strength(x["c"].as_str()), &x["r"]), "{x}");
    }
    let mut made = 0;
    for x in arr(&d["least"]) {
        let got = least_steel("x", x["bar"].as_str().unwrap_or(""), num(&x["s"]), num(&x["H"]));
        match (&got, &x["r"]) {
            (None, Value::String(s)) if s == "throws" => {}
            (Some(g), r) => {
                assert!(same(g, r), "{x}: {g}");
                made += 1;
            }
            _ => panic!("{x}"),
        }
    }
    assert!(made >= 8, "{made}");
}
