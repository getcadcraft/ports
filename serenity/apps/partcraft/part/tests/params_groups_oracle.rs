//! params-groups.js (0.17.0) against the JS: `node tests/oracle_js/params_groups.mjs <partcraft-0.17.0>/app > tests/data/params_groups_oracle.json`.
//! A part whose groups loop (a hand-written file) sends the JS into an endless recursion in a few functions; the Rust answers are
//! bounded there, so those cases are only checked where the JS answered.

mod p1common;

use cc_part::i18n::{F, t};
use cc_part::params_groups as g;
use p1common::{report, same};
use serde_json::{Value, json};

const DATA: &str = include_str!("data/params_groups_oracle.json");

fn arg(op: &Value, undef: &Value, i: usize) -> Option<Value> {
    if undef[i].as_bool() == Some(true) || op[i].is_null() { None } else { Some(op[i].clone()) }
}
fn s(v: &Option<Value>) -> Option<&str> {
    v.as_ref().and_then(Value::as_str)
}
fn threw(r: &Value) -> bool {
    r.get("threw").is_some()
}

#[test]
fn params_groups_against_js() {
    let root: Value = serde_json::from_str(DATA).unwrap();
    let mut bad = Vec::new();
    same(&root["consts"]["max"], &json!(g::MAX_GROUPS), "max", &mut bad);
    same(&root["consts"]["nameMax"], &json!(g::NAME_MAX), "name max", &mut bad);
    same(&root["consts"]["depth"], &json!(g::MAX_DEPTH), "depth", &mut bad);
    for (i, c) in root["names"].as_array().unwrap().iter().enumerate() {
        let sv = if c["undef"].as_bool() == Some(true) { None } else { Some(&c["s"]) };
        same(&c["r"], &json!(g::clean_name(sv)), &format!("name[{i}] {}", c["s"]), &mut bad);
    }
    let var_lists = root["varLists"].as_array().unwrap();
    for (i, c) in root["read"].as_array().unwrap().iter().enumerate() {
        let mut vars: Vec<Value> = var_lists[c["vi"].as_u64().unwrap() as usize].as_array().unwrap().clone();
        let raw = if c["undefRaw"].as_bool() == Some(true) { None } else { Some(&c["raw"]) };
        let rv = if c["undefRv"].as_bool() == Some(true) { None } else { Some(&c["rawVars"]) };
        let got = g::read_groups(raw, &mut vars, rv);
        let id = format!("read[{i}] {} {}", c["raw"], c["rawVars"]);
        same(&c["r"]["r"], &Value::Array(got), &id, &mut bad);
        same(&c["varsAfter"], &Value::Array(vars), &format!("{id} vars"), &mut bad);
    }
    let parts = &root["parts"];
    for (i, c) in root["tree"].as_array().unwrap().iter().enumerate() {
        let p = &parts[c["part"].as_str().unwrap()];
        let n = c["n"].as_str().unwrap();
        if c.get("r").is_some() {
            if threw(&c["r"]) {
                continue;
            }
            let got = json!({"parentOf": g::parent_of(p, n), "children": g::children_of(p, n), "depth": g::depth_of(p, n), "path": g::path_of(p, n), "within": g::within(p, n)});
            same(&c["r"]["r"], &got, &format!("tree[{i}] {} {n}", c["part"]), &mut bad);
        } else {
            if threw(&c["err"]) {
                continue;
            }
            let par = if c["undefPar"].as_bool() == Some(true) { None } else { c["par"].as_str() };
            same(&c["err"]["r"], &json!(g::parent_error(p, n, par)), &format!("parentError[{i}] {} {n} {}", c["part"], c["par"]), &mut bad);
        }
    }
    for (i, c) in root["order"].as_array().unwrap().iter().enumerate() {
        if threw(&c["r"]) {
            continue;
        }
        let p = &parts[c["part"].as_str().unwrap()];
        let groups: Vec<Value> = p.get("paramGroups").and_then(Value::as_array).cloned().unwrap_or_default();
        let vars: Vec<Value> = p.get("params").and_then(|q| q.get("vars")).and_then(Value::as_array).cloned().unwrap_or_default();
        let got = json!({"groups": g::tree_order(&groups), "arrange": g::arrange(&vars, &groups), "vars": g::ordered_vars(p), "params": g::ordered_params(p)});
        same(&c["r"]["r"], &got, &format!("order[{i}] {}", c["part"]), &mut bad);
    }
    for (i, c) in root["rows"].as_array().unwrap().iter().enumerate() {
        let cfg = if c["undef"].as_bool() == Some(true) { Value::Null } else { c["cfg"].clone() };
        if threw(&c["r"]) {
            continue;
        }
        same(&c["r"], &g::ordered_rows(&cfg, &parts[c["part"].as_str().unwrap()]), &format!("rows[{i}] {}", c["cfg"]), &mut bad);
    }
    for (i, c) in root["ops"].as_array().unwrap().iter().enumerate() {
        let mut p = parts[c["part"].as_str().unwrap()].clone();
        let (op, u) = (&c["op"], &c["undefArg"]);
        let name = op[0].as_str().unwrap();
        if threw(&c["r"]) {
            continue;
        }
        let (a1, a2) = (arg(op, u, 1), arg(op, u, 2));
        let a1v = if u[1].as_bool() == Some(true) { None } else { Some(op[1].clone()) };
        let a2v = if u[2].as_bool() == Some(true) { None } else { Some(op[2].clone()) };
        let got = match name {
            "nameError" => json!(g::name_error(&p, a1v.as_ref(), s(&a2))),
            "addGroup" => json!(g::add_group(&mut p, a1v.as_ref())),
            "renameGroup" => json!(g::rename_group(&mut p, op[1].as_str().unwrap(), a2v.as_ref())),
            "removeGroup" => json!(g::remove_group(&mut p, op[1].as_str().unwrap())),
            "moveGroup" => {
                json!(g::move_group(&mut p, op[1].as_str().unwrap(), if op[2].is_string() { f64::NAN } else { op[2].as_f64().unwrap() }))
            }
            "setFolded" => json!(g::set_folded(&mut p, op[1].as_str().unwrap(), op[2].as_bool().unwrap())),
            "setGroup" => json!(g::set_group(&mut p, op[1].as_str().unwrap(), s(&a2))),
            "setParent" => json!(g::set_parent(&mut p, op[1].as_str().unwrap(), s(&a2))),
            "moveVar" => json!(g::move_var(&mut p, op[1].as_str().unwrap(), op[2].as_str().unwrap())),
            _ => {
                let ch = &op[1];
                let into = ch.get("into").and_then(Value::as_str);
                let to = ch.get("to");
                let change = if let Some(n) = ch.get("move").and_then(Value::as_str) {
                    g::Change::Move { name: n, group: ch.get("group").and_then(Value::as_str) }
                } else if let Some(n) = ch.get("rename").and_then(Value::as_str) {
                    g::Change::Rename { group: n, to }
                } else if let Some(n) = ch.get("parent").and_then(Value::as_str) {
                    g::Change::Parent { group: n, into }
                } else if let Some(n) = ch.get("remove").and_then(Value::as_str) {
                    g::Change::Remove { group: n }
                } else if ch.get("on").is_some() {
                    g::Change::On
                } else {
                    // `{}`: nothing named, nothing to do
                    same(&c["r"]["r"], &json!(false), &format!("ops[{i}] {} {op}", c["part"]), &mut bad);
                    continue;
                };
                json!(g::apply_change(&mut p, &change))
            }
        };
        let id = format!("ops[{i}] {} {op}", c["part"]);
        same(&c["r"]["r"], &got, &id, &mut bad);
        same(
            &c["after"],
            &json!({"paramGroups": p.get("paramGroups"), "vars": p.get("params").and_then(|q| q.get("vars"))}),
            &format!("{id} after"),
            &mut bad,
        );
    }
    for (i, c) in root["plan"].as_array().unwrap().iter().enumerate() {
        if threw(&c["r"]) {
            continue;
        }
        let mut p = if let Some(pn) = c["part"].as_str().and_then(|n| parts.get(n)) {
            pn.clone()
        } else {
            parts[c["part"].as_str().unwrap().trim_end_matches('+')].clone()
        };
        if c.get("params").is_some() {
            p["params"] = c["params"].clone();
            p["paramGroups"] = c["groups"].clone();
        }
        let ch = &c["change"];
        let change = if let Some(n) = ch.get("move").and_then(Value::as_str) {
            g::Change::Move { name: n, group: ch.get("group").and_then(Value::as_str) }
        } else if let Some(n) = ch.get("rename").and_then(Value::as_str) {
            g::Change::Rename { group: n, to: ch.get("to") }
        } else if let Some(n) = ch.get("parent").and_then(Value::as_str) {
            g::Change::Parent { group: n, into: ch.get("into").and_then(Value::as_str) }
        } else if let Some(n) = ch.get("remove").and_then(Value::as_str) {
            g::Change::Remove { group: n }
        } else if ch.get("on").is_some() {
            g::Change::On
        } else {
            // `{}`: nothing named, so every name stays: the plan is empty
            g::Change::Remove { group: "\u{0}" }
        };
        let mut got = g::plan(&p, &change);
        // the JS ran with no catalog (a message is its key); the Rust catalog is the app's, so the text of the key is expected
        let mut want = c["r"]["r"].clone();
        if let Some(ps) = want.get_mut("problems").and_then(Value::as_array_mut) {
            for pr in ps.iter_mut() {
                if let Some(k) = pr.get("text").and_then(Value::as_str).map(str::to_string) {
                    let to = pr["new"].as_str().unwrap_or("").to_string();
                    pr["text"] = json!(t(&k, &[("name", F::S(to))]));
                }
            }
        }
        if let Some(ps) = got.get_mut("problems") {
            let _ = ps;
        }
        same(&want, &got, &format!("plan[{i}] {} {}", c["part"], c["change"]), &mut bad);
    }
    for (i, c) in root["safe"].as_array().unwrap().iter().enumerate() {
        let sv = if c["s"].is_string() {
            c["s"].as_str().unwrap().to_string()
        } else if c["undef"].as_bool() == Some(true) {
            "undefined".into()
        } else if c["s"].is_null() {
            "null".into()
        } else {
            c["s"].to_string()
        };
        same(&c["r"], &json!(g::safe_word(&sv)), &format!("safe[{i}] {}", c["s"]), &mut bad);
    }
    for (i, c) in root["prefix"].as_array().unwrap().iter().enumerate() {
        let p = &parts[c["part"].as_str().unwrap()];
        let gr = if c["undef"].as_bool() == Some(true) { None } else { c["g"].as_str() };
        same(&c["prefixOf"], &json!(g::prefix_of(p, gr)), &format!("prefixOf[{i}] {} {}", c["part"], c["g"]), &mut bad);
        let got: Vec<String> = ["x", "frame_x", "legs_x", "", "frame_legs_x"].iter().map(|n| g::prefixed(p, gr, n)).collect();
        same(&c["prefixed"], &json!(got), &format!("prefixed[{i}] {} {}", c["part"], c["g"]), &mut bad);
    }
    report("params_groups", &bad);
}
