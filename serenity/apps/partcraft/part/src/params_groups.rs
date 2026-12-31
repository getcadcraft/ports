//! params-groups.js (0.15 MW.673, 0.17.0): named groups of PartCraft's parameters.
//!
//! `part.paramGroups = [{ name, folded?, parent? }]` are the groups in the order they are shown (absent when there are none);
//! `part.params.vars[i].group = "<name>"` is the group a parameter is in (absent for a main, ungrouped one). The data keeps the order the
//! parameters were added in; [`arrange`] says how they are listed: the main ones first, then each group, favourites first inside each
//! block. A group may carry a `parent` (another group's name), up to 3 levels, for order and finding only (0.16 MW.1119). With
//! `part.paramGroupPrefix` a parameter's name carries its group's path (`frame_door_width`, 0.16 MW.1404).
//!
//! The part is JSON and is changed in place, as in the JS; a function that answers `bool` says whether it changed anything.

use crate::{js, jv, params};
use serde_json::Value;
use unicode_normalization::UnicodeNormalization;

pub const MAX_GROUPS: usize = 100;
pub const NAME_MAX: usize = 40;
pub const MAX_DEPTH: usize = 3;

/// `cleanName(s)`: a group name from text: control characters dropped, trimmed, at most 40 units, trimmed (a non-string is '').
pub fn clean_name(s: Option<&Value>) -> String {
    match s.and_then(Value::as_str) {
        Some(s) => {
            let kept: String = s.chars().filter(|&c| !(c <= '\u{1f}' || c == '\u{7f}')).collect();
            js::trim(&js::slice16(js::trim(&kept), NAME_MAX)).to_string()
        }
        None => String::new(),
    }
}

fn groups_of(part: &Value) -> &[Value] {
    jv::arr(part.get("paramGroups"))
}
fn groups_mut(part: &mut Value) -> Option<&mut Vec<Value>> {
    part.get_mut("paramGroups").and_then(Value::as_array_mut)
}
fn vars_mut(part: &mut Value) -> Option<&mut Vec<Value>> {
    part.get_mut("params").and_then(|p| p.get_mut("vars")).and_then(Value::as_array_mut)
}
fn vars_of(part: &Value) -> &[Value] {
    jv::arr(part.get("params").and_then(|p| p.get("vars")))
}
fn gname(g: &Value) -> &str {
    g.get("name").and_then(Value::as_str).unwrap_or("")
}
fn has(groups: &[Value], name: &str) -> bool {
    groups.iter().any(|g| gname(g) == name)
}
fn same(a: &str, b: &str) -> bool {
    js::lower(a) == js::lower(b)
}
fn position(groups: &[Value], name: &str) -> Option<usize> {
    groups.iter().position(|g| gname(g) == name)
}
/// `parentIn(groups, g)`: the index of the group `groups[i]` is inside.
fn parent_in(groups: &[Value], i: usize) -> Option<usize> {
    let p = groups.get(i)?.get("parent").filter(|p| jv::truthy(Some(p)))?.as_str()?;
    position(groups, p)
}

/// `treeOk(groups)`: true when no group is its own ancestor and no chain is deeper than MAX_DEPTH.
fn tree_ok(groups: &[Value]) -> bool {
    for g in 0..groups.len() {
        let (mut n, mut c) = (1, g);
        while let Some(p) = parent_in(groups, c) {
            n += 1;
            if p == g || n > MAX_DEPTH {
                return false;
            }
            c = p;
        }
    }
    true
}

