//! connectors.js (0.17.0) toWorld, align, cleanConnectors and resolveConnectors against the JS: `tests/connectors_extra_oracle.mjs`
//! ran them under node, `node tests/connectors_extra_oracle.mjs <partcraft-0.17.0>/app > tests/data/connectors_extra_oracle.json`.

mod common;

use cc_part::connectors as c;
use cc_part::jv;
use cc_part::vec::V3;
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/connectors_extra_oracle.json");

fn p3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let n = |i: usize| a.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
    [n(0), n(1), n(2)]
}
fn cframe(v: &Value) -> c::CFrame {
    c::CFrame { o: p3(v.get("o")), x: p3(v.get("x")), y: p3(v.get("y")), z: p3(v.get("z")) }
}
fn placed(v: &Value) -> c::Placed {
    let rows = jv::arr(v.get("R"));
    c::Placed { r: [p3(rows.first()), p3(rows.get(1)), p3(rows.get(2))], t: p3(v.get("t")) }
}
fn placed_json(p: &c::Placed) -> Value {
    json!({"R": [jv::pt3(p.r[0]), jv::pt3(p.r[1]), jv::pt3(p.r[2])], "t": jv::pt3(p.t)})
}

#[test]
fn connector_extras_match_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    for (n, case) in cases.iter().enumerate() {
        let op = jv::s(case, "op");
        let a = &case["args"];
        let got: Result<Value, String> = match op {
            "toWorld" => Ok(c::to_world(&cframe(&a["f"]), &placed(&a["T"])).to_json()),
            "align" => Ok(placed_json(&c::align(&cframe(&a["fa"]), &cframe(&a["fb"]), a["opposed"].as_bool().unwrap_or(true)))),
            "align.default" => Ok(placed_json(&c::align(&cframe(&a["fa"]), &cframe(&a["fb"]), true))),
            "cleanConnectors" => {
                let raw = &a["raw"];
                let big;
                let raw = if jv::is_str(Some(raw), "@undef") {
                    None
                } else if raw.get("count").is_some() {
                    let place = json!({"kind": "face", "o": [0, 0, 1], "n": [0, 0, 1]});
                    big = Value::Array(
                        (0..raw["count"].as_u64().unwrap_or(0)).map(|k| json!({"id": format!("c{}", k + 1), "place": place})).collect(),
                    );
                    Some(&big)
                } else {
                    Some(raw)
                };
                Ok(Value::Array(c::clean_connectors(raw)))
            }
            "resolveConnectors" => {
                let mut part = a["part"].clone();
                let rg = if jv::is_str(a.get("regen"), "@undef") { None } else { a.get("regen") };
                c::resolve_connectors(&mut part, rg)
                    .and_then(|k| c::resolve_connectors(&mut part, rg).map(|again| json!({"n": k, "again": again, "part": part})))
            }
            "resolveConnectors.none" => {
                let mut x = json!({});
                let mut y = json!({"connectors": []});
                let rg = json!({"faces": []});
                Ok(json!([c::resolve_connectors(&mut x, Some(&rg)).unwrap_or(99), c::resolve_connectors(&mut y, Some(&rg)).unwrap_or(99)]))
            }
            other => Err(format!("unknown op {other}")),
        };
        compare(n, op, &case["out"], got, &mut bad, &mut missing);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), bad.iter().take(20).collect::<Vec<_>>());
    eprintln!("connectors_extra: {} cases, {missing} messages with a catalog key the Rust lacks", cases.len());
}
