//! groups.js (CadCraft 0.17.0, ORS.8): named object groups. No DOM.
//!
//! A group is a name some objects of one space share. Each member carries it in extended data: `e.xd.CADCRAFT_GROUP =
//! [[1000, name], [1070, flags], [1000, "=" + description], …]` (three rows per group; flags bit 1 = selectable). Kept on the
//! objects, a group follows undo, erase and copy by itself. Names starting with `*` are unnamed groups (`*A1` …); 2D regions use
//! `*R…` (region2d.js).
//!
//! JS `listGroups(doc, map)` is [`list_groups`] (a space instead of the map; the reference caches by document version, the
//! result is the same). `groupCopyHook` is [`group_copy_hook`] (install it with [`install`]).

use std::sync::Mutex;
use std::sync::atomic::{AtomicI32, Ordering};

use serde_json::{Value, json};

use crate::doc::{Doc, DocError, EntOp, MODEL, SpaceId};
use crate::entity::Entity;
use crate::js;

pub const APP: &str = "CADCRAFT_GROUP";

fn bad_char(c: char) -> bool {
    matches!(c, '<' | '>' | '/' | '\\' | '"' | ':' | ';' | '?' | '*' | '|' | ',' | '=' | '`')
}

/// A group an object is in: `{ name, selectable, desc }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: String,
    pub selectable: bool,
    pub desc: String,
}

/// A group of one space: `{ name, desc, selectable, ids }` (members in drawing order).
#[derive(Clone, Debug, PartialEq)]
pub struct SpaceGroup {
    pub name: String,
    pub desc: String,
    pub selectable: bool,
    pub ids: Vec<u64>,
}

fn code_of(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_array).and_then(|a| a.first()).and_then(Value::as_f64)
}
fn second(v: Option<&Value>) -> Option<&Value> {
    v.and_then(Value::as_array).and_then(|a| a.get(1))
}

/// `groupsOf(e)`: the groups an object is in.
pub fn groups_of(e: &Entity) -> Vec<Group> {
    let Some(rows) = e.extra.get("xd").and_then(|x| x.get(APP)).and_then(Value::as_array) else { return Vec::new() };
    let mut out: Vec<Group> = Vec::new();
    let mut i = 0usize;
    while i < rows.len() {
        let r = rows.get(i);
        let name = if code_of(r) == Some(1000.0) { second(r).and_then(Value::as_str).filter(|s| !s.is_empty()) } else { None };
        i += 1;
        let Some(name) = name else { continue };
        let mut g = Group { name: name.to_string(), selectable: true, desc: String::new() };
        if code_of(rows.get(i)) == Some(1070.0) {
            g.selectable = flag_bit(second(rows.get(i)));
            i += 1;
            if code_of(rows.get(i)) == Some(1000.0) {
                let s = second(rows.get(i)).map(js::to_js_string).unwrap_or_default();
                if let Some(d) = s.strip_prefix('=') {
                    g.desc = d.to_string();
                    i += 1;
                }
            }
        }
        if !out.iter().any(|o| o.name == g.name) {
            out.push(g);
        }
    }
    out
}
/// JS `!!(v & 1)`.
fn flag_bit(v: Option<&Value>) -> bool {
    let n = v.map_or(0.0, js::to_number);
    js::int32(n).rem_euclid(2.0) == 1.0
}

fn rows_for(list: &[Group]) -> Value {
    Value::Array(
        list.iter()
            .flat_map(|g| {
                [
                    json!([1000, js::slice16(&g.name, 250)]),
                    json!([1070, if g.selectable { 1 } else { 0 }]),
                    json!([1000, format!("={}", js::slice16(&g.desc, 249))]),
                ]
            })
            .collect(),
    )
}

/// `withGroups(e, list)`: the object with its groups set to `list` ([] takes the data away; "in no group, CadCraft says": a file's
/// own GROUP object that still lists the object is not read back in).
pub fn with_groups(e: &Entity, list: &[Group]) -> Entity {
    let mut xd = e.extra.get("xd").and_then(Value::as_object).cloned().unwrap_or_default();
    if !list.is_empty() {
        xd.insert(APP.into(), rows_for(list));
    } else if xd.contains_key(APP) {
        xd.insert(APP.into(), json!([[1070, 0]]));
    }
    let mut o = e.clone();
    if xd.is_empty() {
        o.extra.remove("xd");
    } else {
        o.extra.insert("xd".into(), Value::Object(xd));
    }
    o
}
pub fn in_group(e: &Entity, name: &str) -> bool {
    groups_of(e).iter().any(|g| g.name == name)
}

