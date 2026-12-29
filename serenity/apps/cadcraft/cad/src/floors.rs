//! floors.js (CadCraft 0.17.0, 0.9 PLAN2D.3): stacked floors in one model space. The drawing's table is
//! `doc.meta.floors = { list: [{ id, name, elev, on }], active }`, changed with `set_meta` inside a change so it undoes; an
//! object's floor is its own extended data under `CADCRAFT_FLOOR` (`[[1000, id]]`); one with none is on the first floor.
//!
//! The table is held as the JSON the JavaScript keeps (its entries may carry keys this does not know). Not ported:
//! `installFloorHook` (registers `stamp_floor` in the Doc's edit-hook list; [`stamp_floor`] is the hook's body and takes the ids
//! of the objects that were just added to the model), `copyF` and `inModelObj` as functions of their own (private helpers here).
//! A JS object identity test (`doc.model.get(e.id) === e`) is an equality test here.

use serde_json::{Map, Value, json};

use crate::doc::{Doc, DocError, MODEL};
use crate::entity::{Entity, Geo};
use crate::js;

pub const APP: &str = "CADCRAFT_FLOOR";
const MAX: usize = 200;

/// The stored default names, by id (a person sees them through [`floor_label`]).
pub const DEFAULT_NAMES: [(&str, &str); 2] = [("f1", "Ground floor"), ("f2", "First floor")];

fn is_ctrl(c: char) -> bool {
    matches!(c, '\u{0}'..='\u{1f}' | '\u{7f}')
}
fn clean_name(s: &str) -> String {
    let t: String = s.chars().filter(|c| !is_ctrl(*c)).collect();
    js::slice16(js::trim(&t), 64)
}
fn str_of(o: &Map<String, Value>, k: &str) -> Option<String> {
    o.get(k).and_then(Value::as_str).map(str::to_string)
}
fn set_key(v: &mut Value, k: &str, x: Value) {
    if let Some(o) = v.as_object_mut() {
        o.insert(k.to_string(), x);
    }
}
fn valid_id(s: &str) -> bool {
    (1..=16).contains(&s.chars().count()) && s.chars().all(|c| c.is_ascii_alphanumeric())
}

/// `cleanFloors(v)`: a table from any value, or None.
pub fn clean_floors(v: &Value) -> Option<Value> {
    let list_in = v.as_object()?.get("list")?.as_array()?;
    let mut seen: Vec<String> = Vec::new();
    let mut list: Vec<Value> = Vec::new();
    for f in list_in.iter().take(MAX) {
        let Some(fo) = f.as_object() else { continue };
        let Some(id) = str_of(fo, "id") else { continue };
        let Some(name) = fo.get("name").and_then(Value::as_str) else { continue };
        if !valid_id(&id) || seen.contains(&id) {
            continue;
        }
        let name = clean_name(name);
        if name.is_empty() {
            continue;
        }
        let elev = js::finite(fo.get("elev")).unwrap_or(0.0);
        let on = fo.get("on") != Some(&Value::Bool(false));
        list.push(json!({ "id": id, "name": name, "elev": elev, "on": on }));
        seen.push(id);
    }
    let first = list.first()?.get("id")?.as_str()?.to_string();
    let active = v.get("active").and_then(Value::as_str).filter(|a| seen.iter().any(|s| s == a)).map_or(first, str::to_string);
    Some(json!({ "list": list, "active": active }))
}

/// `floorsOf(doc)`: `doc.meta.floors || null`.
pub fn floors_of(doc: &Doc) -> Option<Value> {
    doc.meta.get("floors").filter(|v| js::truthy(Some(v))).cloned()
}
fn list_of(f: &Value) -> Vec<Value> {
    f.get("list").and_then(Value::as_array).cloned().unwrap_or_default()
}
fn id_of(f: &Value) -> Option<&str> {
    f.get("id").and_then(Value::as_str)
}
fn active_of(f: &Value) -> Option<&str> {
    f.get("active").and_then(Value::as_str)
}
fn first_id(f: &Value) -> Option<String> {
    f.get("list").and_then(Value::as_array).and_then(|l| l.first()).and_then(id_of).map(str::to_string)
}
fn has_floor(f: &Value, id: &str) -> bool {
    f.get("list").and_then(Value::as_array).is_some_and(|l| l.iter().any(|x| id_of(x) == Some(id)))
}