/// `readGroups(raw, vars, rawVars)`: the file's list, cleaned, and each parameter's `group` taken from the file's own variables
/// (params.js keeps none); a group a parameter names but the list lacks is added. `vars` is changed in place.
pub fn read_groups(raw: Option<&Value>, vars: &mut [Value], raw_vars: Option<&Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let list: Vec<&Value> = raw.and_then(Value::as_array).map(|a| a.iter().take(MAX_GROUPS * 2).collect()).unwrap_or_default();
    let add = |out: &mut Vec<Value>, name: String, folded: bool| {
        if out.len() < MAX_GROUPS && !name.is_empty() && !out.iter().any(|g| same(gname(g), &name)) {
            out.push(if folded {
                jv::obj(vec![("name", name.into()), ("folded", Value::Bool(true))])
            } else {
                jv::obj(vec![("name", name.into())])
            });
        }
    };
    for g in &list {
        add(&mut out, clean_name(g.get("name")), g.get("folded") == Some(&Value::Bool(true)));
    }
    let mut parent_words: Vec<(String, String)> = Vec::new();
    for g in &list {
        let (n, p) = (clean_name(g.get("name")), clean_name(g.get("parent")));
        if !n.is_empty() && !p.is_empty() {
            let key = js::lower(&n);
            match parent_words.iter_mut().find(|(k, _)| *k == key) {
                Some(e) => e.1 = p,
                None => parent_words.push((key, p)),
            }
        }
    }
    let said = jv::arr(raw_vars);
    for v in vars.iter_mut() {
        let own = v.get("name").cloned();
        let from_file =
            said.iter().rev().find(|s| jv::strict_eq(s.get("name"), own.as_ref())).and_then(|s| s.get("group")).filter(|g| !g.is_null());
        let name = clean_name(from_file.or_else(|| v.get("group")));
        if name.is_empty() {
            jv::del(v, "group");
            continue;
        }
        add(&mut out, name.clone(), false);
        match out.iter().find(|x| same(gname(x), &name)).map(|g| gname(g).to_string()) {
            Some(g) => jv::set(v, "group", g.into()),
            None => jv::del(v, "group"),
        }
    }
    for i in 0..out.len() {
        let key = js::lower(out.get(i).map_or("", |g| gname(g)));
        let Some(w) = parent_words.iter().find(|(k, _)| *k == key).map(|(_, p)| p.clone()) else { continue };
        let Some(p) = out.iter().position(|x| same(gname(x), &w)) else { continue };
        if p == i {
            continue;
        }
        let pname = out.get(p).map_or(String::new(), |g| gname(g).to_string());
        if let Some(g) = out.get_mut(i) {
            jv::set(g, "parent", pname.into());
        }
        if !tree_ok(&out)
            && let Some(g) = out.get_mut(i)
        {
            jv::del(g, "parent");
        }
    }
    out
}