/// `listGroups(doc, map)`: every group of a space, in order of first member.
pub fn list_groups(doc: &Doc, space: SpaceId) -> Vec<SpaceGroup> {
    let mut groups: Vec<SpaceGroup> = Vec::new();
    for e in doc.space_entities(space) {
        if !e.extra.get("xd").is_some_and(|x| x.get(APP).is_some_and(|v| js::truthy(Some(v)))) {
            continue;
        }
        let Some(id) = e.id else { continue };
        for g in groups_of(e) {
            match groups.iter_mut().find(|x| x.name == g.name) {
                Some(x) => x.ids.push(id),
                None => groups.push(SpaceGroup { name: g.name, desc: g.desc, selectable: g.selectable, ids: vec![id] }),
            }
        }
    }
    groups
}
/// `listGroups(doc)` for the open space.
pub fn list_groups_open(doc: &Doc) -> Vec<SpaceGroup> {
    list_groups(doc, doc.space)
}

/// `findGroup(doc, name, map)`: the group's own spelling of a name (compared upper-cased, trimmed).
pub fn find_group(doc: &Doc, name: &str, space: SpaceId) -> Option<String> {
    let u = js::trim(name).to_uppercase();
    list_groups(doc, space).into_iter().map(|g| g.name).find(|k| k.to_uppercase() == u)
}

/// `nameProblem(doc, name, map)`: None | "empty" | "chars" | "exists".
pub fn name_problem(doc: &Doc, name: &str, space: SpaceId) -> Option<&'static str> {
    let n = js::trim(name);
    if n.is_empty() {
        return Some("empty");
    }
    if n.encode_utf16().count() > 250 || n.chars().any(|c| bad_char(c) || js::is_ws(c)) {
        return Some("chars");
    }
    if find_group(doc, n, space).is_some() {
        return Some("exists");
    }
    None
}

/// `unnamedName(doc, prefix, map)`: the first free `prefix + n`.
pub fn unnamed_name(doc: &Doc, prefix: &str, space: SpaceId) -> String {
    let have: std::collections::HashSet<String> = list_groups(doc, space).into_iter().map(|g| g.name.to_uppercase()).collect();
    let mut i: u64 = 1;
    loop {
        let n = format!("{prefix}{i}");
        if !have.contains(&n.to_uppercase()) {
            return n;
        }
        i += 1;
    }
}

