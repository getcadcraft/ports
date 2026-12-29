//! design-option-read.js and design-options.js (BimCraft 0.17.0, 0.14 MW.286): DESIGN OPTIONS, sets of alternatives for a part of the model.
//! On the project `CadCraft_DesignOptions` holds one IfcText per set (JSON `{ options, primary }`, '' = gone); on an element
//! `CadCraft_DesignOption` has `Set` and `Option` (no set = the main model; a set that no longer exists = the main model).
//!
//! The option being edited (`editOption`, `setEditing`, `followEditing`, `replayEditing`) is module state in the JavaScript, here a
//! thread-local. `hiddenFor(w, choice, cache)` has no cache here (the JavaScript's is a speed-up keyed by model revision).

#![allow(clippy::arithmetic_side_effects)]

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

use cc_io_ifc::model::{Id, id_key};
use serde_json::{Map, Value as J, json};

use crate::api::{JsErr, R};
use crate::draw::wall_ops::{Ctx, op};
use crate::draw::writer::{W, key_err};
use crate::jsv::{get, sval};
use crate::wapi::P;

pub const SETS_PSET: &str = "CadCraft_DesignOptions";
pub const MEMBER_PSET: &str = "CadCraft_DesignOption";
pub const MAX_SETS: usize = 50;
pub const MAX_OPTIONS: usize = 50;
pub const MAX_NAME: usize = 60;
pub const MAX_COPY: usize = 5000;

/// One set as `rawSets` reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct RawSet {
    pub options: Vec<String>,
    pub primary: String,
}
/// One element of an option: `{ guid, set, option }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub guid: String,
    pub set: String,
    pub option: String,
}
/// One option of `readSets`.
#[derive(Clone, Debug, PartialEq)]
pub struct OptionRow {
    pub name: String,
    pub primary: bool,
    pub count: usize,
}
/// One set of `readSets`.
#[derive(Clone, Debug, PartialEq)]
pub struct SetRow {
    pub set: String,
    pub primary: String,
    pub options: Vec<OptionRow>,
    pub count: usize,
}

thread_local! {
    static EDITING: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
    static PRESENT: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
}

/// `editOption()`: the (set, option) being edited, or None.
pub fn edit_option() -> Option<(String, String)> {
    EDITING.with(|e| e.borrow().clone())
}
/// `setEditing(set, option)`: start (both given) or stop (otherwise) editing an option.
pub fn set_editing(set: Option<&str>, option: Option<&str>) -> Option<(String, String)> {
    let v = match (set, option) {
        (Some(s), Some(o)) if !s.is_empty() && !o.is_empty() => Some((s.to_string(), o.to_string())),
        _ => None,
    };
    EDITING.with(|e| *e.borrow_mut() = v.clone());
    v
}
/// `followEditing(set, option, to)`: a rename or removal of (set, option) (option None: the whole set): the choice in force, and the one put
/// back after a replay, follow it.
pub fn follow_editing(set: &str, option: Option<&str>, to: Option<(String, String)>) {
    let f = |e: &Option<(String, String)>| -> Option<(String, String)> {
        match e {
            Some((s, o)) if s == set && option.is_none_or(|x| x == o) => to.clone(),
            other => other.clone(),
        }
    };
    EDITING.with(|e| {
        let v = f(&e.borrow());
        *e.borrow_mut() = v;
    });
    PRESENT.with(|e| {
        let v = f(&e.borrow());
        *e.borrow_mut() = v;
    });
}
/// `replayEditing(stamp, fn)`: run `f` (a redo) with the option a step was made in, or the main model (no stamp); the choice in force comes
/// back, also when `f` fails.
pub fn replay_editing<T>(stamp: Option<(&str, &str)>, f: impl FnOnce() -> T) -> T {
    let outer = PRESENT.with(|p| p.borrow().clone());
    let cur = EDITING.with(|e| e.borrow().clone());
    PRESENT.with(|p| *p.borrow_mut() = cur);
    EDITING.with(|e| *e.borrow_mut() = stamp.map(|(s, o)| (s.to_string(), o.to_string())));
    let r = f();
    let back = PRESENT.with(|p| p.borrow().clone());
    EDITING.with(|e| *e.borrow_mut() = back);
    PRESENT.with(|p| *p.borrow_mut() = outer);
    r
}

