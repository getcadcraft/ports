//! materials.js (CadCraft 0.17.0, MW.1670): the drawing's materials. The table is `doc.meta.materials = { list: [record] }` (changed only through
//! `set_meta`, so every step has an Undo); a record is `{ name, color: '#rrggbb', shine, tr, map: null | { pic, w, h, turn, ox, oy }, note, extra? }`.
//! An object names its material in `mat`: absent = by layer, 'ByBlock', 'Global' (none), or a name; a layer names its material in its `mat`.
//!
//! The functions that change the drawing run inside a change, as in the JavaScript (the caller's `Doc::change`). A 3D solid keeps its material as
//! user text [`SOLID_KEY`]; the model of 3D solids is not on [`Doc`], so what the JavaScript reads from `doc.model3d` comes in as an argument
//! (`solid_names`: the material name of each solid placement that has one) and [`assign_solid_text`] is the part of `assignSolids` that is
//! logic. Not here: the DXF side of materials (`materials-dxf.js`).
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use std::collections::HashSet;

use cc_cad::doc::{Block, MODEL, SpaceId};
use cc_cad::entity::Entity;
use cc_cad::{Doc, DocError, Obj, js};
use serde_json::{Map, Value, json};

pub const SOLID_KEY: &str = "cadcraft.material";
pub const MAX_MATERIALS: usize = 1000;
pub const DEFAULT_COLOR: &str = "#b4b0a8";
/// the file block
pub const MATERIALS_BLOCK: &str = "CADCRAFT_MATERIALS";

fn num(v: Option<&Value>, d: f64, lo: f64, hi: f64) -> f64 {
    match v.and_then(Value::as_f64).filter(|x| x.is_finite()) {
        Some(x) => x.max(lo).min(hi),
        None => d,
    }
}
fn low(s: &str) -> String {
    s.to_lowercase()
}
/// `reserved(n)`: `/^(bylayer|byblock|global)$/i` on the trimmed text.
pub fn reserved(n: &str) -> bool {
    matches!(low(js::trim(n)).as_str(), "bylayer" | "byblock" | "global")
}
/// `baseName(f)`: the last part of a path.
pub fn base_name(f: &str) -> String {
    f.rsplit(['\\', '/']).next().unwrap_or("").to_string()
}

/// `validName(n)`: a name a person may give: 1-255 characters, none of the characters a symbol name cannot hold, not a reserved word.
pub fn valid_name(n: &Value) -> bool {
    let Some(s) = n.as_str() else { return false };
    js::trim(s) == s
        && !s.is_empty()
        && s.encode_utf16().count() <= 255
        && !s.chars().any(|c| "<>/\\\":;?*|,=`".contains(c) || (c as u32) < 0x20)
        && !reserved(s)
}

/// `cleanMap(m)`.
pub fn clean_map(m: &Value) -> Option<Value> {
    let o = m.as_object()?;
    let pic = match o.get("pic") {
        Some(v) if js::truthy(Some(v)) => js::slice16(&js::to_js_string(v), 1024),
        _ => String::new(),
    };
    if pic.is_empty() {
        return None;
    }
    Some(json!({ "pic": pic, "w": num(o.get("w"), 1000.0, 1e-6, 1e12), "h": num(o.get("h"), 1000.0, 1e-6, 1e12),
        "turn": num(o.get("turn"), 0.0, -3600.0, 3600.0), "ox": num(o.get("ox"), 0.0, -1e12, 1e12), "oy": num(o.get("oy"), 0.0, -1e12, 1e12) }))
}

fn is_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s.bytes().skip(1).all(|b| b.is_ascii_hexdigit())
}

/// `cleanMaterial(m)`: a record from untrusted data, or None when it has no usable name.
pub fn clean_material(m: &Value) -> Option<Value> {
    let o = m.as_object()?;
    let name = match o.get("name") {
        None | Some(Value::Null) => String::new(),
        Some(v) => js::slice16(&js::to_js_string(v), 255),
    };
    if name.is_empty() || reserved(&name) {
        return None;
    }
    let color = match o.get("color").and_then(Value::as_str) {
        Some(c) if is_color(c) => c.to_lowercase(),
        _ => DEFAULT_COLOR.to_string(),
    };
    let note = match o.get("note") {
        Some(v) if js::truthy(Some(v)) => js::slice16(&js::to_js_string(v), 1000),
        _ => String::new(),
    };
    let mut out = Map::new();
    out.insert("name".into(), Value::String(name));
    out.insert("color".into(), Value::String(color));
    out.insert("shine".into(), json!(num(o.get("shine"), 0.2, 0.0, 1.0)));
    out.insert("tr".into(), json!(num(o.get("tr"), 0.0, 0.0, 1.0)));
    out.insert("map".into(), o.get("map").and_then(clean_map).unwrap_or(Value::Null));
    out.insert("note".into(), Value::String(note));
    if let Some(Value::Array(x)) = o.get("extra") {
        let keep: Vec<Value> = x
            .iter()
            .filter_map(|p| {
                let p = p.as_array()?;
                let code = p.first()?.as_f64().filter(|c| c.fract() == 0.0 && *c > 0.0 && *c < 1100.0)?;
                let val = match p.get(1)? {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => js::num_to_string(n.as_f64()?),
                    _ => return None,
                };
                Some(json!([code as i64, js::slice16(&val, 255)]))
            })
            .take(500)
            .collect();
        if !keep.is_empty() {
            out.insert("extra".into(), Value::Array(keep));
        }
    }
    Some(Value::Object(out))
}

