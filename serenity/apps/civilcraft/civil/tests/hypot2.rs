//! `Math.hypot(a, b)` of V8 against `js::hypot2` and the `.hypot2()` method (the sites that used `f64::hypot`).
//! Oracle: `node tests/oracle_js_w5_v2/hypot_oracle.mjs > tests/data/hypot2_oracle.json`; 196 of the 300 pairs differ in the last
//! bit from Rust's `f64::hypot`, so the test fails if a site goes back to it.
use cc_civil::js::{JsHypot, hypot2};
use serde_json::Value;

fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "$NaN" => f64::NAN,
        Value::String(s) if s == "$Inf" => f64::INFINITY,
        Value::String(s) if s == "$-Inf" => f64::NEG_INFINITY,
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}

#[test]
fn hypot2_matches_v8_to_the_last_bit() {
    let o: Value = serde_json::from_str(include_str!("data/hypot2_oracle.json")).unwrap_or(Value::Null);
    let rows = o.as_array().cloned().unwrap_or_default();
    assert_eq!(rows.len(), 300);
    let mut differs_from_std = 0;
    for r in &rows {
        let (a, b, h) = (num(&r["a"]), num(&r["b"]), num(&r["h"]));
        for got in [hypot2(a, b), a.hypot2(b)] {
            assert!(got == h || (got.is_nan() && h.is_nan()), "hypot({a},{b}): {got} vs {h}");
        }
        if a.hypot(b) != h && !h.is_nan() {
            differs_from_std += 1;
        }
    }
    assert!(differs_from_std > 100, "the oracle must contain pairs where f64::hypot differs ({differs_from_std})");
}
