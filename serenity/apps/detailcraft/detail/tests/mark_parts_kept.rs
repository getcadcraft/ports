//! `markParts(built, { perPhase, kept })` (marks.js) against the JS run under node. Oracle data:
//! tests/data/mark_parts_kept_oracle.json, made with `node --import ./reg.mjs o_partk.mjs mark_parts_kept_oracle.json`
//! (o_partk.mjs imports model.js, build.js, marks.js and kept-marks.js of DetailCraft 0.17.0): a model of beams, columns, a brace
//! and a plate (and, in four cases, base plates welded to the columns, so assemblies have welded-on parts) is marked, `keptFrom` records its marks, the model is changed (a beam resized, removed, merged with another, a
//! section changed, members added, columns lengthened, members moved to a second phase) and marked again with `kept`. Expected part
//! and assembly marks, rows (marks, ids) and the forms (`part:<mark>`, `asm:<mark>`) are what the JS gave.

use cc_detail::kept_marks::clean_kept;
use cc_detail::marks::{Marks, mark_parts_kept};
use cc_detail::model::{Model, starter_state};
use serde_json::Value;
use std::collections::BTreeMap;

fn map_of(v: &Value) -> BTreeMap<String, String> {
    v.as_array()
        .map(|a| a.iter().map(|p| (p[0].as_str().unwrap_or("").to_string(), p[1].as_str().unwrap_or("").to_string())).collect())
        .unwrap_or_default()
}

fn check(m: &Marks, want: &Value, what: &str) {
    let pairs = |l: &[(String, String)]| l.iter().cloned().collect::<BTreeMap<_, _>>();
    assert_eq!(pairs(&m.part_mark), map_of(&want["partMark"]), "part marks {what}");
    assert_eq!(pairs(&m.asm_mark), map_of(&want["asmMark"]), "asm marks {what}");
    assert_eq!(pairs(&m.forms), map_of(&want["forms"]), "forms {what}");
    let rows: Vec<(String, Vec<String>)> = m.parts.iter().map(|p| (p.mark.clone(), p.ids.clone())).collect();
    let wrows: Vec<(String, Vec<String>)> = want["parts"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|p| {
                    (
                        p["mark"].as_str().unwrap_or("").to_string(),
                        p["ids"].as_array().map(|i| i.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()).unwrap_or_default(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(rows, wrows, "part rows {what}");
    let arows: Vec<(String, Vec<String>)> = m.assemblies.iter().map(|p| (p.mark.clone(), p.members.clone())).collect();
    let warows: Vec<(String, Vec<String>)> = want["assemblies"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|p| {
                    (
                        p["mark"].as_str().unwrap_or("").to_string(),
                        p["members"]
                            .as_array()
                            .map(|i| i.iter().map(|x| x.as_str().unwrap_or("").to_string()).collect())
                            .unwrap_or_default(),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    assert_eq!(arows, warows, "assembly rows {what}");
}

fn marks_of(specs: &Value, conns: &Value, per: bool, kept: &[cc_detail::kept_marks::Kept]) -> Marks {
    let mut m = Model::new(starter_state("S"));
    for s in specs.as_array().cloned().unwrap_or_default() {
        assert!(m.change("add", |tx| tx.add_member(Some(&s))).is_ok(), "{s}");
    }
    for i in conns.as_array().cloned().unwrap_or_default() {
        let id = m
            .state
            .members
            .get(i.as_u64().unwrap_or(0) as usize)
            .and_then(|x| x.get("id").and_then(|v| v.as_str()).map(String::from))
            .unwrap_or_default();
        let c = serde_json::json!({ "type": "baseplate", "column": id });
        assert!(m.change("conn", |tx| tx.add_connection(Some(&c))).is_ok(), "{c}");
    }
    let built = cc_detail::build::build(&m.state).expect("build");
    mark_parts_kept(&built, 1.0, per, kept)
}

#[test]
fn kept_marks_stay_on_their_parts() {
    let cases: Vec<Value> = serde_json::from_str::<Value>(include_str!("data/mark_parts_kept_oracle.json"))
        .ok()
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default();
    assert_eq!(cases.len(), 16);
    let mut changed = 0;
    for c in &cases {
        let kept: Vec<_> = c["kept"].as_array().map(|a| a.iter().filter_map(clean_kept).collect()).unwrap_or_default();
        assert_eq!(kept.len(), c["kept"].as_array().map_or(0, Vec::len), "{}", c["name"]);
        let per = c["per"] == Value::Bool(true);
        let got = marks_of(&c["after"], &c["conns"], per, &kept);
        check(&got, &c["r"], &format!("{} (kept)", c["name"]));
        // without kept marks the numbering is what it was
        check(&marks_of(&c["after"], &c["conns"], per, &[]), &c["plain"], &format!("{} (plain)", c["name"]));
        if c["r"]["partMark"] != c["plain"]["partMark"] {
            changed += 1;
        }
    }
    assert!(changed >= 1, "{changed}");
}