/// `cleanList(list)`: at most [`MAX_MATERIALS`] records, a name once (without regard to case).
pub fn clean_list(list: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    if let Value::Array(a) = list {
        for m in a.iter().take(MAX_MATERIALS) {
            let Some(c) = clean_material(m) else { continue };
            let k = low(c["name"].as_str().unwrap_or(""));
            if seen.insert(k) {
                out.push(c);
            }
        }
    }
    out
}

/// `listOf(doc)`: the table's records.
pub fn list_of(doc: &Doc) -> Vec<Value> {
    doc.meta.get("materials").and_then(|m| m.get("list")).and_then(Value::as_array).cloned().unwrap_or_default()
}
fn name_of(r: &Value) -> &str {
    r.get("name").and_then(Value::as_str).unwrap_or("")
}
/// `materialsOf(doc)`: name -> record, in table order (the first of a name wins, as `new Map` keeps the last: names are unique in a cleaned list).
pub fn materials_of(doc: &Doc) -> Vec<(String, Value)> {
    list_of(doc).into_iter().map(|r| (name_of(&r).to_string(), r)).collect()
}
/// `findName(doc, name)`: the table's spelling of a name (without regard to case).
pub fn find_name(doc: &Doc, name: &str) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    let l = low(name);
    list_of(doc).iter().find(|r| low(name_of(r)) == l).map(|r| name_of(r).to_string())
}
/// `materialOf(doc, name)`.
pub fn material_of(doc: &Doc, name: &str) -> Option<Value> {
    let k = find_name(doc, name)?;
    list_of(doc).into_iter().rev().find(|r| name_of(r) == k)
}
/// `freeName(doc, stem, taken)`: the stem, or the stem and the first number from 2 that is free.
pub fn free_name(doc: &Doc, stem: &str, taken: Option<&dyn Fn(&str) -> bool>) -> String {
    let is_taken = |n: &str| match taken {
        Some(f) => f(n),
        None => find_name(doc, n).is_some(),
    };
    let s = js::slice16(if stem.is_empty() { "Material" } else { stem }, 240);
    if !is_taken(&s) {
        return s;
    }
    let mut n = 2u64;
    loop {
        let t = format!("{s} {n}");
        if !is_taken(&t) {
            return t;
        }
        n += 1;
    }
}

/// `effective(doc, e, blockMat)`: the material an object is drawn with (None = the default look). `block_mat` = the reference's, for ByBlock.
pub fn effective(doc: &Doc, e: Option<&Entity>, block_mat: Option<Value>) -> Option<Value> {
    let own = e.and_then(|e| e.get("mat")).filter(|v| !v.is_null());
    let by_layer = |doc: &Doc| -> Option<String> {
        e.and_then(|e| e.layer.as_deref())
            .and_then(|l| doc.layers.get(l))
            .and_then(|l| l.extra.get("mat"))
            .filter(|v| js::truthy(Some(v)))
            .map(js::to_js_string)
    };
    let name = match own {
        None => by_layer(doc),
        // a name that is not text names nothing
        Some(Value::String(s)) if s.eq_ignore_ascii_case("byblock") => return block_mat,
        Some(Value::String(s)) if s.eq_ignore_ascii_case("bylayer") => by_layer(doc),
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => None,
    };
    name.filter(|n| !n.is_empty()).and_then(|n| material_of(doc, &n))
}

