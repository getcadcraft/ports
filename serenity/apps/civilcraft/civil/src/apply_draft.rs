//! apply-draft.js (0.17.0): the Apply pattern. A new terrain template or clip boundary starts as a DRAFT: it is in the
//! project (so it can be edited, saved and reopened) but nothing is computed from it until the person presses Apply. A
//! change to an applied one waits as a PENDING copy on the object until Apply. The model reads only the applied state
//! ([`applied`]), so a draft or a pending change costs no rebuild.
//!
//! An object is a JSON value: `draft: true` marks a draft (the object holds what the person has set so far); `pend: { ... }`
//! holds pending changes to an applied object (the whole working copy except `id`; equal to the applied one = no pend).
//! Files: drafts are saved under their own key; a pending copy rides in the applied object and an older build ignores it.

use serde_json::{Map, Value};

use crate::js::{self, truthy};

const META: [&str; 3] = ["id", "draft", "pend"];

/// `isDraft(x)`.
pub fn is_draft(x: &Value) -> bool {
    truthy(x.get("draft"))
}
/// `hasPend(x)`.
pub fn has_pend(x: &Value) -> bool {
    truthy(x.get("pend"))
}
/// `pendingCount(list)`: how many objects are drafts or carry pending changes.
pub fn pending_count(list: &[Value]) -> usize {
    list.iter().filter(|x| is_draft(x) || has_pend(x)).count()
}

fn strip(x: &Value) -> Value {
    let mut m = x.as_object().cloned().unwrap_or_default();
    m.shift_remove("pend");
    m.shift_remove("draft");
    Value::Object(m)
}

/// `applied(list)`: the list the model computes from: drafts left out, pending copies stripped.
pub fn applied(list: &[Value]) -> Vec<Value> {
    if !list.iter().any(|x| is_draft(x) || has_pend(x)) {
        return list.to_vec();
    }
    list.iter().filter(|x| !is_draft(x)).map(|x| if has_pend(x) { strip(x) } else { x.clone() }).collect()
}

fn id_over(x: &Value, rest: &Value) -> Value {
    let mut m = Map::new();
    if let Some(id) = x.get("id") {
        m.insert("id".into(), id.clone());
    }
    if let Some(r) = rest.as_object() {
        for (k, v) in r {
            m.insert(k.clone(), v.clone());
        }
    }
    Value::Object(m)
}
/// `working(x)`: what the panel shows and edits: the pending copy over the applied object (a draft is its own working copy).
pub fn working(x: &Value) -> Value {
    if has_pend(x) { id_over(x, &x["pend"]) } else { x.clone() }
}

fn body(x: &Value) -> Value {
    Value::Object(
        x.as_object()
            .map(|m| m.iter().filter(|(k, _)| !META.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default(),
    )
}

/// `JSON.stringify(sortKeys(v))`: the text two bodies are compared by.
fn canon(v: &Value, out: &mut String) {
    match v {
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                canon(x, out);
            }
            out.push(']');
        }
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(k).unwrap_or_default());
                out.push(':');
                canon(&m[*k], out);
            }
            out.push('}');
        }
        Value::Number(n) => out.push_str(&js::num_to_string(n.as_f64().unwrap_or(f64::NAN))),
        other => out.push_str(&serde_json::to_string(other).unwrap_or_default()),
    }
}
fn same(a: &Value, b: &Value) -> bool {
    let (mut x, mut y) = (String::new(), String::new());
    canon(a, &mut x);
    canon(b, &mut y);
    x == y
}

fn obj_mut(x: &mut Value) -> Option<&mut Map<String, Value>> {
    x.as_object_mut()
}
fn replace(x: &mut Value, w: &Value) {
    if let Some(m) = obj_mut(x) {
        let keys: Vec<String> = m.keys().filter(|k| k.as_str() != "id").cloned().collect();
        for k in keys {
            m.shift_remove(&k);
        }
        if let Some(b) = body(w).as_object() {
            for (k, v) in b {
                m.insert(k.clone(), v.clone());
            }
        }
    }
}

