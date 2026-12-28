//! attachments.js (0.17.0) against the JS: `node tests/attachments_oracle.mjs <partcraft-0.17.0>/app > tests/data/attachments_oracle.json`;
//! every case is replayed (the ids Math.random makes come from the same fixed sequence).

mod common;

use cc_part::attachments as a;
use cc_part::jv;
use common::compare;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/attachments_oracle.json");

fn und(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.as_str() != Some("$undefined"))
}
/// `{ $rep: [text, n] }` stands for text repeated n times.
fn expand(v: &Value) -> Value {
    match v {
        Value::Array(a) => Value::Array(a.iter().map(expand).collect()),
        Value::Object(o) => match o.get("$rep").and_then(Value::as_array) {
            Some(r) => Value::String(r[0].as_str().unwrap_or("").repeat(r[1].as_u64().unwrap_or(0) as usize)),
            None => Value::Object(o.iter().map(|(k, x)| (k.clone(), expand(x))).collect()),
        },
        x => x.clone(),
    }
}

#[test]
fn attachments_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    let cases = jv::arr(root.get("cases"));
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        let g = &c["args"];
        let got: Result<Value, String> = match op {
            "cleanName" => Ok(Value::String(a::clean_name(und(g.get("s"))))),
            "cleanType" => Ok(Value::String(a::clean_type(und(g.get("s"))))),
            "b64Size" => Ok(jv::num(a::b64_size(und(g.get("s"))))),
            "clean" => {
                let raw = und(g.get("raw")).map(expand);
                let mut k = 0.0f64;
                let mut rng = || {
                    k += 1.0;
                    (k * 0.0137 + 0.003) % 1.0
                };
                let (list, dropped) = a::clean(raw.as_ref(), &mut rng);
                let list: Vec<Value> = list
                    .into_iter()
                    .map(|mut x| {
                        let d = jv::s(&x, "data").to_string();
                        if d.len() > 100 {
                            jv::set(&mut x, "data", format!("len:{}", d.len()).into());
                        }
                        x
                    })
                    .collect();
                Ok(json!({"list": list, "dropped": dropped}))
            }
            "consts" => Ok(json!({"MAX_FILE": a::MAX_FILE, "MAX_TOTAL": a::MAX_TOTAL, "MAX_COUNT": a::MAX_COUNT, "MAX_NAME": a::MAX_NAME})),
            other => Err(format!("unknown op {other}")),
        };
        compare(n, op, &c["out"], got, &mut bad, &mut missing);
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n")
    );
}
