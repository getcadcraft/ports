//! cam-hold.js — what holds back posting a program (0.16 MW.901). It checks nothing itself: it gathers what the
//! simulation, the holder check and the travel check already found.
//!
//! [`post_problems`] answers `{list, stale, unchecked}`; `list` is `[{op, name, kind: 'gouge'|'holder'|'fixture'|'rapid'|
//! 'travel', n, depth?, holder?, against?, fixtures?, line?}]` in the program's order (op null = a gouge of the whole
//! program that no single operation reports).

use crate::jv;
use serde_json::{Map, Value};

/// `holdKey(study)`: the part of a study that shapes the toolpaths (the control, the operator's note and the switch
/// itself change nothing).
pub fn hold_key(study: Option<&Value>) -> String {
    let Some(study) = study.filter(|v| jv::truthy(Some(v))) else { return String::new() };
    let empty = Value::Object(Map::new());
    let setup0 = study.get("setup").filter(|v| jv::truthy(Some(v))).unwrap_or(&empty);
    let mut setup = Map::new();
    let mut mc = Map::new();
    if let Some(m) = setup0.as_object() {
        for (k, v) in m {
            if k != "holdPost" && k != "note" && k != "machine" {
                setup.insert(k.clone(), v.clone());
            }
        }
        if let Some(Value::Object(mm)) = m.get("machine").filter(|v| jv::truthy(Some(v))) {
            for (k, v) in mm {
                if k != "post" {
                    mc.insert(k.clone(), v.clone());
                }
            }
        }
    }
    let or_empty = |k: &str| study.get(k).filter(|v| jv::truthy(Some(v))).cloned().unwrap_or_else(|| Value::Array(Vec::new()));
    jv::stringify(&Value::Array(vec![or_empty("ops"), or_empty("tools"), Value::Object(setup), Value::Object(mc)]))
}

fn op_id_of(p: &Value) -> Value {
    match p.get("op") {
        Some(Value::String(s)) => Value::String(s.clone()),
        Some(o) => o.get("id").cloned().unwrap_or(Value::Null),
        None => Value::Null,
    }
}
fn key_of(kind: &str, op: &Value) -> String {
    let o = if op.is_null() { "null".to_string() } else { op.as_str().map(str::to_string).unwrap_or_else(|| jv::stringify(op)) };
    format!("{kind}:{o}")
}