/// `edit(x, fn, { auto })`: run `f(workingCopy)` the right way: a draft in place; `auto` = at once on the applied object;
/// otherwise on the pending copy.
pub fn edit(x: &mut Value, f: &mut dyn FnMut(&mut Value), auto: bool) {
    if is_draft(x) {
        f(x);
        return;
    }
    if auto && !has_pend(x) {
        f(x);
        return;
    }
    if auto {
        let mut w = working(x);
        f(&mut w);
        replace(x, &w);
        return;
    }
    let mut w2 = if has_pend(x) { id_over(x, &x["pend"]) } else { id_over(x, &body(x)) };
    f(&mut w2);
    let next = body(&w2);
    if same(&next, &body(x)) {
        if let Some(m) = obj_mut(x) {
            m.shift_remove("pend");
        }
    } else if let Some(m) = obj_mut(x) {
        m.insert("pend".into(), next);
    }
}

/// `commit(x)`: Apply: the pending copy (or the draft) becomes the object; draft and pend are gone.
pub fn commit(x: &mut Value) {
    if is_draft(x) {
        if let Some(m) = obj_mut(x) {
            m.shift_remove("draft");
        }
        return;
    }
    if has_pend(x) {
        let w = id_over(x, &x["pend"]);
        replace(x, &w);
    }
}
/// `drop(x)`: cancel the pending changes.
pub fn drop_pend(x: &mut Value) {
    if let Some(m) = obj_mut(x) {
        m.shift_remove("pend");
    }
}

/// `snapBody(x)`: what a live object holds without the bookkeeping, copied (taken before an edit, handed to [`rebase`]
/// after it).
pub fn snap_body(x: &Value) -> Value {
    body(x)
}

/// `rebase(x, before, adjust)`: an edit made straight on an object that also has pending changes (its name, a corner dragged
/// on the plan, a switch that is never held back): what that edit changed is carried into the pending copy too, so Apply does
/// not undo it. `before` = [`snap_body`] taken before the edit; `adjust(key, value, x)` may reshape a value on its way in.
/// When the two copies end up equal the pending copy goes away.
pub fn rebase(x: &mut Value, before: &Value, adjust: Option<&dyn Fn(&str, Value, &Value) -> Value>) {
    if !has_pend(x) {
        return;
    }
    let now = body(x);
    let mut keys: Vec<String> = Vec::new();
    for src in [before, &now] {
        for k in src.as_object().map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default() {
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
    }
    let nul = Value::Null;
    for k in keys {
        let b = before.get(&k).filter(|v| !v.is_null()).unwrap_or(&nul);
        let n = now.get(&k).filter(|v| !v.is_null()).unwrap_or(&nul);
        if same(b, n) {
            continue;
        }
        let val = now.get(&k).cloned();
        let newv = val.map(|v| match adjust {
            Some(f) => f(&k, v, x),
            None => v,
        });
        if let Some(p) = x.get_mut("pend").and_then(Value::as_object_mut) {
            match newv {
                None => {
                    p.shift_remove(&k);
                }
                Some(v) => {
                    p.insert(k.clone(), v);
                }
            }
        }
    }
    if same(&now, &x["pend"]) {
        drop_pend(x);
    }
}

/// `splitDrafts(list)`: `(keep, drafts)`, the file's drafts without the flag (the project puts it back on load).
pub fn split_drafts(list: &[Value]) -> (Vec<Value>, Vec<Value>) {
    let (mut keep, mut drafts) = (Vec::new(), Vec::new());
    for x in list {
        if is_draft(x) { drafts.push(strip(x)) } else { keep.push(x.clone()) }
    }
    (keep, drafts)
}

/// `changedFields(x)`: which fields of an applied object have pending changes (the keys that differ; shapes and clip count
/// as one, `terrain` reads as `surface`).
pub fn changed_fields(x: &Value) -> Vec<String> {
    if !has_pend(x) {
        return vec![];
    }
    let (a, b) = (body(x), x["pend"].clone());
    let mut out: Vec<String> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    for src in [&a, &b] {
        for k in src.as_object().map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default() {
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
    }
    let nul = Value::Null;
    for k in keys {
        let av = a.get(&k).filter(|v| !v.is_null()).unwrap_or(&nul);
        let bv = b.get(&k).filter(|v| !v.is_null()).unwrap_or(&nul);
        if !same(av, bv) {
            let name = match k.as_str() {
                "clip" | "shapes" => "shapes".to_string(),
                "terrain" => "surface".to_string(),
                _ => k,
            };
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}