fn p_text(v: &P) -> String {
    match v {
        P::Null | P::Undef => String::new(),
        other => other.string(),
    }
}
/// `clean(s)`: a name made safe (control characters and runs of blanks become one space, trimmed, 60 characters).
pub fn clean(s: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in s.chars() {
        let blank = c.is_whitespace() || c == '\u{feff}' || ('\u{0}'..='\u{1f}').contains(&c) || c == '\u{7f}';
        if blank {
            gap = true;
        } else {
            if gap && !out.is_empty() {
                out.push(' ');
            }
            gap = false;
            out.push(c);
        }
    }
    crate::js::slice16(&out, MAX_NAME)
}
/// `isTypeLine(w, id)`: a type or style is shared by elements of every option: never a member itself.
pub fn is_type_line(w: &W, id: Id) -> bool {
    match w.line(id) {
        Ok(Some(l)) => {
            let c = l.class.to_ascii_uppercase();
            c.ends_with("TYPE") || c.ends_with("STYLE")
        }
        _ => false,
    }
}
fn project(w: &W) -> Option<Id> {
    w.ids("IFCPROJECT").first().copied()
}

/// `rawSets(w)`: set name → options and the primary one (a record that cannot be read is no set).
pub fn raw_sets(w: &mut W) -> R<Vec<(String, RawSet)>> {
    let mut out: Vec<(String, RawSet)> = Vec::new();
    let Some(pj) = project(w) else { return Ok(out) };
    for (name, v) in w.read_pset_rows(pj, SETS_PSET)?.unwrap_or_default() {
        if !v.truthy() {
            continue;
        }
        let Ok(j) = serde_json::from_str::<J>(&v.string()) else { continue };
        let mut options: Vec<String> = Vec::new();
        if let Some(a) = get(&j, "options").and_then(J::as_array) {
            for o in a {
                let c = clean(&sval(Some(o)));
                if !c.is_empty() && !options.contains(&c) {
                    options.push(c);
                }
            }
        }
        if options.is_empty() {
            continue;
        }
        let primary = match get(&j, "primary").and_then(J::as_str) {
            Some(p) if options.iter().any(|o| o == p) => p.to_string(),
            _ => options[0].clone(),
        };
        let set = RawSet { options, primary };
        match out.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = set,
            None => out.push((name, set)),
        }
    }
    Ok(out)
}

/// `membership(w)`: every element that carries the membership set: id → `{ guid, set, option }`, in the order they were met.
pub fn membership(w: &mut W) -> R<Vec<(Id, Member)>> {
    let mut out: Vec<(Id, Member)> = Vec::new();
    let mut mine: HashMap<u64, Option<HashMap<String, P>>> = HashMap::new();
    for rid in w.ids("IFCRELDEFINESBYPROPERTIES") {
        let r = w.must(rid)?;
        let Some(d) = r.a("RelatingPropertyDefinition").href() else { continue };
        if !mine.contains_key(&id_key(d)) {
            let mut row: Option<HashMap<String, P>> = None;
            if let Some(l) = w.line(d)?
                && l.a("Name").val_str().as_deref() == Some(MEMBER_PSET)
            {
                let mut m = HashMap::new();
                for h in l.a("HasProperties").hrefs() {
                    if let Some(p) = w.line(h)?
                        && p.get("Name").is_some_and(crate::wapi::JV::truthy)
                    {
                        m.insert(p.a("Name").val().string(), p.a("NominalValue").val());
                    }
                }
                row = Some(m);
            }
            mine.insert(id_key(d), row);
        }
        let Some(Some(row)) = mine.get(&id_key(d)).cloned() else { continue };
        let set = clean(&row.get("Set").map(p_text).unwrap_or_default());
        if set.is_empty() {
            continue;
        }
        let option = clean(&row.get("Option").map(p_text).unwrap_or_default());
        for h in r.a("RelatedObjects").hrefs() {
            if is_type_line(w, h) {
                continue;
            }
            let m = Member { guid: w.guid_of(h)?.unwrap_or_default(), set: set.clone(), option: option.clone() };
            match out.iter_mut().find(|(k, _)| id_key(*k) == id_key(h)) {
                Some(slot) => slot.1 = m,
                None => out.push((h, m)),
            }
        }
    }
    Ok(out)
}

