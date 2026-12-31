//! history-folders.js and tree-match.js (0.17.0) against the JS: `tests/oracle_js/history_folders_oracle.mjs` ran them under node on chosen
//! parts, folder sets (broken ones too), queries and body results:
//! `node tests/oracle_js/history_folders_oracle.mjs <partcraft-0.17.0>/app > tests/data/history_folders_oracle.json`. Every case is replayed;
//! a case the JS threw on (a corrupt folder list) is run to see that the Rust does not panic.

mod common;

use cc_part::history_folders as h;
use cc_part::jv;
use cc_part::tree_match;
use common::close;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};

const DATA: &str = include_str!("data/history_folders_oracle.json");

fn strs(v: Option<&Value>) -> Vec<String> {
    jv::arr(v).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect()
}
fn s(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}
fn opt_s(v: &Value) -> Option<String> {
    v.as_str().map(str::to_string)
}
fn results_of(v: &Value) -> h::Results {
    v.as_object()
        .map(|o| {
            o.iter()
                .map(|(k, r)| {
                    let made = r.get("made").map(|m| {
                        jv::arr(Some(m)).iter().map(|b| h::BodyMade { id: s(&b["id"]), from: strs(b.get("from")) }).collect::<Vec<_>>()
                    });
                    let st = h::StepResult {
                        status: r.get("status").and_then(Value::as_str).unwrap_or("").to_string(),
                        made,
                        made_gone: strs(r.get("madeGone")),
                        gone: r.get("gone").filter(|g| g.is_array()).map(|g| strs(Some(g))),
                    };
                    (k.clone(), st)
                })
                .collect()
        })
        .unwrap_or_default()
}
fn deeds_json(m: std::collections::BTreeMap<String, [u32; 4]>) -> Value {
    Value::Object(m.into_iter().map(|(k, v)| (k, json!({"made": v[0], "changed": v[1], "moved": v[2], "removed": v[3]}))).collect())
}
fn obj_get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.get(k).filter(|x| !x.is_null())
}

