//! `readSheet` of sheetmetal.js (PartCraft 0.17.0) against the JS: `tests/asm_sheet_reader_oracle.mjs` read each file
//! feature (every sheet type, the 0.17 additions with good and bad files) and saved the clean feature or the refusal.
//!   node tests/asm_sheet_reader_oracle.mjs <app dir> tests/data/sheet_reader_oracle.json

mod fp19b;

use cc_part::jv;
use cc_part::readers::{Ctx, read_sheet_017};
use fp19b::replay;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

const DATA: &str = include_str!("data/sheet_reader_oracle.json");

fn run(fname: &str, f: &Value) -> Option<Value> {
    if fname != "readSheet" {
        return None;
    }
    let ids: HashSet<String> = ["sk1", "sk2", "p1", "e1", "f1", "f2", "f3"].iter().map(|s| s.to_string()).collect();
    let types: HashMap<String, String> = [
        ("sk1", "sketch"),
        ("sk2", "sketch"),
        ("p1", "point"),
        ("e1", "extrude"),
        ("f1", "sheetbase"),
        ("f2", "sheetflange"),
        ("f3", "sheetloft"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let c = Ctx { ids: &ids, types: &types, any_id: false };
    let mut g = jv::obj(vec![("name", "F".into())]);
    Some(match read_sheet_017(f, &mut g, &c) {
        Ok(ok) => jv::obj(vec![("ok", ok.into()), ("g", g)]),
        Err(e) => jv::obj(vec![("error", e.into()), ("g", g)]),
    })
}

#[test]
fn read_sheet_of_017() {
    let (n, bad) = replay(DATA, &run);
    assert!(bad.is_empty(), "{} of {n} cases differ:\n{}", bad.len(), bad.iter().take(25).cloned().collect::<Vec<_>>().join("\n"));
    assert!(n > 100);
}