/// `floorIdOf(e)`: the floor named in the object's extended data.
pub fn floor_id_of(e: &Entity) -> Option<String> {
    let x = e.extra.get("xd")?.as_object()?.get(APP)?.as_array()?;
    let r = x.iter().find(|c| c.as_array().and_then(|a| a.first()).is_some_and(|c0| js::to_number_opt(Some(c0)) == 1000.0))?;
    Some(r.as_array().and_then(|a| a.get(1)).map_or_else(|| "undefined".to_string(), js::to_js_string))
}
/// `floorOf(doc, e)`: the floor an object is on: its own, else the first.
pub fn floor_of(doc: &Doc, e: &Entity) -> Option<String> {
    let f = floors_of(doc)?;
    match floor_id_of(e) {
        Some(id) if has_floor(&f, &id) => Some(id),
        _ => first_id(&f),
    }
}
/// `withFloor(e, id)`: a copy of the object on a floor (None: on no floor of its own).
pub fn with_floor(e: &Entity, id: Option<&str>) -> Entity {
    let mut xd: Map<String, Value> = e.extra.get("xd").and_then(Value::as_object).cloned().unwrap_or_default();
    xd.remove(APP);
    if let Some(i) = id.filter(|i| !i.is_empty()) {
        xd.insert(APP.to_string(), json!([[1000, i]]));
    }
    let mut out = e.clone();
    if xd.is_empty() {
        out.extra.remove("xd");
    } else {
        out.extra.insert("xd".to_string(), Value::Object(xd));
    }
    out
}

fn is_on(f: &Value, id: Option<&str>) -> bool {
    active_of(f) == id && id.is_some()
        || f.get("list")
            .and_then(Value::as_array)
            .and_then(|l| l.iter().find(|x| id_of(x) == id && id.is_some()))
            .is_none_or(|x| x.get("on") != Some(&Value::Bool(false)))
}
fn in_model_obj(doc: &Doc, e: &Entity) -> bool {
    doc.in_model() || e.id.and_then(|i| doc.get_in(MODEL, i)).is_some_and(|m| m == e)
}
/// `shownByFloor(doc, e)` (doc.visible).
pub fn shown_by_floor(doc: &Doc, e: &Entity) -> bool {
    let Some(f) = floors_of(doc) else { return true };
    if !in_model_obj(doc, e) {
        return true;
    }
    is_on(&f, floor_of(doc, e).as_deref())
}
/// `editableOnFloor(doc, e)` (doc.editable): in the model only the active floor can be changed.
pub fn editable_on_floor(doc: &Doc, e: &Entity) -> bool {
    let Some(f) = floors_of(doc) else { return true };
    if !doc.in_model() || !e.id.and_then(|i| doc.get_in(MODEL, i)).is_some_and(|m| m == e) {
        return true;
    }
    floor_of(doc, e).as_deref() == active_of(&f)
}
/// `floorView(doc, frozen)`: None when floors change nothing here, else `(e) -> 0 draw, 1 draw faded, 2 skip`.
/// `frozen`: None = no viewport set; Some(flr) = a viewport's set, with the floor it shows (if it shows one).
pub fn floor_view<'a>(doc: &'a Doc, frozen: Option<Option<&'a str>>) -> Option<Box<dyn Fn(&Entity) -> u8 + 'a>> {
    let f = floors_of(doc)?;
    if let Some(flr) = frozen {
        let only = flr.filter(|x| has_floor(&f, x)).map(str::to_string);
        return Some(match only {
            Some(o) => Box::new(move |e: &Entity| if floor_of(doc, e).as_deref() == Some(o.as_str()) { 0 } else { 2 }),
            None => Box::new(move |e: &Entity| if is_on(&f, floor_of(doc, e).as_deref()) { 0 } else { 2 }),
        });
    }
    if !doc.in_model() {
        return None;
    }
    Some(Box::new(move |e: &Entity| {
        let id = floor_of(doc, e);
        if id.as_deref() == active_of(&f) {
            0
        } else if is_on(&f, id.as_deref()) {
            1
        } else {
            2
        }
    }))
}

// ---------------------------------------------------------------------------- edits (one undo step each)

fn put(doc: &mut Doc, label: &str, next: Value) -> Result<(), DocError> {
    doc.change(label, |d| {
        let mut p = Map::new();
        p.insert("floors".into(), next);
        d.set_meta(&p)
    })
}
fn next_id(f: &Value) -> String {
    let ids: Vec<String> = list_of(f).iter().filter_map(|x| id_of(x).map(str::to_string)).collect();
    let mut n = 1u64;
    while ids.contains(&format!("f{n}")) {
        n = n.saturating_add(1);
    }
    format!("f{n}")
}