/// `solidMaterialName(inst)`: a solid placement's own material, from its user text `[(key, value)]`.
pub fn solid_material_name(user_text: &[(String, String)]) -> Option<String> {
    user_text.iter().find(|(k, _)| k == SOLID_KEY).map(|(_, v)| v.clone())
}
/// `effectiveSolid(doc, inst)`: the material of a solid: its own, else its layer's (`tag`). A solid that says "bylayer" has the default look.
pub fn effective_solid(doc: &Doc, own: Option<&str>, tag: Option<&str>) -> Option<Value> {
    if let Some(own) = own {
        return if own.eq_ignore_ascii_case("bylayer") { None } else { material_of(doc, own) };
    }
    let l = tag.and_then(|t| doc.layers.get(t))?;
    let m = l.extra.get("mat").and_then(Value::as_str).filter(|m| !m.is_empty())?;
    material_of(doc, m)
}
/// The logic of `assignSolids`: a placement's user text without its material, and with `name` when given (None = by layer).
pub fn assign_solid_text(user_text: &[(String, String)], name: Option<&str>) -> Vec<(String, String)> {
    let mut list: Vec<(String, String)> = user_text.iter().filter(|(k, _)| k != SOLID_KEY).cloned().collect();
    if let Some(n) = name.filter(|n| !n.is_empty()) {
        list.push((SOLID_KEY.to_string(), n.to_string()));
    }
    list
}

// ---- the table ----

fn set_list(doc: &mut Doc, list: Vec<Value>) -> Result<(), DocError> {
    let mut m = Obj::new();
    m.insert("materials".into(), json!({ "list": list }));
    doc.set_meta(&m)
}

/// `addMaterial(doc, rec)`: add a record (inside a change) -> its name (made free when taken), None when it cannot be added.
pub fn add_material(doc: &mut Doc, rec: &Value) -> Result<Option<String>, DocError> {
    let want = match rec.get("name") {
        Some(v) if js::truthy(Some(v)) => js::to_js_string(v),
        _ => "Material".to_string(),
    };
    let name = free_name(doc, &want, None);
    let mut r = rec.as_object().cloned().unwrap_or_default();
    r.insert("name".into(), Value::String(name.clone()));
    let Some(c) = clean_material(&Value::Object(r)) else { return Ok(None) };
    let mut list = list_of(doc);
    if list.len() >= MAX_MATERIALS {
        return Ok(None);
    }
    list.push(c);
    set_list(doc, list)?;
    Ok(Some(name))
}

/// `editMaterial(doc, name, patch)`: change fields of one material (inside a change). Not the name: [`rename_material`].
pub fn edit_material(doc: &mut Doc, name: &str, patch: &Value) -> Result<bool, DocError> {
    let Some(k) = find_name(doc, name) else { return Ok(false) };
    let list: Vec<Value> = list_of(doc)
        .into_iter()
        .map(|r| {
            if name_of(&r) != k {
                return r;
            }
            let mut m = r.as_object().cloned().unwrap_or_default();
            if let Some(p) = patch.as_object() {
                for (a, b) in p {
                    m.insert(a.clone(), b.clone());
                }
            }
            m.insert("name".into(), Value::String(k.clone()));
            clean_material(&Value::Object(m)).unwrap_or(r)
        })
        .collect();
    set_list(doc, list)?;
    Ok(true)
}

/// `copyMaterial(doc, name)`: a copy under a free name -> its name.
pub fn copy_material(doc: &mut Doc, name: &str) -> Result<Option<String>, DocError> {
    match material_of(doc, name) {
        Some(r) => add_material(doc, &r),
        None => Ok(None),
    }
}

fn is_name(v: Option<&Value>, l: &str) -> bool {
    v.and_then(Value::as_str).is_some_and(|s| low(s) == l)
}
fn space_ids(doc: &Doc) -> Vec<SpaceId> {
    let mut v = vec![MODEL];
    v.extend(doc.layouts.iter().map(|l| l.space));
    v
}

/// `repoint(doc, from, to)`: point every reference to `from` (compared without case) at `to` (None = by layer). Inside a change. The solids of the
/// 3D model are the caller's (see [`assign_solid_text`]).
pub fn repoint(doc: &mut Doc, from: &str, to: Option<&str>) -> Result<(), DocError> {
    let l = low(from);
    let fix = |e: &Entity| {
        let mut c = e.clone();
        match to {
            Some(t) => {
                c.extra.insert("mat".into(), Value::String(t.to_string()));
            }
            None => {
                c.extra.remove("mat");
            }
        }
        c
    };
    for sp in space_ids(doc) {
        let hits: Vec<(u64, Entity)> =
            doc.space_entities(sp).filter(|e| is_name(e.get("mat"), &l)).filter_map(|e| e.id.map(|id| (id, fix(e)))).collect();
        for (id, e) in hits {
            doc.update_in(id, e, sp)?;
        }
    }
    let blocks: Vec<Block> = doc.blocks.values().filter(|b| b.entities.iter().any(|e| is_name(e.get("mat"), &l))).cloned().collect();
    for mut b in blocks {
        for e in b.entities.iter_mut() {
            if is_name(e.get("mat"), &l) {
                *e = fix(e);
            }
        }
        doc.define_block_owned(b)?;
    }
    if doc.layers.values().any(|x| is_name(x.extra.get("mat"), &l)) {
        let mut st = doc.layer_state();
        for x in &mut st.list {
            if is_name(x.extra.get("mat"), &l) {
                match to {
                    Some(t) => {
                        x.extra.insert("mat".into(), Value::String(t.to_string()));
                    }
                    None => {
                        x.extra.remove("mat");
                    }
                }
            }
        }
        doc.set_layer_state(&st)?;
    }
    Ok(())
}

