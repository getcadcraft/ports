//! params-uses.js (0.17.0) against the JS: `tests/oracle_js/params_uses_oracle.mjs` ran it under node on chosen parts (shared variables, links,
//! cycles, scripts, rules, drawings, properties, picture parameters, studies, hostile and empty parts):
//! `node tests/oracle_js/params_uses_oracle.mjs <partcraft-0.17.0>/app > tests/data/params_uses_oracle.json`. Every case is replayed.

mod common;

use cc_part::jv;
use cc_part::omap::OMap;
use cc_part::params_uses as old;
use cc_part::params_uses17 as u;
use common::close;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/params_uses_oracle.json");

fn pairs<T>(m: &OMap<T>, f: impl Fn(&T) -> Value) -> Value {
    Value::Array(m.iter().map(|(k, v)| json!([k, f(v)])).collect())
}

#[test]
fn params_uses_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let mut bad: Vec<String> = Vec::new();
    let cases = jv::arr(root.get("cases"));
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let args = jv::arr(c.get("args"));
        let part = args.first().and_then(Value::as_str).and_then(|n| root["parts"].get(n)).cloned().unwrap_or(Value::Null);
        let arg = |k: usize| args.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let got: Value = match op {
            "paramUses" => pairs(&u::param_uses(&part), u::Uses17::to_json),
            "paramSources" => match u::param_sources(&part, None) {
                Ok(m) => pairs(&m, u::Source::to_json),
                Err(e) => json!({"__err": e}),
            },
            "paramSourceEach" => {
                let names = ["width", "depth", "wall", "unused", "half", "logo", "a", "p1", "sharedA", "zzz", "loop_a"];
                match u::param_source(&part, "width") {
                    Err(e) => json!({"__err": e}),
                    Ok(_) => Value::Object(
                        names
                            .iter()
                            .map(|n| (n.to_string(), u::param_source(&part, n).ok().flatten().map_or(Value::Null, |s| s.to_json())))
                            .collect(),
                    ),
                }
            }
            "texts" => {
                let mut o = serde_json::Map::new();
                let srcs = match u::param_sources(&part, None) {
                    Ok(m) => m,
                    Err(e) => {
                        if c["out"].get("err").and_then(Value::as_str) != Some(e.as_str()) {
                            bad.push(format!("case {i} texts: error {e} != {}", c["out"]));
                        }
                        continue;
                    }
                };
                for (k, v) in srcs.iter() {
                    o.insert(k.to_string(), json!([u::source_text(Some(v)), u::source_title(Some(v))]));
                }
                o.insert("null".into(), json!([u::source_text(None), u::source_title(None), u::source_text(None)]));
                Value::Object(o)
            }
            "counts" => {
                let mut o = serde_json::Map::new();
                for (k, v) in u::param_uses(&part).iter() {
                    o.insert(k.to_string(), json!([u::code_uses(Some(v)), u::uses_count(Some(v))]));
                }
                o.insert("none".into(), json!([u::code_uses(None), u::uses_count(None)]));
                Value::Object(o)
            }
            "renameElsewhere" => {
                let mut q = part.clone();
                if q.is_null() {
                    q = json!({});
                }
                u::rename_elsewhere(&mut q, &arg(1), &arg(2));
                q
            }
            "scriptParams" => {
                let s = match &args[0] {
                    Value::String(s) => s.clone(),
                    Value::Null => String::new(),
                    other => cc_part::js::str_of(Some(other)),
                };
                let (names, all) = old::script_params(&s);
                json!({"names": names, "all": all})
            }
            other => {
                bad.push(format!("case {i}: unknown op {other}"));
                continue;
            }
        };
        if let Some(e) = got.get("__err").and_then(Value::as_str) {
            if c["out"].get("err").and_then(Value::as_str) != Some(e) {
                bad.push(format!("case {i} {op}: error {e} != {}", c["out"]));
            }
            continue;
        }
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
