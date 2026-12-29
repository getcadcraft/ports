//! `select-filter.js` (0.17.0): Edit › More › Select by properties: members picked by several properties at once (`filterMembers`) and what the pick
//! does to the selection (`combine`). The model is only read.

use crate::build::Built;
use crate::js::num;
use crate::marks::Marks;
use serde_json::{Value, json};
use std::collections::HashSet;

/// `MODES`.
pub const MODES: [&str; 4] = ["replace", "add", "remove", "keep"];

/// `list(s)`: a text of words between commas, each trimmed, the empty ones left out.
fn list(v: Option<&Value>) -> Vec<String> {
    let text = match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => crate::js::to_js_string(x),
    };
    text.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()
}

/// `fits(w, v)`: does text v fit the words of w between its `*`s, in order? Counted by hand, not with a regular expression.
fn fits(w: &str, v: &str) -> bool {
    let mut bits: Vec<&str> = w.split('*').collect();
    let last = bits.pop().unwrap_or("");
    let Some(first) = bits.first().copied() else { return v == last };
    if !v.starts_with(first) {
        return false;
    }
    let mut at = first.len();
    for b in bits.iter().skip(1) {
        let Some(i) = v.get(at..).and_then(|r| r.find(b)) else { return false };
        at = at.saturating_add(i).saturating_add(b.len());
    }
    v.len().saturating_sub(last.len()) >= at && v.len() >= last.len() && v.ends_with(last)
}

/// `some(words, exact)`: the test of a text against any of the words (case does not count unless `exact`).
fn some(words: &[String], exact: bool) -> impl Fn(&str) -> bool + use<> {
    let f = move |x: &str| if exact { x.to_string() } else { x.to_lowercase() };
    let w: Vec<String> = words.iter().map(|x| f(x)).collect();
    move |v: &str| {
        let v = f(v);
        w.iter().any(|x| fits(x, &v))
    }
}

/// What `filterMembers` is given besides the state and the criteria.
#[derive(Default)]
pub struct FilterOpts<'a> {
    pub built: Option<&'a Built>,
    pub marks: Option<&'a Marks>,
    /// the phase numbers not shown
    pub hidden: Vec<f64>,
    /// the member ids to look in (the selection); None = the whole model
    pub within: Option<&'a HashSet<String>>,
}

fn phase_of(m: &Value) -> f64 {
    let p = num(m.get("phase"));
    if p == 0.0 || p.is_nan() { 1.0 } else { p }
}
fn id_of(m: &Value) -> &str {
    m.get("id").and_then(Value::as_str).unwrap_or("")
}