/// `renameMaterial(doc, name, to)` (inside a change): false when the name is unknown, not valid or taken by another material.
pub fn rename_material(doc: &mut Doc, name: &str, to: &str) -> Result<bool, DocError> {
    let k = find_name(doc, name);
    let other = find_name(doc, to);
    let Some(k) = k else { return Ok(false) };
    if !valid_name(&Value::String(to.to_string())) || other.as_ref().is_some_and(|o| *o != k) {
        return Ok(false);
    }
    if k == to {
        return Ok(true);
    }
    let list: Vec<Value> = list_of(doc)
        .into_iter()
        .map(|mut r| {
            if name_of(&r) == k
                && let Some(o) = r.as_object_mut()
            {
                o.insert("name".into(), Value::String(to.to_string()));
            }
            r
        })
        .collect();
    set_list(doc, list)?;
    repoint(doc, &k, Some(to))?;
    Ok(true)
}

/// `removeMaterial(doc, name)` (inside a change): what used it goes back to by layer.
pub fn remove_material(doc: &mut Doc, name: &str) -> Result<bool, DocError> {
    let Some(k) = find_name(doc, name) else { return Ok(false) };
    let list: Vec<Value> = list_of(doc).into_iter().filter(|r| name_of(r) != k).collect();
    set_list(doc, list)?;
    repoint(doc, &k, None)?;
    Ok(true)
}

/// What uses a material: `{ ids, inBlocks, layers, solids }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsedBy {
    /// objects in model space and on sheets
    pub ids: Vec<u64>,
    pub in_blocks: usize,
    pub layers: Vec<String>,
    pub solids: usize,
}

/// `usedBy(doc, name)`; `solid_names` = the material name of each solid placement of the 3D model that has one.
pub fn used_by(doc: &Doc, name: &str, solid_names: &[String]) -> UsedBy {
    let l = low(name);
    let mut out = UsedBy::default();
    for sp in space_ids(doc) {
        out.ids.extend(doc.space_entities(sp).filter(|e| is_name(e.get("mat"), &l)).filter_map(|e| e.id));
    }
    for b in doc.blocks.values() {
        out.in_blocks += b.entities.iter().filter(|e| is_name(e.get("mat"), &l)).count();
    }
    out.layers = doc.layers.values().filter(|x| is_name(x.extra.get("mat"), &l)).map(|x| x.name.clone()).collect();
    out.solids = solid_names.iter().filter(|s| low(s) == l).count();
    out
}
/// `useCount(u)`.
pub fn use_count(u: &UsedBy) -> usize {
    u.ids.len() + u.in_blocks + u.layers.len() + u.solids
}
/// `unused(doc)`: the materials nothing uses.
pub fn unused(doc: &Doc, solid_names: &[String]) -> Vec<String> {
    list_of(doc).iter().filter(|r| use_count(&used_by(doc, name_of(r), solid_names)) == 0).map(|r| name_of(r).to_string()).collect()
}
/// `texturePictures(doc)`: the picture names the materials use.
pub fn texture_pictures(doc: &Doc) -> Vec<String> {
    list_of(doc).iter().filter_map(|r| r.get("map").and_then(|m| m.get("pic")).and_then(Value::as_str)).map(str::to_string).collect()
}

// ---- opening a file ----

