//! cam-order.js — operations of a setup grouped by tool (0.15 MW.721). The operations are the study's `ops` values;
//! the order is returned as indexes into the list given. What never moves: an operation that is suppressed, has no
//! tool, or whose toolpath failed (`skip`); probe, part-off and manual steps keep their places and nothing is carried
//! across them; with two sides each side is ordered on its own; a rest pass never goes before the operation it
//! follows; an Adaptive that goes down in drilled holes never goes before a drilling that comes before it now.

use crate::cam_cycle::HOLE_CYCLES;
use crate::js;
use crate::jv;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

fn id_key(op: &Value) -> String {
    jv::stringify(op.get("id").unwrap_or(&Value::Null))
}
fn kind(op: &Value) -> &str {
    op.get("type").and_then(Value::as_str).unwrap_or("")
}
fn cycle_of(op: &Value) -> Option<&str> {
    op.get("params").and_then(|p| p.get("cycle")).and_then(Value::as_str)
}
/// MW.1751: a tap, a reamer or a boring bar (a drill operation with one of the hole cycles).
fn finishes(op: &Value) -> bool {
    kind(op) == "drill" && cycle_of(op).is_some_and(|c| HOLE_CYCLES.contains(&c))
}
fn key_of_face(f: &Value) -> String {
    let at: Vec<String> =
        jv::arr(f.get("at")).iter().map(|v| js::num_str(js::round(jv::as_num(Some(v)).unwrap_or(f64::NAN) * 1000.0))).collect();
    format!("{} {}", jv::s(f, "name"), at.join(","))
}
/// `sameHoles(a, b)`: may two operations cut the same holes?
pub fn same_holes(a: &Value, b: &Value) -> bool {
    let fa = jv::arr(a.get("geo").and_then(|g| g.get("faces")));
    let fb = jv::arr(b.get("geo").and_then(|g| g.get("faces")));
    if fa.is_empty() || fb.is_empty() {
        return true;
    }
    let set: HashSet<String> = fa.iter().map(key_of_face).collect();
    fb.iter().any(|f| set.contains(&key_of_face(f)))
}
fn still(op: &Value, skip: Option<&dyn Fn(&Value) -> bool>) -> bool {
    jv::truthy(op.get("suppressed")) || !jv::truthy(op.get("tool")) || skip.is_some_and(|f| f(op))
}
fn side_of(op: &Value) -> u8 {
    u8::from(jv::s(op, "side") == "b")
}
fn is_barrier(t: &str) -> bool {
    matches!(t, "probe" | "turnpart" | "manual")
}
fn is_hole_mill(t: &str) -> bool {
    matches!(t, "bore" | "threadmill")
}

/// `toolChanges(ops, {skip, sides})`: how many times the tool differs from the one before, over the operations that
/// are cut, in program order (side A, then B).
pub fn tool_changes(ops: &[&Value], skip: Option<&dyn Fn(&Value) -> bool>, sides: bool) -> usize {
    let mut list: Vec<&Value> = ops.iter().copied().filter(|o| !still(o, skip)).collect();
    if sides {
        list.sort_by_key(|o| side_of(o));
    }
    let mut n = 0;
    let mut last: Option<&Value> = None;
    for o in list {
        let t = o.get("tool").unwrap_or(&Value::Null);
        if let Some(l) = last {
            if !jv::strict_eq(Some(l), Some(t)) {
                n += 1;
            }
        }
        last = Some(t);
    }
    n
}

type Ready<'a> = dyn Fn(usize, &HashSet<String>, usize) -> bool + 'a;

/// `group(list, ready, wait)`: one segment's operations in their new order (indexes into `ops`).
fn group(ops: &[Value], list: &[usize], ready: &Ready, wait: bool) -> Vec<usize> {
    let mut left: Vec<usize> = list.to_vec();
    let mut done: HashSet<String> = HashSet::new();
    let mut out: Vec<usize> = Vec::new();
    let mut tool: Option<Value> = None; // `null` first: no operation has a null tool here
    let tool_is = |o: usize, t: &Option<Value>| match t {
        None => false,
        Some(t) => jv::strict_eq(ops[o].get("tool"), Some(t)),
    };
    while !left.is_empty() {
        let mut k = left.iter().position(|&o| tool_is(o, &tool) && ready(o, &done, out.len()));
        if k.is_none() {
            if wait {
                let blocked: Vec<Value> = left
                    .iter()
                    .filter(|&&o| !ready(o, &done, out.len()))
                    .map(|&o| ops[o].get("tool").cloned().unwrap_or(Value::Null))
                    .collect();
                k = left
                    .iter()
                    .position(|&o| !blocked.iter().any(|b| jv::strict_eq(Some(b), ops[o].get("tool"))) && ready(o, &done, out.len()));
            }
            if k.is_none() {
                k = left.iter().position(|&o| ready(o, &done, out.len()));
            }
        }
        let k = k.unwrap_or(0); // rest passes that follow each other in a circle (only a hand-made file)
        let o = left.remove(k);
        tool = Some(ops[o].get("tool").cloned().unwrap_or(Value::Null));
        done.insert(id_key(&ops[o]));
        out.push(o);
    }
    out
}