/// `makeGroup(doc, name, ids, { desc, selectable }, map)` (inside `doc.change`) → members.
pub fn make_group(doc: &mut Doc, name: &str, ids: &[u64], desc: &str, selectable: bool, space: SpaceId) -> Result<usize, DocError> {
    let mut n = 0;
    for &id in ids {
        let Some(e) = doc.get_in(space, id).cloned() else { continue };
        if e.typ() == "viewport" {
            continue;
        }
        let mut list: Vec<Group> = groups_of(&e).into_iter().filter(|g| g.name != name).collect();
        list.push(Group { name: name.to_string(), selectable, desc: desc.to_string() });
        doc.update_in(id, with_groups(&e, &list), space)?;
        n += 1;
    }
    Ok(n)
}
/// `ungroup(doc, name, map)`: take the group apart, its objects stay → members it had.
pub fn ungroup(doc: &mut Doc, name: &str, space: SpaceId) -> Result<usize, DocError> {
    let Some(g) = list_groups(doc, space).into_iter().find(|g| g.name == name) else { return Ok(0) };
    for &id in &g.ids {
        if let Some(e) = doc.get_in(space, id).cloned() {
            let list: Vec<Group> = groups_of(&e).into_iter().filter(|x| x.name != name).collect();
            doc.update_in(id, with_groups(&e, &list), space)?;
        }
    }
    Ok(g.ids.len())
}
/// `addToGroup(doc, name, ids, map)`.
pub fn add_to_group(doc: &mut Doc, name: &str, ids: &[u64], space: SpaceId) -> Result<usize, DocError> {
    let Some(g) = list_groups(doc, space).into_iter().find(|g| g.name == name) else { return Ok(0) };
    let fresh: Vec<u64> = ids.iter().copied().filter(|id| !g.ids.contains(id)).collect();
    make_group(doc, name, &fresh, &g.desc, g.selectable, space)
}
/// `removeFromGroup(doc, name, ids, map)`.
pub fn remove_from_group(doc: &mut Doc, name: &str, ids: &[u64], space: SpaceId) -> Result<usize, DocError> {
    let mut n = 0;
    for &id in ids {
        if let Some(e) = doc.get_in(space, id).cloned()
            && in_group(&e, name)
        {
            let list: Vec<Group> = groups_of(&e).into_iter().filter(|x| x.name != name).collect();
            doc.update_in(id, with_groups(&e, &list), space)?;
            n += 1;
        }
    }
    Ok(n)
}
/// `setGroupInfo(doc, name, { rename, desc, selectable }, map)` → members.
pub fn set_group_info(
    doc: &mut Doc,
    name: &str,
    rename: Option<&str>,
    desc: Option<&str>,
    selectable: Option<bool>,
    space: SpaceId,
) -> Result<usize, DocError> {
    let Some(g) = list_groups(doc, space).into_iter().find(|g| g.name == name) else { return Ok(0) };
    for &id in &g.ids {
        if let Some(e) = doc.get_in(space, id).cloned() {
            let list: Vec<Group> = groups_of(&e)
                .into_iter()
                .map(|x| {
                    if x.name != name {
                        x
                    } else {
                        Group {
                            name: rename.unwrap_or(&x.name).to_string(),
                            desc: desc.map_or_else(|| g.desc.clone(), str::to_string),
                            selectable: selectable.unwrap_or(g.selectable),
                        }
                    }
                })
                .collect();
            doc.update_in(id, with_groups(&e, &list), space)?;
        }
    }
    Ok(g.ids.len())
}
/// `renameGroup(doc, name, to, map)`.
pub fn rename_group(doc: &mut Doc, name: &str, to: &str, space: SpaceId) -> Result<usize, DocError> {
    set_group_info(doc, name, Some(to), None, None, space)
}

static STYLE: AtomicI32 = AtomicI32::new(1);
/// `pickStyle()`: 0 = a click selects one object, 1 = its whole group (the start setting).
pub fn pick_style() -> i32 {
    STYLE.load(Ordering::Relaxed)
}
/// `setPickStyle(n)` (`n & 1`) → the new style.
pub fn set_pick_style(n: i32) -> i32 {
    let s = n & 1;
    STYLE.store(s, Ordering::Relaxed);
    s
}

/// `clickGroups(e)`: the groups that make a click on this object select more than it (its selectable groups while pickStyle() is 1,
/// without a 2D region's own group `*R…`).
pub fn click_groups(e: &Entity) -> Vec<Group> {
    if pick_style() & 1 == 0 {
        return Vec::new();
    }
    groups_of(e).into_iter().filter(|g| g.selectable && !g.name.starts_with("*R")).collect()
}

/// A pass of `expandHooks`: more objects that belong together (`(doc, ids, space) → ids`).
pub type ExpandHook = fn(&Doc, Vec<u64>, SpaceId) -> Vec<u64>;
static EXPAND_HOOKS: Mutex<Vec<ExpandHook>> = Mutex::new(Vec::new());
/// `expandHooks.add(h)` (a hook added twice runs once).
pub fn add_expand_hook(h: ExpandHook) {
    if let Ok(mut g) = EXPAND_HOOKS.lock()
        && !g.iter().any(|x| std::ptr::fn_addr_eq(*x, h))
    {
        g.push(h);
    }
}