/// `withUsedNames(doc, list)`: the list with a default record for every name a layer or object uses and the list does not hold.
pub fn with_used_names(doc: &Doc, list: Vec<Value>) -> Vec<Value> {
    let mut out = list;
    let mut seen: HashSet<String> = out.iter().map(|r| low(name_of(r))).collect();
    let mut need = |n: Option<&Value>, out: &mut Vec<Value>| {
        let Some(n) = n.and_then(Value::as_str).filter(|n| !n.is_empty()) else { return };
        if reserved(n) || seen.contains(&low(n)) || out.len() >= MAX_MATERIALS {
            return;
        }
        if let Some(c) = clean_material(&json!({ "name": n })) {
            seen.insert(low(n));
            out.push(c);
        }
    };
    for x in doc.layers.values() {
        need(x.extra.get("mat"), &mut out);
    }
    for sp in space_ids(doc) {
        for e in doc.space_entities(sp) {
            need(e.get("mat"), &mut out);
        }
    }
    for b in doc.blocks.values() {
        for e in b.entities.iter() {
            need(e.get("mat"), &mut out);
        }
    }
    out
}

/// `materialsOnLoad(doc, got)`: after a load, the table and the layers' materials the file kept, and a default entry for every name with no entry.
pub fn materials_on_load(doc: &mut Doc, got: Option<&Value>) {
    let mut list = clean_list(got.and_then(|g| g.get("list")).unwrap_or(&Value::Null));
    let mut seen: HashSet<String> = list.iter().map(|r| low(name_of(r))).collect();
    let have = doc.meta.get("materials").and_then(|m| m.get("list")).cloned().unwrap_or(Value::Null);
    for r in clean_list(&have) {
        if seen.insert(low(name_of(&r))) {
            list.push(r);
        }
    }
    if let Some(Value::Object(layers)) = got.and_then(|g| g.get("layers")) {
        for (ln, m) in layers {
            if let (Some(l), Some(m)) = (doc.layers.get_mut(ln), m.as_str())
                && !m.is_empty()
                && !reserved(m)
            {
                l.extra.insert("mat".into(), Value::String(js::slice16(m, 255)));
            }
        }
    }
    let all = with_used_names(doc, list);
    if all.is_empty() {
        doc.meta.remove("materials");
    } else {
        doc.meta.insert("materials".into(), json!({ "list": all }));
    }
}

/// `fileRecord(doc)`: what the file block keeps -> `{ v, list, layers }`, or None.
pub fn file_record(doc: &Doc) -> Option<Value> {
    let mut layers = Map::new();
    for x in doc.layers.values() {
        if let Some(m) = x.extra.get("mat").filter(|m| js::truthy(Some(m))) {
            layers.insert(x.name.clone(), m.clone());
        }
    }
    let list = list_of(doc);
    if list.is_empty() && layers.is_empty() { None } else { Some(json!({ "v": 1, "list": list, "layers": layers })) }
}

/// `isMaterialsBlock(name)`.
pub fn is_materials_block(name: &str) -> bool {
    name.to_uppercase() == MATERIALS_BLOCK
}

/// `materialsPayload(doc)`: the file block's points: one JSON text in pieces of 230 characters, `CCMTL:<n>:<piece>`.
pub fn materials_payload(doc: &Doc) -> Option<Vec<String>> {
    let rec = file_record(doc)?;
    let mut text = String::new();
    for ch in js::json_stringify(&rec).chars() {
        if ('\u{21}'..='\u{7e}').contains(&ch) {
            text.push(ch);
        } else {
            let mut b = [0u16; 2];
            for u in ch.encode_utf16(&mut b) {
                text.push_str(&format!("\\u{u:04x}"));
            }
        }
    }
    // the text is ASCII now
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    for (i, piece) in bytes.chunks(230).enumerate() {
        out.push(format!("CCMTL:{}:{}", i + 1, String::from_utf8_lossy(piece)));
    }
    Some(out)
}

/// `materialsFromPayload(ents)`: the file block's points (the first extended text of each) -> `{ list, layers }`, or None.
pub fn materials_from_payload(texts: &[String]) -> Option<Value> {
    let mut parts: Vec<(u64, String)> = Vec::new();
    for t in texts {
        let Some(rest) = t.strip_prefix("CCMTL:") else { continue };
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() || digits.len() > 7 {
            continue;
        }
        let Some(body) = rest.get(digits.len()..).and_then(|r| r.strip_prefix(':')) else { continue };
        if let Ok(n) = digits.parse::<u64>() {
            parts.push((n, body.to_string()));
        }
    }
    if parts.is_empty() || parts.len() > 20000 {
        return None;
    }
    parts.sort_by_key(|p| p.0);
    let joined: String = parts.into_iter().map(|p| p.1).collect();
    let v: Value = serde_json::from_str(&joined).ok()?;
    if !v.is_object() {
        return None;
    }
    let layers = match v.get("layers") {
        Some(l) if l.is_object() => l.clone(),
        _ => json!({}),
    };
    Some(json!({ "list": clean_list(v.get("list").unwrap_or(&Value::Null)), "layers": layers }))
}
