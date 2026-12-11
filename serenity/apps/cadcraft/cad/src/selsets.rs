//! selsets.js and selsets-file.js (CadCraft 0.14.0, MW.190): saved Quick select filters and named selection sets.
//!
//! A **filter** is Quick select's rule under a name, kept in `doc.meta.selFilters`
//! (`[{ name, apply: 'all' | 'sel', type, prop, op, value, exclude }]`). A **set** is a name some objects share: each
//! member carries it in extended data, `e.xd.CADCRAFT_SELSET = [[1000, name], …]`, so membership follows undo and erase
//! by itself and DXF and DWG keep it as they keep any extended data; the list of names is `doc.meta.selSets` (in the
//! order made, so a set whose objects were all erased stays listed). Copies do not join ([`copy_plan`], the
//! reference's `setCopyHook`, run by [`Doc::change`]).
//!
//! Every function that changes the drawing must be called inside [`Doc::change`] (it is then one undo step).
//!
//! In the file the two lists ride an unused block `CADCRAFT_SELECTION` whose POINTs carry one JSON text as `CADCRAFT`
//! extended-data strings (`CCSEL:<n>:<part>`, ASCII only): [`payload`] makes the strings, [`from_payload`] reads
//! them, [`apply_data`] is what `doc.load` does with the result.
//!
//! Running a filter is Quick select's (`cc-engine`, `cmd::qselect`): this crate has no geometry. Hide, Show and
//! Isolate are the reference's `objhide.js` session state, which this tree does not have; [`out_of_reach`] therefore
//! never reports an object hidden by it.
//!
//! Bounds on hostile input, the reference's: a name is [`NAME_MAX`] characters, each list is read [`MAX_ITEMS`] long,
//! a filter's text value is 1000 characters, the file's text is 2,000,000 characters. The port's own, where the
//! reference has none: one object's set rows are read [`MAX_ROWS`] at most and it is in [`MAX_ITEMS`] sets at most.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use serde_json::{Map, Value};

use crate::doc::{Doc, DocError, MODEL, Op, SpaceId};
use crate::entity::{Entity, Obj};
use crate::js;

/// The application name a member's set names are kept under (`e.xd.CADCRAFT_SELSET`).
pub const APP: &str = "CADCRAFT_SELSET";
/// The block the lists are kept in, in a DXF or DWG file.
pub const SELSETS_BLOCK: &str = "CADCRAFT_SELECTION";
/// A filter's or set's name: this many characters at most.
pub const NAME_MAX: usize = 64;
/// Filters, and sets, a drawing holds at most.
pub const MAX_ITEMS: usize = 500;
/// The port's read cap on one object's set rows (the reference reads them all).
pub const MAX_ROWS: usize = 16_384;
/// Where the drawing keeps its saved filters (`doc.meta.selFilters`).
pub const FILTERS_KEY: &str = "selFilters";
/// Where the drawing keeps its set names (`doc.meta.selSets`).
pub const SETS_KEY: &str = "selSets";
/// What a reader hands `load` (`selsetsData`: `{ filters, sets }`), at the top of the input or in its `meta`.
pub const DATA_KEY: &str = "selsetsData";

const XD_KEY: &str = "xd";
const PAYLOAD: &str = "cadcraft-selection";
const PREFIX: &str = "CCSEL:";
const CHUNK: usize = 200;
const PER_POINT: usize = 40;
const MAX_TEXT: usize = 2_000_000;
const VALUE_MAX: usize = 1000;
const OPS: [&str; 6] = ["=", "<>", ">", "<", "*", "all"];

/// `isSelsetsBlock(name)`
pub fn is_selsets_block(name: &str) -> bool {
    name.to_uppercase() == SELSETS_BLOCK
}

/// `a.toLowerCase() === b.toLowerCase()`
fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// `cleanSelName(v)`: no control characters, single spaces, at most [`NAME_MAX`] characters. `""` = no name.
pub fn clean_sel_name(v: &str) -> String {
    let mut s = String::with_capacity(v.len().min(256));
    let mut gap = false;
    for ch in v.chars() {
        let ch = if ch <= '\u{1f}' || ch == '\u{7f}' { ' ' } else { ch };
        if js::is_ws(ch) {
            gap = true;
            continue;
        }
        // a run of spaces is one space; a leading run is trimmed
        if gap && !s.is_empty() {
            s.push(' ');
        }
        gap = false;
        s.push(ch);
    }
    js::trim(&js::slice16(&s, NAME_MAX)).to_string()
}

/// `cleanSelName(v)` for a value read from a file (`String(v ?? '')`).
fn clean_name_value(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => clean_sel_name(s),
        Some(other) => clean_sel_name(&js::to_js_string(other)),
    }
}

// ------------------------------------------------------------------------------------------------------------ filters

/// A filter's value: none (`null`), a number or text.
#[derive(Clone, Debug, PartialEq)]
pub enum FilterValue {
    Null,
    Num(f64),
    Str(String),
}

/// One saved Quick select rule.
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub name: String,
    /// `apply: 'sel'`: it looks only inside the current selection (`'all'` otherwise)
    pub apply_sel: bool,
    /// `'any'` or an object type
    pub typ: String,
    pub prop: String,
    /// one of `=` `<>` `>` `<` `*` `all`
    pub op: String,
    pub value: FilterValue,
    pub exclude: bool,
}

impl Filter {
    /// `{ name, apply, type, prop, op, value, exclude }`, the keys in the reference's order.
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("name".into(), Value::String(self.name.clone()));
        m.insert("apply".into(), Value::String(if self.apply_sel { "sel" } else { "all" }.into()));
        m.insert("type".into(), Value::String(self.typ.clone()));
        m.insert("prop".into(), Value::String(self.prop.clone()));
        m.insert("op".into(), Value::String(self.op.clone()));
        m.insert(
            "value".into(),
            match &self.value {
                FilterValue::Null => Value::Null,
                FilterValue::Num(n) => Value::from(*n),
                FilterValue::Str(s) => Value::String(s.clone()),
            },
        );
        m.insert("exclude".into(), Value::Bool(self.exclude));
        Value::Object(m)
    }
}

/// `word(v)`: a type or property key (`/^[a-z0-9_]{1,32}$/i`), else `""`.
fn word(v: Option<&Value>) -> String {
    match v.and_then(Value::as_str) {
        Some(s) if (1..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') => s.to_string(),
        _ => String::new(),
    }
}

/// `cleanFilter(f)`: one filter, or `None` when it cannot be run as it stands (no name, an operator that is not
/// one, no property, a number that is not one).
pub fn clean_filter(f: &Value) -> Option<Filter> {
    let o = f.as_object()?;
    let name = clean_name_value(o.get("name"));
    let op = o.get("op").and_then(Value::as_str).filter(|op| OPS.contains(op))?;
    if name.is_empty() {
        return None;
    }
    let typ = word(o.get("type"));
    let typ = if typ.is_empty() { "any".to_string() } else { typ };
    let prop = word(o.get("prop"));
    if prop.is_empty() && op != "all" {
        return None;
    }
    let mut value = FilterValue::Null;
    if op != "all" {
        match o.get("value") {
            Some(Value::Number(n)) => {
                let x = n.as_f64().filter(|x| x.is_finite())?;
                value = FilterValue::Num(x);
            }
            Some(Value::String(s)) => value = FilterValue::Str(js::slice16(s, VALUE_MAX)),
            _ => {}
        }
    }
    Some(Filter {
        name,
        apply_sel: o.get("apply").and_then(Value::as_str) == Some("sel"),
        typ,
        prop,
        op: op.to_string(),
        value,
        exclude: js::truthy(o.get("exclude")),
    })
}

/// `cleanFilters(v)`: the first [`MAX_ITEMS`] entries cleaned, one per name (case does not count; the first wins).
pub fn clean_filters(v: Option<&Value>) -> Vec<Filter> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for f in v.and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default().iter().take(MAX_ITEMS).filter_map(clean_filter) {
        if seen.insert(f.name.to_lowercase()) {
            out.push(f);
        }
    }
    out
}

/// `cleanSetNames(v)`: the first [`MAX_ITEMS`] entries as names, one per name (case does not count).
pub fn clean_set_names(v: Option<&Value>) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for n in v.and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default().iter().take(MAX_ITEMS) {
        let name = clean_name_value(Some(n));
        if !name.is_empty() && seen.insert(name.to_lowercase()) {
            out.push(name);
        }
    }
    out
}

fn filters_value(list: &[Filter]) -> Value {
    Value::Array(list.iter().map(Filter::to_value).collect())
}
fn names_value(list: &[String]) -> Value {
    Value::Array(list.iter().map(|n| Value::String(n.clone())).collect())
}

/// `listFilters(doc)`
pub fn list_filters(doc: &Doc) -> Vec<Filter> {
    clean_filters(doc.meta.get(FILTERS_KEY))
}

