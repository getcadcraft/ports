//! weld-order.js (0.17.0): the welding order of a Weld step's joints. A person orders the list; nothing is worked out.
//!
//! The step may carry `order`: joint keys, written once the person has moved a joint. The welding order is the ticked joints named
//! there, in that order, then the other ticked joints in the order they are found. A key whose joint is gone is skipped, not dropped.
//! A joint is `{ key, on }`. Keys are compared with `===` (strings and numbers), as the JS `Map` and `Set` do for them.

use crate::{js, jv};
use serde_json::Value;

fn key_of(j: &Value) -> Option<&Value> {
    j.get("key")
}

/// `orderJoints(joints, order)`: the ticked joints in welding order.
pub fn order_joints(joints: &[Value], order: Option<&Value>) -> Vec<Value> {
    let mut on: Vec<Option<&Value>> = Vec::new();
    for j in joints.iter().filter(|j| jv::truthy(j.get("on"))) {
        let k = key_of(j);
        if !on.iter().any(|q| jv::strict_eq(*q, k)) {
            on.push(k);
        }
    }
    let by_key = |k: Option<&Value>| joints.iter().rev().find(|j| jv::truthy(j.get("on")) && jv::strict_eq(key_of(j), k));
    let mut out: Vec<Value> = Vec::new();
    for key in jv::arr(order) {
        if let Some(i) = on.iter().position(|q| jv::strict_eq(*q, Some(key))) {
            if let Some(j) = by_key(Some(key)) {
                out.push(j.clone());
            }
            on.remove(i);
        }
    }
    for j in joints {
        if let Some(i) = on.iter().position(|q| jv::strict_eq(*q, key_of(j))) {
            out.push(j.clone());
            on.remove(i);
        }
    }
    out
}

/// `moveJoint(order, joints, key, by, most = 1000)`: the new full `order` list after the ticked joint `key` moves one step (`by` -1
/// earlier, 1 later), or None when it cannot (not ticked, or already at that end). The joint changes places with its ticked neighbour;
/// unticked and gone keys stay put. `most` bounds the list: beyond it, the oldest keys of joints that are gone are let go.
/// A `by` that is not a number is not handled (the JS then reads `seen[NaN]`).
pub fn move_joint(order: Option<&Value>, joints: &[Value], key: &Value, by: f64, most: f64) -> Option<Vec<Value>> {
    let seen: Vec<Value> = order_joints(joints, order).iter().map(|j| key_of(j).cloned().unwrap_or(Value::Null)).collect();
    let at = seen.iter().position(|k| jv::strict_eq(Some(k), Some(key)))?;
    let step = js::sign(by);
    if step.is_nan() {
        return None;
    }
    let to_f = js::f(at) + step;
    if to_f == js::f(at) || to_f < 0.0 || to_f >= js::f(seen.len()) {
        return None;
    }
    let to = js::usize_of(js::i64_of(to_f));
    let mut full: Vec<Value> = Vec::new();
    let all = jv::arr(order).iter().cloned().chain(joints.iter().map(|j| key_of(j).cloned().unwrap_or(Value::Null)));
    for k in all {
        if !full.iter().any(|q| jv::strict_eq(Some(q), Some(&k))) {
            full.push(k);
        }
    }
    let a = full.iter().position(|q| jv::strict_eq(Some(q), Some(key)))?;
    let b = full.iter().position(|q| jv::strict_eq(Some(q), seen.get(to)))?;
    full.swap(a, b);
    if js::f(full.len()) <= most {
        return Some(full);
    }
    let here: Vec<Value> = joints.iter().map(|j| key_of(j).cloned().unwrap_or(Value::Null)).collect();
    let mut over = js::f(full.len()) - most;
    Some(
        full.into_iter()
            .filter(|k| {
                if here.iter().any(|h| jv::strict_eq(Some(h), Some(k))) {
                    return true;
                }
                let keep = over <= 0.0;
                over -= 1.0;
                keep
            })
            .collect(),
    )
}

/// A cell a spreadsheet would read as a formula gets a leading apostrophe; quotes around commas, quotes and line breaks.
fn cell(v: Option<&Value>) -> String {
    let mut s = js::str_of(v);
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        s.insert(0, '\'');
    }
    if s.contains(['"', ',', '\r', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s }
}

const COLUMNS: [&str; 6] = ["n", "kind", "a", "b", "length", "size"];

/// `orderCsv(rows, words)`: the CSV of a welding order; `rows` are `{ n, kind, a, b, length, size, process? }` in order, `words` the same
/// keys (column heads).
pub fn order_csv(rows: &[Value], words: &Value) -> String {
    let mut columns: Vec<&str> = COLUMNS.to_vec();
    if rows.iter().any(|r| jv::truthy(r.get("process"))) {
        columns.push("process");
    }
    let mut lines: Vec<String> = vec![columns.iter().map(|k| cell(words.get(*k))).collect::<Vec<_>>().join(",")];
    for r in rows {
        lines.push(columns.iter().map(|k| cell(r.get(*k))).collect::<Vec<_>>().join(","));
    }
    lines.join("\r\n") + "\r\n"
}