/// `expandGroups(doc, ids, map)`: the selection grown by group (while pickStyle() is 1), then by every expand hook.
pub fn expand_groups(doc: &Doc, ids: &[u64], space: SpaceId) -> Vec<u64> {
    let mut list = groups_only(doc, ids, space);
    let hooks: Vec<ExpandHook> = EXPAND_HOOKS.lock().map(|g| g.clone()).unwrap_or_default();
    for h in hooks {
        list = h(doc, list, space);
    }
    list
}
/// `groupsOnly(doc, ids, map)`: every object picked brings the rest of its selectable groups (only while pickStyle() is 1).
pub fn groups_only(doc: &Doc, ids: &[u64], space: SpaceId) -> Vec<u64> {
    let list: Vec<u64> = ids.to_vec();
    if pick_style() & 1 == 0 || list.is_empty() {
        return list;
    }
    let mut groups: Option<Vec<SpaceGroup>> = None;
    let mut out: Vec<u64> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for &id in &list {
        if seen.insert(id) {
            out.push(id);
        }
    }
    for &id in &list {
        let Some(e) = doc.get_in(space, id) else { continue };
        if !e.extra.get("xd").is_some_and(|x| x.get(APP).is_some_and(|v| js::truthy(Some(v)))) {
            continue;
        }
        let all = groups.get_or_insert_with(|| list_groups(doc, space));
        for g in groups_of(e) {
            if let Some(gg) = all.iter().find(|x| x.name == g.name)
                && gg.selectable
            {
                for &m in &gg.ids {
                    if doc.get_in(space, m).is_some_and(|o| doc.editable(o)) && seen.insert(m) {
                        out.push(m);
                    }
                }
            }
        }
    }
    out
}

static FRESH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// The stand-in for JS `Math.random().toString(36).slice(2, 10)`: eight base-36 characters, new on every call.
fn random_suffix() -> String {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mut x = u64::try_from(t & u128::from(u64::MAX)).unwrap_or(0)
        ^ FRESH.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 31;
    let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut s = String::new();
    for _ in 0..8 {
        let d = usize::try_from(x % 36).unwrap_or(0);
        s.push(char::from(digits.get(d).copied().unwrap_or(b'0')));
        x /= 36;
        x ^= x << 7;
    }
    s
}

/// `groupCopyHook(doc, ops)`: when a change adds as many members of a group as the group had (once or several times over: COPY,
/// COPY's Array, MIRROR, paste), each full set becomes a new unnamed group, so a copy of a group is a group of its own. A lone
/// piece added with the group's name (TRIM cutting a member in two, a copy of one member) stays in the group.
pub fn group_copy_hook(doc: &mut Doc, ops: &[EntOp]) -> Result<(), DocError> {
    // space → name → [entity] (in order of first sight)
    let mut added: Vec<(SpaceId, Vec<(String, Vec<Entity>)>)> = Vec::new();
    for op in ops {
        if op.before.is_some() {
            continue;
        }
        let Some(after) = &op.after else { continue };
        if !after.extra.get("xd").is_some_and(|x| x.get(APP).is_some_and(|v| js::truthy(Some(v)))) {
            continue;
        }
        if doc.get_in(op.space, op.id) != Some(after) {
            continue;
        }
        let si = match added.iter().position(|(s, _)| *s == op.space) {
            Some(i) => i,
            None => {
                added.push((op.space, Vec::new()));
                added.len() - 1
            }
        };
        let Some((_, by)) = added.get_mut(si) else { continue };
        for g in groups_of(after) {
            match by.iter_mut().find(|(n, _)| *n == g.name) {
                Some((_, v)) => v.push(after.clone()),
                None => by.push((g.name, vec![after.clone()])),
            }
        }
    }
    for (space, by) in added {
        let is_space = space == MODEL || doc.layouts.iter().any(|l| l.space == space);
        if !is_space {
            continue;
        }
        let all = list_groups(doc, space);
        for (name, ents) in by {
            let Some(g) = all.iter().find(|g| g.name == name) else { continue };
            let before = g.ids.len().saturating_sub(ents.len());
            if before < 1 || ents.len() % before != 0 {
                continue;
            }
            let mut taken: std::collections::HashSet<String> = list_groups(doc, space).into_iter().map(|g| g.name.to_uppercase()).collect();
            for chunk in ents.chunks(before) {
                let prefix = if name.starts_with("*R") { "*R" } else { "*A" };
                let mut i: u64 = 1;
                let fresh = loop {
                    let f = if prefix == "*R" { format!("{prefix}{}", random_suffix()) } else { format!("{prefix}{i}") };
                    if !taken.contains(&f.to_uppercase()) {
                        break f;
                    }
                    i += 1;
                };
                taken.insert(fresh.to_uppercase());
                for e in chunk {
                    let Some(id) = e.id else { continue };
                    let Some(cur) = doc.get_in(space, id).cloned() else { continue };
                    let list: Vec<Group> =
                        groups_of(&cur).into_iter().map(|g| if g.name == name { Group { name: fresh.clone(), ..g } } else { g }).collect();
                    doc.update_in(id, with_groups(&cur, &list), space)?;
                }
            }
        }
    }
    Ok(())
}