/// `findFilter(doc, name)`: by name, case not counting.
pub fn find_filter(doc: &Doc, name: &str) -> Option<Filter> {
    let n = clean_sel_name(name);
    list_filters(doc).into_iter().find(|f| same(&f.name, &n))
}

fn put_filters(doc: &mut Doc, list: &[Filter]) -> Result<(), DocError> {
    let mut patch = Obj::new();
    patch.insert(FILTERS_KEY.into(), filters_value(list));
    doc.set_meta(&patch)
}

/// `saveFilter(doc, filter)` → the filter kept, or `None`: no name, a rule that cannot run, or the list is full. One
/// of the same name is replaced where it stands.
pub fn save_filter(doc: &mut Doc, filter: &Value) -> Result<Option<Filter>, DocError> {
    let Some(f) = clean_filter(filter) else { return Ok(None) };
    let mut list = list_filters(doc);
    match list.iter().position(|x| same(&x.name, &f.name)) {
        Some(i) => {
            if let Some(slot) = list.get_mut(i) {
                *slot = f.clone();
            }
        }
        None if list.len() >= MAX_ITEMS => return Ok(None),
        None => list.push(f.clone()),
    }
    put_filters(doc, &list)?;
    Ok(Some(f))
}

/// `renameFilter(doc, from, to)` → `false`: no such filter, no new name, or another one has it.
pub fn rename_filter(doc: &mut Doc, from: &str, to: &str) -> Result<bool, DocError> {
    let mut list = list_filters(doc);
    let name = clean_sel_name(to);
    let from = clean_sel_name(from);
    let Some(i) = list.iter().position(|x| same(&x.name, &from)) else { return Ok(false) };
    if name.is_empty() || list.iter().enumerate().any(|(k, x)| k != i && same(&x.name, &name)) {
        return Ok(false);
    }
    if let Some(f) = list.get_mut(i) {
        f.name = name;
    }
    put_filters(doc, &list)?;
    Ok(true)
}

/// `deleteFilter(doc, name)` → `false` when there is no such filter.
pub fn delete_filter(doc: &mut Doc, name: &str) -> Result<bool, DocError> {
    let list = list_filters(doc);
    let n = clean_sel_name(name);
    let next: Vec<Filter> = list.iter().filter(|x| !same(&x.name, &n)).cloned().collect();
    if next.len() == list.len() {
        return Ok(false);
    }
    put_filters(doc, &next)?;
    Ok(true)
}

// --------------------------------------------------------------------------------------------------------------- sets

/// One selection set: its name and its members' ids, in every space (model, then the sheets in order).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelSet {
    pub name: String,
    pub ids: Vec<u64>,
}

/// DXF writes characters outside its code page as `\U+XXXX` in extended data and reads them back as written
/// (`unescapeDxf`). Half of a pair on its own becomes U+FFFD here (a JavaScript string would keep it).
fn unescape_dxf(s: &str) -> String {
    if !s.contains("\\U+") {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let mut units: Vec<u16> = Vec::with_capacity(chars.len());
    let mut i = 0usize;
    while let Some(&ch) = chars.get(i) {
        if ch == '\\' && chars.get(i.saturating_add(1)) == Some(&'U') && chars.get(i.saturating_add(2)) == Some(&'+') {
            let hex: String = chars.iter().skip(i.saturating_add(3)).take(4).collect();
            if hex.len() == 4
                && hex.bytes().all(|b| b.is_ascii_hexdigit())
                && let Ok(u) = u16::from_str_radix(&hex, 16)
            {
                units.push(u);
                i = i.saturating_add(7);
                continue;
            }
        }
        let mut buf = [0u16; 2];
        units.extend_from_slice(ch.encode_utf16(&mut buf));
        i = i.saturating_add(1);
    }
    String::from_utf16_lossy(&units)
}

/// The object's rows under [`APP`], when it has any (`e.xd?.[APP]` is something).
fn app_rows(e: &Entity) -> Option<&Value> {
    e.extra.get(XD_KEY).and_then(Value::as_object).and_then(|m| m.get(APP)).filter(|v| js::truthy(Some(v)))
}

/// `setsOf(e)`: the names of the sets the object is in (each once, case not counting), as its extended data lists
/// them.
pub fn sets_of(e: &Entity) -> Vec<String> {
    let Some(Value::Array(rows)) = app_rows(e) else { return Vec::new() };
    let mut out: Vec<String> = Vec::new();
    for r in rows.iter().take(MAX_ROWS) {
        let Some(pair) = r.as_array() else { continue };
        if pair.first().and_then(Value::as_f64) != Some(1000.0) {
            continue;
        }
        let raw = match pair.get(1) {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(s)) => s.clone(),
            Some(v) => js::to_js_string(v),
        };
        let n = clean_sel_name(&unescape_dxf(&raw));
        if !n.is_empty() && !out.iter().any(|o| same(o, &n)) {
            out.push(n);
            if out.len() >= MAX_ITEMS {
                break;
            }
        }
    }
    out
}

/// `withSets(e, names)`: the object carrying exactly these set names (none: the rows, and an `xd` left empty, go).
fn with_sets(e: &Entity, names: &[String]) -> Entity {
    let mut xd = match e.extra.get(XD_KEY) {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    };
    if names.is_empty() {
        xd.shift_remove(APP);
    } else {
        let rows = names.iter().map(|n| Value::Array(vec![Value::from(1000), Value::String(n.clone())])).collect();
        xd.insert(APP.into(), Value::Array(rows));
    }
    let mut o = e.clone();
    if xd.is_empty() {
        o.extra.shift_remove(XD_KEY);
    } else {
        o.extra.insert(XD_KEY.into(), Value::Object(xd));
    }
    o
}

/// The model, then every sheet (`spaces(doc)`).
fn spaces(doc: &Doc) -> Vec<SpaceId> {
    let mut v = vec![MODEL];
    v.extend(doc.layouts.iter().map(|l| l.space));
    v
}

/// `listSets(doc)`: the listed names in the order made, then any set found only on objects (a file whose name list
/// was purged still has its sets), each with its members in every space.
pub fn list_sets(doc: &Doc) -> Vec<SelSet> {
    let mut out: Vec<SelSet> = Vec::new();
    let mut by: HashMap<String, usize> = HashMap::new();
    for name in clean_set_names(doc.meta.get(SETS_KEY)) {
        by.insert(name.to_lowercase(), out.len());
        out.push(SelSet { name, ids: Vec::new() });
    }
    for space in spaces(doc) {
        for e in doc.space_entities(space) {
            if app_rows(e).is_none() {
                continue;
            }
            let Some(id) = e.id else { continue };
            for n in sets_of(e) {
                let at = match by.get(&n.to_lowercase()) {
                    Some(at) => *at,
                    None => {
                        let at = out.len();
                        by.insert(n.to_lowercase(), at);
                        out.push(SelSet { name: n, ids: Vec::new() });
                        at
                    }
                };
                if let Some(s) = out.get_mut(at) {
                    s.ids.push(id);
                }
            }
        }
    }
    out
}

/// `findSet(doc, name)`: by name, case not counting.
pub fn find_set(doc: &Doc, name: &str) -> Option<SelSet> {
    let n = clean_sel_name(name);
    list_sets(doc).into_iter().find(|s| same(&s.name, &n))
}

/// `retag(doc, name, fn)`: every member of `name`, in every space, gets the names `f` gives for it (`None`: it stays
/// as it is).
fn retag(doc: &mut Doc, name: &str, mut f: impl FnMut(u64, &[String]) -> Option<Vec<String>>) -> Result<(), DocError> {
    let mut changes: Vec<(SpaceId, u64, Entity)> = Vec::new();
    for space in spaces(doc) {
        for e in doc.space_entities(space) {
            if app_rows(e).is_none() {
                continue;
            }
            let Some(id) = e.id else { continue };
            let have = sets_of(e);
            if !have.iter().any(|n| same(n, name)) {
                continue;
            }
            if let Some(next) = f(id, &have) {
                changes.push((space, id, with_sets(e, &next)));
            }
        }
    }
    for (space, id, e) in changes {
        doc.replace_in(id, e, space)?;
    }
    Ok(())
}

fn is_viewport(e: &Entity) -> bool {
    e.typ() == "viewport"
}

fn put_names(doc: &mut Doc, names: &[String]) -> Result<(), DocError> {
    let mut patch = Obj::new();
    patch.insert(SETS_KEY.into(), names_value(names));
    doc.set_meta(&patch)
}

