//! geo-run.js (0.17.0) `runNet` against the module run under Node.
//! Oracle: `node --import <loader> scratch/gn_oracle.mjs > tests/data/geo_run_net_oracle.json` (a square of four points with distances, an
//! azimuth, an angle and direction sets, fixed, free, weighted-control, under- and un-determined networks, each with three option sets).
mod oracle_util;
use cc_civil::adjust::AdjustOpts;
use cc_civil::geo_run::run_net;
use oracle_util::assert_same;
use serde_json::Value;

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
fn js(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "$NaN" || s == "$Inf" || s == "$-Inf" => Value::Null,
        Value::Array(a) => Value::Array(a.iter().map(js).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, x)| (k.clone(), js(x))).collect()),
        x => x.clone(),
    }
}

#[test]
fn adjusted_networks_match_the_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/geo_run_net_oracle.json")).unwrap_or(Value::Null);
    let cases = list(&o["cases"]);
    assert!(cases.len() >= 21);
    for c in &cases {
        let pts: Vec<(String, Value)> =
            list(&c["points"]).iter().map(|e| (e[0].as_str().unwrap_or("").to_string(), e[1].clone())).collect();
        let d = AdjustOpts::default();
        let opts = &c["opts"];
        let ao = AdjustOpts {
            iterations: opts.get("iterations").and_then(Value::as_u64).map_or(d.iterations, |v| v as usize),
            tol: opts.get("tol").and_then(Value::as_f64).unwrap_or(d.tol),
            alpha: opts.get("alpha").and_then(Value::as_f64).unwrap_or(d.alpha),
            confidence: opts.get("confidence").and_then(Value::as_f64).unwrap_or(d.confidence),
        };
        let got = run_net(&pts, c["free"].as_bool().unwrap_or(false), &list(&c["obs"]), ao);
        assert_same(&c["res"], &js(&got), &format!("runNet {} {}", c["name"], opts));
    }
}
