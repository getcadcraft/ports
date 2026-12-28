//! rulesets.js (0.17.0): named rule sets for drainage, as data. A rule set is what a design office or a regulation fixes
//! before a pipe is sized: the rainfall by duration and return period, the pipe materials with their roughness, the
//! limits. CivilCraft ships none of these numbers: every group of numbers in a rule set carries either `src` (the
//! citation) or `entered: true` (the person typed it in and stands behind it), and a group with neither is dropped when the
//! set is read.
//!
//! A rule set is the JSON `{ format: 'cadcraft-drainage-rules', version: 1, id, name, note, rainfall: [{ ret, tMin, tMax,
//! form: 'idf' | 'montana', a, b, c, src | entered }], materials: [{ key, name, n, src | entered }], limits: { minSlope,
//! minCover, minDrop, src | entered } }`. A rainfall row holds for `tMin <= t <= tMax`; idf is `i = a / (t + b)^c`, montana
//! `i = a t^-b` (stored as idf with b = 0 and c the exponent).

use serde_json::{Map, Value};

use crate::js::{self, fin, jnum, truthy};
use crate::landbook::str_;

pub const RS_FORMAT: &str = "cadcraft-drainage-rules";
pub const RS_VERSION: f64 = 1.0;
pub const RS_EXT: &str = ".ccrules.json";
pub const MAX_RULESETS: usize = 50;
pub const MAX_ROWS: usize = 200;
pub const MAX_MATS: usize = 40;

/// `proof(o)`: the proof a group carries: its citation, or the person's entry.
pub fn proof(o: Option<&Value>) -> Option<(&'static str, Value)> {
    let src = o.and_then(|x| x.get("src")).and_then(Value::as_str);
    if src.is_some() {
        let s = str_(o.and_then(|x| x.get("src")), 300);
        if !s.is_empty() {
            return Some(("src", Value::String(s)));
        }
    }
    if o.and_then(|x| x.get("entered")) == Some(&Value::Bool(true)) { Some(("entered", Value::Bool(true))) } else { None }
}
fn dropped(group: &str, at: usize, why: &str) -> Value {
    crate::jo! { "group" => group, "at" => at, "why" => why }
}

