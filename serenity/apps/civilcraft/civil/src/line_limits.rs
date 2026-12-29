//! line-limits.js (0.17.0, s-3311): places on a line that are kept by a rule, not by a stored station.
//!
//! ```text
//! place = "start" | "end"                                 the line's own ends
//!       | { sta }                                         a station of the line (an offset alignment: its own station)
//!       | { opp: [[curve return id, "start"|"end"], …], pick: "min"|"max", d? }
//!       | { x: line id, near?: { x, y }, d? }             where the line crosses another line
//! ```
//! `clean_place`, `clean_tie`, `clean_limits` and `clean_ruled` are the cleaners of the project file (untrusted); they take the value
//! as the JS does and give the cleaned record or `None`.

use crate::js::{self, string_of};
use crate::re;
use serde_json::{Map, Value, json};

/// `fin(v)` of line-limits.js: a finite number under 1e9 in size.
fn fin(v: Option<&Value>) -> Option<f64> {
    js::fin(v).filter(|x| x.abs() < 1e9)
}
/// `lineId(v)`: `/^[a-z]+\d{1,16}$/` on `String(v)`.
fn line_id(v: Option<&Value>) -> Option<String> {
    let s = match v {
        None => "undefined".to_string(),
        Some(x) => js::to_js_string(x),
    };
    js::test(re!(r"^[a-z]+\d{1,16}$"), &s).then_some(s)
}

/// `cleanPlace(o)`.
pub fn clean_place(o: Option<&Value>) -> Option<Value> {
    let o = o?;
    if let Some(s) = o.as_str() {
        return (s == "start" || s == "end").then(|| json!(s));
    }
    if !o.is_object() {
        return None;
    }
    if let Some(s) = fin(o.get("sta")) {
        return Some(json!({ "sta": js::jnum(s) }));
    }
    if let Some(Value::Array(list)) = o.get("opp") {
        let opp: Vec<Value> = list
            .iter()
            .take(8)
            .filter_map(|q| {
                let q = q.as_array()?;
                let id = string_of(q.first());
                let end = q.get(1).and_then(Value::as_str).filter(|e| *e == "start" || *e == "end")?;
                js::test(re!(r"^rt\d{1,16}$"), &id).then(|| json!([id, end]))
            })
            .collect();
        if opp.is_empty() {
            return None;
        }
        let mut m = Map::new();
        m.insert("opp".into(), Value::Array(opp));
        m.insert("pick".into(), json!(if o.get("pick").and_then(Value::as_str) == Some("max") { "max" } else { "min" }));
        if let Some(d) = fin(o.get("d")) {
            m.insert("d".into(), js::jnum(d));
        }
        return Some(Value::Object(m));
    }
    let x = line_id(o.get("x"))?;
    let mut m = Map::new();
    m.insert("x".into(), json!(x));
    if let Some(n) = o.get("near").filter(|n| js::truthy(Some(n)))
        && let (Some(nx), Some(ny)) = (fin(n.get("x")), fin(n.get("y")))
    {
        m.insert("near".into(), json!({ "x": js::jnum(nx), "y": js::jnum(ny) }));
    }
    if let Some(d) = fin(o.get("d")) {
        m.insert("d".into(), js::jnum(d));
    }
    Some(Value::Object(m))
}
/// `cleanTie(o)`: an offset alignment's table kept in step with a crossing: `{ x, near?, sta }`.
pub fn clean_tie(o: Option<&Value>) -> Option<Value> {
    let o = o.filter(|o| o.is_object())?;
    let probe = json!({ "x": o.get("x"), "near": o.get("near") });
    let p = clean_place(Some(&probe))?;
    let sta = fin(o.get("sta"))?;
    p.get("x")?;
    let mut m = p.as_object().cloned().unwrap_or_default();
    m.insert("sta".into(), js::jnum(sta));
    Some(Value::Object(m))
}
/// `cleanLimits({ from, to })`: the limits of a group's member or of an offset alignment (`lim`).
pub fn clean_limits(o: Option<&Value>) -> Option<Value> {
    let o = o.filter(|o| o.is_object())?;
    let (from, to) = (clean_place(o.get("from")), clean_place(o.get("to")));
    if from.is_none() && to.is_none() {
        return None;
    }
    let mut m = Map::new();
    if let Some(f) = from {
        m.insert("from".into(), f);
    }
    if let Some(t) = to {
        m.insert("to".into(), t);
    }
    Some(Value::Object(m))
}
/// `cleanRuled({ a, b })`: a feature line's ruled ends: `{ on: line id, at: place }`.
pub fn clean_ruled(o: Option<&Value>) -> Option<Value> {
    let o = o.filter(|o| o.is_object())?;
    let end = |e: Option<&Value>| -> Option<Value> {
        let e = e.filter(|e| e.is_object())?;
        let on = line_id(e.get("on"))?;
        let at = clean_place(e.get("at"))?;
        Some(json!({ "on": on, "at": at }))
    };
    let (a, b) = (end(o.get("a")), end(o.get("b")));
    if a.is_none() && b.is_none() {
        return None;
    }
    let mut m = Map::new();
    if let Some(a) = a {
        m.insert("a".into(), a);
    }
    if let Some(b) = b {
        m.insert("b".into(), b);
    }
    Some(Value::Object(m))
}
