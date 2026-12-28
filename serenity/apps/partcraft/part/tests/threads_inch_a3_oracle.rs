//! The inch, pipe and taper thread tables and `holeThread` (threads.js, design-features.js), the tapping helpers of cam-tap.js
//! and `threadForRound` of cam-bore.js (0.17.0) against the JS: `tests/threads_inch_a3_oracle.mjs` ran them under node and saved
//! what they answered (`tests/data/threads_inch_a3_oracle.json`). Numbers at 1e-9 (relative).
//!   node tests/threads_inch_a3_oracle.mjs <app dir of PartCraft 0.17.0> tests/data/threads_inch_a3_oracle.json

use cc_part::cam_tap::{hole_of_face, thread_for_round, thread_key, thread_of_op};
use cc_part::jv;
use cc_part::threads_inch::{gauge_length, hole_thread, inch_form_of, inch_table, thread_dims_inch};
use serde_json::Value;

const DATA: &str = include_str!("data/threads_inch_a3_oracle.json");

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if x != y && (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} != {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            if kx != ky {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            for (k, v) in x {
                if let Some(w) = y.get(k) {
                    close(v, w, &format!("{path}.{k}"), bad);
                }
            }
        }
        _ => {
            if a != b {
                bad.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

fn js_string(v: &Value) -> String {
    match v {
        Value::String(s) if s == "$undef" => "undefined".to_string(),
        other => cc_cad::js::to_js_string(other),
    }
}

fn arr3(v: Option<&Value>) -> Value {
    match v {
        Some(Value::Array(a)) => Value::Array(a.clone()),
        _ => Value::Null,
    }
}

#[test]
fn threads_match_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).unwrap_or_default();
    assert!(cases.len() > 1000, "oracle data missing");
    let features: Vec<Value> =
        cases.iter().find(|c| jv::s(c, "fn") == "$made").map(|c| jv::arr(c["out"].get("ok")).to_vec()).unwrap_or_default();
    let made: Vec<(String, Value)> = cases
        .iter()
        .find(|c| jv::s(c, "fn") == "$made")
        .map(|c| jv::arr(c.get("input")).iter().map(|e| (e[0].as_str().unwrap_or("").to_string(), e[1].clone())).collect())
        .unwrap_or_default();
    let mut bad: Vec<String> = Vec::new();
    let mut counts = std::collections::BTreeMap::new();
    let to_m = |p: [f64; 3]| [p[0] + 1.0, p[1] - 2.0, p[2] - 12.0];
    for (n, c) in cases.iter().enumerate() {
        let f = jv::s(c, "fn").to_string();
        let inp = &c["input"];
        let want = &c["out"];
        let got: Value = match f.as_str() {
            "holeThread" => {
                let size = if inp.get("odd").is_some() { js_string(&inp["size"]) } else { js_string(&inp["size"]) };
                match hole_thread(&size) {
                    Some(r) => jv::obj(vec![("ok", Value::Array(r.iter().map(|x| jv::num(*x)).collect()))]),
                    None => jv::obj(vec![("ok", Value::Null)]),
                }
            }
            "inchFormOf" => jv::obj(vec![("ok", inch_form_of(&js_string(&inp["size"])).map_or(Value::Null, Value::from))]),
            "threadDims" => {
                let ext = match inp.get("external") {
                    Some(Value::Bool(b)) => Some(*b),
                    _ => None,
                };
                match thread_dims_inch(jv::s(inp, "form"), jv::s(inp, "size"), ext) {
                    Some(d) => jv::obj(vec![("ok", d.to_json())]),
                    None => jv::obj(vec![("ok", Value::Null)]),
                }
            }
            "gaugeLength" => jv::obj(vec![("ok", gauge_length(jv::s(inp, "form"), jv::s(inp, "size")).map_or(Value::Null, jv::num))]),
            "table" => jv::obj(vec![(
                "ok",
                Value::Array(
                    inch_table(jv::s(inp, "form"))
                        .into_iter()
                        .map(|(k, d, p)| Value::Array(vec![k.into(), Value::Array(vec![jv::num(d), jv::num(p)])]))
                        .collect(),
                ),
            )]),
            "threadOfOp" => {
                let feats: &[Value] = if jv::s(inp, "i") == "nofeat" { &[] } else { &features };
                jv::obj(vec![("ok", thread_of_op(feats, &inp["op"]).unwrap_or(Value::Null))])
            }
            "threadKey" => {
                let o = &inp["op"];
                let o = if o.as_str() == Some("$undef") { Value::Null } else { o.clone() };
                jv::obj(vec![("ok", Value::String(thread_key(&o)))])
            }
            "holeOfFace" => {
                let name = if inp["name"].as_str() == Some("$undef") { Value::Null } else { inp["name"].clone() };
                jv::obj(vec![("ok", hole_of_face(&features, &name).map_or(Value::Null, |h| h["id"].clone()))])
            }
            "threadForRound" => {
                let (m, fe): (&[(String, Value)], &[Value]) = match jv::s(inp, "i") {
                    "nomade" => (&[], &features),
                    "nofeat" => (&made, &[]),
                    _ => (&made, &features),
                };
                jv::obj(vec![("ok", thread_for_round(&inp["info"], m, fe, &to_m).unwrap_or(Value::Null))])
            }
            _ => continue,
        };
        *counts.entry(f.clone()).or_insert(0) += 1;
        // JS `undefined` results come back as "$undef": the Rust None is null
        let want = if want["ok"].as_str() == Some("$undef") { jv::obj(vec![("ok", Value::Null)]) } else { want.clone() };
        let mut b = Vec::new();
        close(&want, &got, &format!("{f}#{n} {}", inp.to_string().chars().take(100).collect::<String>()), &mut b);
        bad.extend(b);
        let _ = arr3(None);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), &bad[..bad.len().min(20)]);
    assert!(counts.len() >= 8, "all functions ran: {counts:?}");
}
