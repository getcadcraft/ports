//! select-like.js — Edit › More: Select similar, and Select same material, phase or assembly.
//!   `similar_refs(state, refs, hidden)` -> { members, connections } | None: every member with the type and profile of a selected member,
//!     every connection of a selected connection's kind
//!   `same_refs(state, refs, what, marks, hidden)` -> { members, by } | None: every member with a selected member's "material", "phase"
//!     or (assembly) "mark"; by = what they share, for the message
//! refs = the selection ([{ kind, id }]); hidden = the phase numbers not shown: left out, except that "phase" takes the whole phase. None =
//! nothing in the selection to go by. The model is only read. An unknown `what` is where the JS throws: None.

use crate::lock::members_of;
use serde_json::{Value, json};
use std::collections::HashMap;

fn upper(v: Option<&Value>) -> String {
    let s = match v {
        None | Some(Value::Null) => String::new(),
        Some(v) => crate::js::to_js_string(v),
    };
    crate::js::upper(crate::js::trim(&s))
}
fn list<'a>(state: &'a Value, k: &str) -> &'a [Value] {
    state.get(k).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}
fn picked<'a>(items: &'a [Value], refs: &[Value], kind: &str) -> Vec<&'a Value> {
    let ids: Vec<&Value> =
        refs.iter().filter(|r| r.get("kind").and_then(Value::as_str) == Some(kind)).filter_map(|r| r.get("id")).collect();
    items.iter().filter(|x| x.get("id").is_some_and(|id| ids.contains(&id))).collect()
}
/// `m.phase || 1`.
fn phase_of(m: &Value) -> Value {
    match m.get("phase") {
        Some(p) if crate::js::truthy(Some(p)) => p.clone(),
        _ => json!(1),
    }
}
fn shown(hidden: &[Value], phase: &Value) -> bool {
    !hidden.contains(phase)
}
fn type_of(c: &Value) -> String {
    c.get("type").map_or_else(|| "undefined".to_string(), crate::js::to_js_string)
}
/// `connPhase(state, c)`: the phase of the connection's main member.
pub fn conn_phase(state: &Value, c: &Value) -> Value {
    let main = members_of(c).first().copied().flatten();
    let m = list(state, "members").iter().find(|m| m.get("id") == main && main.is_some());
    m.map_or(json!(1), phase_of)
}
/// `similarRefs(state, refs, hidden)`.
pub fn similar_refs(state: &Value, refs: &[Value], hidden: &[Value]) -> Option<Value> {
    let like = |m: &Value| format!("{}|{}", type_of(m), upper(m.get("profile")));
    let members = list(state, "members");
    let conns = list(state, "connections");
    let mk: Vec<String> = picked(members, refs, "member").into_iter().map(like).collect();
    let ck: Vec<String> = picked(conns, refs, "conn").into_iter().map(type_of).collect();
    if mk.is_empty() && ck.is_empty() {
        return None;
    }
    Some(json!({
        "members": members.iter().filter(|m| mk.contains(&like(m)) && shown(hidden, &phase_of(m))).collect::<Vec<_>>(),
        "connections": conns.iter().filter(|c| ck.contains(&type_of(c)) && shown(hidden, &conn_phase(state, c))).collect::<Vec<_>>(),
    }))
}
/// The assemblies a member is in (`asmOf`: member id -> assembly) and their marks (`asmMark`: assembly -> mark).
pub struct Marks<'a> {
    pub asm_of: &'a HashMap<String, String>,
    pub asm_mark: &'a HashMap<String, String>,
}
/// `sameRefs(state, refs, what, marks, hidden)`.
pub fn same_refs(state: &Value, refs: &[Value], what: &str, marks: &Marks, hidden: &[Value]) -> Option<Value> {
    let value = |m: &Value| -> Value {
        match what {
            "material" => match m.get("material") {
                Some(v) if crate::js::truthy(Some(v)) => v.clone(),
                _ => json!(""),
            },
            "phase" => phase_of(m),
            _ => {
                let id = m.get("id").map(crate::js::to_js_string).unwrap_or_default();
                let mark = marks.asm_of.get(&id).and_then(|a| marks.asm_mark.get(a)).cloned().unwrap_or_default();
                json!(mark)
            }
        }
    };
    if !matches!(what, "material" | "phase" | "mark") {
        return None;
    }
    let members = list(state, "members");
    // compared without case, told as the model writes it
    let mut by: Vec<(String, Value)> = Vec::new();
    for m in picked(members, refs, "member") {
        let v = value(m);
        let k = upper(Some(&v));
        if !k.is_empty() && !by.iter().any(|(b, _)| *b == k) {
            by.push((k, v));
        }
    }
    if by.is_empty() {
        return None;
    }
    Some(json!({
        "members": members.iter().filter(|m| by.iter().any(|(k, _)| *k == upper(Some(&value(m)))) && (what == "phase" || shown(hidden, &phase_of(m)))).collect::<Vec<_>>(),
        "by": by.iter().map(|(_, v)| v).collect::<Vec<_>>(),
    }))
}