/// `parentOf(part, name)`: the name of the group `name` is inside, or None.
pub fn parent_of(part: &Value, name: &str) -> Option<String> {
    let gs = groups_of(part);
    let i = position(gs, name)?;
    parent_in(gs, i).and_then(|p| gs.get(p)).map(|g| gname(g).to_string())
}
/// `childrenOf(part, name)`.
pub fn children_of(part: &Value, name: &str) -> Vec<String> {
    groups_of(part).iter().filter(|g| g.get("parent").and_then(Value::as_str) == Some(name)).map(|g| gname(g).to_string()).collect()
}
/// `depthOf(part, name)`: 1 for a top group, 2 inside one, 3 inside that; 0 for a name that is no group.
pub fn depth_of(part: &Value, name: &str) -> usize {
    let gs = groups_of(part);
    let (mut g, mut n) = (position(gs, name), 0);
    while let Some(i) = g {
        if n > MAX_DEPTH + 1 {
            break;
        }
        n += 1;
        g = parent_in(gs, i);
    }
    n
}
/// `pathOf(part, name)`: `["Frame", "Legs"]` for Legs inside Frame (the group last).
pub fn path_of(part: &Value, name: &str) -> Vec<String> {
    let gs = groups_of(part);
    let mut out: Vec<String> = Vec::new();
    let mut g = position(gs, name);
    while let Some(i) = g {
        if out.len() > MAX_DEPTH {
            break;
        }
        out.insert(0, gs.get(i).map_or(String::new(), |x| gname(x).to_string()));
        g = parent_in(gs, i);
    }
    out
}
/// `within(part, name)`: the group and every group inside it.
pub fn within(part: &Value, name: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut todo: Vec<String> = vec![name.to_string()];
    while !todo.is_empty() {
        let n = todo.remove(0);
        if out.contains(&n) {
            continue;
        }
        out.push(n.clone());
        todo.extend(children_of(part, &n));
    }
    if has(groups_of(part), name) { out } else { Vec::new() }
}
fn height_of(part: &Value, name: &str, guard: usize) -> usize {
    if guard > 64 {
        return 64;
    }
    1 + children_of(part, name).iter().map(|c| height_of(part, c, guard + 1)).max().unwrap_or(0)
}
/// `parentError(part, name, parent)`: None, or why `name` may not go inside `parent`: 'unknown' | 'same' | 'loop' | 'deep'. `parent`
/// None or "" = to the top.
pub fn parent_error(part: &Value, name: &str, parent: Option<&str>) -> Option<&'static str> {
    let gs = groups_of(part);
    if !has(gs, name) {
        return Some("unknown");
    }
    let Some(parent) = parent.filter(|p| !p.is_empty()) else { return if parent_of(part, name).is_some() { None } else { Some("same") } };
    if !has(gs, parent) {
        return Some("unknown");
    }
    if parent_of(part, name).as_deref() == Some(parent) {
        return Some("same");
    }
    if within(part, name).iter().any(|x| x == parent) {
        return Some("loop");
    }
    if depth_of(part, parent) + height_of(part, name, 0) > MAX_DEPTH {
        return Some("deep");
    }
    None
}
/// `setParent(part, name, parent)`: put `name` inside `parent` (None / "" = to the top). False = nothing to do.
pub fn set_parent(part: &mut Value, name: &str, parent: Option<&str>) -> bool {
    if parent_error(part, name, parent).is_some() {
        return false;
    }
    if let Some(gs) = groups_mut(part)
        && let Some(g) = gs.iter_mut().find(|g| gname(g) == name)
    {
        match parent.filter(|p| !p.is_empty()) {
            Some(p) => jv::set(g, "parent", p.into()),
            None => jv::del(g, "parent"),
        }
    }
    true
}

/// `treeOrder(groups)`: the groups depth first: each top group in list order, its children after it in list order. A group whose parent
/// is missing is a top one.
pub fn tree_order(groups: &[Value]) -> Vec<Value> {
    fn walk(groups: &[Value], i: usize, seen: &mut Vec<usize>, out: &mut Vec<Value>) {
        if seen.contains(&i) {
            return;
        }
        seen.push(i);
        if let Some(g) = groups.get(i) {
            out.push(g.clone());
            for c in 0..groups.len() {
                if groups.get(c).and_then(|x| x.get("parent")).and_then(Value::as_str) == Some(gname(g)) {
                    walk(groups, c, seen, out);
                }
            }
        }
    }
    let (mut out, mut seen) = (Vec::new(), Vec::new());
    for (i, g) in groups.iter().enumerate() {
        let top = !jv::truthy(g.get("parent")) || !g.get("parent").and_then(Value::as_str).is_some_and(|p| has(groups, p));
        if top {
            walk(groups, i, &mut seen, &mut out);
        }
    }
    for i in 0..groups.len() {
        walk(groups, i, &mut seen, &mut out);
    }
    out
}
fn depth_in(groups: &[Value], i: usize) -> usize {
    let (mut n, mut c) = (1, i);
    while let Some(p) = parent_in(groups, c) {
        if n > MAX_DEPTH + 1 {
            break;
        }
        n += 1;
        c = p;
    }
    n
}