/// What [`order_by_tool`] answers: `order` (indexes into the list given), `before`, `after`, `moved`.
#[derive(Clone, Debug, PartialEq)]
pub struct Ordered {
    pub order: Vec<usize>,
    pub before: usize,
    pub after: usize,
    pub moved: usize,
}

fn changes_of(ops: &[Value], order: &[usize], skip: Option<&dyn Fn(&Value) -> bool>, sides: bool) -> usize {
    let refs: Vec<&Value> = order.iter().map(|&i| &ops[i]).collect();
    tool_changes(&refs, skip, sides)
}

/// `orderByTool(ops, {skip, sides})`: the new order. When it would not save a tool change, `order` is the present one
/// and `moved` is 0.
pub fn order_by_tool(ops: &[Value], skip: Option<&dyn Fn(&Value) -> bool>, sides: bool) -> Ordered {
    let mut at: HashMap<String, usize> = HashMap::new();
    for (i, o) in ops.iter().enumerate() {
        at.insert(id_key(o), i);
    }
    let at_of = |o: &Value| at.get(&id_key(o)).copied();
    let solve = |wait: bool| -> Vec<usize> {
        let mut order: Vec<usize> = (0..ops.len()).collect();
        let sides_list: Vec<Option<u8>> = if sides { vec![Some(0), Some(1)] } else { vec![None] };
        for side in sides_list {
            let mine: Vec<usize> = (0..ops.len()).filter(|&i| side.is_none_or(|s| side_of(&ops[i]) == s)).collect();
            let mut slots: Vec<usize> = Vec::new();
            let flush = |slots: &mut Vec<usize>, order: &mut Vec<usize>| {
                if slots.is_empty() {
                    return;
                }
                let list = slots.clone();
                let in_list: HashSet<String> = list.iter().map(|&i| id_key(&ops[i])).collect();
                let here = slots.clone();
                let ready = |oi: usize, done: &HashSet<String>, n: usize| -> bool {
                    let o = &ops[oi];
                    let me = at_of(o);
                    let before_me = |d: &Value| matches!((at_of(d), me), (Some(a), Some(b)) if a < b);
                    if kind(o) == "adaptive"
                        && o.get("params").and_then(|p| p.get("entry")).and_then(Value::as_str) == Some("drilled")
                        && list.iter().any(|&di| {
                            let d = &ops[di];
                            kind(d) == "drill" && !done.contains(&id_key(d)) && before_me(d) && side_of(d) == side_of(o)
                        })
                    {
                        return false;
                    }
                    if is_hole_mill(kind(o))
                        && list.iter().any(|&di| {
                            let d = &ops[di];
                            kind(d) == "drill" && !done.contains(&id_key(d)) && before_me(d) && same_holes(d, o)
                        })
                    {
                        return false;
                    }
                    if finishes(o)
                        && list.iter().any(|&di| {
                            let d = &ops[di];
                            kind(d) == "drill" && !finishes(d) && !done.contains(&id_key(d)) && before_me(d) && same_holes(d, o)
                        })
                    {
                        return false;
                    }
                    let rest = o.get("restOf").filter(|v| jv::truthy(Some(v)));
                    let Some(rest) = rest else { return true };
                    let rk = jv::stringify(rest);
                    let p = at.get(&rk).copied();
                    let Some(p) = p else { return true };
                    if in_list.contains(&rk) {
                        return done.contains(&rk);
                    }
                    match me {
                        Some(m) => p > m || here.get(n).is_some_and(|&h| h > p),
                        None => here.get(n).is_some_and(|&h| h > p),
                    }
                };
                let grouped = group(ops, &list, &ready, wait);
                for (k, o) in grouped.into_iter().enumerate() {
                    order[slots[k]] = o;
                }
                slots.clear();
            };
            for &i in &mine {
                let t = kind(&ops[i]);
                if is_barrier(t) && (t == "manual" || !still(&ops[i], skip)) {
                    flush(&mut slots, &mut order);
                } else if !still(&ops[i], skip) {
                    slots.push(i);
                }
            }
            flush(&mut slots, &mut order);
        }
        order
    };
    let identity: Vec<usize> = (0..ops.len()).collect();
    let before = changes_of(ops, &identity, skip, sides);
    let mut order = solve(false);
    let mut after = changes_of(ops, &order, skip, sides);
    let other = solve(true);
    let n = changes_of(ops, &other, skip, sides);
    if n < after {
        order = other;
        after = n;
    }
    if after >= before {
        return Ordered { order: identity, before, after: before, moved: 0 };
    }
    let moved = order.iter().enumerate().filter(|(i, o)| **o != *i).count();
    Ordered { order, before, after, moved }
}
