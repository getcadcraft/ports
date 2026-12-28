//! lock.js — members locked against change (0.17). A member with `locked: true` and the parts welded to it may not change, nor may the
//! connections that touch them; a command that would change one is undone as a whole (the app does that; this says how many changed).
//!
//!   `locked_ids(state)`   the ids locked: locked members and the parts welded to them
//!   `lock_guard(state)`   None when nothing is locked; else a guard whose `broken(after)` says how many locked things changed (0: none)

use serde_json::Value;
use std::collections::HashMap;

fn list<'a>(state: &'a Value, k: &str) -> &'a [Value] {
    state.get(k).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}
fn has_id(l: &[Value], id: Option<&Value>) -> bool {
    id.is_some_and(|id| l.contains(id))
}
/// `membersOf(c)` of a connection of 0.17: the members it touches, the main one first.
pub fn members_of(c: &Value) -> Vec<Option<&Value>> {
    let g = |k: &str| c.get(k);
    match c.get("type").and_then(Value::as_str) {
        Some("splice" | "mitre") => vec![g("a"), g("b")],
        Some("gusset") => vec![g("support"), g("brace")],
        Some("purlin") => vec![g("support"), g("purlin")],
        Some("endplate" | "sheartab" | "clipangle" | "moment") => vec![g("beam"), g("column")],
        _ => vec![g("column")],
    }
}
/// `lockedIds(state)`: the ids locked, in the order of the members.
pub fn locked_ids(state: &Value) -> Vec<Value> {
    let members = list(state, "members");
    let locked: Vec<Value> =
        members.iter().filter(|m| m.get("locked") == Some(&Value::Bool(true))).filter_map(|m| m.get("id").cloned()).collect();
    let mut out: Vec<Value> = Vec::new();
    if locked.is_empty() {
        return out;
    }
    for m in members {
        let own = has_id(&locked, m.get("id"));
        let att = m.get("attach").filter(|a| crate::js::truthy(Some(a))).is_some_and(|a| locked.contains(a));
        if (own || att)
            && let Some(id) = m.get("id")
            && !out.contains(id)
        {
            out.push(id.clone());
        }
    }
    out
}
fn key_of(prefix: &str, id: Option<&Value>) -> String {
    format!("{prefix}{}", id.map_or_else(|| "undefined".to_string(), crate::js::to_js_string))
}
/// What may not change, keyed: each locked member (its lock aside), the parts welded to it, and the connections that touch it.
fn snap(state: &Value, l: &[Value]) -> HashMap<String, Value> {
    let mut out = HashMap::new();
    for m in list(state, "members") {
        if has_id(l, m.get("id")) {
            let mut rest = m.as_object().cloned().unwrap_or_default();
            rest.shift_remove("locked");
            out.insert(key_of("m:", m.get("id")), Value::String(crate::js::stringify(&Value::Object(rest))));
        } else if let Some(a) = m.get("attach").filter(|a| crate::js::truthy(Some(a)))
            && l.contains(a)
        {
            out.insert(key_of("a:", m.get("id")), a.clone());
        }
    }
    for c in list(state, "connections") {
        if members_of(c).iter().any(|id| has_id(l, *id)) {
            out.insert(key_of("c:", c.get("id")), Value::String(crate::js::stringify(c)));
        }
    }
    out
}
/// What `lockGuard` returns.
pub struct LockGuard {
    ids: Vec<Value>,
    before: HashMap<String, Value>,
}
impl LockGuard {
    /// `broken(after)`: how many locked things changed (0: none).
    pub fn broken(&self, after: &Value) -> usize {
        let now = snap(after, &self.ids);
        let changed = self.before.iter().filter(|(k, v)| now.get(*k) != Some(*v)).count();
        changed + now.keys().filter(|k| !self.before.contains_key(*k)).count()
    }
}
/// `lockGuard(state)`: None when nothing is locked.
pub fn lock_guard(state: &Value) -> Option<LockGuard> {
    let ids = locked_ids(state);
    if ids.is_empty() {
        return None;
    }
    let before = snap(state, &ids);
    Some(LockGuard { ids, before })
}