/// `filterMembers(state, crit, { built, marks, hidden, within })`: the members that fit the criteria, or None when none is given.
/// crit: `{ match: 'all' | 'any', types, profile, material, mark, phases, min, max (mm), locked, connected }`.
pub fn filter_members(state: &Value, crit: &Value, o: &FilterOpts<'_>) -> Option<Vec<Value>> {
    let members: Vec<&Value> = state.get("members").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default();
    let conns: Vec<&Value> = state.get("connections").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default();
    type Test<'a> = Box<dyn Fn(&Value) -> bool + 'a>;
    let mut tests: Vec<Test<'_>> = Vec::new();
    let has = |v: Option<&Value>| {
        !matches!(v, None | Some(Value::Null) | Some(Value::String(_))) || matches!(v, Some(Value::String(s)) if !s.is_empty())
    };
    let types: Vec<String> = crit
        .get("types")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    if !types.is_empty() {
        tests.push(Box::new(move |m| m.get("type").and_then(Value::as_str).is_some_and(|t| types.iter().any(|x| x == t))));
    }
    for k in ["profile", "material"] {
        let w = list(crit.get(k));
        if !w.is_empty() {
            let is = some(&w, false);
            tests.push(Box::new(move |m| {
                let text = match m.get(k) {
                    Some(v) if crate::js::truthy(Some(v)) => crate::js::to_js_string(v),
                    _ => String::new(),
                };
                is(text.trim())
            }));
        }
    }
    let w = list(crit.get("mark"));
    if !w.is_empty() {
        let marks = o.marks;
        let of = move |m: &Value| -> Vec<String> {
            let id = id_of(m);
            let Some(mk) = marks else { return Vec::new() };
            [mk.part_mark(id), mk.asm_of(id).and_then(|a| mk.asm_mark(a))]
                .into_iter()
                .flatten()
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        };
        let every: Vec<String> = members.iter().flat_map(|m| of(m)).collect();
        let is: Vec<Box<dyn Fn(&str) -> bool>> = w
            .iter()
            .map(|x| {
                let exact = some(std::slice::from_ref(x), true);
                if every.iter().any(|k| exact(k)) {
                    Box::new(exact) as Box<dyn Fn(&str) -> bool>
                } else {
                    Box::new(some(std::slice::from_ref(x), false))
                }
            })
            .collect();
        tests.push(Box::new(move |m| of(m).iter().any(|k| is.iter().any(|f| f(k)))));
    }
    let phases: Vec<f64> =
        crit.get("phases").and_then(Value::as_array).map(|a| a.iter().map(|x| num(Some(x))).collect()).unwrap_or_default();
    if !phases.is_empty() {
        let ph = phases.clone();
        tests.push(Box::new(move |m| ph.contains(&phase_of(m))));
    }
    if has(crit.get("min")) || has(crit.get("max")) {
        let lo = if has(crit.get("min")) { num(crit.get("min")) } else { 0.0 };
        let hi = if has(crit.get("max")) { num(crit.get("max")) } else { f64::INFINITY };
        let built = o.built;
        tests.push(Box::new(move |m| {
            let cut = match built.and_then(|b| b.get(id_of(m))) {
                Some(p) => p.shaped.curve.as_ref().map_or(p.length, |c| c.dev),
                None => {
                    let pt = |k: &str, i: usize| m.get(k).and_then(|a| a.get(i)).map_or(f64::NAN, |x| num(Some(x)));
                    (0..3).map(|i| pt("end", i) - pt("start", i)).map(|d| d * d).sum::<f64>().sqrt()
                }
            };
            cut >= lo - 0.05 && cut <= hi + 0.05
        }));
    }
    if let Some(want) = crit.get("locked").and_then(Value::as_bool) {
        let ids: HashSet<String> = crate::lock::locked_ids(state).iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
        tests.push(Box::new(move |m| ids.contains(id_of(m)) == want));
    }
    if let Some(want) = crit.get("connected").and_then(Value::as_bool) {
        let ids: HashSet<String> = conns
            .iter()
            .flat_map(|c| crate::state::Conn::from_json(c).members_of().into_iter().flatten().map(str::to_string).collect::<Vec<_>>())
            .collect();
        tests.push(Box::new(move |m| ids.contains(id_of(m)) == want));
    }
    if tests.is_empty() {
        return None;
    }
    let asked = &phases;
    let any = crit.get("match").and_then(Value::as_str) == Some("any");
    let shown = |m: &Value| !o.hidden.contains(&phase_of(m)) || asked.contains(&phase_of(m));
    let hit = |m: &Value| if any { tests.iter().any(|f| f(m)) } else { tests.iter().all(|f| f(m)) };
    Some(members.into_iter().filter(|m| shown(m) && o.within.is_none_or(|w| w.contains(id_of(m))) && hit(m)).cloned().collect())
}

/// `combine(current, found, mode)`: the selection after a pick: `replace` the found, `add` them, `remove` them, or `keep` of the selection only what was
/// found. Anything that is not a member stays with `add` and `remove` and goes with the others.
pub fn combine(current: &[Value], found: &[Value], mode: &str) -> Vec<Value> {
    let key = |r: &Value| {
        format!(
            "{}:{}",
            crate::js::to_js_string(r.get("kind").unwrap_or(&Value::Null)),
            crate::js::to_js_string(r.get("id").unwrap_or(&Value::Null))
        )
    };
    let f: Vec<Value> = found.iter().map(|m| json!({ "kind": "member", "id": m.get("id").cloned().unwrap_or(Value::Null) })).collect();
    let keys: HashSet<String> = f.iter().map(key).collect();
    let have: HashSet<String> = current.iter().map(key).collect();
    match mode {
        "add" => current.iter().cloned().chain(f.iter().filter(|r| !have.contains(&key(r))).cloned()).collect(),
        "remove" => current.iter().filter(|r| !keys.contains(&key(r))).cloned().collect(),
        "keep" => current.iter().filter(|r| keys.contains(&key(r))).cloned().collect(),
        _ => f,
    }
}
