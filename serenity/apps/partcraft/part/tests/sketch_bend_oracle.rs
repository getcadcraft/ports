//! sketch-bend.js (0.17.0) against the JS: `node tests/oracle_js/sketch_bend.mjs <partcraft-0.17.0>/app > tests/data/sketch_bend_oracle.json`.
//! joinsOf and canBend on every entity of 21 sketches (a free line, an arc, lines held by Horizontal / Distance / Fix, a tangent join, a circle,
//! splines, an ellipse, derived and endless lines, curves named by a pattern or a text), shapeThrough on 11 chords, and bend / bendLine / bendArc on
//! a copy of each sketch for several pointer places and snaps: the whole bent sketch, or the refusal. Floats to 1e-9.

mod p1common;

use cc_part::jv;
use cc_part::sketch_bend::*;
use p1common::same;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/sketch_bend_oracle.json");

fn p2(v: &Value) -> [f64; 2] {
    let n = |x: &Value| x.as_f64().unwrap_or(f64::NAN);
    [n(&v[0]), n(&v[1])]
}

#[test]
fn sketch_bend_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let sketches = &root["sketches"];
    let mut bad: Vec<String> = Vec::new();
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for (n, c) in root["cases"].as_array().expect("cases").iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("?");
        let inp = &c["input"];
        *counts.entry(op.to_string()).or_default() += 1;
        let id = format!("#{n} {op} {}", inp["name"].as_str().unwrap_or(""));
        let sk = sketches[inp["name"].as_str().unwrap_or("")].clone();
        let eid = inp["id"].as_str().unwrap_or("");
        let run = |sk: &mut Value, f: &dyn Fn(&mut Value, &str, [f64; 2], f64) -> Result<(), String>| -> Result<Value, String> {
            f(sk, eid, p2(&inp["through"]), inp["snap"].as_f64().unwrap_or(0.0))?;
            Ok(sk.clone())
        };
        let got: Result<Value, String> = match op {
            "canBend" => Ok(can_bend(&sk, eid)),
            "joinsOf" => Ok(Value::Array(
                joins_of(&sk, eid)
                    .iter()
                    .map(|j| json!({ "c": j.c.get("id"), "other": j.other, "mine": j.mine, "theirs": j.theirs }))
                    .collect(),
            )),
            "shapeThrough" => {
                let s = shape_through(p2(&inp["first"]), p2(&inp["second"]), p2(&inp["through"]), inp["snap"].as_f64().unwrap_or(0.0));
                Ok(match s {
                    Shape::Line => json!({ "line": true }),
                    Shape::Arc { c, r, flip } => json!({ "c": c, "r": jv::num(r), "flip": flip }),
                })
            }
            "bend" => {
                let mut s = sk;
                run(&mut s, &bend)
            }
            "bendLine" | "bendArc" => {
                let mut s = sk.clone();
                let f: &dyn Fn(&mut Value, &str, [f64; 2], f64) -> Result<(), String> =
                    if op == "bendLine" { &bend_line } else { &bend_arc };
                run(&mut s, f).map(|v| json!({ "returned": true, "sk": v }))
            }
            other => {
                bad.push(format!("{id}: unknown op {other}"));
                continue;
            }
        };
        let mut here = Vec::new();
        match (c["out"].get("ok"), c["out"].get("err"), got) {
            (Some(w), _, Ok(g)) => same(w, &g, &id, &mut here),
            (Some(_), _, Err(e)) => here.push(format!("{id}: Rust refused ({e}), the JS answered")),
            (None, Some(w), Err(e)) => {
                if w.as_str() != Some(e.as_str()) {
                    here.push(format!("{id}: refusal JS {w} != Rust {e:?}"));
                }
            }
            (None, Some(w), Ok(_)) => here.push(format!("{id}: the JS refused ({w}), Rust answered")),
            _ => here.push(format!("{id}: odd case")),
        }
        bad.extend(here.into_iter().take(2));
    }
    eprintln!("{counts:?}");
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(40).cloned().collect::<Vec<_>>().join("\n"));
}
