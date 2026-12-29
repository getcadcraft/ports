//! rc/schedule.js — bar marks and the bending schedule over a whole structure (cc-rc, 0.9 RC.1). No DOM.
//!
//! `rcSchedule(items, { bars, roleLabel })` → `{ rows, byElement, fittings }`: identical bars (size, shape, schedule dimensions and
//! cut length to the millimetre) of the same kind of element share one mark, numbered per size in the order the model
//! lists them: `<size><K><n>` with K = B beam, C column, S slab, W wall (loose bars keep their file mark or X).

use crate::js::{num_to_string, round, string_of, to_js_string, truthy};
use serde_json::{Map, Value, json};

/// The bar fields the schedule reads.
#[derive(Clone, Debug)]
pub struct ScheduleBar {
    pub mark_pre: String,
    pub mass: f64,
}

/// `KIND_LETTER` (0.17: `placed` is P, the bars set by hand).
pub fn kind_letter(kind: &str) -> &'static str {
    match kind {
        "beam" => "B",
        "column" => "C",
        "slab" => "S",
        "wall" => "W",
        "placed" => "P",
        _ => "X",
    }
}

/// An array element as `Array.prototype.join` writes it: null and absent are empty.
fn joined(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => to_js_string(x),
    }
}

/// `rcSchedule(items, { barOf, roleLabel })`: the marks and rows of the bending schedule, and (MW.1656) one fittings row per kind,
/// bar size and typed sizes.
pub fn rc_schedule(items: &Value, bar_of: &dyn Fn(&str) -> Option<ScheduleBar>, role_label: &dyn Fn(&Value, &Value) -> String) -> Value {
    struct Row {
        mark: String,
        bar: String,
        shape: String,
        dims: Value,
        extra: Map<String, Value>,
        count: f64,
        length: f64,
        mass: f64,
        roles: Vec<String>,
        elements: Vec<Value>,
    }
    let mut by_key: Vec<(String, usize)> = Vec::new();
    let mut rows: Vec<Row> = Vec::new();
    let mut by_element: Vec<(String, Value)> = Vec::new();
    let mut counters: Vec<(String, f64)> = Vec::new();
    let mut taken: Vec<String> = Vec::new();
    let mut part_marks: Vec<(String, String)> = Vec::new();
    // MW.1656: end fittings, one row per kind, bar size and typed sizes
    let mut fit_keys: Vec<(String, Map<String, Value>)> = Vec::new();
    for item in items.as_array().into_iter().flatten() {
        let el = item.get("el").cloned().unwrap_or(json!({}));
        let el_id = el.get("id").cloned().unwrap_or(Value::Null);
        let el_id_s = string_of(Some(&el_id));
        let kind = el.get("kind").and_then(Value::as_str).unwrap_or("");
        let kletter = kind_letter(kind);
        let mut list: Vec<Value> = Vec::new();
        for g in item.get("groups").and_then(Value::as_array).into_iter().flatten() {
            let bar_name = g.get("bar").and_then(Value::as_str).unwrap_or("").to_string();
            let Some(b) = bar_of(&bar_name) else { continue };
            let dims = g.get("dims").cloned().unwrap_or(json!({}));
            let mut dkeys: Vec<String> = dims.as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
            dkeys.sort();
            let dim_key = dkeys
                .iter()
                .map(|k| {
                    let v = dims.get(k).map(|x| crate::js::num(Some(x))).unwrap_or(f64::NAN);
                    format!("{}{}", k, num_to_string(round(v)))
                })
                .collect::<Vec<_>>()
                .join(",");
            let shape = g.get("shape").and_then(Value::as_str).unwrap_or("").to_string();
            let len = g.get("length").map(|v| crate::js::num(Some(v))).unwrap_or(f64::NAN);
            let file_mark = if (kind == "loose" || kind == "placed") && truthy(g.get("mark")) {
                to_js_string(g.get("mark").unwrap_or(&Value::Null))
            } else {
                String::new()
            };
            let has_form = truthy(g.get("form"));
            let has_part = truthy(g.get("part"));
            // MW.1645: a radius or a turn out of plane tells pieces apart; MW.1514: the pieces of a lapped bar
            let mut key_parts: Vec<String> = vec![
                if file_mark.is_empty() { kletter.to_string() } else { file_mark.clone() },
                bar_name.clone(),
                shape.clone(),
                dim_key,
                num_to_string(round(len)),
                if truthy(g.get("bends")) { to_js_string(g.get("bends").unwrap_or(&Value::Null)) } else { String::new() },
            ];
            if has_form {
                key_parts.push(joined(g.get("form")));
            }
            if has_part {
                key_parts.push(joined(g.get("partSig")));
                key_parts.push(joined(g.get("part")));
            }
            let key = key_parts.join("|");
            let row_idx = if let Some(&(_, i)) = by_key.iter().find(|(k, _)| *k == key) {
                i
            } else {
                let part_key = if has_part {
                    format!("{}|{}", if file_mark.is_empty() { kletter } else { &file_mark }, joined(g.get("partSig")))
                } else {
                    String::new()
                };
                let mut mark = if part_key.is_empty() {
                    String::new()
                } else {
                    part_marks.iter().find(|(k, _)| *k == part_key).map(|(_, m)| m.clone()).unwrap_or_default()
                };
                if mark.is_empty() && !file_mark.is_empty() && !taken.contains(&file_mark) {
                    mark = file_mark.clone();
                }
                if mark.is_empty() {
                    let pre = format!("{}{}", b.mark_pre, kletter);
                    let n0 = counters.iter().find(|(k, _)| *k == pre).map_or(0.0, |(_, v)| *v) + 1.0;
                    let mut n = n0;
                    while taken.contains(&format!("{}{}", pre, num_to_string(n))) {
                        n += 1.0;
                    }
                    if let Some(c) = counters.iter_mut().find(|(k, _)| *k == pre) {
                        c.1 = n;
                    } else {
                        counters.push((pre.clone(), n));
                    }
                    mark = format!("{}{}", pre, num_to_string(n));
                }
                taken.push(mark.clone());
                if !part_key.is_empty() {
                    if let Some(pm) = part_marks.iter_mut().find(|(k, _)| *k == part_key) {
                        pm.1 = mark.clone();
                    } else {
                        part_marks.push((part_key, mark.clone()));
                    }
                    mark.push_str(&joined(g.get("part")));
                }
                let mut extra = Map::new();
                if has_form {
                    for k in ["radii", "space"] {
                        if let Some(v) = g.get(k) {
                            extra.insert(k.into(), v.clone());
                        }
                    }
                    let curve = match g.get("draw").filter(|v| truthy(Some(v))) {
                        Some(d) => d.clone(),
                        None => {
                            let centre = g.get("centre");
                            let pts = centre
                                .and_then(|c| c.get("pts"))
                                .filter(|v| truthy(Some(v)))
                                .cloned()
                                .unwrap_or_else(|| g.get("polys").and_then(|p| p.get(0)).cloned().unwrap_or(Value::Null));
                            let rc = centre
                                .and_then(|c| c.get("rc"))
                                .filter(|v| !v.is_null())
                                .cloned()
                                .unwrap_or_else(|| g.get("rc").cloned().unwrap_or(Value::Null));
                            json!({ "pts": pts, "rc": rc })
                        }
                    };
                    extra.insert("curve".into(), curve);
                }
                if truthy(g.get("ends")) {
                    extra.insert("ends".into(), g.get("ends").cloned().unwrap_or(Value::Null));
                }
                if truthy(g.get("cranks")) {
                    extra.insert("cranks".into(), g.get("cranks").cloned().unwrap_or(Value::Null));
                }
                let idx = rows.len();
                rows.push(Row {
                    mark,
                    bar: bar_name.clone(),
                    shape,
                    dims,
                    extra,
                    count: 0.0,
                    length: len,
                    mass: b.mass,
                    roles: Vec::new(),
                    elements: Vec::new(),
                });
                by_key.push((key, idx));
                idx
            };
            let gcount = g.get("count").map(|v| crate::js::num(Some(v))).unwrap_or(0.0);
            if let Some(r) = rows.get_mut(row_idx) {
                r.count += gcount;
                let label = role_label(&el, g);
                if !r.roles.contains(&label) {
                    r.roles.push(label);
                }
                if !r.elements.contains(&el_id) {
                    r.elements.push(el_id.clone());
                }
                list.push(json!({ "group": g, "mark": r.mark }));
                for f in g.get("fits").and_then(Value::as_array).into_iter().flatten() {
                    let fk = [
                        joined(f.get("kind")),
                        bar_name.clone(),
                        joined(f.get("length")),
                        joined(f.get("dia")),
                        joined(f.get("side")),
                        joined(f.get("thick")),
                    ]
                    .join("|");
                    let at = match fit_keys.iter().position(|(k, _)| *k == fk) {
                        Some(i) => i,
                        None => {
                            let mut q = Map::new();
                            q.insert("kind".into(), f.get("kind").cloned().unwrap_or(Value::Null));
                            q.insert("bar".into(), json!(bar_name));
                            for k in ["length", "dia", "side", "thick"] {
                                q.insert(k.into(), f.get(k).cloned().unwrap_or(Value::Null));
                            }
                            q.insert("count".into(), json!(0));
                            q.insert("marks".into(), json!([]));
                            q.insert("elements".into(), json!([]));
                            fit_keys.push((fk, q));
                            fit_keys.len() - 1
                        }
                    };
                    if let Some((_, q)) = fit_keys.get_mut(at) {
                        let c = q.get("count").and_then(Value::as_f64).unwrap_or(0.0) + gcount;
                        q.insert("count".into(), json!(c));
                        if let Some(m) = q.get_mut("marks").and_then(Value::as_array_mut)
                            && !m.iter().any(|x| x.as_str() == Some(r.mark.as_str()))
                        {
                            m.push(json!(r.mark));
                        }
                        if let Some(e) = q.get_mut("elements").and_then(Value::as_array_mut)
                            && !e.contains(&el_id)
                        {
                            e.push(el_id.clone());
                        }
                    }
                }
            }
        }
        if let Some(pos) = by_element.iter().position(|(k, _)| *k == el_id_s) {
            if let Some(slot) = by_element.get_mut(pos) {
                slot.1 = Value::Array(list);
            }
        } else {
            by_element.push((el_id_s, Value::Array(list)));
        }
    }
    let mut out_rows: Vec<Value> = Vec::new();
    for r in rows {
        let total_length = r.length * r.count;
        let unit_weight = r.mass * r.length / 1000.0;
        let total_weight = unit_weight * r.count;
        let mut m = r.extra;
        m.insert("mark".into(), json!(r.mark));
        m.insert("bar".into(), json!(r.bar));
        m.insert("shape".into(), json!(r.shape));
        m.insert("dims".into(), r.dims);
        m.insert("count".into(), json!(r.count));
        m.insert("length".into(), json!(r.length));
        m.insert("mass".into(), json!(r.mass));
        m.insert("roles".into(), Value::Array(r.roles.into_iter().map(Value::from).collect()));
        m.insert("elements".into(), Value::Array(r.elements));
        m.insert("totalLength".into(), json!(total_length));
        m.insert("unitWeight".into(), json!(unit_weight));
        m.insert("totalWeight".into(), json!(total_weight));
        out_rows.push(Value::Object(m));
    }
    let mut be = Map::new();
    for (k, v) in by_element {
        be.insert(k, v);
    }
    json!({ "rows": out_rows, "byElement": Value::Object(be), "fittings": fit_keys.into_iter().map(|(_, q)| Value::Object(q)).collect::<Vec<_>>() })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn marks_and_rows() {
        let items = json!([
            { "el": { "id": "e1", "kind": "beam" }, "groups": [
                { "role": "Bottom", "bar": "#8", "shape": "S", "dims": { "A": 5000.4 }, "count": 2, "length": 5000 },
                { "role": "Bottom", "bar": "#8", "shape": "S", "dims": { "A": 5000.6 }, "count": 1, "length": 5000 }
            ] },
            { "el": { "id": "e2", "kind": "column" }, "groups": [
                { "role": "Tie", "bar": "#5", "shape": "T", "dims": { "B": 300, "A": 400, "C": 60 }, "count": 4, "length": 1400 }
            ] },
            { "el": { "id": "e3", "kind": "loose" }, "groups": [
                { "role": "Loose", "bar": "#5", "shape": "S", "dims": { "A": 1000 }, "count": 1, "length": 1000, "mark": "Z9" }
            ] }
        ]);
        let bar_of = |n: &str| -> Option<ScheduleBar> {
            match n {
                "#8" => Some(ScheduleBar { mark_pre: "8".into(), mass: 3.973 }),
                "#5" => Some(ScheduleBar { mark_pre: "5".into(), mass: 0.994 }),
                _ => None,
            }
        };
        let role_label = |_el: &Value, g: &Value| -> String { g.get("role").and_then(Value::as_str).unwrap_or("").to_string() };
        let r = rc_schedule(&items, &bar_of, &role_label);
        let rows = r["rows"].as_array().cloned().unwrap_or_default();
        // 5000.4 rounds to 5000 and 5000.6 to 5001, so the two bars do not share a mark; the 5000 rows differ
        assert_eq!(rows.len(), 4);
        let r8 = &rows[0];
        assert_eq!(r8["mark"], json!("8B1"));
        assert_eq!(r8["count"].as_f64(), Some(2.0));
        assert_eq!(r8["roles"], json!(["Bottom"]));
        assert_eq!(r8["elements"], json!(["e1"]));
        assert_eq!(r8["totalWeight"].as_f64().unwrap_or(0.0), (3.973_f64 * 5000.0 / 1000.0) * 2.0);
        assert_eq!(rows[1]["mark"], json!("8B2"));
        assert_eq!(rows[1]["count"].as_f64(), Some(1.0));
        let rt = &rows[2];
        assert_eq!(rt["mark"], json!("5C1"));
        assert_eq!(rt["dims"], json!({ "A": 400, "B": 300, "C": 60 }));
        assert_eq!(rows[3]["mark"], json!("Z9"));
        assert_eq!(r["byElement"]["e1"].as_array().map_or(0, Vec::len), 2);
    }
}
