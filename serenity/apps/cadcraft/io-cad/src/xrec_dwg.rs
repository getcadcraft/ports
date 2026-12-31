//! xrec.js (CadCraft 0.17.0): the data records another program keeps in an object's extension dictionary, read from and written to cc-dwg's model.
//! `xrecFromDwg(entity, objByH)` ([`xrec_from_dwg`]) and `linkXrec(pending, objects)` ([`link_xrec`]); the cleaning is `cc_cad_geom::xrec`.
//! The model is the dynamic value of `cc_io_dwg::value` (`Obj`, `V`), as in the JavaScript.

use std::collections::{HashMap, HashSet};

use cc_cad_geom::xrec::{MAX_RECORDS, clean_record, clean_xrec};
use cc_io_dwg::value::{Obj, V};
use serde_json::{Map, Value};

use crate::dyn_blocks::hex_key;
use crate::jsv;

/// `RESERVED`: `/^(acad|acdb|adsk|aec_|\*)/i`.
fn reserved(name: &str) -> bool {
    let low = name.to_lowercase();
    ["acad", "acdb", "adsk", "aec_", "*"].iter().any(|p| low.starts_with(p))
}

/// `xrecFromDwg(e, objByH)`: the records of one object of cc-dwg's model (`by_h` = its objects by handle text) and how many of the dictionary's
/// entries were left out. The records are `None` when there are none: `{ records: xrec | null, skipped: n }`.
pub fn xrec_from_dwg(e: &Obj, by_h: &HashMap<String, &V>) -> (Option<Value>, usize) {
    let ext = e.get("extDict");
    let dict = if jsv::truthy(ext) { by_h.get(&jsv::to_str(ext)).copied() } else { None };
    let Some(V::Obj(dict)) = dict else { return (None, 0) };
    let Some(V::Obj(entries)) = dict.get("entries") else { return (None, 0) };
    let mut records: Vec<Value> = Vec::new();
    let mut skipped = 0usize;
    for name in jsv::keys_js(entries) {
        if reserved(name) {
            continue;
        }
        let Some(o) = by_h.get(&jsv::to_str(entries.get(name))).copied() else { continue };
        let ok = matches!(o, V::Obj(o) if jsv::s(o.get("type")) == Some("XRECORD")
            && !["partial", "incompleteData", "damaged", "undecoded"].iter().any(|k| o.truthy(k)))
            && records.len() < MAX_RECORDS;
        let rec = match o {
            V::Obj(o) if ok => {
                let data = if o.truthy("data") { o.get("data").map(jsv::to_json).unwrap_or(Value::Null) } else { Value::Array(Vec::new()) };
                let mut r = Map::new();
                r.insert("name".into(), Value::String(name.to_string()));
                r.insert("data".into(), data);
                if let Some(c) = o.get("cloning") {
                    r.insert("cloning".into(), jsv::to_json(c));
                }
                r.insert("hard".into(), Value::Bool(dict.truthy("hardOwner")));
                clean_record(&Value::Object(r))
            }
            _ => None,
        };
        match rec {
            Some(c) => records.push(c),
            None => skipped = skipped.saturating_add(1),
        }
    }
    (if records.is_empty() { None } else { Some(Value::Array(records)) }, skipped)
}

/// `linkXrec(pending, objects)`: `pending` = the entities of the drawing being saved with the records each carries. Each entity gets (or keeps,
/// with these added) an extension dictionary of its own that owns new XRECORD objects. Nothing given is changed but the entities (their handle
/// and extDict). → the objects to write.
pub fn link_xrec(pending: &mut [(&mut Obj, &Value)], objects: &[V]) -> Vec<V> {
    if pending.is_empty() {
        return objects.to_vec();
    }
    let mut out: Vec<V> = objects.to_vec();
    let mut at: HashMap<String, usize> = HashMap::new();
    for (i, o) in out.iter().enumerate() {
        let k = match o {
            V::Obj(o) => hex_key(o.get("handle")),
            _ => String::new(),
        };
        if !k.is_empty() {
            at.insert(k, i);
        }
    }
    let mut n = 0u64;
    let mut handle = || {
        n = n.saturating_add(1);
        format!("CE{n:06X}")
    };
    for (ent, xrec) in pending.iter_mut() {
        let Some(Value::Array(records)) = clean_xrec(xrec) else { continue };
        if !ent.truthy("handle") {
            ent.set("handle", handle());
        }
        let old = if ent.truthy("extDict") { at.get(&hex_key(ent.get("extDict"))).copied() } else { None };
        let di = match old {
            Some(i) => {
                let mut d = match out.get(i) {
                    Some(V::Obj(d)) => d.clone(),
                    _ => Obj::new(),
                };
                let entries = match d.get("entries") {
                    Some(V::Obj(e)) => e.clone(),
                    _ => Obj::new(),
                };
                d.set("entries", entries);
                d.remove("raw");
                if let Some(slot) = out.get_mut(i) {
                    *slot = V::Obj(d);
                }
                i
            }
            None => {
                let h = handle();
                ent.set("extDict", h.clone());
                let eh = ent.get("handle").cloned().unwrap_or(V::Null);
                let mut d = Obj::new();
                d.set("handle", h.clone());
                d.set("owner", eh.clone());
                d.set("reactors", V::Arr(vec![eh]));
                d.set("type", "DICTIONARY");
                d.set("entries", Obj::new());
                d.set("hardOwner", 1.0);
                d.set("cloning", 1.0);
                at.insert(hex_key(Some(&V::Str(h))), out.len());
                out.push(V::Obj(d));
                out.len().saturating_sub(1)
            }
        };
        let (dict_handle, mut have): (V, HashSet<String>) = match out.get(di) {
            Some(V::Obj(d)) => (
                d.get("handle").cloned().unwrap_or(V::Null),
                d.obj("entries").map(|e| e.keys().map(str::to_uppercase).collect()).unwrap_or_default(),
            ),
            _ => (V::Null, HashSet::new()),
        };
        for r in &records {
            let Some(name) = r.get("name").and_then(Value::as_str) else { continue };
            if have.contains(&name.to_uppercase()) {
                continue;
            }
            have.insert(name.to_uppercase());
            let h = handle();
            if let Some(V::Obj(d)) = out.get_mut(di)
                && let Some(entries) = d.obj_mut("entries")
            {
                entries.set(std::borrow::Cow::Owned(name.to_string()), h.clone());
            }
            let mut x = Obj::new();
            x.set("handle", h);
            x.set("owner", dict_handle.clone());
            x.set("reactors", V::Arr(vec![dict_handle.clone()]));
            x.set("type", "XRECORD");
            x.set("data", jsv::from_json(r.get("data").unwrap_or(&Value::Null)));
            x.set_opt("cloning", r.get("cloning").map(jsv::from_json));
            out.push(V::Obj(x));
        }
    }
    out
}