/// `moveVar(part, name, target)`: move a parameter in the list to where `target` is (before it when coming from below, after it from
/// above). The list order is how rows are shown; values do not depend on it. True when the order changed.
pub fn move_var(part: &mut Value, name: &str, target: &str) -> bool {
    let Some(vars) = vars_mut(part) else { return false };
    let at = |n: &str, vars: &[Value]| vars.iter().position(|v| v.get("name").and_then(Value::as_str) == Some(n));
    let (Some(a), Some(b)) = (at(name, vars), at(target, vars)) else { return false };
    if a == b {
        return false;
    }
    let v = vars.remove(a);
    vars.insert(b, v);
    true
}

fn fav_first(list: Vec<&Value>) -> Vec<Value> {
    list.iter()
        .filter(|v| jv::truthy(v.get("fav")))
        .chain(list.iter().filter(|v| !jv::truthy(v.get("fav"))))
        .map(|v| (*v).clone())
        .collect()
}
fn group_is(v: &Value, name: &str) -> bool {
    v.get("group").and_then(Value::as_str) == Some(name)
}

/// `arrange(vars, groups)`: `{ main: [vars], groups: [{ name, folded, parent?, depth, vars }] }`: how the parameters are listed.
pub fn arrange(vars: &[Value], groups: &[Value]) -> Value {
    let main = fav_first(
        vars.iter()
            .filter(|v| !jv::truthy(v.get("group")) || !v.get("group").and_then(Value::as_str).is_some_and(|g| has(groups, g)))
            .collect(),
    );
    let gs: Vec<Value> = tree_order(groups)
        .iter()
        .map(|g| {
            let i = groups.iter().position(|x| x == g).unwrap_or(0);
            let mut o = jv::obj(vec![
                ("name", g.get("name").cloned().unwrap_or(Value::Null)),
                ("folded", Value::Bool(jv::truthy(g.get("folded")))),
            ]);
            if jv::truthy(g.get("parent")) {
                jv::set(&mut o, "parent", g.get("parent").cloned().unwrap_or(Value::Null));
            }
            jv::set(&mut o, "depth", jv::unum(depth_in(groups, i)));
            jv::set(&mut o, "vars", Value::Array(fav_first(vars.iter().filter(|v| group_is(v, gname(g))).collect())));
            o
        })
        .collect();
    jv::obj(vec![("main", Value::Array(main)), ("groups", Value::Array(gs))])
}
/// `ordered(vars, groups)`: the variables in listing order.
pub fn ordered(vars: &[Value], groups: &[Value]) -> Vec<Value> {
    let a = arrange(vars, groups);
    let mut out: Vec<Value> = jv::arr(a.get("main")).to_vec();
    for g in jv::arr(a.get("groups")) {
        out.extend(jv::arr(g.get("vars")).iter().cloned());
    }
    out
}
/// `orderedVars(part)`.
pub fn ordered_vars(part: &Value) -> Vec<Value> {
    ordered(vars_of(part), groups_of(part))
}
/// `orderedParams(part)`: `part.params` with its variables in listing order (a copy: for lists only, never written back).
pub fn ordered_params(part: &Value) -> Value {
    match part.get("params").filter(|p| jv::truthy(Some(p))) {
        Some(p) => {
            let mut c = p.clone();
            jv::set(&mut c, "vars", Value::Array(ordered_vars(part)));
            c
        }
        None => part.get("params").cloned().unwrap_or(Value::Null),
    }
}
/// `orderedRows(cfg, part)`: a configuration table whose rows name their values in listing order (for showing and exporting).
pub fn ordered_rows(cfg: &Value, part: &Value) -> Value {
    if !jv::truthy(Some(cfg)) {
        return cfg.clone();
    }
    let names: Vec<String> = ordered_vars(part).iter().map(|v| js::str_of(v.get("name"))).collect();
    let mut out = cfg.clone();
    let rows: Vec<Value> = jv::arr(cfg.get("rows"))
        .iter()
        .map(|r| {
            let vals = r.get("values").and_then(Value::as_object);
            let mut keyed = jv::obj(vec![]);
            if let Some(vals) = vals {
                for n in names.iter().filter(|n| vals.contains_key(*n)).chain(vals.keys().filter(|k| !names.contains(k))) {
                    jv::set(&mut keyed, n, vals.get(n).cloned().unwrap_or(Value::Null));
                }
            }
            let mut r = r.clone();
            jv::set(&mut r, "values", keyed);
            r
        })
        .collect();
    jv::set(&mut out, "rows", Value::Array(rows));
    out
}