/// `cleanRuleset(o, units)`: `(rs, dropped)` where `rs` is None when nothing usable is left; `dropped` lists
/// `{ group, at, why }` (why is 'bad' or 'nosource').
pub fn clean_ruleset(o: &Value) -> (Option<Value>, Vec<Value>) {
    let mut dropped_l: Vec<Value> = Vec::new();
    if !o.is_object() {
        return (None, dropped_l);
    }
    let (mut rainfall, mut materials): (Vec<Value>, Vec<Value>) = (Vec::new(), Vec::new());
    for (i, r) in js::arr(o.get("rainfall")).iter().take(MAX_ROWS).enumerate() {
        let pr = proof(Some(r));
        let form = if r.get("form").and_then(Value::as_str) == Some("montana") { "montana" } else { "idf" };
        let g = |k: &str| fin(r.get(k));
        let ok = (|| {
            if !r.is_object() {
                return None;
            }
            let ret = g("ret").filter(|v| *v > 0.0 && *v <= 10000.0)?;
            let (t_min, t_max) = (g("tMin")?, g("tMax")?);
            if !(t_min >= 0.0 && t_max > t_min && t_max <= 100000.0) {
                return None;
            }
            let a = g("a").filter(|v| *v > 0.0 && *v < 1e7)?;
            let c = g("c").filter(|v| *v > 0.0 && *v < 10.0)?;
            let b = if form == "idf" { g("b").filter(|v| *v >= 0.0 && *v < 1000.0)? } else { 0.0 };
            Some((ret, t_min, t_max, a, b, c))
        })();
        let Some((ret, t_min, t_max, a, b, c)) = ok else {
            dropped_l.push(dropped("rainfall", i + 1, "bad"));
            continue;
        };
        let Some((pk, pv)) = pr else {
            dropped_l.push(dropped("rainfall", i + 1, "nosource"));
            continue;
        };
        let mut row = crate::jo! { "ret" => ret, "tMin" => t_min, "tMax" => t_max, "form" => form, "a" => a, "b" => if form == "montana" { 0.0 } else { b }, "c" => c };
        if let Some(m) = row.as_object_mut() {
            m.insert(pk.into(), pv);
        }
        rainfall.push(row);
    }
    for (i, m) in js::arr(o.get("materials")).iter().take(MAX_MATS).enumerate() {
        let pr = proof(Some(m));
        let key_ok = m.is_object() && js::test(crate::re!(r"^[a-z][a-z0-9_]{0,23}$"), &js::string_of(m.get("key")));
        let dup = materials.iter().any(|x: &Value| x.get("key") == m.get("key"));
        let n = fin(m.get("n")).filter(|n| *n > 0.0 && *n < 1.0);
        let (true, false, Some(n)) = (key_ok, dup, n) else {
            dropped_l.push(dropped("materials", i + 1, "bad"));
            continue;
        };
        let Some((pk, pv)) = pr else {
            dropped_l.push(dropped("materials", i + 1, "nosource"));
            continue;
        };
        let key = m.get("key").cloned().unwrap_or(Value::Null);
        let name = str_(m.get("name"), 60);
        let mut row = crate::jo! { "key" => key.clone(), "name" => if name.is_empty() { key } else { Value::String(name) }, "n" => n };
        if let Some(mm) = row.as_object_mut() {
            mm.insert(pk.into(), pv);
        }
        materials.push(row);
    }
    let mut limits: Option<Value> = None;
    if let Some(lim) = o.get("limits").filter(|l| l.is_object()) {
        let pr = proof(Some(lim));
        let mut l = Map::new();
        for k in ["minSlope", "minCover", "minDrop"] {
            if let Some(v) = fin(lim.get(k)).filter(|v| *v >= 0.0 && *v < if k == "minSlope" { 1.0 } else { 1000.0 }) {
                l.insert(k.into(), jnum(v));
            }
        }
        if !l.is_empty() {
            match pr {
                Some((pk, pv)) => {
                    l.insert(pk.into(), pv);
                    limits = Some(Value::Object(l));
                }
                None => dropped_l.push(dropped("limits", 1, "nosource")),
            }
        }
    }
    if rainfall.is_empty() && materials.is_empty() && limits.is_none() {
        return (None, dropped_l);
    }
    let name = str_(o.get("name"), 80);
    let mut rs = crate::jo! { "name" => if name.is_empty() { "Rule set".to_string() } else { name }, "note" => str_(o.get("note"), 500), "rainfall" => Value::Array(rainfall), "materials" => Value::Array(materials) };
    if let Some(m) = rs.as_object_mut() {
        if let Some(l) = limits {
            m.insert("limits".into(), l);
        }
        if let Some(id) = o.get("id").and_then(Value::as_str).filter(|id| js::test(crate::re!(r"^rs[0-9]{1,9}$"), id)) {
            m.insert("id".into(), id.into());
        }
    }
    (Some(rs), dropped_l)
}

/// `returnPeriods(rs)`: the distinct return periods in years, ascending.
pub fn return_periods(rs: &Value) -> Vec<f64> {
    let mut v: Vec<f64> = Vec::new();
    for r in js::arr(rs.get("rainfall")) {
        let x = js::numf(r.get("ret"));
        if !v.iter().any(|y| *y == x || (x.is_nan() && y.is_nan())) {
            v.push(x);
        }
    }
    js::sort_by(&mut v, |a, b| a - b);
    v
}
/// `materialN(rs, key)`: Manning's n of a material, or None.
pub fn material_n(rs: &Value, key: &str) -> Option<f64> {
    js::arr(rs.get("materials"))
        .iter()
        .find(|m| m.get("key").and_then(Value::as_str) == Some(key))
        .and_then(|m| m.get("n"))
        .and_then(Value::as_f64)
}

/// `rainfallFor(rs, ret, tc)`: `{ a, b, c, row, outside }`, the row of that return period whose range holds `tc`; none
/// holds it: the nearest range's row with `outside: true`; no row of that return period: None.
pub fn rainfall_for(rs: &Value, ret: f64, tc: f64) -> Option<Value> {
    let rows: Vec<&Value> = js::arr(rs.get("rainfall")).iter().filter(|r| js::numf(r.get("ret")) == ret).collect();
    if rows.is_empty() {
        return None;
    }
    let pick = |r: &Value, outside: bool| crate::jo! { "a" => r.get("a").cloned(), "b" => r.get("b").cloned(), "c" => r.get("c").cloned(), "row" => r.clone(), "outside" => outside };
    if let Some(hit) = rows.iter().find(|r| tc >= js::numf(r.get("tMin")) && tc <= js::numf(r.get("tMax"))) {
        return Some(pick(hit, false));
    }
    let mut best: Option<(&Value, f64)> = None;
    for r in &rows {
        let d = if tc < js::numf(r.get("tMin")) { js::numf(r.get("tMin")) - tc } else { tc - js::numf(r.get("tMax")) };
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((r, d));
        }
    }
    best.map(|(r, _)| pick(r, true))
}

