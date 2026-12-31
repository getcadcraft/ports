//! xrec.rs (xrec.js `cleanXrec`, CadCraft 0.17.0) against the JavaScript: `tests/data/xrec_oracle.json` was made by
//! `node tests/oracle_js/xrec_oracle.mjs <0.17.0 app dir> > tests/data/xrec_oracle.json` (68 inputs: reserved names, unique names, every kind of
//! group code and its values, the limits).
use cc_cad_geom::xrec::clean_xrec;
use serde_json::Value;

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys");
            for (k, p) in x {
                if let Some(q) = y.get(k) {
                    same(p, q, &format!("{path}.{k}"));
                }
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}

#[test]
fn clean_xrec_matches_the_javascript() {
    let all: Vec<Value> = serde_json::from_str(include_str!("data/xrec_oracle.json")).unwrap();
    assert!(all.len() >= 60);
    for (i, c) in all.iter().enumerate() {
        let got = clean_xrec(&c["input"]).unwrap_or(Value::Null);
        same(&got, &c["out"], &format!("case {i}"));
    }
}
