//! `agents.js` readers (takeoffSummary, itemsList, takeoffQuantities, takeoffEstimate, objS) against the JS run under node.
//! Oracle data: tests/data/agents_oracle.json, made with `node ag.mjs > agents_oracle.json`: a script that builds six takeoffs
//! with model.js (linear, area, count and fixed items, a component, a bad formula, an area, a signed-off one and one whose
//! sign-off went stale after an edit), keeps each `state` and what agents.js answers for it.

use cc_takeoff::agents::*;
use serde_json::{Value, json};

fn oracle() -> Vec<Value> {
    serde_json::from_str::<Value>(include_str!("data/agents_oracle.json")).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()
}
fn label(k: &str) -> String {
    format!("S-{}", k.get(k.len().saturating_sub(3)..).unwrap_or(k))
}

/// Same values, numbers to 1e-9.
fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            assert!((x - y).abs() <= 1e-9 * (1.0 + y.abs()), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let kx: Vec<&String> = x.keys().collect();
            let ky: Vec<&String> = y.keys().collect();
            assert_eq!(kx, ky, "{path}: keys (and their order)");
            for (k, v) in x {
                // node ran without a language catalog, so a message comes back as its key ("f.err.var.use"); the Rust one is the
                // English text of that key
                if k == "error" && y[k].as_str().is_some_and(|key| !key.contains(' ')) {
                    assert!(v.as_str().is_some_and(|t| !t.is_empty()), "{path}.error");
                    continue;
                }
                same(v, &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}

#[test]
fn the_readers_agree_with_the_js() {
    let cases = oracle();
    assert_eq!(cases.len(), 6);
    for c in &cases {
        let name = c["name"].as_str().unwrap_or("?");
        let st = &c["state"];
        same(&takeoff_summary(st, &label), &c["summary"], &format!("{name}.summary"));
        same(&items_list(st), &c["items"], &format!("{name}.items"));
        same(&takeoff_quantities(st, &label, "item"), &c["qItem"], &format!("{name}.qItem"));
        same(&takeoff_quantities(st, &label, "sheet"), &c["qSheet"], &format!("{name}.qSheet"));
        same(&takeoff_estimate(st), &c["est"], &format!("{name}.est"));
    }
}

#[test]
fn money_and_schema_helpers() {
    assert_eq!(money(4508000.0), "$45,080.00");
    assert_eq!(money(-123456.0), "-$1,234.56");
    assert_eq!(money(5.0), "$0.05");
    assert_eq!(money(0.0), "$0.00");
    assert_eq!(
        obj_s(json!({ "by": { "type": "string" } }), &["by"]),
        json!({ "type": "object", "properties": { "by": { "type": "string" } }, "required": ["by"], "additionalProperties": false })
    );
}