/// `applyRuleset(hydro, rules, rs, ret)`: `(hydro, rules)`, the network's settings with the set in force (a copy; idf at
/// the shortest range of that return period, so the plain boxes show something true).
pub fn apply_ruleset(hydro: &Value, rules: &Value, rs: &Value, ret: Option<f64>) -> (Value, Value) {
    let mut t_min = f64::INFINITY;
    if let Some(r) = ret {
        for row in js::arr(rs.get("rainfall")).iter().filter(|x| js::numf(x.get("ret")) == r) {
            t_min = js::min(t_min, js::numf(row.get("tMin")));
        }
    }
    let tc = if t_min == 0.0 || t_min.is_nan() { 0.0 } else { t_min };
    let first = ret.and_then(|r| rainfall_for(rs, r, tc));
    let mut h = hydro.as_object().cloned().unwrap_or_default();
    h.insert("rs".into(), rs.clone());
    h.insert("rsId".into(), if truthy(rs.get("id")) { rs["id"].clone() } else { Value::Null });
    h.insert("ret".into(), ret.map_or(Value::Null, jnum));
    if let Some(f) = first {
        h.insert("idf".into(), crate::jo! { "a" => f["a"].clone(), "b" => f["b"].clone(), "c" => f["c"].clone() });
    }
    let new_rules = match rs.get("limits").and_then(Value::as_object) {
        Some(l) => {
            let mut r = rules.as_object().cloned().unwrap_or_default();
            for k in ["minSlope", "minCover", "minDrop"] {
                if let Some(v) = l.get(k) {
                    r.insert(k.into(), v.clone());
                }
            }
            Value::Object(r)
        }
        None => rules.clone(),
    };
    (Value::Object(h), new_rules)
}

/// `rulesetFile(list)`: the `.ccrules.json` file.
pub fn ruleset_file(list: &[Value]) -> Value {
    crate::jo! { "format" => RS_FORMAT, "version" => RS_VERSION, "rulesets" => Value::Array(list.to_vec()) }
}
/// `readRulesetFile(obj, units)`: `(rulesets, notes)`; a note reads `group:at:why`, or `format` for a file that is not one.
pub fn read_ruleset_file(obj: &Value) -> (Vec<Value>, Vec<String>) {
    let mut notes = Vec::new();
    let mut rulesets = Vec::new();
    if obj.get("format").and_then(Value::as_str) != Some(RS_FORMAT) || !obj.get("rulesets").is_some_and(Value::is_array) {
        return (rulesets, vec!["format".to_string()]);
    }
    for r in js::arr(obj.get("rulesets")).iter().take(MAX_RULESETS) {
        let (rs, dropped) = clean_ruleset(r);
        if let Some(rs) = rs {
            rulesets.push(rs);
        }
        for d in dropped {
            notes.push(format!("{}:{}:{}", js::string_of(d.get("group")), js::string_of(d.get("at")), js::string_of(d.get("why"))));
        }
    }
    (rulesets, notes)
}

/// `ruleFromNetwork(net, name)`: what the network uses now (its storm settings and limits), as a rule set the person entered.
pub fn rule_from_network(net: &Value, name: &str) -> Value {
    let h = net.get("hydro");
    let r = net.get("rules").filter(|v| truthy(Some(v)));
    let or0 = |k: &str| -> Value {
        let v = r.and_then(|r| r.get(k));
        if truthy(v) { v.cloned().unwrap_or(Value::Null) } else { jnum(0.0) }
    };
    let mut rainfall = Vec::new();
    let mut materials = Vec::new();
    if let Some(idf) = h.and_then(|h| h.get("idf")).filter(|v| truthy(Some(v))) {
        rainfall.push(crate::jo! { "ret" => 10, "tMin" => 0, "tMax" => 1440, "form" => "idf", "a" => idf.get("a").cloned(), "b" => idf.get("b").cloned(), "c" => idf.get("c").cloned(), "entered" => true });
    }
    if truthy(h.and_then(|h| h.get("n"))) {
        materials.push(crate::jo! { "key" => "pipe", "name" => "Pipe", "n" => h.and_then(|h| h.get("n")).cloned(), "entered" => true });
    }
    crate::jo! { "name" => name, "note" => "", "rainfall" => Value::Array(rainfall), "materials" => Value::Array(materials),
    "limits" => crate::jo! { "minSlope" => or0("minSlope"), "minCover" => or0("minCover"), "minDrop" => or0("minDrop"), "entered" => true } }
}
