//! file-info.js, work-time.js (cleanWorked), pptx-choices.js, export-on-save.js, asm-order-read.js, asm-text-notes.js and
//! addons/addon-data.js (0.17.0) against the JS: `node tests/asm_read17_oracle.mjs <partcraft-0.17.0>/app > tests/data/asm_read17_oracle.json`
//! (floats to 1e-9, texts exactly).

mod common;

use cc_part::asm_read17 as a;
use cc_part::jv;
use common::compare;
use serde_json::{Value, json};
use std::collections::HashSet;

const DATA: &str = include_str!("data/asm_read17_oracle.json");

fn und(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.as_str() != Some("$undefined"))
}

#[test]
fn asm_readers_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let (mut bad, mut missing) = (Vec::new(), 0usize);
    let cases = jv::arr(root.get("cases"));
    for (n, c) in cases.iter().enumerate() {
        let op = jv::s(c, "op");
        let g = &c["args"];
        let v = und(g.get("v"));
        let got: Result<Value, String> = match op {
            "cleanWorked" => Ok(jv::num(a::clean_worked(v))),
            "cleanPlates" => Ok(jv::num(a::clean_plates(v))),
            "cleanDescription" => Ok(Value::String(a::clean_description(v))),
            "cleanCreated" => Ok(Value::String(a::clean_created(v))),
            "readInfo" => {
                let mut d = json!({"name": "x"});
                a::read_info(und(g.get("j")), &mut d);
                Ok(d)
            }
            "cleanDeckChoices" => Ok(a::clean_deck_choices(und(g.get("j"))).unwrap_or(Value::Null)),
            "cleanExportOnSave" => Ok(a::clean_export_on_save(v).unwrap_or(Value::Null)),
            "readOrder" if g.get("many").is_some() => {
                let all: HashSet<String> = (1..=6000).map(|k| format!("i{k}")).collect();
                if g["many"] == "steps600" {
                    let steps: Vec<Value> = (1..=600).map(|k| json!({"adds": [format!("i{k}")]})).collect();
                    let r = a::read_order(Some(&json!({"edited": true, "steps": steps})), &all).unwrap_or(Value::Null);
                    Ok(json!({"n": jv::arr(r.get("steps")).len(), "last": jv::arr(r.get("steps")).last()}))
                } else {
                    let adds: Vec<Value> = (1..=6000).map(|k| json!(format!("i{k}"))).collect();
                    let r = a::read_order(Some(&json!({"edited": true, "steps": [{"adds": adds}]})), &all).unwrap_or(Value::Null);
                    Ok(json!({"n": jv::arr(r["steps"][0].get("adds")).len()}))
                }
            }
            "readOrder" => {
                let ids: HashSet<String> = jv::arr(g.get("ids")).iter().filter_map(|x| x.as_str().map(str::to_string)).collect();
                Ok(a::read_order(und(g.get("raw")), &ids).unwrap_or(Value::Null))
            }
            "readAsmCodeNotes" => Ok(a::read_asm_code_notes(und(g.get("raw"))).unwrap_or(Value::Null)),
            "readAddonData" if g.get("big").is_some() => {
                let raw = json!({"a": {"s": "x".repeat(3_999_980)}, "b": {"s": "x".repeat(4_000_000)}, "c": {"n": 1}});
                let r = a::read_addon_data(Some(&raw)).unwrap_or(Value::Null);
                Ok(json!({"keys": r.as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()), "la": jv::stringify(&r["a"]).len()}))
            }
            "readAddonData" => Ok(a::read_addon_data(und(g.get("raw"))).unwrap_or(Value::Null)),
            "consts" => Ok(
                json!({"DESCRIPTION_MAX": a::DESCRIPTION_MAX, "PLATES_MAX": a::PLATES_MAX, "WORKED_MAX": a::WORKED_MAX, "FORMATS": a::EXPORT_FORMATS, "WHEN": a::EXPORT_WHEN,
                "DEFAULT_PATTERN": a::DEFAULT_PATTERN, "MAX_STEPS": a::MAX_STEPS, "HOW_CHOICES": a::HOW_CHOICES, "DATA_LIMITS": {"addons": a::ADDON_MAX, "chars": a::ADDON_CHARS}}),
            ),
            other => Err(format!("unknown op {other}")),
        };
        compare(n, op, &c["out"], got, &mut bad, &mut missing);
    }
    assert!(
        bad.is_empty(),
        "{} of {} cases differ:\n{}",
        bad.len(),
        cases.len(),
        bad.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}