/// `nameError(part, name, self)`: None, or 'empty' | 'twice' | 'many'.
pub fn name_error(part: &Value, name: Option<&Value>, own: Option<&str>) -> Option<&'static str> {
    let n = clean_name(name);
    if n.is_empty() {
        return Some("empty");
    }
    if groups_of(part).iter().any(|g| Some(gname(g)) != own && same(gname(g), &n)) {
        return Some("twice");
    }
    if own.is_none() && groups_of(part).len() >= MAX_GROUPS {
        return Some("many");
    }
    None
}
/// `addGroup(part, name)`.
pub fn add_group(part: &mut Value, name: Option<&Value>) -> bool {
    if name_error(part, name, None).is_some() {
        return false;
    }
    let mut list = groups_of(part).to_vec();
    list.push(jv::obj(vec![("name", clean_name(name).into())]));
    jv::set(part, "paramGroups", Value::Array(list));
    true
}
/// `renameGroup(part, from, to)`.
pub fn rename_group(part: &mut Value, from: &str, to: Option<&Value>) -> bool {
    let n = clean_name(to);
    if !has(groups_of(part), from) || n == from || name_error(part, Some(&Value::String(n.clone())), Some(from)).is_some() {
        return false;
    }
    if let Some(gs) = groups_mut(part) {
        if let Some(g) = gs.iter_mut().find(|g| gname(g) == from) {
            jv::set(g, "name", n.clone().into());
        }
        for c in gs.iter_mut().filter(|c| c.get("parent").and_then(Value::as_str) == Some(from)) {
            jv::set(c, "parent", n.clone().into());
        }
    }
    if let Some(vs) = vars_mut(part) {
        for v in vs.iter_mut().filter(|v| group_is(v, from)) {
            jv::set(v, "group", n.clone().into());
        }
    }
    true
}
/// `removeGroup(part, name)`: delete a group; its parameters become main ones, the groups inside it move up one level.
pub fn remove_group(part: &mut Value, name: &str) -> bool {
    if !has(groups_of(part), name) {
        return false;
    }
    let up = parent_of(part, name);
    if let Some(gs) = groups_mut(part) {
        for c in gs.iter_mut().filter(|c| c.get("parent").and_then(Value::as_str) == Some(name)) {
            match &up {
                Some(u) => jv::set(c, "parent", u.clone().into()),
                None => jv::del(c, "parent"),
            }
        }
    }
    let rest: Vec<Value> = groups_of(part).iter().filter(|g| gname(g) != name).cloned().collect();
    if rest.is_empty() {
        jv::del(part, "paramGroups");
    } else {
        jv::set(part, "paramGroups", Value::Array(rest));
    }
    if let Some(vs) = vars_mut(part) {
        for v in vs.iter_mut().filter(|v| group_is(v, name)) {
            jv::del(v, "group");
        }
    }
    true
}
/// `moveGroup(part, name, delta)`: one place earlier or later among the groups inside the same group.
pub fn move_group(part: &mut Value, name: &str, delta: f64) -> bool {
    let mut list: Vec<Value> = groups_of(part).to_vec();
    let Some(i) = position(&list, name) else { return false };
    let key = |g: &Value| g.get("parent").filter(|p| jv::truthy(Some(p))).cloned();
    let mine = list.get(i).and_then(key);
    let sib: Vec<usize> = (0..list.len()).filter(|k| list.get(*k).and_then(key) == mine).collect();
    let Some(si) = sib.iter().position(|k| *k == i) else { return false };
    let want = js::f(si) + delta;
    let Some(j) = js::idx(want).and_then(|w| sib.get(w).copied()) else { return false };
    list.swap(i, j);
    jv::set(part, "paramGroups", Value::Array(list));
    true
}
/// `setFolded(part, name, folded)`.
pub fn set_folded(part: &mut Value, name: &str, folded: bool) -> bool {
    let Some(g) = groups_mut(part).and_then(|gs| gs.iter_mut().find(|g| gname(g) == name)) else { return false };
    if jv::truthy(g.get("folded")) == folded {
        return false;
    }
    if folded {
        jv::set(g, "folded", Value::Bool(true));
    } else {
        jv::del(g, "folded");
    }
    true
}
/// `setGroup(part, varName, group)`: put a parameter of the part in a group, or with None / "" among the main ones.
pub fn set_group(part: &mut Value, var_name: &str, group: Option<&str>) -> bool {
    let group = group.filter(|g| !g.is_empty());
    let known = group.is_none_or(|g| has(groups_of(part), g));
    let Some(v) = vars_mut(part).and_then(|vs| vs.iter_mut().find(|x| x.get("name").and_then(Value::as_str) == Some(var_name))) else {
        return false;
    };
    if !known || js::str_of(v.get("group").filter(|g| jv::truthy(Some(g)))) == group.unwrap_or("") {
        return false;
    }
    match group {
        Some(g) => jv::set(v, "group", g.into()),
        None => jv::del(v, "group"),
    }
    true
}