/// `saveSet(doc, name, ids)` → how many members: a set of that name gets exactly these objects of the open space
/// (viewports never join). `0`: no name, no object, or a new set when the drawing already has [`MAX_ITEMS`].
pub fn save_set(doc: &mut Doc, name: &str, ids: &[u64]) -> Result<usize, DocError> {
    let old = find_set(doc, name);
    let n = match &old {
        Some(s) => s.name.clone(),
        None => clean_sel_name(name),
    };
    let mut keep: Vec<u64> = Vec::new();
    let mut keep_set: HashSet<u64> = HashSet::new();
    for id in ids {
        if doc.get(*id).is_some_and(|e| !is_viewport(e)) && keep_set.insert(*id) {
            keep.push(*id);
        }
    }
    if n.is_empty() || keep.is_empty() || (old.is_none() && list_sets(doc).len() >= MAX_ITEMS) {
        return Ok(0);
    }
    retag(doc, &n, |id, have| if keep_set.contains(&id) { None } else { Some(have.iter().filter(|x| !same(x, &n)).cloned().collect()) })?;
    for id in &keep {
        let Some(e) = doc.get(*id) else { continue };
        let mut have = sets_of(e);
        if !have.iter().any(|x| same(x, &n)) {
            have.push(n.clone());
            let next = with_sets(e, &have);
            doc.update(*id, next)?;
        }
    }
    let mut names = clean_set_names(doc.meta.get(SETS_KEY));
    if !names.iter().any(|x| same(x, &n)) {
        names.push(n);
        put_names(doc, &names)?;
    }
    Ok(keep.len())
}

/// `addToSet(doc, name, ids)`: adds objects to a set that exists, without saving it again → how many joined (one
/// already in it, a viewport or an id that is not in the open space does not count); `None`: no such set.
pub fn add_to_set(doc: &mut Doc, name: &str, ids: &[u64]) -> Result<Option<usize>, DocError> {
    let Some(s) = find_set(doc, name) else { return Ok(None) };
    let mut seen: HashSet<u64> = HashSet::new();
    let mut n = 0usize;
    for id in ids {
        if !seen.insert(*id) {
            continue;
        }
        let Some(e) = doc.get(*id) else { continue };
        if is_viewport(e) {
            continue;
        }
        let mut have = sets_of(e);
        if have.iter().any(|x| same(x, &s.name)) {
            continue;
        }
        have.push(s.name.clone());
        let next = with_sets(e, &have);
        doc.update(*id, next)?;
        n = n.saturating_add(1);
    }
    Ok(Some(n))
}

/// `removeFromSet(doc, name, ids)`: takes objects out of a set (the set stays, even empty) → how many left it;
/// `None`: no such set.
pub fn remove_from_set(doc: &mut Doc, name: &str, ids: &[u64]) -> Result<Option<usize>, DocError> {
    let Some(s) = find_set(doc, name) else { return Ok(None) };
    let drop: HashSet<u64> = ids.iter().copied().collect();
    let mut n = 0usize;
    retag(doc, &s.name, |id, have| {
        if !drop.contains(&id) {
            return None;
        }
        n = n.saturating_add(1);
        Some(have.iter().filter(|x| !same(x, &s.name)).cloned().collect())
    })?;
    Ok(Some(n))
}

/// `renameSet(doc, from, to)` → `false`: no such set, no new name, or another set has it.
pub fn rename_set(doc: &mut Doc, from: &str, to: &str) -> Result<bool, DocError> {
    let name = clean_sel_name(to);
    let Some(s) = find_set(doc, from) else { return Ok(false) };
    if name.is_empty() || (!same(&s.name, &name) && find_set(doc, &name).is_some()) {
        return Ok(false);
    }
    retag(doc, &s.name, |_, have| Some(have.iter().map(|x| if same(x, &s.name) { name.clone() } else { x.clone() }).collect()))?;
    let mut names = clean_set_names(doc.meta.get(SETS_KEY));
    if names.iter().any(|x| same(x, &s.name)) {
        for x in &mut names {
            if same(x, &s.name) {
                x.clone_from(&name);
            }
        }
    } else {
        names.push(name);
    }
    put_names(doc, &names)?;
    Ok(true)
}

/// `deleteSet(doc, name)`: the name leaves its objects and the list; the objects stay → `false`: no such set.
pub fn delete_set(doc: &mut Doc, name: &str) -> Result<bool, DocError> {
    let Some(s) = find_set(doc, name) else { return Ok(false) };
    retag(doc, &s.name, |_, have| Some(have.iter().filter(|x| !same(x, &s.name)).cloned().collect()))?;
    let names: Vec<String> = clean_set_names(doc.meta.get(SETS_KEY)).into_iter().filter(|x| !same(x, &s.name)).collect();
    put_names(doc, &names)?;
    Ok(true)
}

/// `here(doc, set)`: the members in the open space.
pub fn here(doc: &Doc, set: &SelSet) -> Vec<u64> {
    set.ids.iter().copied().filter(|id| doc.get(*id).is_some()).collect()
}

/// `pickable(doc, set)`: the members of the open space that can be selected.
pub fn pickable(doc: &Doc, set: &SelSet) -> Vec<u64> {
    set.ids.iter().copied().filter(|id| doc.get(*id).is_some_and(|e| doc.editable(e))).collect()
}

/// What keeps a set's members of the open space from being seen or picked (`outOfReach`): each object once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reach {
    /// out of sight for another reason than its layer (the reference: hidden for the session, or its class or floor
    /// is off; this tree has none of the three, so the list stays empty)
    pub hidden: Vec<u64>,
    /// on a layer that is off or frozen
    pub off: Vec<u64>,
    /// on a locked layer
    pub locked: Vec<u64>,
}

/// `outOfReach(doc, set)`
pub fn out_of_reach(doc: &Doc, set: &SelSet) -> Reach {
    let mut out = Reach::default();
    for id in &set.ids {
        let Some(e) = doc.get(*id) else { continue };
        let l = doc.layers.get(e.layer_str());
        if l.is_some_and(|l| !l.on || l.frozen) {
            out.off.push(*id);
        } else if !doc.visible(e) {
            out.hidden.push(*id);
        } else if l.is_some_and(|l| l.locked) {
            out.locked.push(*id);
        }
    }
    out
}

/// `setCopyHook(doc, ops)`, as a plan: copies do not join. An object **added** with set names (COPY, ARRAY, MIRROR,
/// paste, the pieces of an exploded block that held members) loses them, except as many as the same change took
/// away (an object replaced by another, or moved to another space, keeps them). → the objects to write back,
/// `(space, id, object)`; [`Doc::change`] writes them into the same undo step.
///
/// The step's ops keep only the side that is not in the drawing (see [`Op::Ent`]), so what the reference reads off
/// `op.before` / `op.after` is read here from the op that follows for the same object: an op with a `before` is a
/// removal when the object is gone after it, and an object "as added" is the next op's `before`, or the object in the
/// drawing when no op follows.
pub(crate) fn copy_plan(doc: &Doc, ops: &[Op]) -> Vec<(SpaceId, u64, Entity)> {
    let in_drawing = |space: SpaceId| space == MODEL || doc.layouts.iter().any(|l| l.space == space);
    let current = |space: SpaceId, id: u64| doc.space_map(space).and_then(|m| m.get(&id));
    // the adds that could lose a name: nothing to do without one (every ordinary change ends here)
    let cands: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter(|(_, op)| match op {
            Op::Ent { space, id, before: None, .. } => in_drawing(*space) && current(*space, *id).is_some_and(|e| app_rows(e).is_some()),
            _ => false,
        })
        .map(|(i, _)| i)
        .collect();
    if cands.is_empty() {
        return Vec::new();
    }
    // the op that follows each op for the same object
    let mut next: Vec<Option<usize>> = vec![None; ops.len()];
    let mut last: HashMap<(SpaceId, u64), usize> = HashMap::new();
    for (i, op) in ops.iter().enumerate().rev() {
        if let Op::Ent { space, id, .. } = op
            && let Some(slot) = next.get_mut(i)
        {
            *slot = last.insert((*space, *id), i);
        }
    }
    let before_of = |i: usize| match ops.get(i) {
        Some(Op::Ent { before, .. }) => before.as_deref(),
        _ => None,
    };
    // what the change took away, by set name
    let mut freed: HashMap<String, usize> = HashMap::new();
    for (i, op) in ops.iter().enumerate() {
        let Op::Ent { space, id, before: Some(b), .. } = op else { continue };
        if app_rows(b).is_none() {
            continue;
        }
        let gone = match next.get(i).copied().flatten() {
            Some(j) => before_of(j).is_none(),
            None => current(*space, *id).is_none(),
        };
        if gone {
            for n in sets_of(b) {
                let slot = freed.entry(n.to_lowercase()).or_insert(0);
                *slot = slot.saturating_add(1);
            }
        }
    }
    let mut plan: Vec<(SpaceId, u64, Entity)> = Vec::new();
    // where an object's latest entry of the plan is (a scan of the plan per candidate made a copy of n members cost n²)
    let mut planned: HashMap<(SpaceId, u64), usize> = HashMap::new();
    for i in cands {
        let Some(Op::Ent { space, id, .. }) = ops.get(i) else { continue };
        // as it was added: with set names?
        let added = match next.get(i).copied().flatten() {
            Some(j) => before_of(j),
            None => current(*space, *id),
        };
        if !added.is_some_and(|e| app_rows(e).is_some()) {
            continue;
        }
        // as it is now (an earlier add of the same id in this plan counts)
        let now = planned.get(&(*space, *id)).and_then(|at| plan.get(*at)).map(|(_, _, e)| e).or_else(|| current(*space, *id));
        let Some(e) = now else { continue };
        let have = sets_of(e);
        let keep: Vec<String> = have
            .iter()
            .filter(|n| match freed.get_mut(&n.to_lowercase()) {
                Some(left) if *left > 0 => {
                    *left = left.saturating_sub(1);
                    true
                }
                _ => false,
            })
            .cloned()
            .collect();
        if keep.len() != have.len() {
            let stripped = with_sets(e, &keep);
            planned.insert((*space, *id), plan.len());
            plan.push((*space, *id, stripped));
        }
    }
    plan
}