/// `floorLabel(f, t)`: the stored name, except an untouched default name, which `t` shows in the page's language.
pub fn floor_label(f: &Value, t: Option<&dyn Fn(&str) -> String>) -> String {
    if !js::truthy(Some(f)) {
        return String::new();
    }
    let id = f.get("id").and_then(Value::as_str).unwrap_or("");
    let name = f.get("name");
    if let Some(t) = t
        && let Some((_, d)) = DEFAULT_NAMES.iter().find(|(i, _)| *i == id)
        && name.and_then(Value::as_str) == Some(*d)
    {
        return t(if id == "f1" { "plan2d.floors.ground" } else { "plan2d.floors.first" });
    }
    name.map(js::to_js_string).unwrap_or_default()
}

/// `enableFloors(doc, names, label)`: the first step: a table with these floors; everything drawn so far is on the first.
pub fn enable_floors(doc: &mut Doc, names: &[&str], label: &str) -> Result<Option<Value>, DocError> {
    if let Some(f) = floors_of(doc) {
        return Ok(Some(f));
    }
    let list: Vec<Value> = names
        .iter()
        .enumerate()
        .map(|(i, n)| json!({ "id": format!("f{}", i.saturating_add(1)), "name": n, "elev": 0, "on": true }))
        .collect();
    let active = list.first().and_then(id_of).map(str::to_string);
    put(doc, label, json!({ "list": list, "active": active }))?;
    Ok(floors_of(doc))
}
/// `addFloor(doc, name, label)`: a new floor, which becomes the active one → it, or None.
pub fn add_floor(doc: &mut Doc, name: &str, label: &str) -> Result<Option<Value>, DocError> {
    let clean = clean_name(name);
    if clean.is_empty() {
        return Ok(None);
    }
    let Some(f) = floors_of(doc) else {
        enable_floors(doc, &[DEFAULT_NAMES[0].1, &clean], label)?;
        let g = floors_of(doc);
        let second = g.as_ref().and_then(|g| list_of(g).get(1).cloned());
        if let Some(s) = &second {
            set_active_floor(doc, id_of(s).unwrap_or(""), label)?;
        }
        return Ok(second);
    };
    if list_of(&f).len() >= MAX {
        return Ok(None);
    }
    let mut list = list_of(&f);
    let nf = json!({ "id": next_id(&f), "name": clean, "elev": 0, "on": true });
    list.push(nf.clone());
    let active = id_of(&nf).map(str::to_string);
    let mut next = f.clone();
    set_key(&mut next, "list", Value::Array(list));
    set_key(&mut next, "active", json!(active));
    put(doc, label, next)?;
    Ok(Some(nf))
}
/// `setActiveFloor(doc, id, label)`.
pub fn set_active_floor(doc: &mut Doc, id: &str, label: &str) -> Result<bool, DocError> {
    let Some(f) = floors_of(doc) else { return Ok(false) };
    if active_of(&f) == Some(id) || !has_floor(&f, id) {
        return Ok(false);
    }
    let mut next = f.clone();
    set_key(&mut next, "active", json!(id));
    put(doc, label, next)?;
    Ok(true)
}
fn patch(doc: &mut Doc, id: &str, p: &[(&str, Value)], label: &str) -> Result<bool, DocError> {
    let Some(f) = floors_of(doc) else { return Ok(false) };
    if !has_floor(&f, id) {
        return Ok(false);
    }
    let mut next = f.clone();
    if let Some(l) = next.get_mut("list").and_then(Value::as_array_mut)
        && let Some(x) = l.iter_mut().find(|x| id_of(x) == Some(id))
        && let Some(o) = x.as_object_mut()
    {
        for (k, v) in p {
            o.insert((*k).to_string(), v.clone());
        }
    }
    put(doc, label, next)?;
    Ok(true)
}
/// `renameFloor`.
pub fn rename_floor(doc: &mut Doc, id: &str, name: &str, label: &str) -> Result<bool, DocError> {
    let n = clean_name(name);
    if n.is_empty() { Ok(false) } else { patch(doc, id, &[("name", json!(n))], label) }
}
/// `setFloorOn`.
pub fn set_floor_on(doc: &mut Doc, id: &str, on: bool, label: &str) -> Result<bool, DocError> {
    patch(doc, id, &[("on", json!(on))], label)
}
/// `setFloorElev`.
pub fn set_floor_elev(doc: &mut Doc, id: &str, elev: f64, label: &str) -> Result<bool, DocError> {
    if elev.is_finite() { patch(doc, id, &[("elev", json!(elev))], label) } else { Ok(false) }
}
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // j is a whole number in 0..len
/// `moveFloorTo(doc, id, to, label)`: a floor at a place in the order (`to` = the index it ends at).
pub fn move_floor_to(doc: &mut Doc, id: &str, to: f64, label: &str) -> Result<bool, DocError> {
    let Some(f) = floors_of(doc) else { return Ok(false) };
    let list = list_of(&f);
    let i = list.iter().position(|x| id_of(x) == Some(id));
    let top = list.len().saturating_sub(1) as f64;
    let j = js::max(0.0, js::min(top, to.trunc()));
    let Some(i) = i else { return Ok(false) };
    if !j.is_finite() || i as f64 == j {
        return Ok(false);
    }
    let j = j as usize;
    let first = first_id(&f);
    doc.change(label, |d| {
        if i == 0 || j == 0 {
            let todo: Vec<Entity> = d.model().filter(|e| floor_id_of(e).is_none() && !matches!(e.geo, Geo::Viewport(_))).cloned().collect();
            for e in todo {
                if let Some(i) = e.id {
                    d.update_in(i, with_floor(&e, first.as_deref()), MODEL)?;
                }
            }
        }
        let mut next = f.clone();
        let mut l = list_of(&f);
        let x = l.remove(i);
        l.insert(j.min(l.len()), x);
        set_key(&mut next, "list", Value::Array(l));
        let mut p = Map::new();
        p.insert("floors".into(), next);
        d.set_meta(&p)
    })?;
    Ok(true)
}
/// `moveFloor(doc, id, by, label)`.
pub fn move_floor(doc: &mut Doc, id: &str, by: f64, label: &str) -> Result<bool, DocError> {
    let Some(f) = floors_of(doc) else { return Ok(false) };
    match list_of(&f).iter().position(|x| id_of(x) == Some(id)) {
        Some(i) => move_floor_to(doc, id, i as f64 + by, label),
        None => Ok(false),
    }
}

