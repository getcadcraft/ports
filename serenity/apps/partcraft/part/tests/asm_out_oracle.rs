//! asm-out.js, asm-glue.js and asm-params-read.js (0.17.0) against the JS: `tests/asm_out_oracle.mjs` ran them under node on chosen
//! inputs (hostile ones too), `node tests/asm_out_oracle.mjs <partcraft-0.17.0>/app > tests/data/asm_out_oracle.json`.

mod common;

use cc_part::{asm_glue, asm_out, asm_params_read as pr, jv};
use common::compare;
use serde_json::{Value, json};
use std::collections::HashSet;

const DATA: &str = include_str!("data/asm_out_oracle.json");

fn strs(v: Option<&Value>) -> Vec<String> {
    jv::arr(v).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()
}

#[test]
fn asm_out_glue_and_params_match_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    let ids: HashSet<String> = ["i1", "i2", "i3"].iter().map(|s| s.to_string()).collect();
    let jids: HashSet<String> = ["j1", "j2"].iter().map(|s| s.to_string()).collect();
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        let a = &c["args"];
        let id_arg = |a: &Value| -> Option<Value> { if jv::is_str(a.get("id"), "@undef") { None } else { a.get("id").cloned() } };
        let got: Result<Value, String> = match op {
            "outSet" => Ok(jv::strs(&asm_out::out_set(&a["asm"]))),
            "jointOut" => Ok(Value::Bool(asm_out::joint_out(&strs(a.get("out")), &a["j"]))),
            "readTable" => Ok(asm_out::read_table(a.get("raw"), &ids, &jids, 500, 400).unwrap_or(Value::Null)),
            "readTable.cap" => Ok(asm_out::read_table(a.get("raw"), &ids, &jids, 2, 2).unwrap_or(Value::Null)),
            "exportCopies" => Ok(asm_out::export_copies(&a["asm"], id_arg(a).as_ref())),
            "asmExportView" => Ok(asm_out::asm_export_view(&a["asm"], id_arg(a).as_ref()).cloned().unwrap_or(Value::Null)),
            "findExportView" => {
                let r = if jv::is_str(a.get("ref"), "@undef") { Value::String("undefined".into()) } else { a["ref"].clone() };
                let doc = &a["doc"];
                asm_out::find_export_view(doc, &r).cloned()
            }
            "setGlue" => {
                let mut j = a["j"].clone();
                let o = &a["o"];
                if o.is_null() {
                    asm_glue::set_glue(&mut j, None, None, None);
                } else {
                    let undef: Vec<String> = strs(o.get("@undef"));
                    let get = |k: &str| if undef.iter().any(|u| u == k) { None } else { o.get(k) };
                    let glued = get("glued").and_then(Value::as_bool);
                    asm_glue::set_glue(&mut j, glued, get("glue"), get("glueNote"));
                }
                Ok(j)
            }
            "usesGlue" => Ok(Value::Bool(asm_glue::uses_glue(&a["asm"]))),
            "cleanExpr" => {
                let keys: Vec<String> = strs(a.get("keys"));
                let k: Vec<&str> = keys.iter().map(String::as_str).collect();
                Ok(pr::clean_expr(a.get("raw"), &k).unwrap_or(Value::Null))
            }
            "readAsmLink" => {
                let mut asm = json!({});
                pr::read_asm_link(&a["raw"], &mut asm).map(|()| asm)
            }
            "usesAsmParams" => Ok(Value::Bool(pr::uses_asm_params(&a["asm"]))),
            "formulaHold" => {
                let hold = a.get("hold").filter(|h| !h.is_null()).map(|h| strs(Some(h)));
                Ok(pr::formula_hold(&a["asm"], hold.as_deref()).map_or(Value::Null, |v| jv::strs(&v)))
            }
            "const" => Ok(json!({"J": pr::JOINT_KEYS, "P": pr::PATTERN_KEYS, "G": [asm_glue::GLUE_MAX, asm_glue::GLUE_NOTE_MAX]})),
            other => Err(format!("unknown op {other}")),
        };
        compare(n, op, &c["out"], got, &mut bad, &mut missing);
    }
    assert!(bad.is_empty(), "{} differences, first: {:#?}", bad.len(), bad.iter().take(15).collect::<Vec<_>>());
    eprintln!("asm_out: {} cases, {missing} messages with a catalog key the Rust lacks", cases.len());
}