/// `Doc.editHooks.add(groupCopyHook)` (once).
pub fn install() {
    crate::doc::install_op_hook(group_copy_hook);
}

// ---------------------------------------------------------------------------
// Files

fn is_hex_handle(s: &str) -> bool {
    !s.is_empty() && s.len() <= 16 && s.bytes().all(|b| b.is_ascii_digit() || (b'A'..=b'F').contains(&b))
}

/// A file's group: `{ h, desc, selectable, handles }`.
#[derive(Clone, Debug, PartialEq)]
pub struct FileGroup {
    pub h: String,
    pub desc: String,
    pub selectable: bool,
    pub handles: Vec<String>,
}

/// `fileGroupFromDxf(pairs, decode)`: a DXF GROUP object's `[code, value]` pairs.
pub fn file_group_from_dxf(pairs: &[(i64, String)], decode: &dyn Fn(&str) -> String) -> FileGroup {
    let one = |c: i64| pairs.iter().find(|q| q.0 == c).map(|q| js::trim(&q.1).to_string()).unwrap_or_default();
    let k = pairs.iter().position(|q| q.0 == 100 && js::trim(&q.1) == "AcDbGroup");
    let own = match k {
        Some(k) => pairs.get(k..).unwrap_or(&[]),
        None => pairs,
    };
    let desc = decode(&own.iter().find(|q| q.0 == 300).map(|q| q.1.clone()).unwrap_or_default());
    let sel = own.iter().find(|q| q.0 == 71).map_or_else(|| "1".to_string(), |q| q.1.clone());
    FileGroup {
        h: one(5).to_uppercase(),
        desc,
        selectable: js::trim(&sel) != "0",
        handles: own.iter().filter(|q| q.0 == 340).map(|q| js::trim(&q.1).to_uppercase()).filter(|x| is_hex_handle(x)).collect(),
    }
}

/// handle (upper case) → the groups the file lists it in.
type ByHandle = Vec<(String, Vec<Group>)>;
fn by_handle(groups: &[FileGroup], name_of: &dyn Fn(&FileGroup) -> Option<String>) -> ByHandle {
    let mut map: ByHandle = Vec::new();
    for g in groups {
        let Some(name) = name_of(g).filter(|n| !n.is_empty()) else { continue };
        if g.handles.is_empty() {
            continue;
        }
        for h in &g.handles {
            let k = h.to_uppercase();
            let i = match map.iter().position(|(x, _)| *x == k) {
                Some(i) => i,
                None => {
                    map.push((k, Vec::new()));
                    map.len() - 1
                }
            };
            if let Some((_, l)) = map.get_mut(i)
                && !l.iter().any(|x| x.name == name)
            {
                l.push(Group { name: name.clone(), desc: g.desc.clone(), selectable: g.selectable });
            }
        }
    }
    map
}
fn tag(e: &mut Entity, list: &[Group]) {
    if e.extra.get("xd").and_then(Value::as_object).is_some_and(|x| x.contains_key(APP)) {
        return;
    }
    let mut xd = e.extra.get("xd").and_then(Value::as_object).cloned().unwrap_or_default();
    xd.insert(APP.into(), rows_for(list));
    e.extra.insert("xd".into(), Value::Object(xd));
}
fn dict_names(dicts: &[Vec<(String, String)>]) -> Vec<(String, String)> {
    // upper-cased GROUP handle → dictionary key (the first one wins)
    let mut names: Vec<(String, String)> = Vec::new();
    for d in dicts {
        for (k, v) in d {
            let u = v.to_uppercase();
            if !names.iter().any(|(x, _)| *x == u) {
                names.push((u, k.clone()));
            }
        }
    }
    names
}
fn handle_of(e: &Entity) -> Option<String> {
    e.extra.get("handle").and_then(Value::as_str).map(str::to_string)
}

/// `applyFileGroups(ents, groups, dictByH)`: objects read from a DXF (each with its `handle`) get the groups the file's GROUP objects
/// list them in (names from the dictionaries: key → GROUP handle, one list of pairs per dictionary) → objects tagged.
pub fn apply_file_groups(ents: &mut [Entity], groups: &[FileGroup], dict_by_h: &[Vec<(String, String)>]) -> usize {
    if groups.is_empty() {
        return 0;
    }
    let names = dict_names(dict_by_h);
    let map = by_handle(groups, &|g| names.iter().find(|(h, _)| *h == g.h).map(|(_, k)| k.clone()));
    let mut n = 0;
    for e in ents.iter_mut() {
        let Some(h) = handle_of(e) else { continue };
        let u = h.to_uppercase();
        if let Some((_, l)) = map.iter().find(|(k, _)| *k == u) {
            tag(e, l);
            n += 1;
        }
    }
    n
}