/// `readSets(w)`: `[{ set, primary, options: [{ name, primary, count }], count }]`; a file with none reads as `[]`.
pub fn read_sets(w: &mut W) -> R<Vec<SetRow>> {
    let raw = raw_sets(w)?;
    let mem = membership(w)?;
    let mut n: HashMap<(String, String), usize> = HashMap::new();
    for (_, m) in &mem {
        *n.entry((m.set.clone(), m.option.clone())).or_insert(0) += 1;
    }
    Ok(raw
        .into_iter()
        .map(|(set, s)| {
            let options: Vec<OptionRow> = s
                .options
                .iter()
                .map(|name| OptionRow {
                    name: name.clone(),
                    primary: *name == s.primary,
                    count: n.get(&(set.clone(), name.clone())).copied().unwrap_or(0),
                })
                .collect();
            let count = options.iter().map(|o| o.count).sum();
            SetRow { set, primary: s.primary, options, count }
        })
        .collect())
}

/// `choiceOf(sets, choice)`: set → the option in force; a view's choice per set, default (or an option that is gone): the primary.
pub fn choice_of(sets: &[SetRow], choice: Option<&J>) -> Vec<(String, String)> {
    sets.iter()
        .map(|s| {
            let want = choice.and_then(|c| get(c, &s.set)).and_then(J::as_str);
            let pick = match want {
                Some(o) if s.options.iter().any(|x| x.name == o) => o.to_string(),
                _ => s.primary.clone(),
            };
            (s.set.clone(), pick)
        })
        .collect()
}

/// `cleanChoice(o)`: a view's stored choice made safe: `{ set: option }`, or None when it chooses nothing.
pub fn clean_choice(o: Option<&J>) -> Option<J> {
    let m = o.and_then(J::as_object)?;
    let list: Vec<(&String, &J)> = crate::work_status_read::js_entries(m)
        .into_iter()
        .filter(|(k, x)| !k.is_empty() && x.as_str().is_some_and(|s| !s.is_empty()))
        .take(MAX_SETS)
        .collect();
    if list.is_empty() {
        return None;
    }
    let mut out = Map::new();
    for (k, v) in list {
        out.insert(k.clone(), v.clone());
    }
    Some(J::Object(out))
}

