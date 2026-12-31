//! asm-parts-list.js (0.17.0) against the JS: `tests/oracle_js/asm_parts_list_oracle.mjs` ran it under node on chosen lists, bom rows, edits
//! and files (hostile ones too): `node tests/oracle_js/asm_parts_list_oracle.mjs <partcraft-0.17.0>/app > tests/data/asm_parts_list_oracle.json`.
//! (The two Kind words, `pipelist.kind` and `mw520.kind.part`, are in no Rust catalog: the JS ran without them.)

mod common;

use cc_part::asm_parts_list as l;
use cc_part::jv;
use common::close;
use serde_json::{Value, json};

const DATA: &str = include_str!("data/asm_parts_list_oracle.json");

fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

#[test]
fn parts_list_matches_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let cases = jv::arr(root.get("cases"));
    let more = jv::arr(root.get("more")).to_vec();
    let mut bad: Vec<String> = Vec::new();
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let args = jv::arr(c.get("args"));
        let a = |k: usize| args.get(k).cloned().unwrap_or(Value::Null);
        let start: Value = c.get("pl").and_then(Value::as_str).and_then(|n| root["pls"].get(n)).cloned().unwrap_or(Value::Null);
        let mut pl = start.clone();
        let bom: Vec<Value> =
            c.get("bom").and_then(Value::as_str).and_then(|n| root["boms"].get(n)).map(|b| jv::arr(Some(b)).to_vec()).unwrap_or_default();
        let with_more = args.first().and_then(Value::as_str) == Some("more");
        let m: &[Value] = if with_more { &more } else { &[] };
        let got: Result<Value, String> = match op {
            "partsRows" => Ok(json!(l::parts_rows(&pl, &bom, m))),
            "listCols" => {
                let rows = l::parts_rows(&pl, &bom, m);
                Ok(json!(l::list_cols(&pl, &rows)))
            }
            "listColsRaw" => {
                let rows: Vec<Value> = jv::arr(Some(&a(1))).to_vec();
                Ok(json!(l::list_cols(&json!({"cols": a(0), "props": ["A"]}), &rows)))
            }
            "sync" => Ok(json!(l::sync_parts_list(&mut pl, &bom))),
            "renumber" => {
                l::renumber_parts(&mut pl, &bom);
                Ok(Value::Null)
            }
            "sortByNumber" => {
                l::sort_by_number(&mut pl, &bom);
                Ok(Value::Null)
            }
            "addHandRow" => l::add_hand_row(&mut pl, &bom).map(|k| json!(k)),
            "withFastenerHeading" => {
                let rows = l::parts_rows(&pl, &bom, &[]);
                Ok(json!(l::with_fastener_heading(&rows, &pl, &s(&a(0)))))
            }
            "movePart" => Ok(json!(l::move_part(&mut pl, &s(&a(0)), a(1).as_i64().unwrap_or(0), &bom))),
            "setItemNumber" => l::set_item_number(&mut pl, &s(&a(0)), a(1).as_f64().unwrap_or(f64::NAN), &bom).map(|_| Value::Null),
            "setPartText" => {
                let v = a(2);
                let value = if v.get("undef").is_some() { None } else { Some(&v) };
                l::set_part_text(&mut pl, &s(&a(0)), &s(&a(1)), value, &bom);
                Ok(Value::Null)
            }
            "removeHandRow" => {
                l::remove_hand_row(&mut pl, &s(&a(0)));
                Ok(Value::Null)
            }
            "setColumn" => {
                l::set_column(&mut pl, &s(&a(0)), a(1).as_bool().unwrap_or(false));
                Ok(Value::Null)
            }
            "setPropColumn" => {
                l::set_prop_column(&mut pl, &s(&a(0)), a(1).as_bool().unwrap_or(false));
                Ok(Value::Null)
            }
            "readPartsList" => {
                let raw0 = a(0);
                let raw = match raw0.get("$order").and_then(Value::as_u64) {
                    Some(n) => json!({"order": (0..n).map(|k| format!("k{k}")).collect::<Vec<_>>()}),
                    None => raw0,
                };
                Ok(l::read_parts_list(&raw).unwrap_or(Value::Null))
            }
            "consts" => Ok(
                json!({"PL_COLUMNS": l::PL_COLUMNS, "PL_DEFAULT_COLUMNS": l::PL_DEFAULT_COLUMNS, "PL_FIELDS": l::PL_FIELDS, "MAX_ROWS": l::MAX_ROWS, "MAX_EXTRA": l::MAX_EXTRA, "MAX_PROP_COLS": l::MAX_PROP_COLS, "fresh": l::new_parts_list()}),
            ),
            other => {
                bad.push(format!("#{i}: op {other} has no Rust answer"));
                continue;
            }
        };
        common::compare(i, op, &c["out"], got, &mut bad, &mut 0);
        if !start.is_null() {
            let want = c.get("after").cloned().unwrap_or_else(|| start.clone());
            close(&want, &pl, &format!("#{i} {op} list afterwards"), &mut bad);
        }
    }
    assert!(bad.is_empty(), "{} differences:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    assert!(cases.len() > 800);
}