/// The function `groupTagger(objects)` returns.
pub struct GroupTagger {
    map: ByHandle,
}
impl GroupTagger {
    /// `(entity, handle) => void`: tag the converted object by the handle of the file entity it came from.
    pub fn tag(&self, e: &mut Entity, handle: &str) {
        if let Some((_, l)) = self.map.iter().find(|(k, _)| *k == handle.to_uppercase()) {
            tag(e, l);
        }
    }
}
fn js_str(v: Option<&Value>) -> String {
    v.map(js::to_js_string).unwrap_or_default()
}
/// `groupTagger(objects)` (dwg/read.js objects: GROUP `{ handle, name, selectable, entities }`, DICTIONARY `{ entries }`) → None when the
/// file has no groups (or none that name an object).
pub fn group_tagger(objects: &[Value]) -> Option<GroupTagger> {
    let groups: Vec<&Value> = objects
        .iter()
        .filter(|o| {
            o.get("type").and_then(Value::as_str) == Some("GROUP")
                && o.get("entities").and_then(Value::as_array).is_some_and(|a| !a.is_empty())
        })
        .collect();
    if groups.is_empty() {
        return None;
    }
    let mut dicts: Vec<Vec<(String, String)>> = Vec::new();
    for o in objects {
        let is_dict = o.get("type").is_some_and(|t| js::to_js_string(t).contains("DICTIONARY"));
        if let (true, Some(en)) = (is_dict, o.get("entries").and_then(Value::as_object)) {
            dicts.push(en.iter().map(|(k, v)| (k.clone(), js::to_js_string(v))).collect());
        }
    }
    let names = dict_names(&dicts);
    let fgs: Vec<FileGroup> = groups
        .iter()
        .map(|o| FileGroup {
            h: js_str(o.get("handle")).to_uppercase(),
            desc: o.get("name").filter(|n| js::truthy(Some(n))).map(js::to_js_string).unwrap_or_default(),
            selectable: !matches!(o.get("selectable"), Some(Value::Bool(false)))
                && o.get("selectable").and_then(Value::as_f64) != Some(0.0),
            handles: o.get("entities").and_then(Value::as_array).map(|a| a.iter().map(js::to_js_string).collect()).unwrap_or_default(),
        })
        .collect();
    let map = by_handle(&fgs, &|g| names.iter().find(|(h, _)| *h == g.h).map(|(_, k)| k.clone()));
    if map.is_empty() { None } else { Some(GroupTagger { map }) }
}

/// A group to write as a GROUP object.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupObject {
    pub h: String,
    pub name: String,
    pub desc: String,
    pub unnamed: bool,
    pub selectable: bool,
    pub handles: Vec<String>,
}
/// `groupObjects(doc, newHandle)`: the drawing's groups as GROUP objects to write (DXF 2000): members by the handles the writer gave
/// them. Names are unique across spaces.
pub fn group_objects(doc: &Doc, new_handle: &mut dyn FnMut() -> String) -> Vec<GroupObject> {
    let mut out = Vec::new();
    let mut taken: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut spaces: Vec<SpaceId> = vec![MODEL];
    spaces.extend(doc.layouts.iter().map(|l| l.space));
    for s in spaces {
        for g in list_groups(doc, s) {
            let handles: Vec<String> =
                g.ids.iter().filter_map(|id| doc.get_in(s, *id).and_then(handle_of)).filter(|h| is_hex_handle(h)).collect();
            if handles.is_empty() {
                continue;
            }
            let mut name = g.name.clone();
            let mut i = 2;
            while taken.contains(&name.to_uppercase()) {
                name = format!("{}_{i}", g.name);
                i += 1;
            }
            taken.insert(name.to_uppercase());
            out.push(GroupObject {
                h: new_handle(),
                unnamed: g.name.starts_with('*'),
                desc: g.desc.clone(),
                selectable: g.selectable,
                name,
                handles,
            });
        }
    }
    out
}
