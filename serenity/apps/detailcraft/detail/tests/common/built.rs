//! Shared by the 0.17 build tests: a built model as the JS oracle scripts dump it (`dump()` in their `o_*.mjs`), and a deep comparison that gives the floats
//! 1e-9 and reads "@nan" as NaN. Texts the JS made with its i18n stub come as `key` or `key#[[name, value], ...]`: [`render`] says them in the Rust catalogs,
//! so a key the Rust catalog lacks (the lead adds those) comes out as the key, as it does in the app.
#![allow(dead_code)]

use cc_detail::build::Built;
use cc_detail::i18n::{F, t};
use serde_json::{Map, Value, json};

pub fn nj(x: f64) -> Value {
    if x.is_finite() {
        json!(x)
    } else if x.is_nan() {
        json!("@nan")
    } else if x > 0.0 {
        json!("@inf")
    } else {
        json!("@-inf")
    }
}
pub fn pj(a: [f64; 3]) -> Value {
    json!([nj(a[0]), nj(a[1]), nj(a[2])])
}
/// A text the JS stub made, said in the Rust catalog.
pub fn render(s: &str) -> String {
    match s.split_once('#') {
        Some((k, f)) if !k.contains(' ') => {
            let fills: Vec<(String, String)> = serde_json::from_str::<Vec<(String, String)>>(f).unwrap_or_default();
            // a fill that is made of other texts (a part's role and name) is made of keys too
            let said: Vec<(String, String)> = fills
                .iter()
                .map(|(a, b)| {
                    let w: Vec<String> = b
                        .split(' ')
                        .map(|x| {
                            let key = x.starts_with(|c: char| c.is_ascii_lowercase())
                                && x.contains('.')
                                && !x.ends_with(':')
                                && x.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || ".-_".contains(c));
                            if key { t(x, &[]) } else { x.to_string() }
                        })
                        .collect();
                    (a.clone(), w.join(" "))
                })
                .collect();
            let v: Vec<(&str, F)> = said.iter().map(|(a, b)| (a.as_str(), F::S(b.clone()))).collect();
            t(k, &v)
        }
        _ => t(s, &[]),
    }
}
fn texts(v: &Value) -> Value {
    match v {
        Value::String(s) => json!(render(s)),
        o => o.clone(),
    }
}
/// The expected side: every text the JS made, rendered.
pub fn want(c: &Value) -> Value {
    let mut o = Map::new();
    let parts: Vec<Value> = c["parts"].as_array().cloned().unwrap_or_default();
    o.insert("parts".into(), Value::Array(parts));
    o.insert("bolts".into(), c["bolts"].clone());
    let welds: Vec<Value> = c["welds"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|mut w| {
            w["where"] = texts(&w["where"]);
            w
        })
        .collect();
    o.insert("welds".into(), Value::Array(welds));
    let probs: Vec<Value> = c["problems"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|p| json!([p[0].clone(), texts(&p[1]), p[2].clone()]))
        .collect();
    o.insert("problems".into(), Value::Array(probs));
    Value::Object(o)
}
fn slot_j(s: Option<cc_detail::slot::Slot>) -> Value {
    s.map_or(Value::Null, |s| json!({ "run": nj(s.run), "a": nj(s.a) }))
}
/// The built model as the oracle dumps it.
pub fn got(b: &Built) -> Value {
    let parts: Vec<Value> = b
        .parts
        .iter()
        .map(|p| {
            let holes: Vec<Value> = p
                .holes
                .iter()
                .map(|h| json!({ "face": h.face.as_str(), "x": nj(h.x), "y": nj(h.y), "d": nj(h.d), "conn": h.conn.as_deref(), "slot": slot_j(h.slot) }))
                .collect();
            let cuts: Vec<Value> = p
                .cuts
                .iter()
                .map(|c| json!({ "kind": c.kind, "end": c.end, "side": c.side, "length": nj(c.length), "depth": nj(c.depth) }))
                .collect();
            let end_cuts = p.end_cuts.as_ref().map_or(Value::Null, |e| {
                let f = |x: &Option<cc_detail::build::Face>| x.as_ref().map_or(Value::Null, |q| json!([nj(q.x0), nj(q.ku), nj(q.kv)]));
                json!([f(&e.start), f(&e.end)])
            });
            let bev = p.shaped.end_bevels.as_ref().map_or(Value::Null, |e| {
                json!({ "start": e[0].clone().unwrap_or(Value::Null), "end": e[1].clone().unwrap_or(Value::Null) })
            });
            json!({
                "id": p.id, "type": p.kind.as_str(), "profileName": p.profile_name, "start": pj(p.start), "end": pj(p.end), "rotation": nj(p.rotation),
                "length": nj(p.length), "holes": holes, "cuts": cuts, "outline": p.outline.clone().unwrap_or(Value::Null),
                "preps": if p.shaped.preps.is_empty() { Value::Null } else { Value::Array(p.shaped.preps.clone()) }, "endBevels": bev,
                "setback": { "start": nj(p.setback[0]), "end": nj(p.setback[1]) }, "endCuts": end_cuts, "attachTo": p.attach_to,
                "conn": p.conn, "member": p.member, "ifc": p.ifc,
            })
        })
        .collect();
    let bolts: Vec<Value> = b
        .bolts
        .iter()
        .map(|x| {
            json!({ "conn": x.conn, "d": nj(x.d), "length": nj(x.length), "grip": nj(x.grip), "grade": x.grade, "head": pj(x.head), "axis": pj(x.axis),
                "kind": x.kind, "shop": x.shop, "phase": nj(x.phase) })
        })
        .collect();
    let welds: Vec<Value> = b
        .welds
        .iter()
        .map(|w| {
            let open = match (w.x.open_dir, w.open) {
                (Some(d), _) => pj(d),
                (None, true) => json!(true),
                _ => Value::Null,
            };
            json!({ "conn": w.conn, "kind": w.kind, "size": nj(w.size), "between": w.between, "length": nj(w.length), "where": w.r#where,
                "allRound": w.all_round, "open": open, "zone": w.x.zone.map(nj), "both": w.both, "moment": w.x.moment, "pending": w.pending, "site": w.x.site,
                "toe": w.x.toe.map(pj), "edge": w.x.edge.map(nj), "face": w.x.face.map(nj),
                "slot": w.x.slot.map(|(a, l)| json!({ "t": nj(a), "lap": nj(l) })), "groove": w.groove })
        })
        .collect();
    let probs: Vec<Value> = b.problems.iter().map(|p| json!([p.r#ref, p.text, p.hard == Some(true)])).collect();
    json!({ "parts": parts, "bolts": bolts, "welds": welds, "problems": probs })
}
fn num_of(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) if s == "@nan" => Some(f64::NAN),
        Value::String(s) if s == "@inf" => Some(f64::INFINITY),
        Value::String(s) if s == "@-inf" => Some(f64::NEG_INFINITY),
        _ => None,
    }
}
/// Deep comparison: numbers to 1e-9 (relative), `null` and a missing key the same, the rest equal. Err: where it differs.
pub fn same(a: &Value, b: &Value, path: &str) -> Result<(), String> {
    if let (Some(x), Some(y)) = (num_of(a), num_of(b)) {
        return if (x.is_nan() && y.is_nan()) || x == y || (x - y).abs() <= 1e-9 * (1.0 + y.abs()) {
            Ok(())
        } else {
            Err(format!("{path}: {x} vs {y}"))
        };
    }
    match (a, b) {
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                return Err(format!("{path}: {} items vs {}", x.len(), y.len()));
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"))?;
            }
            Ok(())
        }
        (Value::Object(x), Value::Object(y)) => {
            let keys: std::collections::BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            for k in keys {
                same(x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), &format!("{path}.{k}"))?;
            }
            Ok(())
        }
        _ => {
            if a == b {
                Ok(())
            } else {
                Err(format!("{path}: {a} vs {b}"))
            }
        }
    }
}