/// `safeWord(name)`: a group's name as part of a parameter's name: as typed; anything the name rule refuses becomes one "_" (accents are
/// dropped first).
pub fn safe_word(name: &str) -> String {
    let base: String = name.nfd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect();
    let mut out = String::new();
    let mut gap = false;
    for c in base.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            if gap {
                out.push('_');
                gap = false;
            }
            out.push(c);
        } else {
            gap = true;
        }
    }
    if gap {
        out.push('_');
    }
    let mut collapsed = String::new();
    for c in out.chars() {
        if !(c == '_' && collapsed.ends_with('_')) {
            collapsed.push(c);
        }
    }
    let t = collapsed.strip_prefix('_').unwrap_or(&collapsed);
    t.strip_suffix('_').unwrap_or(t).to_string()
}
/// `prefixOf(part, group)`: "frame_door_" for a group, "" for none (or for a path with no usable letter).
pub fn prefix_of(part: &Value, group: Option<&str>) -> String {
    let Some(group) = group.filter(|g| !g.is_empty()) else { return String::new() };
    let words: Vec<String> = path_of(part, group).iter().map(|w| safe_word(w)).filter(|w| !w.is_empty()).collect();
    let mut joined = String::new();
    for c in words.join("_").chars() {
        if !(c == '_' && joined.ends_with('_')) {
            joined.push(c);
        }
    }
    if joined.is_empty() {
        return String::new();
    }
    format!("{}{joined}_", if joined.starts_with(|c: char| c.is_ascii_digit()) { "_" } else { "" })
}
/// `prefixed(part, group, name)`: the name a parameter of `group` gets when `name` is typed for it: unchanged with the switch off or the
/// prefix already there.
pub fn prefixed(part: &Value, group: Option<&str>, name: &str) -> String {
    let p = if jv::truthy(part.get("paramGroupPrefix")) { prefix_of(part, group) } else { String::new() };
    if p.is_empty() || name.starts_with(&p) { name.to_string() } else { format!("{p}{name}") }
}