// ------------------------------------------------------------------------------------------------------- in the file

/// What a file's block says: the saved filters and the set names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Data {
    pub filters: Vec<Filter>,
    pub sets: Vec<String>,
}

impl Data {
    /// `{ filters, sets }`, the shape `load` takes under [`DATA_KEY`].
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("filters".into(), filters_value(&self.filters));
        m.insert("sets".into(), names_value(&self.sets));
        Value::Object(m)
    }
}

/// `JSON.stringify(s)` with every character outside printable ASCII written `\uXXXX`.
fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for u in s.encode_utf16() {
        match u {
            0x22 => out.push_str("\\\""),
            0x5c => out.push_str("\\\\"),
            0x08 => out.push_str("\\b"),
            0x0c => out.push_str("\\f"),
            0x0a => out.push_str("\\n"),
            0x0d => out.push_str("\\r"),
            0x09 => out.push_str("\\t"),
            0x20..=0x7e => out.push(char::from(u8::try_from(u).unwrap_or(b'?'))),
            _ => {
                // a `String` takes any write
                let _ = write!(out, "\\u{u:04x}");
            }
        }
    }
    out.push('"');
}

/// The JSON text the block carries (`{ format, version, filters, sets }`), ASCII only, a space next to a space
/// written as its JSON escape (a DXF reader trims a string's spaces). `None`: the drawing has nothing of this to keep, or the
/// text would pass 2,000,000 characters.
pub fn payload_text(doc: &Doc) -> Option<String> {
    let filters = clean_filters(doc.meta.get(FILTERS_KEY));
    let sets = clean_set_names(doc.meta.get(SETS_KEY));
    if filters.is_empty() && sets.is_empty() {
        return None;
    }
    let mut json = String::new();
    json.push_str("{\"format\":");
    push_json_str(&mut json, PAYLOAD);
    json.push_str(",\"version\":1,\"filters\":[");
    for (i, f) in filters.iter().enumerate() {
        if i > 0 {
            json.push(',');
        }
        json.push_str("{\"name\":");
        push_json_str(&mut json, &f.name);
        json.push_str(",\"apply\":");
        push_json_str(&mut json, if f.apply_sel { "sel" } else { "all" });
        json.push_str(",\"type\":");
        push_json_str(&mut json, &f.typ);
        json.push_str(",\"prop\":");
        push_json_str(&mut json, &f.prop);
        json.push_str(",\"op\":");
        push_json_str(&mut json, &f.op);
        json.push_str(",\"value\":");
        match &f.value {
            FilterValue::Null => json.push_str("null"),
            FilterValue::Num(n) if n.is_finite() => js::push_num(&mut json, *n),
            FilterValue::Num(_) => json.push_str("null"),
            FilterValue::Str(s) => push_json_str(&mut json, s),
        }
        json.push_str(",\"exclude\":");
        json.push_str(if f.exclude { "true" } else { "false" });
        json.push('}');
    }
    json.push_str("],\"sets\":[");
    for (i, n) in sets.iter().enumerate() {
        if i > 0 {
            json.push(',');
        }
        push_json_str(&mut json, n);
    }
    json.push_str("]}");
    // a space with a space beside it (`/ (?= )|(?<= ) /g`)
    let bytes = json.as_bytes();
    let mut out = String::with_capacity(json.len());
    for (i, b) in bytes.iter().enumerate() {
        let beside = |k: Option<usize>| k.and_then(|k| bytes.get(k)) == Some(&b' ');
        if *b == b' ' && (beside(i.checked_sub(1)) || beside(i.checked_add(1))) {
            out.push_str("\\u0020");
        } else {
            out.push(char::from(*b));
        }
    }
    (out.len() <= MAX_TEXT).then_some(out)
}

/// `selsetsPayload(doc)`: one POINT's strings each (`CCSEL:<n>:<part>`, 200 characters a part, 40 parts a POINT), or
/// `None` when the drawing has nothing of this to keep.
pub fn payload(doc: &Doc) -> Option<Vec<Vec<String>>> {
    let json = payload_text(doc)?;
    let bytes = json.as_bytes();
    let len = bytes.len();
    let space_at = |k: usize| bytes.get(k) == Some(&b' ');
    let mut parts: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < len {
        let mut end = len.min(i.saturating_add(CHUNK));
        // a part neither ends nor starts on a space: a DXF reader trims a string's spaces
        while end < len && end > i.saturating_add(1) && (space_at(end.saturating_sub(1)) || space_at(end)) {
            end = end.saturating_sub(1);
        }
        let piece = json.get(i..end).unwrap_or_default();
        parts.push(format!("{PREFIX}{}:{piece}", parts.len().saturating_add(1)));
        if end <= i {
            break;
        }
        i = end;
    }
    Some(parts.chunks(PER_POINT).map(<[String]>::to_vec).collect())
}

/// `selsetsFromPayload(ents)`, given every POINT's `CADCRAFT` strings: the parts in the order their numbers give,
/// joined and read → the lists, cleaned; `None` when there is no part, the text passes 2,000,000 characters, it is not
/// JSON, or it is not this format's version 1. (A number too large for a double is refused with the whole text here;
/// `JSON.parse` reads it as Infinity and the reference then drops that one filter.)
pub fn from_payload<'a>(strings: impl IntoIterator<Item = &'a str>) -> Option<Data> {
    data_from_text(&join_parts(strings)?)
}

/// The text the parts make (`CCSEL:<n>:<part>`, any other string passed over), in the order their numbers give;
/// `None` when there is no part or the text passes 2,000,000 characters.
pub fn join_parts<'a>(strings: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let mut parts: Vec<(u32, &str)> = Vec::new();
    let mut total = 0usize;
    for s in strings {
        let Some(rest) = s.strip_prefix(PREFIX) else { continue };
        let Some((num, part)) = rest.split_once(':') else { continue };
        if !(1..=7).contains(&num.len()) || !num.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(n) = num.parse::<u32>() else { continue };
        total = total.saturating_add(part.encode_utf16().count());
        if total > MAX_TEXT {
            return None;
        }
        parts.push((n, part));
    }
    if parts.is_empty() {
        return None;
    }
    parts.sort_by_key(|p| p.0);
    Some(parts.iter().map(|p| p.1).collect())
}

/// The block's JSON text, joined → the lists (see [`from_payload`]).
pub fn data_from_text(json: &str) -> Option<Data> {
    if json.encode_utf16().count() > MAX_TEXT {
        return None;
    }
    data_from_value(&serde_json::from_str(json).ok()?)
}

/// The block's JSON, read → the lists, cleaned; `None` when it is not this format's version 1.
pub fn data_from_value(v: &Value) -> Option<Data> {
    let o = v.as_object()?;
    if o.get("format").and_then(Value::as_str) != Some(PAYLOAD) || o.get("version").and_then(Value::as_f64) != Some(1.0) {
        return None;
    }
    Some(Data { filters: clean_filters(o.get("filters")), sets: clean_set_names(o.get("sets")) })
}

/// `applySelsetsData(doc, data)`, at `load`: what the file's block said (`data`, else `meta.selsetsData`), else what
/// the drawing's own meta already holds, each of the two lists by itself; cleaned either way (untrusted). An empty
/// list leaves no key.
pub fn apply_data(doc: &mut Doc, data: Option<&Value>) {
    let data = data.filter(|d| !d.is_null()).cloned().or_else(|| doc.meta.get(DATA_KEY).filter(|d| !d.is_null()).cloned());
    let pick = |key: &str, own: &str| match data.as_ref().and_then(|d| d.get(key)).filter(|v| !v.is_null()) {
        Some(v) => Some(v.clone()),
        None => doc.meta.get(own).cloned(),
    };
    let filters = clean_filters(pick("filters", FILTERS_KEY).as_ref());
    let sets = clean_set_names(pick("sets", SETS_KEY).as_ref());
    doc.meta.shift_remove(DATA_KEY);
    doc.meta.shift_remove(FILTERS_KEY);
    doc.meta.shift_remove(SETS_KEY);
    if !filters.is_empty() {
        doc.meta.insert(FILTERS_KEY.into(), filters_value(&filters));
    }
    if !sets.is_empty() {
        doc.meta.insert(SETS_KEY.into(), names_value(&sets));
    }
}