/// `postProblems(result, study, {madeFrom, travel, partChanged, nameOf})`. `made_from` None = the study itself.
pub fn post_problems(
    result: Option<&Value>,
    study: Option<&Value>,
    made_from: Option<&Value>,
    travel: &[Value],
    part_changed: bool,
    name_of: Option<&dyn Fn(&Value) -> Option<String>>,
) -> Value {
    let Some(result) = result.filter(|v| jv::truthy(Some(v))) else {
        return jv::obj(vec![("list", Value::Array(Vec::new())), ("stale", Value::Bool(false)), ("unchecked", Value::Bool(true))]);
    };
    let made = made_from.or(study);
    let made_ops: Vec<Value> = made.map(|m| jv::arr(m.get("ops")).to_vec()).unwrap_or_default();
    let off: Vec<Value> =
        made_ops.iter().filter(|o| jv::truthy(o.get("suppressed"))).map(|o| o.get("id").cloned().unwrap_or(Value::Null)).collect();
    let is_off = |id: &Value| off.iter().any(|x| jv::strict_eq(Some(x), Some(id)));
    let name = |id: &Value| -> Value {
        if let Some(n) =
            made_ops.iter().find(|o| jv::strict_eq(o.get("id"), Some(id))).and_then(|o| o.get("name")).filter(|v| jv::truthy(Some(v)))
        {
            return n.clone();
        }
        if let Some(n) = name_of.and_then(|f| f(id)).filter(|s| !s.is_empty()) {
            return Value::String(n);
        }
        id.clone()
    };
    let mut order: Vec<Value> = Vec::new();
    let mut found: Vec<(String, Value)> = Vec::new();
    let gouge_any = std::cell::Cell::new(false);
    let mut add = |op: &Value, kind: &str, n: f64, more: Vec<(&str, Value)>| {
        if kind == "gouge" {
            gouge_any.set(true);
        }
        let key = key_of(kind, op);
        if !order.iter().any(|x| jv::strict_eq(Some(x), Some(op))) {
            order.push(op.clone());
        }
        if let Some((_, f)) = found.iter_mut().find(|(k, _)| *k == key) {
            let cur = jv::n(f, "n");
            jv::set(f, "n", jv::num(cur + n));
            let get = |k: &str| more.iter().find(|(a, _)| *a == k).map(|(_, v)| v.clone());
            if let Some(fx) = get("fixtures") {
                let mut all: Vec<Value> = jv::arr(f.get("fixtures")).to_vec();
                for x in jv::arr(Some(&fx)) {
                    if !all.iter().any(|y| jv::strict_eq(Some(y), Some(x))) {
                        all.push(x.clone());
                    }
                }
                let mut uniq: Vec<Value> = Vec::new();
                for x in all {
                    if !uniq.iter().any(|y| jv::strict_eq(Some(y), Some(&x))) {
                        uniq.push(x);
                    }
                }
                jv::set(f, "fixtures", Value::Array(uniq));
            }
            if let Some(d) = get("depth") {
                if jv::as_num(Some(&d)).unwrap_or(f64::NAN) > jv::n(f, "depth") {
                    // `more.depth > f.depth`: only a number can be larger (an unset depth compares false)
                    if f.get("depth").is_some() {
                        jv::set(f, "depth", d);
                    }
                }
            }
            if get("holder").as_ref().and_then(Value::as_str) == Some("hit") && f.get("holder").and_then(Value::as_str) != Some("hit") {
                for (k, v) in &more {
                    jv::set(f, k, v.clone());
                }
            }
            return;
        }
        let nm = if op.is_null() { Value::String(String::new()) } else { name(op) };
        let mut pairs = vec![("op", op.clone()), ("name", nm), ("kind", Value::String(kind.to_string())), ("n", jv::num(n))];
        pairs.extend(more);
        found.push((key, jv::obj(pairs)));
    };
    let mut simulated = false;
    for p in jv::arr(result.get("paths")) {
        let id = op_id_of(p);
        if jv::truthy(p.get("suppressed")) || is_off(&id) || jv::truthy(p.get("error")) {
            continue;
        }
        if let Some(sim) = p.get("sim").filter(|v| jv::truthy(Some(v))) {
            simulated = true;
            if jv::n(sim, "gouges") > 0.0 {
                let d = sim.get("deepest").filter(|v| jv::truthy(Some(v))).cloned().unwrap_or_else(|| jv::num(0.0));
                add(&id, "gouge", jv::n(sim, "gouges"), vec![("depth", d)]);
            }
        }
        if let Some(h) = p.get("holder").filter(|v| jv::truthy(Some(v))) {
            let st = jv::s(h, "status");
            if st == "hit" || st == "shank" {
                let mut more = vec![("holder", Value::String(st.to_string()))];
                if let Some(a) = h.get("against").filter(|v| jv::truthy(Some(v))) {
                    more.push(("against", a.clone()));
                }
                add(&id, "holder", 1.0, more);
            }
        }
        if let Some(x) = p.get("fixture").filter(|v| jv::truthy(Some(v))) {
            if jv::s(x, "status") == "hit" {
                let names: Vec<Value> = jv::arr(x.get("list")).iter().map(|q| q.get("name").cloned().unwrap_or(Value::Null)).collect();
                add(&id, "fixture", 1.0, vec![("fixtures", Value::Array(names))]);
            }
        }
        if let Some(sim) = p.get("sim").filter(|v| jv::truthy(Some(v))) {
            if jv::n(sim, "rapidCuts") > 0.0 {
                add(&id, "rapid", jv::n(sim, "rapidCuts"), Vec::new());
            }
        }
    }
    for line in travel {
        let k = jv::s(line, "kind");
        let lop = line.get("op").cloned().unwrap_or(Value::Null);
        if (k == "travel" || k == "rotary") && !is_off(&lop) {
            add(&lop, "travel", 1.0, vec![("line", line.clone())]);
        }
    }
    if !jv::truthy(result.get("sheet")) {
        if let Some(rep) = result.get("report").filter(|v| jv::truthy(Some(v))) {
            if jv::n(rep, "gouges") > 0.0 && !gouge_any.get() {
                let d = rep.get("deepest").filter(|v| jv::truthy(Some(v))).cloned().unwrap_or_else(|| jv::num(0.0));
                add(&Value::Null, "gouge", jv::n(rep, "gouges"), vec![("depth", d)]);
            }
        }
    }
    let mut list = Vec::new();
    for op in &order {
        for k in ["gouge", "holder", "fixture", "rapid", "travel"] {
            let key = key_of(k, op);
            if let Some((_, f)) = found.iter().find(|(kk, _)| *kk == key) {
                list.push(f.clone());
            }
        }
    }
    let stale = part_changed || hold_key(study) != hold_key(made);
    jv::obj(vec![
        ("list", Value::Array(list)),
        ("stale", Value::Bool(stale)),
        ("unchecked", Value::Bool(jv::truthy(result.get("sheet")) || !simulated)),
    ])
}

/// `holdNote({list, stale})`: the comment a program posted over open findings begins with (file content: ASCII, English).
pub fn hold_note(list_len: usize, stale: bool) -> Option<String> {
    let mut out = Vec::new();
    if list_len > 0 {
        out.push(format!("posted with {} open {} of the check", list_len, if list_len == 1 { "finding" } else { "findings" }));
    }
    if stale {
        out.push("toolpaths older than the operations".to_string());
    }
    if out.is_empty() { None } else { Some(out.join("; ")) }
}