/// A change for [`apply_change`] and [`plan`].
#[derive(Clone, Debug, PartialEq)]
pub enum Change<'a> {
    /// `{ on: true }`: the prefix switch goes on.
    On,
    /// `{ move: name, group }`.
    Move { name: &'a str, group: Option<&'a str> },
    /// `{ rename: group, to }`.
    Rename { group: &'a str, to: Option<&'a Value> },
    /// `{ parent: group, into }`.
    Parent { group: &'a str, into: Option<&'a str> },
    /// `{ remove: group }`.
    Remove { group: &'a str },
}

/// `applyChange(part, change)`.
pub fn apply_change(part: &mut Value, c: &Change) -> bool {
    match c {
        Change::On => false,
        Change::Move { name, group } => set_group(part, name, *group),
        Change::Rename { group, to } => rename_group(part, group, *to),
        Change::Parent { group, into } => set_parent(part, group, *into),
        Change::Remove { group } => remove_group(part, group),
    }
}

/// `plan(part, change)`: `{ list: [[old, new]], problems: [{ old, new, why: 'twice' | 'long' | 'name', text? }] }`; nothing is changed.
pub fn plan(part: &Value, change: &Change) -> Value {
    let vars = vars_of(part);
    let mut list: Vec<Value> = Vec::new();
    let mut problems: Vec<Value> = Vec::new();
    let mut after = jv::obj(vec![
        ("paramGroups", Value::Array(groups_of(part).to_vec())),
        (
            "params",
            jv::obj(vec![(
                "vars",
                Value::Array(
                    vars.iter()
                        .map(|v| {
                            let mut o = jv::obj(vec![("name", v.get("name").cloned().unwrap_or(Value::Null))]);
                            if let Some(g) = v.get("group") {
                                jv::set(&mut o, "group", g.clone());
                            }
                            o
                        })
                        .collect(),
                ),
            )]),
        ),
    ]);
    if *change != Change::On {
        apply_change(&mut after, change);
    }
    let mut taken: Vec<String> = vars.iter().map(|v| js::str_of(v.get("name"))).collect();
    taken.extend(
        jv::arr(part.get("params").and_then(|p| p.get("shared")).and_then(|s| s.get("vars"))).iter().map(|v| js::str_of(v.get("name"))),
    );
    taken.extend(jv::arr(part.get("picParams")).iter().map(|v| js::str_of(v.get("name"))));
    let mut made: Vec<String> = Vec::new();
    for (i, v) in vars.iter().enumerate() {
        let vname = js::str_of(v.get("name"));
        let group_of = |p: &Value, i: usize| vars_of(p).get(i).and_then(|v| v.get("group")).and_then(Value::as_str).map(str::to_string);
        let was = if *change == Change::On { String::new() } else { prefix_of(part, v.get("group").and_then(Value::as_str)) };
        let now = prefix_of(&after, group_of(&after, i).as_deref());
        if was == now {
            continue;
        }
        let base = if !was.is_empty() && vname.starts_with(&was) && js::len16(&vname) > js::len16(&was) {
            vname.get(was.len()..).unwrap_or("").to_string()
        } else {
            vname.clone()
        };
        let to = if !now.is_empty() && base.starts_with(&now) { base } else { format!("{now}{base}") };
        if to == vname {
            continue;
        }
        let problem = params::name_problem(Some(&Value::String(to.clone())), None, None);
        let bad: Option<(&str, Option<String>)> = if js::len16(&to) > NAME_MAX {
            Some(("long", None))
        } else if taken.contains(&to) || made.contains(&to) {
            Some(("twice", None))
        } else {
            problem.map(|p| ("name", Some(p)))
        };
        made.push(to.clone());
        if let Some((why, text)) = bad {
            let mut o = jv::obj(vec![("old", vname.clone().into()), ("new", to.clone().into()), ("why", why.into())]);
            if let Some(t) = text {
                jv::set(&mut o, "text", t.into());
            }
            problems.push(o);
        }
        list.push(Value::Array(vec![vname.into(), to.into()]));
    }
    jv::obj(vec![("list", Value::Array(list)), ("problems", Value::Array(problems))])
}