/// `hiddenInModel(w, guids, keyBase)`: those GlobalIds as the viewer's element keys.
pub fn hidden_in_model(w: &mut W, guids: &[String], key_base: f64) -> R<Vec<f64>> {
    let mut keys: Vec<f64> = Vec::new();
    for g in guids {
        if let Some(id) = w.product_by_guid(g)? {
            let k = key_base + id;
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
    }
    Ok(keys)
}
/// `itemHidden(d, gone)`: a view-only item (tag, dimension, note, detail line) that is, or points at, something in `gone`: not drawn either.
pub fn item_hidden(d: &J, gone: &HashSet<String>) -> bool {
    if gone.is_empty() {
        return false;
    }
    if get(d, "guid").and_then(J::as_str).is_some_and(|g| gone.contains(g)) {
        return true;
    }
    let mut refs: Vec<&J> = get(d, "refs").and_then(J::as_array).map(|a| a.iter().collect()).unwrap_or_default();
    if let Some(r) = get(d, "ref") {
        refs.push(r);
    }
    if let Some(a) = get(d, "walls").and_then(J::as_array) {
        refs.extend(a.iter());
    }
    refs.iter().any(|r| match r {
        J::String(s) => gone.contains(s),
        J::Object(o) => o.values().any(|v| v.as_str().is_some_and(|s| gone.contains(s))),
        J::Array(a) => a.iter().any(|v| v.as_str().is_some_and(|s| gone.contains(s))),
        _ => false,
    })
}
/// `withoutHidden(model, guids)`: a section model (walls, openings, niches) without them; what a hidden wall carries goes too.
pub fn without_hidden(model: &J, guids: &HashSet<String>) -> J {
    if guids.is_empty() {
        return model.clone();
    }
    let walls: Vec<J> = get(model, "walls").and_then(J::as_array).cloned().unwrap_or_default();
    let gone: Vec<&J> = walls
        .iter()
        .filter(|x| get(x, "guid").and_then(J::as_str).is_some_and(|g| guids.contains(g)))
        .filter_map(|x| get(x, "id"))
        .collect();
    let keep = |o: &J| -> bool {
        !get(o, "guid").and_then(J::as_str).is_some_and(|g| guids.contains(g)) && !get(o, "wall").is_some_and(|w| gone.contains(&w))
    };
    let mut out = model.clone();
    if let Some(m) = out.as_object_mut() {
        m.insert(
            "walls".into(),
            J::Array(walls.iter().filter(|x| !get(x, "guid").and_then(J::as_str).is_some_and(|g| guids.contains(g))).cloned().collect()),
        );
        for k in ["openings", "niches"] {
            let list: Vec<J> = get(model, k).and_then(J::as_array).cloned().unwrap_or_default();
            m.insert(k.into(), J::Array(list.into_iter().filter(|o| keep(o)).collect()));
        }
    }
    out
}
/// `hiddenFor(w, choice)`: the GlobalIds a view with this choice hides.
pub fn hidden_for(w: &mut W, choice: Option<&J>) -> R<HashSet<String>> {
    let sets = read_sets(w)?;
    let in_force = choice_of(&sets, choice);
    let mut hide = HashSet::new();
    for (_, m) in membership(w)? {
        if let Some((_, o)) = in_force.iter().find(|(s, _)| *s == m.set)
            && *o != m.option
            && !m.guid.is_empty()
        {
            hide.insert(m.guid);
        }
    }
    Ok(hide)
}
/// `countNotPrimary(w)`: how many elements belong to an option that is not primary (for the export report).
pub fn count_not_primary(w: &mut W) -> R<usize> {
    Ok(read_sets(w)?.iter().flat_map(|s| s.options.iter()).filter(|o| !o.primary).map(|o| o.count).sum())
}
/// `roomWallsHidden(w, choice)`: the walls rooms are not measured with: those of an option that is not primary.
pub fn room_walls_hidden(w: &mut W, choice: Option<&J>) -> R<HashSet<String>> {
    if raw_sets(w)?.is_empty() { Ok(HashSet::new()) } else { hidden_for(w, choice) }
}
/// `viewHidden(w, choice)`: what a section, elevation or 3D view with this stored choice leaves out, the option being edited shown.
pub fn view_hidden(w: &mut W, choice: Option<&J>) -> R<HashSet<String>> {
    match edit_option() {
        Some((s, o)) => {
            let mut c = choice.and_then(J::as_object).cloned().unwrap_or_default();
            c.insert(s, J::String(o));
            hidden_for(w, Some(&J::Object(c)))
        }
        None => hidden_for(w, choice),
    }
}

/// `guidsOf(w, set, option)`: the GlobalIds that belong to (set, option).
pub fn guids_of(w: &mut W, set: &str, option: &str) -> R<Vec<String>> {
    Ok(membership(w)?.into_iter().filter(|(_, m)| m.set == set && m.option == option && !m.guid.is_empty()).map(|(_, m)| m.guid).collect())
}
/// `optionOf(w, guid)`: the set and option of one element, or None.
pub fn option_of(w: &mut W, guid: &str) -> R<Option<Member>> {
    let Some(id) = w.product_by_guid(guid)? else { return Ok(None) };
    Ok(membership(w)?.into_iter().find(|(k, _)| id_key(*k) == id_key(id)).map(|(_, m)| m))
}

// ------------------------------------------------------------------------------------------------- the ops (design-options.js)

fn no_project() -> JsErr {
    JsErr("TypeError: no project".into())
}
fn done(w: &W) -> R<J> {
    let p = project(w).ok_or_else(no_project)?;
    Ok(json!({ "id": p, "ids": [] }))
}
/// `writeSet(w, set, rec)`: a set kept on the project (None = gone).
pub fn write_set(w: &mut W, set: &str, rec: Option<&RawSet>) -> R<()> {
    let p = project(w).ok_or_else(no_project)?;
    let text = match rec {
        Some(r) => serde_json::to_string(&json!({ "options": r.options, "primary": r.primary })).map_err(|e| JsErr(e.to_string()))?,
        None => String::new(),
    };
    w.upsert_pset(p, SETS_PSET, &[(set.to_string(), "IFCTEXT".to_string(), P::s(&text))])?;
    Ok(())
}
fn need(w: &mut W, set: &str, option: Option<&str>) -> R<RawSet> {
    let Some(s) = raw_sets(w)?.into_iter().find(|(n, _)| n == set).map(|x| x.1) else { return Err(key_err("model.err.do.noset")) };
    if let Some(o) = option
        && !s.options.iter().any(|x| x == o)
    {
        return Err(key_err("model.err.do.nooption"));
    }
    Ok(s)
}
fn product_ids(w: &mut W, guids: &[String]) -> R<Vec<Id>> {
    let mut out = Vec::new();
    for g in guids {
        if let Some(id) = w.product_by_guid(g)? {
            out.push(id);
        }
    }
    Ok(out)
}
fn mark(w: &mut W, id: Id, set: &str, option: &str) -> R<()> {
    w.upsert_pset(
        id,
        MEMBER_PSET,
        &[("Set".to_string(), "IFCLABEL".to_string(), P::s(set)), ("Option".to_string(), "IFCLABEL".to_string(), P::s(option))],
    )?;
    Ok(())
}

/// `addSet(name, firstOption)`
pub fn add_set(w: &mut W, ctx: &mut Ctx<'_>, name: &str, first_option: &str) -> R<J> {
    let n = clean(name);
    let o = if clean(first_option).is_empty() { n.clone() } else { clean(first_option) };
    op(w, ctx, |w, _| {
        if n.is_empty() {
            return Err(key_err("model.err.do.name"));
        }
        let all = raw_sets(w)?;
        if all.iter().any(|(k, _)| *k == n) {
            return Err(key_err("model.err.do.dup"));
        }
        if all.len() >= MAX_SETS {
            return Err(key_err("model.err.do.limit"));
        }
        write_set(w, &n, Some(&RawSet { options: vec![o.clone()], primary: o }))?;
        done(w)
    })
}
/// `addOption(set, name)`
pub fn add_option(w: &mut W, ctx: &mut Ctx<'_>, set: &str, name: &str) -> R<J> {
    let o = clean(name);
    op(w, ctx, |w, _| {
        let s = need(w, set, None)?;
        if o.is_empty() {
            return Err(key_err("model.err.do.name"));
        }
        if s.options.contains(&o) {
            return Err(key_err("model.err.do.dup"));
        }
        if s.options.len() >= MAX_OPTIONS {
            return Err(key_err("model.err.do.limit"));
        }
        let mut options = s.options.clone();
        options.push(o);
        write_set(w, set, Some(&RawSet { options, primary: s.primary }))?;
        done(w)
    })
}
/// `setPrimary(set, option)`
pub fn set_primary(w: &mut W, ctx: &mut Ctx<'_>, set: &str, option: &str) -> R<J> {
    op(w, ctx, |w, _| {
        let s = need(w, set, Some(option))?;
        write_set(w, set, Some(&RawSet { options: s.options, primary: option.to_string() }))?;
        done(w)
    })
}
/// `assign(guids, set, option)`
pub fn assign(w: &mut W, ctx: &mut Ctx<'_>, guids: &[String], set: &str, option: &str) -> R<J> {
    op(w, ctx, |w, _| {
        need(w, set, Some(option))?;
        let list = product_ids(w, guids)?;
        for id in &list {
            mark(w, *id, set, option)?;
        }
        let first = match list.first() {
            Some(i) => json!(i),
            None => json!(project(w)),
        };
        Ok(json!({ "id": first, "ids": list }))
    })
}
/// `toMain(guids)`: the set set empty = the main model.
pub fn to_main(w: &mut W, ctx: &mut Ctx<'_>, guids: &[String]) -> R<J> {
    op(w, ctx, |w, _| {
        let mem = membership(w)?;
        let list: Vec<Id> = product_ids(w, guids)?.into_iter().filter(|i| mem.iter().any(|(k, _)| id_key(*k) == id_key(*i))).collect();
        for id in &list {
            mark(w, *id, "", "")?;
        }
        let first = match list.first() {
            Some(i) => json!(i),
            None => json!(project(w)),
        };
        Ok(json!({ "id": first, "ids": list }))
    })
}
/// `acceptPrimary(set)`: the primary option's elements become ordinary, the other options' elements are deleted, the set is gone.
pub fn accept_primary(w: &mut W, ctx: &mut Ctx<'_>, set: &str) -> R<J> {
    op(w, ctx, |w, _| {
        let s = need(w, set, None)?;
        let (mut drop, mut keep): (Vec<Id>, Vec<Id>) = (Vec::new(), Vec::new());
        for (id, m) in membership(w)? {
            if m.set == set {
                if m.option == s.primary { keep.push(id) } else { drop.push(id) }
            }
        }
        for id in &keep {
            mark(w, *id, "", "")?;
        }
        if !drop.is_empty() {
            w.drop_product(&drop)?;
        }
        write_set(w, set, None)?;
        let p = project(w).ok_or_else(no_project)?;
        Ok(json!({ "id": p, "ids": [], "kept": keep.len(), "deleted": drop.len() }))
    })
}
const FRAME: [&str; 4] = ["IFCPROJECT", "IFCSITE", "IFCBUILDING", "IFCBUILDINGSTOREY"];
/// `markMade(w, made)`: what is made while one option is edited belongs to it (`made` = the GlobalIds the run handed out).
pub fn mark_made(w: &mut W, made: &[String]) -> R<()> {
    let Some((set, option)) = edit_option() else { return Ok(()) };
    if made.is_empty() {
        return Ok(());
    }
    let Some(s) = raw_sets(w)?.into_iter().find(|(n, _)| *n == set).map(|x| x.1) else { return Ok(()) };
    if !s.options.contains(&option) {
        return Ok(());
    }
    let frame: HashSet<u64> = FRAME.iter().flat_map(|c| w.ids(c)).map(id_key).collect();
    let mem = membership(w)?;
    for g in made {
        let Some(id) = w.product_by_guid(g)? else { continue };
        if frame.contains(&id_key(id)) || mem.iter().any(|(k, _)| id_key(*k) == id_key(id)) || is_type_line(w, id) {
            continue;
        }
        mark(w, id, &set, &option)?;
    }
    Ok(())
}
/// `renameOption(set, from, to)`: the elements follow.
pub fn rename_option(w: &mut W, ctx: &mut Ctx<'_>, set: &str, from: &str, to: &str) -> R<J> {
    let n = clean(to);
    op(w, ctx, |w, _| {
        let s = need(w, set, Some(from))?;
        if n.is_empty() {
            return Err(key_err("model.err.do.name"));
        }
        if n != from && s.options.contains(&n) {
            return Err(key_err("model.err.do.dup"));
        }
        let options = s.options.iter().map(|o| if o == from { n.clone() } else { o.clone() }).collect();
        let primary = if s.primary == from { n.clone() } else { s.primary.clone() };
        write_set(w, set, Some(&RawSet { options, primary }))?;
        for (id, m) in membership(w)? {
            if m.set == set && m.option == from {
                mark(w, id, set, &n)?;
            }
        }
        follow_editing(set, Some(from), Some((set.to_string(), n.clone())));
        done(w)
    })
}
/// `removeOption(set, option)`: its elements go to the main model.
pub fn remove_option(w: &mut W, ctx: &mut Ctx<'_>, set: &str, option: &str) -> R<J> {
    op(w, ctx, |w, _| {
        let s = need(w, set, Some(option))?;
        if s.options.len() < 2 {
            return Err(key_err("model.err.do.last"));
        }
        for (id, m) in membership(w)? {
            if m.set == set && m.option == option {
                mark(w, id, "", "")?;
            }
        }
        let rest: Vec<String> = s.options.iter().filter(|o| *o != option).cloned().collect();
        let primary = if s.primary == option { rest[0].clone() } else { s.primary.clone() };
        write_set(w, set, Some(&RawSet { options: rest, primary }))?;
        follow_editing(set, Some(option), None);
        done(w)
    })
}
/// `removeSet(set)`: its elements go to the main model.
pub fn remove_set(w: &mut W, ctx: &mut Ctx<'_>, set: &str) -> R<J> {
    op(w, ctx, |w, _| {
        need(w, set, None)?;
        for (id, m) in membership(w)? {
            if m.set == set {
                mark(w, id, "", "")?;
            }
        }
        write_set(w, set, None)?;
        follow_editing(set, None, None);
        done(w)
    })
}