/// Every expected value here was measured by running CadCraft 0.14.0's `selsets.js` / `selsets-file.js` under node on
/// the same input (the reference ships no tests of its own for these modules).
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ent(v: Value) -> Entity {
        Entity::from_value(&v)
    }
    /// Five lines (ids 1 to 5) and a circle carrying another application's data (id 6).
    fn seeded() -> Doc {
        let mut d = Doc::new();
        d.change("seed", |d| {
            for i in 0..5 {
                d.add(ent(json!({"type": "line", "x1": 0, "y1": i, "x2": 10, "y2": i})))?;
            }
            d.add(ent(json!({"type": "circle", "cx": 0, "cy": 0, "r": 1, "xd": {"OTHER": [[1000, "keep"]]}})))?;
            Ok(())
        })
        .expect("seeded");
        d
    }
    fn xd(d: &Doc, id: u64) -> Option<Value> {
        d.get(id).and_then(|e| e.extra.get(XD_KEY).cloned())
    }
    fn sets(d: &Doc) -> Vec<(String, Vec<u64>)> {
        list_sets(d).into_iter().map(|s| (s.name, s.ids)).collect()
    }
    fn set(name: &str, ids: &[u64]) -> (String, Vec<u64>) {
        (name.to_string(), ids.to_vec())
    }
    fn names(d: &Doc) -> Option<Value> {
        d.meta.get(SETS_KEY).cloned()
    }
    fn with_meta(meta: Value) -> Doc {
        let mut d = Doc::new();
        d.load(&json!({ "entities": [], "meta": meta }));
        d
    }

    #[test]
    fn a_name_is_cleaned_the_way_the_reference_cleans_it() {
        assert_eq!(clean_sel_name("  Walls  "), "Walls");
        assert_eq!(clean_sel_name("a\tb\n c"), "a b c");
        assert_eq!(clean_sel_name(&"x".repeat(70)), "x".repeat(64));
        assert_eq!(clean_sel_name("a     b"), "a b");
        assert_eq!(clean_sel_name(""), "");
        assert_eq!(clean_sel_name("   "), "");
        assert_eq!(clean_sel_name("\u{7f}z\u{1}"), "z", "control characters are spaces");
        assert_eq!(clean_sel_name(&format!("{}z", "é".repeat(64))), "é".repeat(64), "64 characters, not bytes");
        // cut at 64, and the space the cut leaves at the end goes too
        assert_eq!(clean_sel_name(&format!("ab {} d", "c".repeat(61))), format!("ab {}", "c".repeat(61)));
        assert_eq!(clean_sel_name("\u{a0}nb\u{a0}sp\u{3000}"), "nb sp", "every space JavaScript calls one");
        assert_eq!(clean_name_value(Some(&json!(42))), "42");
        assert_eq!(clean_name_value(Some(&Value::Null)), "");
        assert_eq!(clean_name_value(None), "");
        assert!(is_selsets_block("cadcraft_selection") && !is_selsets_block("CADCRAFT_SELECTIONS"));
    }

    #[test]
    fn a_filter_is_kept_only_when_it_can_run() {
        let clean = |v: Value| clean_filter(&v).map(|f| f.to_value());
        assert_eq!(
            clean(json!({"name": " Long  lines ", "type": "line", "prop": "length", "op": ">", "value": 5})),
            Some(
                json!({"name": "Long lines", "apply": "all", "type": "line", "prop": "length", "op": ">", "value": 5.0, "exclude": false})
            )
        );
        // "all" needs no property and keeps no value
        assert_eq!(
            clean(json!({"name": "all circles", "type": "circle", "op": "all", "value": "x", "prop": ""})),
            Some(
                json!({"name": "all circles", "apply": "all", "type": "circle", "prop": "", "op": "all", "value": null, "exclude": false})
            )
        );
        assert_eq!(clean(json!({"name": "noprop", "type": "line", "op": "=", "value": 1})), None);
        assert_eq!(clean(json!({"name": "badop", "type": "line", "prop": "layer", "op": ">=", "value": 1})), None);
        assert_eq!(clean(json!({"name": "", "type": "line", "prop": "layer", "op": "=", "value": "a"})), None);
        // a value that is neither a number nor text is no value
        assert_eq!(
            clean(json!({"name": "boolv", "type": "line", "prop": "layer", "op": "=", "value": true})),
            Some(json!({"name": "boolv", "apply": "all", "type": "line", "prop": "layer", "op": "=", "value": null, "exclude": false}))
        );
        // a type or property that is not a plain word is dropped: the type falls back to any, the property to none
        assert_eq!(
            clean(json!({"name": "badtype", "type": "li ne", "prop": "la-yer", "op": "all"})),
            Some(json!({"name": "badtype", "apply": "all", "type": "any", "prop": "", "op": "all", "value": null, "exclude": false}))
        );
        assert_eq!(clean(json!({"name": "badtype2", "type": "li ne", "prop": "la-yer", "op": "=", "value": "q"})), None);
        let long = clean_filter(
            &json!({"name": "sel", "apply": "sel", "type": "LINE", "prop": "Layer", "op": "<>", "value": "A".repeat(1005), "exclude": 1}),
        )
        .expect("kept");
        assert!(long.apply_sel && long.exclude);
        assert_eq!((long.typ.as_str(), long.prop.as_str()), ("LINE", "Layer"), "the spelling stays");
        assert_eq!(long.value, FilterValue::Str("A".repeat(1000)), "text is cut at 1000");
        assert_eq!(
            clean(json!({"name": "nullv", "type": "any", "prop": "color", "op": "=", "value": null, "exclude": 0, "apply": "x"})),
            Some(json!({"name": "nullv", "apply": "all", "type": "any", "prop": "color", "op": "=", "value": null, "exclude": false}))
        );
        let w =
            clean_filter(&json!({"name": "long32", "type": "a".repeat(33), "prop": "b".repeat(32), "op": "*", "value": ""})).expect("kept");
        assert_eq!(
            (w.typ.as_str(), w.prop.len(), &w.value),
            ("any", 32, &FilterValue::Str(String::new())),
            "a word is 32 characters at most"
        );
        for junk in [Value::Null, json!(5), json!("str"), json!([1])] {
            assert_eq!(clean_filter(&junk), None);
        }
        assert_eq!(
            clean_filter(&json!({"name": "x", "op": "=", "prop": "layer", "type": 7, "value": 0})).map(|f| f.typ),
            Some("any".into())
        );
    }

    #[test]
    fn lists_keep_one_of_a_name_and_500_at_most() {
        let fs = clean_filters(Some(&json!([
            {"name": "A", "prop": "layer", "op": "=", "value": "x"},
            {"name": "a", "prop": "layer", "op": "=", "value": "y"},
            null,
            {"name": "B", "op": "all"}
        ])));
        assert_eq!(fs.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["A", "B"]);
        assert_eq!(fs.first().map(|f| &f.value), Some(&FilterValue::Str("x".into())), "the first of a name wins");
        assert_eq!(
            clean_set_names(Some(&json!(["Walls", " walls ", "", null, "Doors", 7, "DOORS", {"a": 1}]))),
            ["Walls", "Doors", "7", "[object Object]"]
        );
        assert!(clean_set_names(Some(&json!("nope"))).is_empty());
        assert!(clean_filters(Some(&json!({}))).is_empty());
        assert!(clean_filters(None).is_empty());
        let many: Vec<Value> = (0..600).map(|i| json!(format!("s{i}"))).collect();
        assert_eq!(clean_set_names(Some(&Value::Array(many))).len(), 500);
    }

    #[test]
    fn the_payload_is_the_references_text_cut_as_it_cuts_it() {
        assert_eq!(payload(&Doc::new()), None, "nothing to keep, no block");
        let d = with_meta(json!({
            "selSets": ["Walls", "Dörr  x"],
            "selFilters": [
                {"name": "Long", "type": "line", "prop": "length", "op": ">", "value": 5.5},
                {"name": "T", "type": "text", "prop": "contents", "op": "*", "value": "a  b   c \"q\" \\ é\n\u{7f} \u{1f600}"}
            ]
        }));
        let want = [
            r#"CCSEL:1:{"format":"cadcraft-selection","version":1,"filters":[{"name":"Long","apply":"all","type":"line","prop":"length","op":">","value":5.5,"exclude":false},{"name":"T","apply":"all","type":"text","prop":"c"#,
            r#"CCSEL:2:ontents","op":"*","value":"a~u0020~u0020b~u0020~u0020~u0020c \"q\" \\ ~u00e9\n~u007f ~ud83d~ude00","exclude":false}],"sets":["Walls","D~u00f6rr x"]}"#,
        ];
        // `~u` stands for a backslash and `u`: the escapes the reference writes
        assert_eq!(payload(&d), Some(vec![want.iter().map(|s| s.replace("~u", "\\u")).collect::<Vec<_>>()]));
        // a part neither ends nor starts on a space
        let d =
            with_meta(json!({"selFilters": [{"name": "S", "type": "text", "prop": "contents", "op": "=", "value": "ab ".repeat(120)}]}));
        let p = payload(&d).expect("a payload");
        let parts = p.first().expect("one point");
        assert_eq!(parts.iter().map(String::len).collect::<Vec<_>>(), [208, 206, 130]);
        assert!(parts.first().is_some_and(|s| s.ends_with("b ab a")) && parts.get(1).is_some_and(|s| s.starts_with("CCSEL:2:b ab ")));
        // 30 names: five parts on one point; 500 long names: 168 parts, 40 to a point
        let d = with_meta(json!({"selSets": (0..30).map(|i| format!("Set number {i} of the drawing")).collect::<Vec<_>>()}));
        let p = payload(&d).expect("a payload");
        assert_eq!(p.len(), 1);
        assert_eq!(p.first().map(|pt| pt.iter().map(String::len).collect::<Vec<_>>()), Some(vec![207, 207, 207, 208, 196]));
        assert_eq!(
            p.first().and_then(|pt| pt.get(4)).map(String::as_str),
            Some(
                r#"CCSEL:5:,"Set number 24 of the drawing","Set number 25 of the drawing","Set number 26 of the drawing","Set number 27 of the drawing","Set number 28 of the drawing","Set number 29 of the drawing"]}"#
            )
        );
        let d = with_meta(json!({"selSets": (0..500).map(|i| format!("{:x<64}", format!("Set {i} "))).collect::<Vec<_>>()}));
        let p = payload(&d).expect("a payload");
        assert_eq!(p.iter().map(Vec::len).collect::<Vec<_>>(), [40, 40, 40, 40, 8]);
        assert_eq!(p.first().and_then(|pt| pt.first()).map(String::len), Some(208));
        let last = p.get(4).and_then(|pt| pt.get(7)).expect("the last part");
        assert_eq!(last.len(), 183);
        assert!(
            last.starts_with("CCSEL:168:xxxx")
                && last.ends_with(r#"","Set 499 xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"]}"#)
        );
    }

    #[test]
    fn the_payload_writes_numbers_as_javascript_does_and_refuses_too_much_text() {
        let d = with_meta(json!({"selFilters": [
            {"name": "n", "prop": "length", "op": "=", "value": 1e21},
            {"name": "m", "prop": "length", "op": "=", "value": -0.0},
            {"name": "k", "prop": "length", "op": "=", "value": 0.30000000000000004},
            {"name": "j", "prop": "length", "op": "=", "value": 1e-7},
            {"name": "i", "prop": "length", "op": "=", "value": 123456789012345680000.0}
        ]}));
        let text = payload_text(&d).expect("text");
        for piece in [
            r#""value":1e+21,"#,
            r#""value":0,"#,
            r#""value":0.30000000000000004,"#,
            r#""value":1e-7,"#,
            r#""value":123456789012345680000,"#,
        ] {
            assert!(text.contains(piece), "{piece} in {text}");
        }
        // 500 filters of 1000 'é' are 3,000,000 characters once escaped: no block at all; 300 fit (9147 parts on 229 points)
        let big = |n: usize| {
            let fs: Vec<Value> = (0..n)
                .map(|i| json!({"name": format!("f{i}"), "prop": "contents", "type": "text", "op": "=", "value": "é".repeat(1000)}))
                .collect();
            with_meta(json!({ "selFilters": fs }))
        };
        assert_eq!(payload(&big(500)), None);
        let p = payload(&big(300)).expect("fits");
        assert_eq!((p.len(), p.iter().map(Vec::len).sum::<usize>()), (229, 9147));
    }

    #[test]
    fn the_payload_reads_back_and_a_wrong_one_is_refused() {
        let meta = json!({
            "selSets": ["Walls", "Dörr  x"],
            "selFilters": [{"name": "T", "type": "text", "prop": "contents", "op": "*", "value": "a  b   c \"q\" \\ é\n\u{7f} \u{1f600}"}]
        });
        let p = payload(&with_meta(meta)).expect("a payload");
        let back = from_payload(p.iter().flatten().map(String::as_str)).expect("read back");
        assert_eq!(
            back.to_value(),
            json!({
                "filters": [{"name": "T", "apply": "all", "type": "text", "prop": "contents", "op": "*",
                             "value": "a  b   c \"q\" \\ é\n\u{7f} \u{1f600}", "exclude": false}],
                "sets": ["Walls", "Dörr x"]
            })
        );
        // the numbers order the parts; a string that is not a part is passed over
        let d =
            from_payload([r#"CCSEL:2:"sets":["A"]}"#, "junk", r#"CCSEL:1:{"format":"cadcraft-selection","version":1,"#]).expect("joined");
        assert_eq!(d, Data { filters: Vec::new(), sets: vec!["A".into()] });
        assert_eq!(
            from_payload([r#"CCSEL:0001:{"format":"cadcraft-selection","version":1,"sets":["Z"]}"#]).map(|d| d.sets),
            Some(vec!["Z".to_string()])
        );
        // parts with the same number keep the order they came in (they join to text that is not JSON here)
        assert_eq!(from_payload(["CCSEL:2:B", "CCSEL:2:C", "CCSEL:1:A"]), None);
        for bad in [
            r#"CCSEL:1:{"format":"cadcraft-selection","version":2,"sets":["A"]}"#,
            r#"CCSEL:1:{"format":"other","version":1,"sets":["A"]}"#,
            "CCSEL:1:[1]",
            "CCSEL:1:null",
            "CCSEL:1:{bad",
            "CCSEL:12345678:{}",
            "CCSEL::{}",
            "CCSEL:x:{}",
            "ccsel:1:{}",
        ] {
            assert_eq!(from_payload([bad]), None, "{bad}");
        }
        assert_eq!(from_payload(std::iter::empty()), None);
        // neither list given: both empty; lists of the wrong kind are empty
        assert_eq!(from_payload([r#"CCSEL:1:{"format":"cadcraft-selection","version":1}"#]), Some(Data::default()));
        let d = from_payload([r#"CCSEL:1:{"format":"cadcraft-selection","version":1.0,"sets":"x","filters":[{"name":"a","op":"all"}]}"#])
            .expect("read");
        assert_eq!((d.filters.len(), d.sets.len()), (1, 0));
        // more text than the limit is refused before it is joined
        let part = format!("CCSEL:1:{}", "x".repeat(1_000_001));
        assert_eq!(from_payload([part.as_str(), part.as_str()]), None);
    }

    #[test]
    fn a_set_is_saved_changed_renamed_and_deleted() {
        let mut d = seeded();
        // ids that are not in the drawing are passed over; the name is cleaned
        assert_eq!(d.change("S", |d| save_set(d, "  Walls ", &[1, 2, 6, 99])), Ok(3));
        assert_eq!(sets(&d), [set("Walls", &[1, 2, 6])]);
        assert_eq!(names(&d), Some(json!(["Walls"])));
        assert_eq!(xd(&d, 1), Some(json!({"CADCRAFT_SELSET": [[1000, "Walls"]]})));
        assert_eq!(
            xd(&d, 6),
            Some(json!({"OTHER": [[1000, "keep"]], "CADCRAFT_SELSET": [[1000, "Walls"]]})),
            "other data stays, ours after it"
        );
        assert_eq!(d.undo_stack.len(), 2);
        // saving again under the name, whatever its case: exactly the new objects, the first spelling
        assert_eq!(d.change("S", |d| save_set(d, "WALLS", &[2, 3, 3])), Ok(2));
        assert_eq!(sets(&d), [set("Walls", &[2, 3])]);
        assert_eq!(xd(&d, 1), None, "an object that left has no empty record");
        assert_eq!(xd(&d, 6), Some(json!({"OTHER": [[1000, "keep"]]})));
        assert_eq!(d.change("S", |d| save_set(d, "Doors", &[3, 6])), Ok(2));
        assert_eq!(sets(&d), [set("Walls", &[2, 3]), set("Doors", &[3, 6])]);
        assert_eq!(xd(&d, 3), Some(json!({"CADCRAFT_SELSET": [[1000, "Walls"], [1000, "Doors"]]})));
        assert_eq!(names(&d), Some(json!(["Walls", "Doors"])));
        // nothing is saved without a name or an object
        let depth = d.undo_stack.len();
        assert_eq!(d.change("S", |d| save_set(d, "   ", &[1])), Ok(0));
        assert_eq!(d.change("S", |d| save_set(d, "X", &[])), Ok(0));
        assert_eq!(d.change("S", |d| save_set(d, "X", &[77])), Ok(0));
        assert_eq!(d.undo_stack.len(), depth, "and nothing is an undo step");
        assert_eq!(find_set(&d, " walls"), Some(SelSet { name: "Walls".into(), ids: vec![2, 3] }));
        assert_eq!(find_set(&d, "nope"), None);
        // add: one already in it, a repeat and a missing id do not count
        assert_eq!(d.change("S", |d| add_to_set(d, "walls", &[1, 2, 2, 99, 6])), Ok(Some(2)));
        assert_eq!(d.change("S", |d| add_to_set(d, "zzz", &[1])), Ok(None));
        assert_eq!(sets(&d), [set("Walls", &[1, 2, 3, 6]), set("Doors", &[3, 6])]);
        assert_eq!(xd(&d, 6), Some(json!({"OTHER": [[1000, "keep"]], "CADCRAFT_SELSET": [[1000, "Doors"], [1000, "Walls"]]})));
        assert_eq!(d.change("S", |d| remove_from_set(d, "WALLS", &[2, 5, 99])), Ok(Some(1)));
        assert_eq!(d.change("S", |d| remove_from_set(d, "zzz", &[1])), Ok(None));
        assert_eq!(sets(&d), [set("Walls", &[1, 3, 6]), set("Doors", &[3, 6])]);
        // rename: not onto another set, not to nothing; a change of case alone is a rename
        assert_eq!(d.change("S", |d| rename_set(d, "Walls", "doors")), Ok(false));
        assert_eq!(d.change("S", |d| rename_set(d, "Walls", " ")), Ok(false));
        assert_eq!(d.change("S", |d| rename_set(d, "q", "r")), Ok(false));
        assert_eq!(d.change("S", |d| rename_set(d, "walls", "WALLS")), Ok(true));
        assert_eq!(sets(&d), [set("WALLS", &[1, 3, 6]), set("Doors", &[3, 6])]);
        assert_eq!(names(&d), Some(json!(["WALLS", "Doors"])));
        assert_eq!(d.change("S", |d| rename_set(d, "walls", "Outer walls")), Ok(true));
        assert_eq!(sets(&d), [set("Outer walls", &[1, 3, 6]), set("Doors", &[3, 6])]);
        assert_eq!(xd(&d, 3), Some(json!({"CADCRAFT_SELSET": [[1000, "Outer walls"], [1000, "Doors"]]})), "the name keeps its place");
        // a set whose objects all left stays listed, and can be saved into again
        assert_eq!(d.change("S", |d| remove_from_set(d, "Doors", &[3, 6])), Ok(Some(2)));
        assert_eq!(sets(&d), [set("Outer walls", &[1, 3, 6]), set("Doors", &[])]);
        assert_eq!(d.change("S", |d| save_set(d, "doors", &[4])), Ok(1));
        assert_eq!(sets(&d), [set("Outer walls", &[1, 3, 6]), set("Doors", &[4])]);
        // delete: the objects stay, one undo step brings the set back
        assert_eq!(d.change("S", |d| delete_set(d, "outer WALLS")), Ok(true));
        assert_eq!(d.change("S", |d| delete_set(d, "outer WALLS")), Ok(false));
        assert_eq!(sets(&d), [set("Doors", &[4])]);
        assert_eq!(names(&d), Some(json!(["Doors"])));
        assert_eq!((xd(&d, 1), xd(&d, 6)), (None, Some(json!({"OTHER": [[1000, "keep"]]}))));
        assert_eq!(d.count(), 6);
        assert_eq!(d.undo_stack.len(), 11);
        d.undo();
        assert_eq!(sets(&d), [set("Outer walls", &[1, 3, 6]), set("Doors", &[4])]);
        assert_eq!(names(&d), Some(json!(["Outer walls", "Doors"])));
    }

    #[test]
    fn a_set_is_read_off_the_objects_even_when_the_list_does_not_name_it() {
        let mut d = Doc::new();
        d.load(&json!({
            "entities": [
                {"type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 1, "y2": 0, "xd": {"CADCRAFT_SELSET":
                    [[1000, "D\\U+00F6rr"], [1000, "dörr"], [1070, 3], [1000, "  "], "x", [1000, "B  b"], [1000, 7]]}},
                {"type": "line", "layer": "0", "x1": 0, "y1": 1, "x2": 1, "y2": 1, "xd": {"CADCRAFT_SELSET": "nope"}},
                {"type": "line", "layer": "0", "x1": 0, "y1": 2, "x2": 1, "y2": 2, "xd": {"CADCRAFT_SELSET":
                    [[1000, "b B"], [1000, "\\U+D83D\\U+DE00 smile"], [1000, "\\U+12 x \\u+0041 \\U+004g"]]}}
            ],
            "meta": {"selSets": ["Listed", "b b", "Listed", 5], "selFilters": [{"name": "F", "op": "all"}, {"name": "bad"}]},
            "layouts": [{"name": "Sheet", "paper": {"w": 100, "h": 100}, "entities": [
                {"type": "line", "layer": "0", "x1": 0, "y1": 0, "x2": 1, "y2": 0, "xd": {"CADCRAFT_SELSET": [[1000, "Listed"]]}}
            ]}]
        }));
        // a DXF escape is read back, a name counts once whatever its case, rows that are not names are passed over
        let of: Vec<Vec<String>> = d.entities().map(sets_of).collect();
        assert_eq!(of, [vec!["Dörr", "B b", "7"], vec![], vec!["b B", "😀 smile", "\\U+12 x \\u+0041 \\U+004g"]]);
        // load cleaned the two lists
        assert_eq!(names(&d), Some(json!(["Listed", "b b", "5"])));
        assert_eq!(list_filters(&d).iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["F"]);
        // the listed names first, in their order; then the ones only objects carry. The sheet's line is object 4.
        assert_eq!(
            sets(&d),
            [
                set("Listed", &[4]),
                set("b b", &[1, 3]),
                set("5", &[]),
                set("Dörr", &[1]),
                set("7", &[1]),
                set("😀 smile", &[3]),
                set("\\U+12 x \\u+0041 \\U+004g", &[3])
            ]
        );
        let listed = find_set(&d, "listed").expect("the set");
        assert!(here(&d, &listed).is_empty() && pickable(&d, &listed).is_empty(), "its one member is on the sheet");
        // saving over a set whose members are on a sheet: they leave it (every space is retagged)
        assert_eq!(d.change("S", |d| save_set(d, "LISTED", &[1])), Ok(1));
        assert_eq!(find_set(&d, "Listed").map(|s| s.ids), Some(vec![1]));
        let sheet = d.layouts.first().map(|l| l.space).expect("the sheet");
        assert_eq!(d.space_entities(sheet).next().and_then(|e| e.extra.get(XD_KEY).cloned()), None);
        // a viewport never joins
        let vp = d
            .change("v", |d| d.add_id(ent(json!({"type": "viewport", "x": 0, "y": 0, "w": 5, "h": 5, "cx": 0, "cy": 0, "scale": 1}))))
            .expect("added");
        assert_eq!(d.change("S", |d| save_set(d, "V", &[vp])), Ok(0));
        assert_eq!(d.change("S", |d| add_to_set(d, "listed", &[vp])), Ok(Some(0)));
        assert_eq!(names(&d), Some(json!(["Listed", "b b", "5"])));
    }

    #[test]
    fn what_keeps_a_member_out_of_reach_is_told_apart() {
        let mut d = seeded();
        d.change("x", |d| {
            for (id, layer) in [(1u64, "Off"), (2, "Frozen"), (3, "Locked")] {
                let mut e = d.get(id).cloned().ok_or(DocError::NotInChange)?;
                e.layer = Some(layer.into());
                d.update(id, e)?;
            }
            Ok(())
        })
        .expect("moved");
        for (name, key) in [("Off", "on"), ("Frozen", "frozen"), ("Locked", "locked")] {
            let mut patch = Obj::new();
            patch.insert(key.into(), Value::Bool(key != "on"));
            d.set_layer(name, &patch, false).expect("layer");
        }
        d.change("S", |d| save_set(d, "All", &[1, 2, 3, 4, 5])).expect("saved");
        let s = find_set(&d, "All").expect("the set");
        assert_eq!(out_of_reach(&d, &s), Reach { hidden: vec![], off: vec![1, 2], locked: vec![3] });
        assert_eq!(pickable(&d, &s), [4, 5]);
        assert_eq!(here(&d, &s), [1, 2, 3, 4, 5]);
    }

    /// A copy of object `id` (the reference's `{ ...doc.get(id), id: undefined, … }`), moved to `y`.
    fn copy_of(d: &Doc, id: u64, x2: f64) -> Entity {
        let mut e = d.get(id).cloned().expect("the object");
        e.id = None;
        if let crate::entity::Geo::Line(l) = &mut e.geo {
            l.x2 = x2;
        }
        e
    }

    #[test]
    fn copies_do_not_join_and_a_replacement_keeps_what_the_change_freed() {
        let mut d = seeded();
        d.change("S", |d| {
            save_set(d, "A", &[1, 2])?;
            save_set(d, "B", &[2])
        })
        .expect("saved");
        // a plain copy: the copies (7, 8) carry no name
        d.change("COPY", |d| {
            let (a, b) = (copy_of(d, 1, 10.0), copy_of(d, 2, 10.0));
            d.add(a)?;
            d.add(b)?;
            Ok(())
        })
        .expect("copied");
        assert_eq!(sets(&d), [set("A", &[1, 2]), set("B", &[2])]);
        assert_eq!((xd(&d, 7), xd(&d, 8)), (None, None));
        // object 2 replaced by two in one change: the first (9) keeps both names, the second (10) none
        d.change("REPLACE", |d| {
            let (a, b) = (copy_of(d, 2, 20.0), copy_of(d, 2, 30.0));
            d.remove(2)?;
            d.add(a)?;
            d.add(b)?;
            Ok(())
        })
        .expect("replaced");
        assert_eq!(sets(&d), [set("A", &[1, 9]), set("B", &[9])]);
        assert_eq!(xd(&d, 9), Some(json!({"CADCRAFT_SELSET": [[1000, "A"], [1000, "B"]]})));
        assert_eq!(xd(&d, 10), None);
        // an update is not a removal: the copy made beside it (11) joins nothing
        d.change("UPD+ADD", |d| {
            let (moved, copy) = (copy_of(d, 1, 11.0), copy_of(d, 1, 40.0));
            d.update(1, moved)?;
            d.add(copy)?;
            Ok(())
        })
        .expect("done");
        assert_eq!(sets(&d), [set("A", &[1, 9]), set("B", &[9])]);
        assert_eq!(xd(&d, 11), None);
        // added without a name and tagged in the same change: it stays (it was not added with one)
        d.change("ADD+TAG", |d| {
            let id = d.add_id(ent(json!({"type": "line", "x1": 0, "y1": 50, "x2": 1, "y2": 50})))?;
            add_to_set(d, "A", &[id])?;
            Ok(())
        })
        .expect("done");
        assert_eq!(sets(&d), [set("A", &[1, 9, 12]), set("B", &[9])]);
        // added with names and changed again in the same change: still a copy
        d.change("ADD+UPD", |d| {
            let id = d.add_id(copy_of(d, 1, 11.0))?;
            let again = copy_of(d, id, 99.0);
            d.update(id, again)?;
            Ok(())
        })
        .expect("done");
        assert_eq!(xd(&d, 13), None);
        assert_eq!(sets(&d), [set("A", &[1, 9, 12]), set("B", &[9])]);
        // changed and then removed in one change counts as one removal: of two new objects the first (14) keeps the name
        d.change("UPD+DEL+ADD", |d| {
            let (moved, a, b) = (copy_of(d, 1, 12.0), copy_of(d, 1, 70.0), copy_of(d, 1, 71.0));
            d.update(1, moved)?;
            d.remove(1)?;
            d.add(a)?;
            d.add(b)?;
            Ok(())
        })
        .expect("done");
        assert_eq!(sets(&d), [set("A", &[9, 12, 14]), set("B", &[9])]);
        assert_eq!((xd(&d, 14), xd(&d, 15)), (Some(json!({"CADCRAFT_SELSET": [[1000, "A"]]})), None));
        assert_eq!(d.undo_stack.len(), 8, "the hook's edits are part of each change's own step");
        // undo takes the replacement back whole (sorted: this tree's undo puts an erased object back last in the draw
        // order, the reference puts it back in its place)
        d.undo();
        let mut a = find_set(&d, "A").map(|s| s.ids).unwrap_or_default();
        a.sort_unstable();
        assert_eq!(a, [1, 9, 12]);
        assert_eq!(find_set(&d, "B").map(|s| s.ids), Some(vec![9]));
    }

    #[test]
    fn load_takes_the_files_lists_over_the_drawings_own() {
        let mut d = Doc::new();
        let own = json!({"selSets": ["m1"], "selFilters": [{"name": "mf", "op": "all"}]});
        // what the file's block said wins, list by list: no filters given there, so the drawing's own stay
        d.load(&json!({"entities": [], "meta": own, "selsetsData": {"sets": ["d1", "D1", ""], "filters": []}}));
        assert_eq!(names(&d), Some(json!(["d1"])));
        assert_eq!(d.meta.get(FILTERS_KEY), None, "an empty list leaves no key");
        d.load(&json!({"entities": [], "meta": own, "selsetsData": {"sets": []}}));
        assert_eq!(names(&d), None);
        assert_eq!(list_filters(&d).iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["mf"]);
        // a reader that keeps the block's lists in meta is read the same way, and the key does not stay
        let mut meta = own.clone();
        meta["selsetsData"] = json!({"sets": ["from the block"]});
        d.load(&json!({"entities": [], "meta": meta}));
        assert_eq!(names(&d), Some(json!(["from the block"])));
        assert_eq!(d.meta.get(DATA_KEY), None);
    }

    #[test]
    fn filters_are_saved_replaced_renamed_and_deleted() {
        let mut d = seeded();
        let depth = d.undo_stack.len();
        let long = json!({"name": "Long", "type": "line", "prop": "length", "op": ">", "value": 5});
        assert_eq!(d.change("F", |d| save_filter(d, &long)).map(|f| f.map(|f| f.name)), Ok(Some("Long".into())));
        assert_eq!(d.change("F", |d| save_filter(d, &json!({"name": "bad"}))), Ok(None));
        // the same name in another case replaces it where it stands, with the new spelling
        let short = json!({"name": "long", "type": "line", "prop": "length", "op": "<", "value": 5});
        assert!(d.change("F", |d| save_filter(d, &short)).is_ok_and(|f| f.is_some()));
        assert_eq!(
            d.meta.get(FILTERS_KEY),
            Some(&json!([{"name": "long", "apply": "all", "type": "line", "prop": "length", "op": "<", "value": 5.0, "exclude": false}]))
        );
        assert_eq!(d.undo_stack.len(), depth + 2, "a refused filter is no undo step");
        d.change("F", |d| save_filter(d, &json!({"name": "InSel", "apply": "sel", "type": "any", "op": "all"}))).expect("saved");
        assert_eq!(find_filter(&d, " LONG ").map(|f| f.op), Some("<".into()));
        assert_eq!(find_filter(&d, "x"), None);
        assert_eq!(d.change("F", |d| rename_filter(d, "long", "InSel")), Ok(false));
        assert_eq!(d.change("F", |d| rename_filter(d, "long", " ")), Ok(false));
        assert_eq!(d.change("F", |d| rename_filter(d, "zzz", "q")), Ok(false));
        assert_eq!(d.change("F", |d| rename_filter(d, "LONG", "Short")), Ok(true));
        assert_eq!(list_filters(&d).iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["Short", "InSel"]);
        assert_eq!(d.change("F", |d| delete_filter(d, "short")), Ok(true));
        assert_eq!(d.change("F", |d| delete_filter(d, "short")), Ok(false));
        assert_eq!(list_filters(&d).iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["InSel"]);
    }

    #[test]
    fn a_drawing_holds_500_filters_and_500_sets() {
        let mut d = Doc::new();
        d.change("F", |d| {
            for i in 0..500 {
                save_filter(d, &json!({"name": format!("f{i}"), "op": "all"}))?;
            }
            Ok(())
        })
        .expect("saved");
        assert_eq!(d.change("F", |d| save_filter(d, &json!({"name": "one more", "op": "all"}))), Ok(None), "the list is full");
        // one that is there can still be replaced
        let again = d.change("F", |d| save_filter(d, &json!({"name": "F7", "op": "all", "type": "line"}))).expect("in a change");
        assert_eq!(again.map(|f| f.typ), Some("line".into()));
        assert_eq!(list_filters(&d).len(), 500);
        let mut d = Doc::new();
        d.change("S", |d| {
            let id = d.add_id(ent(json!({"type": "line", "x1": 0, "y1": 0, "x2": 1, "y2": 0})))?;
            for i in 0..500 {
                save_set(d, &format!("s{i}"), &[id])?;
            }
            Ok(())
        })
        .expect("saved");
        assert_eq!(d.change("S", |d| save_set(d, "one more", &[1])), Ok(0), "no 501st set");
        assert_eq!(d.change("S", |d| save_set(d, "S7", &[1])), Ok(1), "one that is there can be saved again");
        assert_eq!(list_sets(&d).len(), 500);
        assert_eq!(d.get(1).map(|e| sets_of(e).len()), Some(500));
    }
}