/// `FLOOR_STATES`.
pub const FLOOR_STATES: [&str; 3] = ["on", "pass", "off"];
/// `floorState(doc, id)`: 'on' = the floor you draw on, 'pass' = faded and snappable, 'off' = gone.
pub fn floor_state(doc: &Doc, id: &str) -> Option<&'static str> {
    let f = floors_of(doc)?;
    let x = list_of(&f).into_iter().find(|x| id_of(x) == Some(id))?;
    Some(if active_of(&f) == Some(id) {
        "on"
    } else if x.get("on") == Some(&Value::Bool(false)) {
        "off"
    } else {
        "pass"
    })
}
/// `setFloorState(doc, id, state, label)`: the active floor cannot be passed through or turned off.
pub fn set_floor_state(doc: &mut Doc, id: &str, state: &str, label: &str) -> Result<bool, DocError> {
    let Some(f) = floors_of(doc) else { return Ok(false) };
    let Some(cur) = floor_state(doc, id) else { return Ok(false) };
    if !FLOOR_STATES.contains(&state) || cur == state {
        return Ok(false);
    }
    if state == "on" {
        let mut next = f.clone();
        if let Some(x) = next.get_mut("list").and_then(Value::as_array_mut).and_then(|l| l.iter_mut().find(|x| id_of(x) == Some(id))) {
            set_key(x, "on", json!(true));
        }
        set_key(&mut next, "active", json!(id));
        put(doc, label, next)?;
        return Ok(true);
    }
    if cur == "on" {
        return Ok(false);
    }
    patch(doc, id, &[("on", json!(state == "pass"))], label)
}
/// `deleteFloor(doc, id, label)`: its objects go to the first floor left → how many moved (-1: no such floor).
pub fn delete_floor(doc: &mut Doc, id: &str, label: &str) -> Result<i64, DocError> {
    let Some(f) = floors_of(doc) else { return Ok(-1) };
    if !has_floor(&f, id) {
        return Ok(-1);
    }
    let first = first_id(&f);
    let mut moved = 0i64;
    doc.change(label, |d| {
        let list: Vec<Value> = list_of(&f).into_iter().filter(|x| id_of(x) != Some(id)).collect();
        let to = list.first().and_then(id_of).map(str::to_string);
        let all: Vec<Entity> = d.model().cloned().collect();
        for e in all {
            if floor_of(d, &e).as_deref() != Some(id) {
                continue;
            }
            if to != first || floor_id_of(&e).is_some() {
                if let Some(i) = e.id {
                    d.update_in(i, with_floor(&e, to.as_deref()), MODEL)?;
                }
            }
            moved = moved.saturating_add(1);
        }
        let mut next = f.clone();
        let empty = list.is_empty();
        set_key(&mut next, "list", Value::Array(list));
        if active_of(&f) == Some(id) {
            set_key(&mut next, "active", json!(to));
        }
        let mut p = Map::new();
        p.insert("floors".into(), if empty { Value::Null } else { next });
        d.set_meta(&p)
    })?;
    Ok(moved)
}
/// `setFloorOf(doc, ids, id, label)`: put objects on a floor → how many.
pub fn set_floor_of(doc: &mut Doc, ids: &[u64], id: Option<&str>, label: &str) -> Result<usize, DocError> {
    let mut n = 0usize;
    doc.change(label, |d| {
        for i in ids {
            let Some(e) = d.get_in(MODEL, *i).cloned() else { continue };
            if matches!(e.geo, Geo::Viewport(_)) {
                continue;
            }
            d.update_in(*i, with_floor(&e, id), MODEL)?;
            n = n.saturating_add(1);
        }
        Ok(())
    })?;
    Ok(n)
}
/// `copyToFloor(doc, ids, id, label)`: a copy of the objects on another floor, at the same coordinates → the new ids.
pub fn copy_to_floor(doc: &mut Doc, ids: &[u64], id: Option<&str>, label: &str) -> Result<Vec<u64>, DocError> {
    let mut out = Vec::new();
    doc.change(label, |d| {
        for i in ids {
            let Some(e) = d.get_in(MODEL, *i).cloned() else { continue };
            if matches!(e.geo, Geo::Viewport(_)) {
                continue;
            }
            let mut c = with_floor(&e, id);
            c.id = None;
            c.extra.remove("id");
            c.extra.remove("key");
            let a = d.add_in(c, MODEL)?;
            if let Some(n) = a.id {
                out.push(n);
            }
        }
        Ok(())
    })?;
    Ok(out)
}
/// `floorsToLayers(doc, label)`: every object moves to a layer "<floor>-<layer>" and floors turn off → how many moved.
pub fn floors_to_layers(doc: &mut Doc, label: &str) -> Result<usize, DocError> {
    let Some(f) = floors_of(doc) else { return Ok(0) };
    let mut n = 0usize;
    doc.change(label, |d| {
        let names: Vec<(String, Value)> = list_of(&f)
            .iter()
            .map(|x| (id_of(x).unwrap_or("undefined").to_string(), x.get("name").cloned().unwrap_or(Value::Null)))
            .collect();
        let mut state = d.layer_state();
        let all: Vec<Entity> = d.model().cloned().collect();
        for e in all {
            if matches!(e.geo, Geo::Viewport(_)) {
                continue;
            }
            let fid = floor_of(d, &e).unwrap_or_default();
            let nm = names.iter().find(|x| x.0 == fid).map_or_else(|| "undefined".to_string(), |x| js::to_js_string(&x.1));
            let lay = format!("{nm}-{}", e.layer.clone().unwrap_or_else(|| "0".into()));
            if !state.list.iter().any(|l| l.name == lay) {
                let own = e.layer.clone().unwrap_or_else(|| "0".into());
                let mut l = state.list.iter().find(|l| l.name == own).cloned().unwrap_or_else(|| {
                    crate::doc::Layer::from_value(
                        &json!({ "name": lay, "color": 7, "on": true, "frozen": false, "locked": false, "plot": true }),
                    )
                });
                l.name = lay.clone();
                l.on = true;
                l.frozen = false;
                state.list.push(l);
            }
            let mut ne = with_floor(&e, None);
            ne.layer = Some(lay);
            if let Some(i) = e.id {
                d.update_in(i, ne, MODEL)?;
            }
            n = n.saturating_add(1);
        }
        d.set_layer_state(&state)?;
        let mut p = Map::new();
        p.insert("floors".into(), Value::Null);
        d.set_meta(&p)
    })?;
    Ok(n)
}
/// `stampFloor(doc, ops)`: what is drawn in the model goes on the active floor. `added`: the ids of the objects just added to the model.
pub fn stamp_floor(doc: &mut Doc, added: &[u64]) -> Result<(), DocError> {
    let Some(f) = floors_of(doc) else { return Ok(()) };
    let first = first_id(&f);
    let active = active_of(&f).map(str::to_string);
    if active == first {
        return Ok(());
    }
    for id in added {
        let Some(cur) = doc.get_in(MODEL, *id).cloned() else { continue };
        if matches!(cur.geo, Geo::Viewport(_)) || floor_id_of(&cur).is_some() {
            continue;
        }
        doc.update_in(*id, with_floor(&cur, active.as_deref()), MODEL)?;
    }
    Ok(())
}
