//! pipes.js (0.17.0) typed slope and length, and the default diameters, against the module run under Node.
//! Oracle: `node --import <stub> scratch/pe_oracle.mjs > tests/data/pipes_edit_oracle.json` (a network of structures and pipes,
//! refusals included; a key that is `null` on one side and absent on the other is the same JSON).
mod oracle_util;
use cc_civil::js::J;
use cc_civil::pipes::read_network;
use cc_civil::pipes_edit::*;
use oracle_util::assert_same;
use serde_json::{Map, Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/pipes_edit_oracle.json")).unwrap_or(Value::Null)
}
fn drop_nulls(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            Value::Object(m.iter().filter(|(_, x)| !x.is_null()).map(|(k, x)| (k.clone(), drop_nulls(x))).collect::<Map<_, _>>())
        }
        Value::Array(a) => Value::Array(a.iter().map(drop_nulls).collect()),
        x => x.clone(),
    }
}
fn edit_json(e: &Edit) -> Value {
    json!({ "net": e.net.as_ref().map(J::j), "problem": e.problem, "other": e.other.as_ref().map(J::j) })
}
fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        Value::String(s) if s == "Inf" => f64::INFINITY,
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}

#[test]
fn typed_slopes_lengths_and_default_diameters_match_the_javascript() {
    let o = oracle();
    let net = read_network(&o["net"]);
    let u = [default_pipe_dia("ft"), default_pipe_dia("m"), default_pipe_dia("x"), default_struct_dia("ft"), default_struct_dia("m")];
    assert_same(&o["units"], &json!(u), "diameters");
    for row in o["slope"].as_array().cloned().unwrap_or_default() {
        let got = edit_json(&set_pipe_slope(&net, row[0].as_str().unwrap_or(""), num(&row[1])));
        assert_same(&drop_nulls(&row[2]), &drop_nulls(&got), &format!("setPipeSlope {} {}", row[0], row[1]));
    }
    for row in o["len"].as_array().cloned().unwrap_or_default() {
        let got = edit_json(&set_pipe_length(&net, row[0].as_str().unwrap_or(""), num(&row[1]), row[2].as_str().unwrap_or("ft")));
        assert_same(&drop_nulls(&row[3]), &drop_nulls(&got), &format!("setPipeLength {} {} {}", row[0], row[1], row[2]));
    }
    assert!(pipe_ends(&net, "q3").is_none() && pipe_ends(&net, "q1").is_some_and(|e| (e.len - 100.0).abs() < 1e-12));
    assert!(
        (off_seg(5.0, 3.0, (0.0, 0.0), (10.0, 0.0)) - 3.0).abs() < 1e-12
            && (off_seg(-3.0, 4.0, (0.0, 0.0), (10.0, 0.0)) - 5.0).abs() < 1e-12
            && (off_seg(3.0, 4.0, (1.0, 1.0), (1.0, 1.0)) - 3.605_551_275_463_989).abs() < 1e-9
    );
}
