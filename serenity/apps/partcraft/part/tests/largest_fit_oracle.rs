//! largest-fit.js (0.17.0) against the JS: `node tests/oracle_js/largest_fit.mjs <partcraft-0.17.0>/app >
//! tests/data/largest_fit_oracle.json`. chamferSizes / oldChamfer, chamferRoom (10 row sets x 3 sizes x fillet|chamfer), sizeKeys and
//! sizesAt on 20 features, sizeStep, closedMesh on 11 meshes, builtTrue on 31 results (fillet, chamfer, corner chamfer, offset / move
//! face, shell with inner walls), and largestThatFits against a stand-in engine (59 searches: closed-form ratio, a hole in the fits, a
//! fallback engine, stop, limit, negative sizes): the answer, the number of builds and the sizes tried in order. Floats to 1e-9.

mod p1common;

use cc_part::jv;
use cc_part::kernel_checks::RoundRow;
use cc_part::largest_fit::*;
use p1common::same;
use serde_json::{Map, Value, json};

const DATA: &str = include_str!("data/largest_fit_oracle.json");

fn num(v: &Value) -> f64 {
    match v {
        Value::String(t) if t == "NaN" => f64::NAN,
        Value::String(t) if t == "Inf" => f64::INFINITY,
        Value::String(t) if t == "-Inf" => f64::NEG_INFINITY,
        other => other.as_f64().unwrap_or(f64::NAN),
    }
}
fn v3(v: &Value) -> [f64; 3] {
    [num(&v[0]), num(&v[1]), num(&v[2])]
}
fn rows_of(v: &Value) -> Vec<RoundRow> {
    jv::arr(Some(v))
        .iter()
        .map(|r| RoundRow {
            s: num(&r["s"]),
            reach: num(&r["reach"]),
            size: if r["of"].is_null() { num(&r["s"]) } else { num(&r["of"]) },
            keepable: false,
            two: false,
            face: r["face"].as_str().unwrap_or("").to_string(),
            u: v3(&r["u"]),
            a: v3(&r["a"]),
            edge: None,
        })
        .collect()
}
fn pairs_json(p: &[(&str, f64)]) -> Value {
    let mut o = Map::new();
    for (k, v) in p {
        o.insert((*k).to_string(), jv::num(*v));
    }
    Value::Object(o)
}

#[test]
fn largest_fit_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad: Vec<String> = Vec::new();
    let mut counts: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for (n, c) in root["cases"].as_array().expect("cases").iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("?");
        let inp = &c["input"];
        *counts.entry(op.to_string()).or_default() += 1;
        let id = format!("#{n} {op}");
        let got: Value = match op {
            "chamferSizes" => json!(chamfer_sizes(&inp["f"])),
            "oldChamfer" => json!(old_chamfer(&inp["f"])),
            "chamferRoom" => match chamfer_room(&rows_of(&inp["rows"]), num(&inp["d"]), inp["round"].as_bool().unwrap_or(false)) {
                Some(e) => json!({ "message": e.message, "info": e.info }),
                None => Value::Null,
            },
            "sizeKeys" => json!(size_keys(&inp["f"])),
            "sizesAt" => pairs_json(&sizes_at(&inp["f"], num(&inp["n"]), num(&inp["q"]))),
            "sizeStep" => jv::num(size_step(num(&inp["v"]))),
            "closedMesh" => json!(closed_mesh(Some(&inp["mesh"]))),
            "builtTrue" => json!(built_true(&inp["f"], if inp["r"].is_null() { None } else { Some(&inp["r"]) })),
            "largestThatFits" => {
                let opts = &inp["opts"];
                let limit_t = num(&inp["T"]);
                let hole = opts.get("hole").map(|h| (num(&h[0]), num(&h[1])));
                let fb = opts["fb"].as_bool().unwrap_or(false);
                let cur = opts.get("curFb").and_then(Value::as_bool).map(|b| json!({ "krn": { "fallback": b } }));
                let mut tried: Vec<Value> = Vec::new();
                let mut build = |copy: &Value, up_to: usize| -> Value {
                    let f = &copy["features"][up_to - 1];
                    let key = size_keys(f).first().copied().unwrap_or("r");
                    let val = num(&f[key]);
                    tried.push(jv::num(val));
                    let a = val.abs();
                    let ok = a <= limit_t && !hole.is_some_and(|(lo, hi)| a >= lo && a <= hi);
                    let fid = f["id"].as_str().unwrap_or("");
                    let faces: Vec<Value> = if ok {
                        (0..jv::arr(f.get("edges")).len()).map(|k| json!({ "name": format!("{fid}.blend:{k}") })).collect()
                    } else {
                        vec![]
                    };
                    json!({ "results": { fid: { "status": if ok { "ok" } else { "error" } } }, "faces": faces, "krn": { "fallback": fb } })
                };
                let mut calls = 0usize;
                let stop_after = opts.get("stopAfter").and_then(Value::as_u64).map(|x| x as usize);
                let mut stopped = || {
                    let r = stop_after.is_some_and(|s| calls >= s);
                    calls += 1;
                    r
                };
                let limit = opts.get("limit").and_then(Value::as_u64).map_or(14, |x| x as usize);
                let info = if inp["info"].is_null() { None } else { Some(&inp["info"]) };
                let out =
                    largest_that_fits(&inp["part"], inp["id"].as_str().unwrap_or(""), &mut build, cur.as_ref(), info, &mut stopped, limit);
                let mut j = out.to_json();
                j["tried"] = Value::Array(tried);
                j
            }
            other => {
                bad.push(format!("{id}: unknown op {other}"));
                continue;
            }
        };
        if let Some(e) = c["out"].get("err") {
            bad.push(format!("{id}: the JS threw ({e})"));
        } else {
            let mut here = Vec::new();
            same(&c["out"]["ok"], &got, &id, &mut here);
            bad.extend(here.into_iter().take(2));
        }
    }
    eprintln!("{counts:?}");
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n"));
}
