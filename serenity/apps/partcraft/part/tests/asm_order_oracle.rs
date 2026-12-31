//! asm-order.js (0.17.0) against the JS: `tests/oracle_js/asm_order_oracle.mjs` ran spanAlong, pullOf, cmpName (every pair of 47 names),
//! boxesOf, stacksOf, headDirection, storedOrder, reconcile, frames, outOfOrder and walkOffsets under node (the three private functions
//! through a copy with an export line): `node tests/oracle_js/asm_order_oracle.mjs <partcraft-0.17.0>/app > tests/data/asm_order_oracle.json`.
//! `buildOrder`, `fastenerMap` and `measuredPieces` are not ported (they stand on asm-fasteners.js and fastener-stack.js).

mod common;

use cc_part::asm_order as o;
use cc_part::jv;
use common::close;
use serde_json::{Value, json};
use std::cmp::Ordering;
use std::collections::HashMap;

const DATA: &str = include_str!("data/asm_order_oracle.json");

fn v3(v: &Value) -> [f64; 3] {
    let a = jv::arr(Some(v));
    let f = |k: usize| a.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
    [f(0), f(1), f(2)]
}
fn bx(v: &Value) -> o::Box3 {
    o::Box3 { min: v3(&v["min"]), max: v3(&v["max"]) }
}
fn m4(v: &Value) -> [f64; 16] {
    let a = jv::arr(Some(v));
    let mut m = [f64::NAN; 16];
    for (k, s) in m.iter_mut().enumerate() {
        *s = a.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
    }
    m
}

#[test]
fn asm_order_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = jv::arr(root.get("cases"));
    let boxes: HashMap<String, o::Box3> = root["boxes"].as_object().expect("boxes").iter().map(|(k, v)| (k.clone(), bx(v))).collect();
    let mut bad: Vec<String> = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let args = jv::arr(c.get("args"));
        let a = |k: usize| args.get(k).cloned().unwrap_or(Value::Null);
        let got: Value = match op {
            "spanAlong" => json!(o::span_along(&bx(&a(0)), v3(&a(1)))),
            "pullOf" => jv::num(o::pull_of(&bx(&a(0)), v3(&a(1)))),
            "cmpName" => {
                let r = o::cmp_name(a(0).as_str().unwrap_or(""), a(1).as_str().unwrap_or(""));
                json!(match r {
                    Ordering::Less => -1,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                })
            }
            "boxesOf" => {
                let builds: HashMap<String, Value> =
                    root["builds1"].as_object().expect("b").iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                let world: HashMap<String, [f64; 16]> =
                    root["world1"].as_object().expect("w").iter().map(|(k, v)| (k.clone(), m4(v))).collect();
                let out = o::boxes_of(&root["asm1"], &builds, &world);
                Value::Object(out.iter().map(|(k, b)| (k.to_string(), b.to_json())).collect())
            }
            "stacksOf" => {
                let s = &root["stackCases"][a(0).as_u64().and_then(|n| usize::try_from(n).ok()).unwrap_or(0)];
                let ids: Vec<String> = jv::arr(s.get("ids")).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect();
                let axes: HashMap<String, o::Axis> = s["axes"]
                    .as_object()
                    .expect("axes")
                    .iter()
                    .map(|(k, v)| (k.clone(), o::Axis { o: v3(&v["o"]), d: v3(&v["d"]), r: 0.0, box3: bx(&v["box"]) }))
                    .collect();
                json!(o::stacks_of(&s["asm"], &ids, &axes))
            }
            "headDirection" => {
                let pos: Vec<f64> = jv::arr(a(0).get("positions")).iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect();
                let h = a(1);
                json!(o::head_direction(&pos, &m4(&h["W"]), v3(&h["o"]), v3(&h["d"])))
            }
            "storedOrder" | "frames" | "outOfOrder" => {
                let steps: Vec<Value> = match a(0) {
                    Value::String(n) if n == "steps1" => jv::arr(root.get("steps1")).to_vec(),
                    Value::String(n) if n == "bad" => jv::arr(root.get("bad")).to_vec(),
                    other => jv::arr(Some(&other)).to_vec(),
                };
                match op {
                    "storedOrder" => o::stored_order(&steps),
                    "frames" => Value::Array(o::frames(&steps)),
                    _ => Value::Array(o::out_of_order(&steps)),
                }
            }
            "reconcile" => {
                let saved = root["saveds"].get(a(0).as_str().unwrap_or("")).cloned().unwrap_or_else(|| json!({"steps": []}));
                let fresh = root["freshs"].get(a(1).as_str().unwrap_or("")).cloned().unwrap_or_else(|| json!({"steps": [], "info": {}}));
                let n = a(2).as_u64().and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
                let src = if a(1).as_str() == Some("fresh1") { &root["asmR"] } else { &root["asmR"] };
                let insts: Vec<Value> = jv::arr(src.get("instances")).iter().take(n).cloned().collect();
                o::reconcile(&saved, &fresh, &json!({"instances": insts}))
            }
            "walkOffsets" => {
                let step = &root["wsteps"][a(0).as_u64().and_then(|n| usize::try_from(n).ok()).unwrap_or(0)];
                let out = o::walk_offsets(step, &boxes, a(1).as_f64().unwrap_or(f64::NAN));
                Value::Object(out.iter().map(|(k, v)| (k.to_string(), json!(v))).collect())
            }
            other => {
                bad.push(format!("case {i}: unknown op {other}"));
                continue;
            }
        };
        match c["out"].get("ok") {
            Some(want) => close(&got, want, &format!("case {i} {op} {:?}", c["args"]), &mut bad),
            None => bad.push(format!("case {i} {op}: the JS threw {}", c["out"])),
        }
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n")
    );
}
