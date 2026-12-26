//! ids-mc.js — ModelCraft's ids from session tags (0.11 DC.27; `history_ids` has the scheme). ModelCraft has a counter for
//! the model (`next_id`: definitions d<n>, guides, dimensions, lights, sections) and one in each definition (`next`: its
//! vertices, edges, faces, placements, curves). When a file opens, each counter draws its own random tag, not one the numbers
//! it hands out already use.

use serde_json::Value;

use crate::def::Def;
use crate::history_ids::{FILE_IDS, IdBlocks, OLD_LIMIT_9, drop_blocks, id_number, max_of, narrow_ids, open_block, saved_counter};
use crate::js;
use crate::model::Model;

/// `innerIds(d)`: the numbers a definition's own counter has handed out.
pub fn inner_ids(d: &Def) -> Vec<f64> {
    let mut v: Vec<f64> = d.verts.keys().collect();
    v.extend(d.edges.keys());
    v.extend(d.faces.keys());
    v.extend(d.insts.keys());
    v.extend(d.splines.keys().map(|k| id_number(k)));
    v
}

/// `modelIds(m)`: the numbers the model's counter has handed out.
pub fn model_ids(m: &Model) -> Vec<f64> {
    let mut v: Vec<f64> = m.defs.keys().map(|k| id_number(k)).collect();
    v.extend(m.guides.keys());
    v.extend(m.dims.keys());
    v.extend(m.lights.keys());
    v.extend(m.sections.keys());
    v
}

/// `takeIdBlock(model)`, after the model is loaded: every counter moves to its tag (not an undo step). `holder` keeps the
/// blocks (the JS keeps them by model object). → the model's counter.
pub fn take_id_block(model: &mut Model, holder: &mut IdBlocks, rand: &mut dyn FnMut() -> f64) -> Result<f64, String> {
    drop_blocks(holder);
    let used = model_ids(model);
    let c = if js::truthy(model.next_id) { model.next_id } else { 1.0 };
    model.next_id = open_block(Some(holder), "", c, &used, false, rand)?;
    let mut err = None;
    let ids: Vec<String> = model.defs.keys().cloned().collect();
    for id in ids {
        let Some(d) = model.defs.get_mut(&id) else { continue };
        if d.mesh.is_some() {
            continue; // a mesh definition's numbers are its mesh's own
        }
        let used = inner_ids(d);
        let c = if js::truthy(d.next) { d.next } else { 1.0 };
        match open_block(Some(holder), &d.id.clone(), c, &used, false, rand) {
            Ok(n) => d.next = n,
            Err(e) => {
                err = Some(e);
                break;
            }
        }
    }
    match err {
        Some(e) => Err(e),
        None => Ok(model.next_id),
    }
}

/// `fileIds(model, j)`: on the file's JSON, formatVersion, and each counter this session did not use written as the file had it.
pub fn file_ids(holder: &IdBlocks, j: &mut Value) {
    let Some(o) = j.as_object_mut() else { return };
    o.insert("formatVersion".into(), Value::from(FILE_IDS));
    let int = |v: Option<&Value>| v.and_then(Value::as_f64).filter(|x| x.fract() == 0.0);
    if let Some(n) = int(o.get("nextId")) {
        o.insert("nextId".into(), Value::from(saved_counter(Some(holder), "", n)));
    }
    if let Some(defs) = o.get_mut("defs").and_then(Value::as_array_mut) {
        for d in defs {
            let id = d.get("id").and_then(Value::as_str).unwrap_or("").to_string();
            if let Some(n) = int(d.get("next")) {
                if let Some(m) = d.as_object_mut() {
                    m.insert("next".into(), Value::from(saved_counter(Some(holder), &id, n)));
                }
            }
        }
    }
}

fn safe_int(x: f64) -> bool {
    x.fract() == 0.0 && x.abs() <= 9_007_199_254_740_991.0
}