#[test]
fn history_folders_match_the_js() {
    let root: Value = serde_json::from_str(DATA).expect("oracle json");
    let parts = &root["parts"];
    let ctx_t = &root["ctx"];
    let results = &root["results"];
    let deps_t = &root["deps"];
    let edits = &root["edits"];
    let cases = jv::arr(root.get("cases"));
    let mut bad: Vec<String> = Vec::new();
    let mut memory: HashMap<String, HashSet<String>> = HashMap::new();
    let mut ran = 0usize;
    let mut threw = 0usize;
    for (i, c) in cases.iter().enumerate() {
        let op = c["op"].as_str().unwrap_or("");
        let args = jv::arr(c.get("args"));
        let arg = |k: usize| args.get(k).cloned().unwrap_or(Value::Null);
        let part0: Option<Value> = c.get("part").and_then(Value::as_str).and_then(|n| parts.get(n)).cloned();
        let mut part = part0.clone().unwrap_or(Value::Null);
        let want = &c["out"];
        let mut after_check = true;
        let deps = |id: &str| strs(deps_t.get(id));
        let got: Value = match op {
            "foldersOf" => json!(h::folders_of(&part, &s(&arg(0)))),
            "folderOf" => json!(h::folder_of(&part, &s(&arg(0)))),
            "folderById" => json!(h::folder_by_id(&part, &s(&arg(0)))),
            "chainOf" => json!(h::chain_of(&part, &s(&arg(0)))),
            "parentOf" => json!(h::parent_of(&part, &s(&arg(0)))),
            "members" => match h::folder_by_id(&part, &s(&arg(0))) {
                Some(fo) => json!(h::members(&part, &fo)),
                None => Value::Null,
            },
            "list" => json!(h::list_of(&part)),
            "canGroup" => h::can_group(&part, &strs(Some(&arg(0)))),
            "group" => json!(h::group(&mut part, &strs(Some(&arg(0))), Some(&arg(1)))),
            "rename" => json!(h::rename(&mut part, &s(&arg(0)), Some(&arg(1)))),
            "setOpen" => json!(h::set_open(&mut part, &s(&arg(0)), arg(1).as_bool().unwrap_or(false))),
            "ungroup" => json!(h::ungroup(&mut part, &s(&arg(0)))),
            "takeIn" => h::take_in(&mut part, &s(&arg(0)), &s(&arg(1))),
            "takeOut" => h::take_out(&mut part, &s(&arg(0))),
            "tidy" => {
                h::tidy(&mut part);
                Value::Null
            }
            "place" => h::place(&mut part, &strs(Some(&arg(0))), opt_s(&arg(1)).as_deref(), arg(2).as_bool().unwrap_or(false)),
            "afterChange" => {
                let key = s(&c["edit"]);
                let order = strs(edits.get(&key));
                let by_id: HashMap<String, Value> = jv::arr(part.get("features")).iter().map(|f| (s(&f["id"]), f.clone())).collect();
                part["features"] = Value::Array(order.iter().filter_map(|id| by_id.get(id).cloned()).collect());
                let all: Vec<String> = (1..=12).map(|n| format!("f{n}")).collect();
                let (before, moved) = if key == "restore" {
                    (all.iter().filter(|x| *x != "f3").cloned().collect::<Vec<_>>(), h::Moved::One("f3".to_string()))
                } else {
                    let m = match args.get(2).and_then(Value::as_str) {
                        Some("f3") => h::Moved::One("f3".to_string()),
                        Some("set") => h::Moved::Set(["f3", "f4"].iter().map(|x| x.to_string()).collect()),
                        Some("set2") => h::Moved::Set(["f2", "f3", "f4"].iter().map(|x| x.to_string()).collect()),
                        _ => h::Moved::None,
                    };
                    (all, m)
                };
                h::after_change(&mut part, &before, &moved);
                Value::Null
            }
            "replaceSteps" => {
                let orig = c.get("orig").and_then(Value::as_str).and_then(|n| parts.get(n)).cloned().unwrap_or(Value::Null);
                h::replace_steps(&mut part, &orig, &s(&arg(1)), &strs(Some(&arg(2))), &strs(Some(&arg(3))));
                Value::Null
            }
            "read" => {
                let use_fn = |u: Option<&Value>| match u {
                    Some(u) if u.get("ids").is_some_and(Value::is_array) => {
                        json!({"ids": jv::arr(u.get("ids")).iter().take(5).cloned().collect::<Vec<_>>()})
                    }
                    _ => Value::Null,
                };
                let raw = args.first().filter(|x| !x.is_null());
                let f: Option<&dyn Fn(Option<&Value>) -> Value> = if c.get("noUse").is_some() { None } else { Some(&use_fn) };
                h::read(raw, &part, f)
            }
            "rows" => {
                let fr = s(&arg(0));
                let force = |id: &str, _fo: &Value| match fr.as_str() {
                    "none" => false,
                    "all" => true,
                    x => id == x,
                };
                json!(h::rows(&part, &force))
            }
            "passes" | "active" => {
                let q = arg(if op == "passes" { 1 } else { 0 });
                let query = h::Query {
                    text: q.get("text").and_then(Value::as_str).unwrap_or("").to_string(),
                    filters: strs(q.get("filters")).into_iter().collect(),
                    param: q.get("param").and_then(Value::as_str).unwrap_or("").to_string(),
                    body: q.get("body").cloned().unwrap_or(Value::Null),
                    deed: q.get("deed").and_then(Value::as_str).unwrap_or("").to_string(),
                };
                if op == "active" {
                    json!(h::active(&query))
                } else {
                    let with_opt = arg(2).as_bool().unwrap_or(true);
                    let result = |id: &str| ctx_t["results"].get(id).cloned().unwrap_or(Value::Null);
                    let uses = |id: &str| strs(ctx_t["uses"].get(id));
                    let names = |id: &str| strs(ctx_t["names"].get(id));
                    let in_body = |id: &str, b: &Value| b.as_str().is_some_and(|b| strs(ctx_t["inBody"].get(b)).iter().any(|x| x == id));
                    let deed = |id: &str| ctx_t["deeds"].get(id).cloned().unwrap_or(Value::Null);
                    let ctx = h::Ctx {
                        result: &result,
                        uses_of: &uses,
                        names: if with_opt { Some(&names) } else { None },
                        in_body: if with_opt { Some(&in_body) } else { None },
                        deed_of: if with_opt { Some(&deed) } else { None },
                    };
                    json!(h::passes(&arg(0), &query, &ctx))
                }
            }
            "match" => {
                let fields: Vec<Option<String>> = jv::arr(Some(&arg(1))).iter().map(opt_s).collect();
                match tree_match::compile(&s(&arg(0))) {
                    Some(m) => json!(m.matches(&fields)),
                    None => Value::Null,
                }
            }
            "fold" => json!(tree_match::fold(&if arg(0).is_null() { String::new() } else { cc_part::js::string_of(Some(&arg(0))) })),
            "knowsBodies" => json!(h::knows_bodies(Some(&results_of(&results[s(&arg(0)).as_str()])))),
            "knowsBodies_null" => json!(h::knows_bodies(None)),
            "bodySteps" => {
                let r = results_of(&results[s(c["results"].as_str().map_or(&Value::Null, |_| &c["results"])).as_str()]);
                let mut v: Vec<String> = h::body_steps(&part, &r, &strs(Some(&arg(1))), &deps).into_iter().collect();
                v.sort();
                json!(v)
            }
            "stepDeeds" => {
                let r = results_of(&results[s(&c["results"]).as_str()]);
                deeds_json(h::step_deeds(&part, &r, &strs(Some(&arg(1)))))
            }
            "bodyLists" | "bodyLists_nores" => {
                let r = if op == "bodyLists" { results_of(&results[s(&c["results"]).as_str()]) } else { HashMap::new() };
                if c.get("memory_in").and_then(Value::as_str) == Some("fresh") {
                    memory.clear();
                }
                let ids: Vec<String> = if op == "bodyLists" { (1..=6).map(|n| format!("b{n}")).collect() } else { vec!["b1".to_string()] };
                let mut mem = if op == "bodyLists" { std::mem::take(&mut memory) } else { HashMap::new() };
                let l = h::body_lists(&part, &r, &ids, &deps, &mut mem);
                let out = if op == "bodyLists" {
                    let of: serde_json::Map<String, Value> =
                        ["b1", "b2", "b3", "b4", "b5", "b6", "zz"].iter().map(|b| (b.to_string(), json!(l.of(b)))).collect();
                    json!({"of": of, "rest": l.rest()})
                } else {
                    json!({"of": l.of("b1"), "rest": l.rest()})
                };
                drop(l);
                memory = mem;
                out
            }
            "consts" => {
                json!({"NAME_MAX": h::NAME_MAX, "MAX_DEPTH": h::MAX_DEPTH, "FILTERS": h::FILTERS, "MOVE_TYPES": h::MOVE_TYPES, "DEEDS": h::DEEDS})
            }
            other => {
                bad.push(format!("#{i}: op {other} has no Rust answer"));
                after_check = false;
                Value::Null
            }
        };
        ran += 1;
        if want.get("err").is_some() {
            threw += 1;
            continue;
        }
        match want.get("ok") {
            Some(w) => close(w, &got, &format!("#{i} {op} {}", c["args"]), &mut bad),
            None => bad.push(format!("#{i} {op}: no answer in the oracle")),
        }
        // the part afterwards: `after` null means the folders are as they were
        if after_check
            && part0.is_some()
            && !matches!(op, "foldersOf" | "folderOf" | "folderById" | "chainOf" | "parentOf" | "members" | "list" | "canGroup" | "rows")
        {
            let was = part0.as_ref().and_then(|p| p.get("folders")).cloned().unwrap_or(Value::Null);
            let now = part.get("folders").cloned().unwrap_or(Value::Null);
            let after = c.get("after").or(want.get("after")).filter(|a| !a.is_null());
            let want_f = match after {
                Some(a) => a.get("folders").cloned().unwrap_or(Value::Null),
                None => was,
            };
            // an unset `part.folders` is null in the saved JSON
            close(&want_f, &now, &format!("#{i} {op} folders afterwards"), &mut bad);
            if let Some(names) = after.and_then(|a| a.get("names")) {
                let got_names: Vec<Value> =
                    jv::arr(part.get("features")).iter().map(|f| f.get("name").cloned().unwrap_or(Value::Null)).collect();
                close(names, &Value::Array(got_names), &format!("#{i} {op} step names afterwards"), &mut bad);
            }
        }
    }
    assert!(
        bad.is_empty(),
        "{} differences ({} of {} cases run, {} were JS throws):\n{}",
        bad.len(),
        ran,
        cases.len(),
        threw,
        bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n")
    );
    assert!(cases.len() > 2000 && threw < 200, "cases {} threw {}", cases.len(), threw);
}