/// `fileNumbers(j)`: every id number of a .modelcraft file's JSON, with the inner ids of each definition: (model-level
/// numbers, [(def id, inner numbers)]).
pub fn file_numbers(j: &Value) -> (Vec<f64>, Vec<(String, Vec<f64>)>) {
    let (mut top, mut inner) = (Vec::new(), Vec::<(String, Vec<f64>)>::new());
    let empty = Vec::new();
    for d in j.get("defs").and_then(Value::as_array).unwrap_or(&empty) {
        let Some(id) = d.get("id").and_then(Value::as_str) else { continue };
        if id != "root" {
            top.push(id_number(id));
        }
        let mut own: Vec<f64> = Vec::new();
        let arr = |k: &str| d.get(k).and_then(Value::as_array).unwrap_or(&empty).clone();
        for v in arr("verts") {
            if let Some(a) = v.as_array() {
                own.push(a.first().and_then(Value::as_f64).unwrap_or(f64::NAN));
            }
        }
        for e in arr("edges") {
            if let Some(a) = e.as_array() {
                own.push(a.first().and_then(Value::as_f64).unwrap_or(f64::NAN));
            }
        }
        for f in arr("faces") {
            if crate::json::truthy(Some(&f)) {
                own.push(f.get("id").and_then(Value::as_f64).unwrap_or(f64::NAN));
            }
        }
        for i in arr("insts") {
            if crate::json::truthy(Some(&i)) {
                own.push(i.get("id").and_then(Value::as_f64).unwrap_or(f64::NAN));
            }
        }
        for s in arr("splines") {
            if crate::json::truthy(Some(&s)) {
                own.push(id_number(s.get("id").and_then(Value::as_str).unwrap_or("")));
            }
        }
        own.retain(|x| x.is_finite() && safe_int(*x));
        match inner.iter_mut().find(|(k, _)| k == id) {
            Some(slot) => slot.1 = own,
            None => inner.push((id.to_string(), own)),
        }
    }
    for k in ["guides", "dims", "lights", "sections"] {
        for g in j.get(k).and_then(Value::as_array).unwrap_or(&empty) {
            if let Some(x) = g.get("id").and_then(Value::as_f64).filter(|x| safe_int(*x)) {
                top.push(x);
            }
        }
    }
    (top, inner)
}

/// `olderCopy(j)`: Save for an older version: a copy of that JSON with every id above 999,999,999 numbered again (0.10 and
/// older read 9-digit ids), every reference rewritten, the counters after the highest ids, no formatVersion.
pub fn older_copy(j: &Value) -> Result<Value, String> {
    let (top, inner) = file_numbers(j);
    let mut ids = top;
    for (_, v) in &inner {
        ids.extend(v);
    }
    let mut obj = narrow_ids(j, Some(&ids), OLD_LIMIT_9, true)?.obj;
    if let Some(o) = obj.as_object_mut() {
        o.remove("formatVersion");
        if o.remove("filaments").is_some() {
            let mesh = o
                .get("defs")
                .and_then(Value::as_array)
                .is_some_and(|d| d.iter().any(|x| crate::json::truthy(Some(x)) && crate::json::truthy(x.get("mesh"))));
            o.insert("version".into(), Value::from(if mesh { 2 } else { 1 }));
        }
    }
    let (top2, inner2) = file_numbers(&obj);
    let was_next = j.get("nextId").and_then(Value::as_f64).filter(|x| x.fract() == 0.0 && *x <= OLD_LIMIT_9);
    let next_id = was_next.unwrap_or(1.0).max(max_of(&top2) + 1.0);
    if let Some(o) = obj.as_object_mut() {
        o.insert("nextId".into(), Value::from(next_id));
    }
    let orig = j.get("defs").and_then(Value::as_array).cloned().unwrap_or_default();
    if let Some(defs) = obj.get_mut("defs").and_then(Value::as_array_mut) {
        for (i, d) in defs.iter_mut().enumerate() {
            let Some(cur) = d.get("next").and_then(Value::as_f64).filter(|x| x.fract() == 0.0) else { continue };
            let _ = cur;
            let was = orig.get(i).and_then(|x| x.get("next")).and_then(Value::as_f64).filter(|x| x.fract() == 0.0 && *x <= OLD_LIMIT_9);
            let id = d.get("id").and_then(Value::as_str).unwrap_or("");
            let own = inner2.iter().find(|(k, _)| k == id).map(|(_, v)| max_of(v)).unwrap_or(0.0);
            let next = was.unwrap_or(1.0).max(own + 1.0);
            if let Some(m) = d.as_object_mut() {
                m.insert("next".into(), Value::from(next));
            }
        }
    }
    Ok(obj)
}
