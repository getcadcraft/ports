//! history-folders.js (0.17.0): folders in a part's history (0.13 MW.20; DOM-free), the history's filters and the steps of one body.
//!
//!   part.folders = [{ id, name, first, last, open }]   (optional; absent when none)
//!
//! A folder holds the steps from `first` to `last` of part.features, in the order they have there. Folders may lie inside one another
//! (0.16 MW.1604), at most `MAX_DEPTH` deep. The part is a JSON value, changed in place as the JS changes its object; a folder is told apart
//! from another by its place in `part.folders` (the JS compares objects). Positions that are not found are NaN, so a comparison with one
//! is false, as `undefined` compares in the JS.
//!
//! Differences from the JS: `bodySteps` on a step with `gone` but no `made` throws in the JS (`made.map`); here its `made` is empty.
//! `bodyLists` keeps a copy of the memory map as it stands when it is called (the JS closes over the caller's map). The search box's
//! matcher is compiled for each `passes` call (the JS keeps the last one).
//! The words are the catalog keys `folders.why.*` and `folders.file.*` (the callers translate them).

use crate::js;
use crate::jv;
use crate::tree_match;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const NAME_MAX: usize = 60;
pub const MAX_DEPTH: usize = 8;
/// `FILTERS`.
pub const FILTERS: [&str; 5] = ["issues", "suppressed", "param", "sketch", "body"];
/// `MOVE_TYPES`: the steps that only PLACE a body.
pub const MOVE_TYPES: [&str; 1] = ["movebody"];
/// `DEEDS`: the order the words come in.
pub const DEEDS: [&str; 4] = ["made", "changed", "moved", "removed"];

/// `clean(s)`: `String(s ?? '').replace(/[\u0000-\u001f]/g, ' ').trim().slice(0, NAME_MAX)`.
fn clean(s: Option<&Value>) -> String {
    let t = match s {
        None | Some(Value::Null) => String::new(),
        Some(v) => js::string_of(Some(v)),
    };
    let t: String = t.chars().map(|c| if c <= '\u{1f}' { ' ' } else { c }).collect();
    js::slice16(js::trim(&t), NAME_MAX)
}

fn features(part: &Value) -> &[Value] {
    jv::arr(part.get("features"))
}
fn fid(f: &Value) -> String {
    js::string_of(f.get("id"))
}
/// `part.folders || []` (a list that is not one reads as none).
fn list(part: &Value) -> Vec<Value> {
    if !jv::truthy(part.get("folders")) {
        return Vec::new();
    }
    jv::arr(part.get("folders")).to_vec()
}
fn num(n: usize) -> f64 {
    n as f64
}

/// `pos(part)`: step id → place (a later step of the same id wins, as `new Map`).
struct Pos(HashMap<String, usize>);
impl Pos {
    fn of(part: &Value) -> Pos {
        Pos(features(part).iter().enumerate().map(|(i, f)| (fid(f), i)).collect())
    }
    fn get(&self, id: Option<&Value>) -> f64 {
        id.and_then(Value::as_str).and_then(|s| self.0.get(s)).map_or(f64::NAN, |i| num(*i))
    }
    fn id(&self, id: &str) -> f64 {
        self.0.get(id).map_or(f64::NAN, |i| num(*i))
    }
    fn span(&self, x: &Value) -> [f64; 2] {
        [self.get(x.get("first")), self.get(x.get("last"))]
    }
    /// `holds(p, outer, inner)`.
    fn holds(&self, outer: &Value, inner: &Value) -> bool {
        let [a, b] = self.span(outer);
        let [c, d] = self.span(inner);
        a <= c && d <= b
    }
    /// `byRun(p)`: outer before inner: by the first step, then the longer run (a comparison that is NaN is no order).
    fn by_run(&self, x: &Value, y: &Value) -> std::cmp::Ordering {
        let [xa, xb] = self.span(x);
        let [ya, yb] = self.span(y);
        let v = xa - ya;
        let v = if v == 0.0 || v.is_nan() { yb - xb } else { v };
        v.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
    }
}
fn same_ids(a: Option<&Value>, b: &str) -> bool {
    a.and_then(Value::as_str) == Some(b)
}

/// `list(part)`.
pub fn list_of(part: &Value) -> Vec<Value> {
    list(part)
}
fn index_by_id(part: &Value, id: &str) -> Option<usize> {
    list(part).iter().position(|x| same_ids(x.get("id"), id))
}
/// `folderById(part, id)`.
pub fn folder_by_id(part: &Value, id: &str) -> Option<Value> {
    list(part).into_iter().find(|x| same_ids(x.get("id"), id))
}

/// `members(part, folder)`: the step ids inside a folder, in order (the steps of the folders inside it too).
pub fn members(part: &Value, folder: &Value) -> Vec<String> {
    let p = Pos::of(part);
    let [a, b] = p.span(folder);
    if a.is_nan() || b.is_nan() || b < a {
        return Vec::new();
    }
    features(part).iter().skip(a as usize).take((b - a) as usize + 1).map(fid).collect()
}

/// Indices (into the folders) of the folders around a step, the outermost first.
fn folders_of_idx(part: &Value, step_id: &str) -> Vec<usize> {
    let p = Pos::of(part);
    let i = p.id(step_id);
    if i.is_nan() {
        return Vec::new();
    }
    let all = list(part);
    let mut v: Vec<usize> = (0..all.len())
        .filter(|k| {
            let [a, b] = p.span(&all[*k]);
            a <= i && i <= b
        })
        .collect();
    v.sort_by(|x, y| p.by_run(&all[*x], &all[*y]));
    v
}
/// `foldersOf(part, stepId)`: the folders around a step, the outermost first ([] when in none).
pub fn folders_of(part: &Value, step_id: &str) -> Vec<Value> {
    let all = list(part);
    folders_of_idx(part, step_id).into_iter().filter_map(|i| all.get(i).cloned()).collect()
}
/// `folderOf(part, stepId)`: the innermost folder a step is in.
pub fn folder_of(part: &Value, step_id: &str) -> Option<Value> {
    folders_of(part, step_id).pop()
}
/// The folders (indices) that hold the folder with this id and it, the outermost first.
fn chain_idx(part: &Value, folder_id: &str) -> Vec<usize> {
    let Some(fo) = folder_by_id(part, folder_id) else { return Vec::new() };
    let p = Pos::of(part);
    let all = list(part);
    let mut v: Vec<usize> = (0..all.len()).filter(|k| p.holds(&all[*k], &fo)).collect();
    v.sort_by(|x, y| p.by_run(&all[*x], &all[*y]));
    v
}
/// `chainOf(part, folderId)`: a folder and the folders around it, the outermost first.
pub fn chain_of(part: &Value, folder_id: &str) -> Vec<Value> {
    let all = list(part);
    chain_idx(part, folder_id).into_iter().filter_map(|i| all.get(i).cloned()).collect()
}
/// `parentOf(part, folderId)`: the folder right around a folder.
pub fn parent_of(part: &Value, folder_id: &str) -> Option<Value> {
    let c = chain_of(part, folder_id);
    c.len().checked_sub(2).and_then(|i| c.get(i).cloned())
}
/// `height(part, fo)`: how many levels a folder and the folders inside it make (1: it holds none).
fn height(part: &Value, fo: &Value) -> f64 {
    let p = Pos::of(part);
    let id = js::string_of(fo.get("id"));
    let own = num(chain_idx(part, &id).len());
    let deepest = list(part)
        .iter()
        .filter(|x| p.holds(fo, x))
        .map(|x| num(chain_idx(part, &js::string_of(x.get("id"))).len()))
        .fold(f64::NEG_INFINITY, f64::max);
    deepest - own + 1.0
}

fn next_id(part: &Value) -> String {
    let used: HashSet<String> = list(part).iter().map(|x| js::string_of(x.get("id"))).collect();
    let mut n = 1;
    while used.contains(&format!("d{n}")) {
        n += 1;
    }
    format!("d{n}")
}

fn no(reason: &str, vars: Option<Value>) -> Value {
    match vars {
        Some(v) => json!({"ok": false, "reason": reason, "vars": v}),
        None => json!({"ok": false, "reason": reason}),
    }
}

/// `canGroup(part, ids)`: may these steps be grouped? → `{ ok }` or `{ ok: false, reason, vars }`.
pub fn can_group(part: &Value, ids: &[String]) -> Value {
    let mut sel: Vec<&String> = Vec::new();
    for i in ids {
        if !sel.contains(&i) {
            sel.push(i);
        }
    }
    let p = Pos::of(part);
    let mut at: Vec<f64> = sel.iter().map(|i| p.id(i)).collect();
    if sel.is_empty() || at.iter().any(|i| i.is_nan()) {
        return no("folders.why.few", None);
    }
    if sel.len() < 2 && folder_of(part, sel[0]).is_none() {
        return no("folders.why.few", None);
    }
    at.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    for k in 1..at.len() {
        if at[k] != at[k - 1] + 1.0 {
            let name = features(part).get(at[k - 1] as usize + 1).and_then(|f| f.get("name")).cloned().unwrap_or(Value::Null);
            return no("folders.why.gap", Some(json!({"name": name})));
        }
    }
    let (lo, hi) = (at[0], at[at.len() - 1]);
    let (mut around, mut within) = (0usize, f64::NEG_INFINITY);
    within = within.max(0.0);
    for fo in list(part) {
        let [a, b] = p.span(&fo);
        if b < lo || a > hi {
            continue;
        }
        let name = fo.get("name").cloned().unwrap_or(Value::Null);
        if a == lo && b == hi {
            return no("folders.why.same", Some(json!({"name": name})));
        }
        if lo <= a && b <= hi {
            within = within.max(height(part, &fo));
            continue;
        }
        if a <= lo && hi <= b {
            if jv::truthy(fo.get("use")) {
                return no("folders.why.in_component", Some(json!({"name": name})));
            }
            around += 1;
            continue;
        }
        return no("folders.why.cut", Some(json!({"name": name})));
    }
    if num(around) + 1.0 + within > num(MAX_DEPTH) {
        return no("folders.why.deep", Some(json!({"n": MAX_DEPTH})));
    }
    json!({"ok": true})
}

/// `sortFolders(part)`.
fn sort_folders(part: &mut Value) {
    if !jv::truthy(part.get("folders")) {
        return;
    }
    let p = Pos::of(part);
    if let Some(Value::Array(a)) = part.get_mut("folders") {
        a.sort_by(|x, y| p.by_run(x, y));
    }
}
/// `store(part, arr)`.
fn store(part: &mut Value, arr: Vec<Value>) {
    if arr.is_empty() {
        jv::del(part, "folders");
    } else {
        jv::set(part, "folders", Value::Array(arr));
    }
}
fn set_folder(part: &mut Value, idx: usize, key: &str, v: Value) {
    if let Some(Value::Array(a)) = part.get_mut("folders") {
        if let Some(f) = a.get_mut(idx) {
            jv::set(f, key, v);
        }
    }
}

/// `group(part, ids, name)`: the steps into a new open folder (call `can_group` first) → the folder.
pub fn group(part: &mut Value, ids: &[String], name: Option<&Value>) -> Option<Value> {
    let c = can_group(part, ids);
    if c.get("ok") != Some(&Value::Bool(true)) {
        return None;
    }
    let p = Pos::of(part);
    let mut at: Vec<f64> = ids.iter().map(|i| p.id(i)).collect();
    at.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let step = |i: f64| features(part).get(i as usize).map_or(Value::Null, |f| f.get("id").cloned().unwrap_or(Value::Null));
    let n = clean(name);
    let fo = json!({"id": next_id(part), "name": if n.is_empty() { "Folder".to_string() } else { n }, "first": step(at[0]), "last": step(at[at.len() - 1]), "open": true});
    let mut all = list(part);
    all.push(fo.clone());
    jv::set(part, "folders", Value::Array(all));
    sort_folders(part);
    Some(fo)
}

/// `rename(part, id, name)`.
pub fn rename(part: &mut Value, id: &str, name: Option<&Value>) -> bool {
    let n = clean(name);
    let Some(i) = index_by_id(part, id) else { return false };
    if n.is_empty() {
        return false;
    }
    let fo = list(part)[i].clone();
    if jv::truthy(fo.get("use")) {
        let old = js::string_of(fo.get("name"));
        let ids: Vec<String> = jv::arr(fo.get("use").and_then(|u| u.get("ids"))).iter().map(|x| js::string_of(Some(x))).collect();
        let prefix = format!("{old}.");
        if let Some(Value::Array(fs)) = part.get_mut("features") {
            for f in fs.iter_mut() {
                let name = js::string_of(f.get("name"));
                if ids.contains(&fid(f)) && name.starts_with(&prefix) {
                    let tail: String = utf16_from(&name, js::len16(&old));
                    jv::set(f, "name", json!(js::slice16(&format!("{n}{tail}"), NAME_MAX)));
                }
            }
        }
    }
    set_folder(part, i, "name", json!(n));
    true
}
/// `s.slice(from)` in UTF-16 units.
fn utf16_from(s: &str, from: usize) -> String {
    let u: Vec<u16> = s.encode_utf16().collect();
    String::from_utf16_lossy(u.get(from..).unwrap_or(&[]))
}

/// `setOpen(part, id, open)`.
pub fn set_open(part: &mut Value, id: &str, open: bool) -> bool {
    match index_by_id(part, id) {
        Some(i) => {
            set_folder(part, i, "open", json!(open));
            true
        }
        None => false,
    }
}
/// `ungroup(part, id)`: remove one folder; its steps and the folders inside it stay in the folder around it.
pub fn ungroup(part: &mut Value, id: &str) -> bool {
    let Some(i) = index_by_id(part, id) else { return false };
    let mut all = list(part);
    all.remove(i);
    store(part, all);
    true
}

/// `takeIn(part, folderId, stepId)`: take the step right before `first` or right after `last` into the folder (the order stays).
pub fn take_in(part: &mut Value, folder_id: &str, step_id: &str) -> Value {
    let p = Pos::of(part);
    let i = p.id(step_id);
    let Some(fi) = index_by_id(part, folder_id) else { return no("folders.why.edge", None) };
    if i.is_nan() {
        return no("folders.why.edge", None);
    }
    let all = list(part);
    let fo = all[fi].clone();
    if jv::truthy(fo.get("use")) {
        return no("folders.why.component", None);
    }
    let chain = chain_idx(part, folder_id);
    let other = folders_of_idx(part, step_id).into_iter().filter(|x| !chain.contains(x)).next_back();
    let single = json!({"first": step_id, "last": step_id});
    if other.is_some() || p.holds(&fo, &single) {
        let x = other.map_or(&fo, |k| &all[k]);
        return no("folders.why.in_folder", Some(json!({"name": x.get("name").cloned().unwrap_or(Value::Null)})));
    }
    let [a, b] = p.span(&fo);
    if i != a - 1.0 && i != b + 1.0 {
        return no("folders.why.edge", None);
    }
    let grown: Vec<[f64; 2]> = chain
        .iter()
        .map(|k| {
            let [c, d] = p.span(&all[*k]);
            [js::min(c, i), js::max(d, i)]
        })
        .collect();
    for k in 1..grown.len() {
        if grown[k] == grown[k - 1] {
            return no("folders.why.same", Some(json!({"name": all[chain[k - 1]].get("name").cloned().unwrap_or(Value::Null)})));
        }
    }
    for (k, g) in chain.iter().zip(&grown) {
        let id_at = |x: f64| features(part).get(x as usize).and_then(|f| f.get("id")).cloned().unwrap_or(Value::Null);
        let (first, last) = (id_at(g[0]), id_at(g[1]));
        set_folder(part, *k, "first", first);
        set_folder(part, *k, "last", last);
    }
    sort_folders(part);
    json!({"ok": true})
}

/// `takeOut(part, stepId)`: take a step at the first or last place of its innermost folder out.
pub fn take_out(part: &mut Value, step_id: &str) -> Value {
    let idx = folders_of_idx(part, step_id);
    let Some(&fi) = idx.last() else { return no("folders.why.no_folder", None) };
    let all = list(part);
    let fo = all[fi].clone();
    if jv::truthy(fo.get("use")) {
        return no("folders.why.component", None);
    }
    let m = members(part, &fo);
    let fid_s = js::string_of(fo.get("id"));
    if m.len() < if parent_of(part, &fid_s).is_some() { 2 } else { 3 } {
        return no("folders.why.two", None);
    }
    if m.first().map(String::as_str) != Some(step_id) && m.last().map(String::as_str) != Some(step_id) {
        return no("folders.why.edge", None);
    }
    let first = if m.first().map(String::as_str) == Some(step_id) { m[1].clone() } else { m[0].clone() };
    let last = if m.last().map(String::as_str) == Some(step_id) { m[m.len() - 2].clone() } else { m[m.len() - 1].clone() };
    let twin = all.iter().enumerate().find(|(k, x)| *k != fi && same_ids(x.get("first"), &first) && same_ids(x.get("last"), &last));
    if let Some((_, x)) = twin {
        return no("folders.why.same", Some(json!({"name": x.get("name").cloned().unwrap_or(Value::Null)})));
    }
    set_folder(part, fi, "first", json!(first));
    set_folder(part, fi, "last", json!(last));
    sort_folders(part);
    json!({"ok": true})
}

/// `tidy(part)`: make the folders obey the rule: two that cross: the later is trimmed; two with the same steps: the inner goes; deeper than 8 goes.
pub fn tidy(part: &mut Value) {
    if !jv::truthy(part.get("folders")) {
        return;
    }
    let p = Pos::of(part);
    let mut sorted = list(part);
    sorted.sort_by(|x, y| p.by_run(x, y));
    let mut out: Vec<Value> = Vec::new();
    for mut fo in sorted {
        let [mut a, b] = p.span(&fo);
        for o in &out {
            let [c, d] = p.span(o);
            if a > c && a <= d && b > d {
                a = d + 1.0;
            }
        }
        if a.is_nan() || b.is_nan() || b < a {
            continue;
        }
        let Some(first) = features(part).get(a as usize).and_then(|f| f.get("id")).cloned() else { continue };
        jv::set(&mut fo, "first", first);
        if out.iter().any(|o| jv::strict_eq(o.get("first"), fo.get("first")) && jv::strict_eq(o.get("last"), fo.get("last"))) {
            continue;
        }
        if out.iter().filter(|o| p.holds(o, &fo)).count() >= MAX_DEPTH {
            continue;
        }
        out.push(fo);
    }
    // the sort sees the places the new `first` ids give
    let q = Pos::of(part);
    out.sort_by(|x, y| q.by_run(x, y));
    store(part, out);
}

/// What `afterChange`'s `moved` can be.
pub enum Moved {
    None,
    One(String),
    Set(HashSet<String>),
}

/// `afterChange(part, before, moved)`: after a move, a delete, a restore or a cut of steps (`before` is the list of step ids as it was).
pub fn after_change(part: &mut Value, before: &[String], moved: &Moved) {
    if !jv::truthy(part.get("folders")) {
        return;
    }
    let old: HashMap<&str, usize> = before.iter().enumerate().map(|(i, id)| (id.as_str(), i)).collect();
    let gone: HashSet<String> = match moved {
        Moved::None => HashSet::new(),
        Moved::One(s) => HashSet::from([s.clone()]),
        Moved::Set(s) => s.clone(),
    };
    let flat: Vec<Value> =
        features(part).iter().filter(|f| !gone.contains(&fid(f)) && old.contains_key(fid(f).as_str())).cloned().collect();
    let now: HashMap<String, usize> = flat.iter().enumerate().map(|(i, f)| (fid(f), i)).collect();
    let mut out: Vec<Value> = Vec::new();
    for fo in list(part) {
        let a = fo.get("first").and_then(Value::as_str).and_then(|s| old.get(s)).copied();
        let b = fo.get("last").and_then(Value::as_str).and_then(|s| old.get(s)).copied();
        if a.is_none() && b.is_none() {
            continue;
        }
        let end = before.len().saturating_sub(1);
        let (x, y) = (a.unwrap_or(0), b.unwrap_or(end));
        let was: &[String] = before.get(x.min(y)..=x.max(y)).unwrap_or(&[]);
        if matches!(moved, Moved::Set(_)) && was.iter().all(|id| gone.contains(id)) {
            out.push(fo.clone());
            continue;
        }
        let mut surv: Vec<usize> = was.iter().filter_map(|id| now.get(id).copied()).collect();
        surv.sort_unstable();
        let (mut best, mut run): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
        for i in surv {
            if run.last().is_some_and(|l| i == l + 1) {
                run.push(i);
            } else {
                run = vec![i];
            }
            if run.len() > best.len() {
                best = run.clone();
            }
        }
        let (Some(f0), Some(f1)) = (best.first(), best.last()) else { continue };
        let mut g = fo.clone();
        jv::set(&mut g, "first", flat.get(*f0).and_then(|f| f.get("id")).cloned().unwrap_or(Value::Null));
        jv::set(&mut g, "last", flat.get(*f1).and_then(|f| f.get("id")).cloned().unwrap_or(Value::Null));
        out.push(g);
    }
    store(part, out);
    tidy(part);
}

/// `place(part, ids, folderId, keep)`: the steps `ids` (next to each other, already where they belong) are to sit directly in the folder
/// `folder_id` (None: in none). → `{ ok }` or `{ ok: false, reason, vars }`; the part is changed only when ok.
pub fn place(part: &mut Value, ids: &[String], folder_id: Option<&str>, keep: bool) -> Value {
    let p = Pos::of(part);
    let mut at: Vec<f64> = ids.iter().map(|i| p.id(i)).collect();
    at.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    // undefined sorts last in the JS: NaN does the same here
    at.sort_by(|a, b| a.is_nan().cmp(&b.is_nan()));
    let (lo, hi) = (at.first().copied().unwrap_or(f64::NAN), at.last().copied().unwrap_or(f64::NAN));
    let all = list(part);
    let inner: Vec<usize> = if keep {
        (0..all.len())
            .filter(|k| {
                let [a, b] = p.span(&all[*k]);
                a >= lo && b <= hi
            })
            .collect()
    } else {
        Vec::new()
    };
    let chain: Vec<usize> = folder_id.map_or_else(Vec::new, |id| chain_idx(part, id));
    if chain.iter().any(|x| inner.contains(x)) {
        return no("folders.why.itself", None);
    }
    let mut want: Vec<(usize, [f64; 2])> = Vec::new();
    for (k, fo) in all.iter().enumerate() {
        if inner.contains(&k) {
            continue;
        }
        let [mut a, mut b] = p.span(fo);
        if chain.contains(&k) {
            if b < lo - 1.0 || a > hi + 1.0 {
                return no("folders.why.edge", None);
            }
            a = js::min(a, lo);
            b = js::max(b, hi);
        } else if a >= lo && b <= hi {
            continue;
        } else if a < lo && b > hi {
            return no("folders.why.edge", None);
        } else if a >= lo && a <= hi {
            a = hi + 1.0;
        } else if b >= lo && b <= hi {
            b = lo - 1.0;
        }
        want.push((k, [a, b]));
    }
    let show = |v: [f64; 2]| format!("{},{}", js::num_str(v[0]), js::num_str(v[1]));
    let runs: Vec<String> = want.iter().map(|(_, v)| show(*v)).chain(inner.iter().map(|k| show(p.span(&all[*k])))).collect();
    for k in &chain {
        let Some((_, v)) = want.iter().find(|(w, _)| w == k) else { continue };
        let key = show(*v);
        if runs.iter().position(|r| *r == key) != runs.iter().rposition(|r| *r == key) {
            return no("folders.why.same", Some(json!({"name": all[*k].get("name").cloned().unwrap_or(Value::Null)})));
        }
    }
    let lens: Vec<f64> = inner.iter().map(|k| num(chain_idx(part, &js::string_of(all[*k].get("id"))).len())).collect();
    let under = if lens.is_empty() {
        0.0
    } else {
        lens.iter().copied().fold(f64::NEG_INFINITY, f64::max) - lens.iter().copied().fold(f64::INFINITY, f64::min) + 1.0
    };
    if num(chain.len()) + under > num(MAX_DEPTH) {
        return no("folders.why.deep", Some(json!({"n": MAX_DEPTH})));
    }
    if chain.iter().any(|k| jv::truthy(all[*k].get("use"))) {
        return no("folders.why.component", None);
    }
    let mut next: Vec<Value> = Vec::new();
    for (k, [a, b]) in &want {
        let mut fo = all[*k].clone();
        let id_at = |x: f64| features(part).get(x as usize).and_then(|f| f.get("id")).cloned();
        if let (true, Some(f0), Some(f1)) = (a.is_finite() && b.is_finite() && *a >= 0.0 && *b >= 0.0, id_at(*a), id_at(*b)) {
            jv::set(&mut fo, "first", f0);
            jv::set(&mut fo, "last", f1);
        }
        next.push(fo);
    }
    next.extend(inner.iter().map(|k| all[*k].clone()));
    store(part, next);
    tidy(part);
    json!({"ok": true})
}

/// `replaceSteps(part, orig, folderId, was, ids)`: the steps of an instance folder were built again; every folder that held the old ones
/// holds the new ones.
pub fn replace_steps(part: &mut Value, orig: &Value, folder_id: &str, was: &[String], ids: &[String]) {
    let gone: HashSet<&String> = was.iter().collect();
    let now = Pos::of(part);
    let all = list(part);
    for (k, fo) in all.iter().enumerate() {
        if same_ids(fo.get("id"), folder_id) {
            continue;
        }
        let m = folder_by_id(orig, &js::string_of(fo.get("id"))).map(|o| members(orig, &o)).unwrap_or_default();
        if !m.iter().any(|id| gone.contains(id)) {
            continue;
        }
        let mut run: Vec<String> =
            m.into_iter().filter(|id| !gone.contains(id) && !now.id(id).is_nan()).chain(ids.iter().cloned()).collect();
        run.sort_by(|a, b| (now.id(a) - now.id(b)).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        match (run.first(), run.last()) {
            (Some(f0), Some(f1)) => {
                set_folder(part, k, "first", json!(f0));
                set_folder(part, k, "last", json!(f1));
            }
            _ => {
                if let Some(Value::Array(a)) = part.get_mut("folders") {
                    if let Some(f) = a.get_mut(k) {
                        jv::del(f, "first");
                        jv::del(f, "last");
                    }
                }
            }
        }
    }
    sort_folders(part);
}

/// `^[A-Za-z0-9_-]{1,20}$`.
fn good_id(s: &str) -> bool {
    (1..=20).contains(&s.chars().count()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// `read(raw, part, readUse)`: read the `folders` of a file against its steps → `{ folders, notes: [{ key, vars }] }`; a broken folder is
/// dropped with a note. `read_use` is `readUse?.(r?.use)`: a value that is truthy makes the folder a component instance.
pub fn read(raw: Option<&Value>, part: &Value, read_use: Option<&dyn Fn(Option<&Value>) -> Value>) -> Value {
    let mut notes: Vec<Value> = Vec::new();
    let raw = match raw {
        None | Some(Value::Null) => return json!({"folders": [], "notes": notes}),
        Some(Value::Array(a)) => a,
        Some(_) => return json!({"folders": [], "notes": [{"key": "folders.file.bad"}]}),
    };
    let p = Pos::of(part);
    let mut ids: HashSet<String> = HashSet::new();
    let mut out: Vec<Value> = Vec::new();
    for r in raw.iter().take(500) {
        let nm = if jv::is_obj_like(Some(r)) { clean(r.get("name")) } else { String::new() };
        let id = r.get("id").and_then(Value::as_str).filter(|s| good_id(s) && !ids.contains(*s)).map(str::to_string);
        let (fi, la) = (p.get(r.get("first")), p.get(r.get("last")));
        let used = read_use.map_or(Value::Null, |f| f(r.get("use")));
        let use_t = jv::truthy(Some(&used));
        let crosses = || {
            out.iter().any(|o| {
                let [c, d] = p.span(o);
                let o_use = jv::truthy(o.get("use"));
                if la < c || fi > d {
                    return false;
                }
                if fi == c && la == d {
                    return true;
                }
                if c <= fi && la <= d {
                    return o_use && !use_t;
                }
                !(fi <= c && d <= la) || (use_t && !o_use)
            })
        };
        let why = if id.is_none() {
            "bad_id"
        } else if fi.is_nan() || la.is_nan() {
            "unknown"
        } else if la < fi {
            "order"
        } else if crosses() {
            "overlap"
        } else {
            ""
        };
        if !why.is_empty() {
            let name = if nm.is_empty() { if jv::nullish(r.get("id")) { String::new() } else { js::string_of(r.get("id")) } } else { nm };
            notes.push(json!({"key": format!("folders.file.{why}"), "vars": {"name": name}}));
            continue;
        }
        let Some(id) = id else { continue };
        ids.insert(id.clone());
        let mut fo = json!({"id": id, "name": if nm.is_empty() { "Folder".to_string() } else { nm }, "first": r.get("first").cloned().unwrap_or(Value::Null), "last": r.get("last").cloned().unwrap_or(Value::Null), "open": r.get("open") != Some(&Value::Bool(false))});
        if use_t {
            jv::set(&mut fo, "use", used);
        }
        out.push(fo);
    }
    out.sort_by(|x, y| p.by_run(x, y));
    let mut kept: Vec<Value> = Vec::new();
    for fo in out {
        if kept.iter().filter(|o| p.holds(o, &fo)).count() >= MAX_DEPTH {
            notes.push(
                json!({"key": "folders.file.deep", "vars": {"name": fo.get("name").cloned().unwrap_or(Value::Null), "n": MAX_DEPTH}}),
            );
            continue;
        }
        kept.push(fo);
    }
    json!({"folders": kept, "notes": notes})
}

/// `rows(part, force)`: the rows of the history for drawing, in order. `force(stepId, folder)` true opens every folder around a step for
/// display only.
pub fn rows(part: &Value, force: &dyn Fn(&str, &Value) -> bool) -> Vec<Value> {
    let p = Pos::of(part);
    let mut sorted = list(part);
    sorted.sort_by(|x, y| p.by_run(x, y));
    let mut around: HashMap<String, Vec<Value>> = features(part).iter().map(|f| (fid(f), Vec::new())).collect();
    for fo in &sorted {
        for id in members(part, fo) {
            if let Some(v) = around.get_mut(&id) {
                v.push(fo.clone());
            }
        }
    }
    let mut open: HashMap<String, Value> = HashMap::new();
    let mut ids_of: HashMap<String, Vec<String>> = HashMap::new();
    let mut done: HashSet<String> = HashSet::new();
    let mut out: Vec<Value> = Vec::new();
    for f in features(part) {
        let chain = around.get(&fid(f)).cloned().unwrap_or_default();
        let mut shut = false;
        for (k, fo) in chain.iter().enumerate() {
            if shut {
                break;
            }
            let key = js::string_of(fo.get("id"));
            if !open.contains_key(&key) {
                let m = members(part, fo);
                let o = match fo.get("open") {
                    Some(v) if jv::truthy(Some(v)) => v.clone(),
                    _ => json!(m.iter().any(|i| force(i, fo))),
                };
                ids_of.insert(key.clone(), m);
                open.insert(key.clone(), o);
            }
            let o = open.get(&key).cloned().unwrap_or(Value::Null);
            if done.insert(key.clone()) {
                out.push(
                    json!({"kind": "folder", "folder": fo, "ids": ids_of.get(&key).cloned().unwrap_or_default(), "open": o, "depth": k}),
                );
            }
            shut = !jv::truthy(Some(&o));
        }
        if shut {
            continue;
        }
        let id = f.get("id").cloned().unwrap_or(Value::Null);
        out.push(match chain.last() {
            Some(last) => json!({"kind": "step", "id": id, "in": last.get("id").cloned().unwrap_or(Value::Null), "chain": chain.iter().map(|x| x.get("id").cloned().unwrap_or(Value::Null)).collect::<Vec<_>>()}),
            None => json!({"kind": "step", "id": id}),
        });
    }
    out
}

/// The search box's query (`q` of `passes`).
#[derive(Clone, Debug, Default)]
pub struct Query {
    pub text: String,
    pub filters: HashSet<String>,
    pub param: String,
    pub body: Value,
    pub deed: String,
}
/// What `passes` asks of its context `ctx`.
pub struct Ctx<'a> {
    pub result: &'a dyn Fn(&str) -> Value,
    pub uses_of: &'a dyn Fn(&str) -> Vec<String>,
    pub names: Option<&'a dyn Fn(&str) -> Vec<String>>,
    pub in_body: Option<&'a dyn Fn(&str, &Value) -> bool>,
    pub deed_of: Option<&'a dyn Fn(&str) -> Value>,
}
/// `passes(f, q, ctx)`: does a step pass the filters and the typed text?
pub fn passes(f: &Value, q: &Query, ctx: &Ctx) -> bool {
    let id = fid(f);
    let text = js::lower(js::trim(&q.text));
    if !text.is_empty() {
        let mut fields: Vec<Option<String>> = vec![f.get("name").filter(|v| !v.is_null()).map(|v| js::string_of(Some(v)))];
        fields.extend(ctx.names.map(|n| n(&id)).unwrap_or_default().into_iter().map(Some));
        if let Some(m) = tree_match::compile(&text) {
            if !m.matches(&fields) {
                return false;
            }
        }
    }
    let fl = &q.filters;
    if fl.contains("issues") {
        let r = (ctx.result)(&id);
        let r = if jv::truthy(Some(&r)) { r } else { json!({}) };
        let st = r.get("status").and_then(Value::as_str);
        if !(st == Some("error") || st == Some("skipped") || jv::truthy(r.get("warning")) || jv::truthy(r.get("addonState"))) {
            return false;
        }
    }
    if fl.contains("suppressed") && !jv::truthy(f.get("suppressed")) {
        return false;
    }
    if fl.contains("sketch") && !jv::is_str(f.get("type"), "sketch") {
        return false;
    }
    if fl.contains("param") {
        let u = (ctx.uses_of)(&id);
        if if q.param.is_empty() { u.is_empty() } else { !u.contains(&q.param) } {
            return false;
        }
    }
    if fl.contains("body") && !ctx.in_body.is_some_and(|b| b(&id, &q.body)) {
        return false;
    }
    if fl.contains("body") && !q.deed.is_empty() {
        let d = ctx.deed_of.map(|g| g(&id)).unwrap_or(Value::Null);
        let has = jv::truthy(Some(&d));
        let bad = if q.deed == "moves" {
            !(has && jv::truthy(d.get("moved")))
        } else {
            has && !(jv::truthy(d.get("made")) || jv::truthy(d.get("changed")) || jv::truthy(d.get("removed")))
        };
        if bad {
            return false;
        }
    }
    true
}
/// `active(q)`.
pub fn active(q: &Query) -> bool {
    !js::trim(&q.text).is_empty() || !q.filters.is_empty()
}

/// One body a step made: its id and the ids it was made from.
#[derive(Clone, Debug, Default)]
pub struct BodyMade {
    pub id: String,
    pub from: Vec<String>,
}
/// One step's regen result, as far as these functions read it: `made` (the list `madeBy` answers; its own `gone` field is `made_gone`),
/// `gone` (the result's own list) and `status`.
#[derive(Clone, Debug, Default)]
pub struct StepResult {
    pub status: String,
    pub made: Option<Vec<BodyMade>>,
    pub made_gone: Vec<String>,
    pub gone: Option<Vec<String>>,
}
impl StepResult {
    /// `r.gone || made.gone || []`.
    fn gone_list(&self) -> Vec<String> {
        self.gone.clone().unwrap_or_else(|| self.made_gone.clone())
    }
}
pub type Results = HashMap<String, StepResult>;

/// `knowsBodies(results)`: does this build say which steps made which body?
pub fn knows_bodies(results: Option<&Results>) -> bool {
    results.is_some_and(|r| r.values().any(|x| x.made.as_ref().is_some_and(|m| !m.is_empty())))
}

type Hist = HashMap<String, HashSet<String>>;
/// The one pass that says which steps built which body: (hist, builders).
fn history(part: &Value, results: &Results) -> (Hist, HashSet<String>) {
    let (mut hist, mut builders): (Hist, HashSet<String>) = (HashMap::new(), HashSet::new());
    for f in features(part) {
        let id = fid(f);
        let Some(r) = results.get(&id) else { continue };
        let made = r.made.clone().unwrap_or_default();
        let gone = r.gone_list();
        if made.is_empty() && gone.is_empty() {
            continue;
        }
        builders.insert(id.clone());
        let next: Vec<(String, HashSet<String>)> = made
            .iter()
            .map(|m| {
                let mut s: HashSet<String> = m.from.iter().flat_map(|x| hist.get(x).cloned().unwrap_or_default()).collect();
                s.insert(id.clone());
                (m.id.clone(), s)
            })
            .collect();
        for (b, steps) in &next {
            hist.insert(b.clone(), steps.clone());
        }
        for g in &gone {
            if hist.contains_key(g) && !next.iter().any(|(n, _)| n == g) {
                if let Some(h) = hist.get_mut(g) {
                    h.insert(id.clone());
                }
            }
        }
    }
    (hist, builders)
}

/// `bodySteps(part, results, bodyId, depsOf)`: the steps of one body (or of a list of bodies): every step that changed or made it or a
/// body that went into it, plus the sketches and reference features those steps need. `deps_of(stepId)` → the ids it needs.
pub fn body_steps(part: &Value, results: &Results, body_ids: &[String], deps_of: &dyn Fn(&str) -> Vec<String>) -> HashSet<String> {
    let (hist, builders) = history(part, results);
    let mut out: HashSet<String> = body_ids.iter().flat_map(|b| hist.get(b).cloned().unwrap_or_default()).collect();
    if out.is_empty() {
        return out;
    }
    let by_id: HashMap<String, &Value> = features(part).iter().map(|f| (fid(f), f)).collect();
    let ok = |id: &str| by_id.contains_key(id) && results.get(id).is_some_and(|r| r.status == "ok");
    let mut stack: Vec<String> = out.iter().cloned().collect();
    while let Some(s) = stack.pop() {
        if !by_id.contains_key(&s) {
            continue;
        }
        for d in deps_of(&s) {
            if out.contains(&d) || builders.contains(&d) || !ok(&d) {
                continue;
            }
            out.insert(d.clone());
            stack.push(d);
        }
    }
    for f in features(part) {
        let id = fid(f);
        if jv::is_str(f.get("type"), "thread")
            && !builders.contains(&id)
            && ok(&id)
            && deps_of(&id).iter().any(|d| builders.contains(d) && out.contains(d))
        {
            out.insert(id);
        }
    }
    out
}

/// What `bodyLists` answers: `of(id)` and `rest()`.
pub struct BodyLists<'a> {
    part: &'a Value,
    hist: Hist,
    kept: Hist,
    builders: HashSet<String>,
    memory: HashMap<String, HashSet<String>>,
    results: &'a Results,
    body_ids: Vec<String>,
    deps_of: &'a dyn Fn(&str) -> Vec<String>,
}
/// `key(f)`: `[f.id, f.type, f.sketch ?? f.name].join(' ')`.
fn step_key(f: &Value) -> String {
    let s = |v: Option<&Value>| if jv::nullish(v) { String::new() } else { js::string_of(v) };
    let third = if jv::nullish(f.get("sketch")) { f.get("name") } else { f.get("sketch") };
    format!("{} {} {}", s(f.get("id")), s(f.get("type")), s(third))
}
/// `bodyLists(part, results, bodyIds, depsOf, memory)`: the steps under each body, for the Bodies list.
pub fn body_lists<'a>(
    part: &'a Value,
    results: &'a Results,
    body_ids: &[String],
    deps_of: &'a dyn Fn(&str) -> Vec<String>,
    memory: &mut HashMap<String, HashSet<String>>,
) -> BodyLists<'a> {
    let (hist, builders) = history(part, results);
    let by_id: HashMap<String, &Value> = features(part).iter().map(|f| (fid(f), f)).collect();
    let ok = |id: &str| results.get(id).is_some_and(|r| r.status == "ok");
    let mut own: HashMap<String, HashSet<String>> = HashMap::new();
    for (body, steps) in &hist {
        for id in steps {
            if let Some(f) = by_id.get(id) {
                own.entry(step_key(f)).or_default().insert(body.clone());
            }
        }
    }
    for (k, set) in own {
        memory.insert(k, set);
    }
    let mut kept: Hist = HashMap::new();
    for f in features(part) {
        let id = fid(f);
        if ok(&id) || builders.contains(&id) {
            continue;
        }
        for body in memory.get(&step_key(f)).cloned().unwrap_or_default() {
            kept.entry(body).or_default().insert(id.clone());
        }
    }
    BodyLists { part, hist, kept, builders, memory: memory.clone(), results, body_ids: body_ids.to_vec(), deps_of }
}
impl BodyLists<'_> {
    fn ok(&self, id: &str) -> bool {
        self.results.get(id).is_some_and(|r| r.status == "ok")
    }
    fn seeds_of(&self, body: &str) -> Vec<String> {
        self.hist.get(body).into_iter().chain(self.kept.get(body)).flatten().cloned().collect()
    }
    fn closure(&self, seeds: &[String]) -> HashSet<String> {
        let by_id: HashMap<String, &Value> = features(self.part).iter().map(|f| (fid(f), f)).collect();
        let mut out: HashSet<String> = seeds.iter().filter(|id| by_id.contains_key(*id)).cloned().collect();
        let mut stack: Vec<String> = out.iter().cloned().collect();
        while let Some(s) = stack.pop() {
            for d in (self.deps_of)(&s) {
                let Some(fd) = by_id.get(&d) else { continue };
                if out.contains(&d) || self.builders.contains(&d) || (self.ok(&s) && !self.ok(&d)) {
                    continue;
                }
                if !self.ok(&d) && self.memory.contains_key(&step_key(fd)) {
                    continue;
                }
                out.insert(d.clone());
                stack.push(d);
            }
        }
        for f in features(self.part) {
            let id = fid(f);
            if jv::is_str(f.get("type"), "thread")
                && !self.builders.contains(&id)
                && self.ok(&id)
                && (self.deps_of)(&id).iter().any(|d| self.builders.contains(d) && out.contains(d))
            {
                out.insert(id);
            }
        }
        out
    }
    /// `of(body)`: the step ids under one body, in build order.
    pub fn of(&self, body: &str) -> Vec<String> {
        let held = self.closure(&self.seeds_of(body));
        features(self.part).iter().map(fid).filter(|id| held.contains(id)).collect()
    }
    /// `rest()`: the ids in no listed body.
    pub fn rest(&self) -> Vec<String> {
        let seeds: Vec<String> = self.body_ids.iter().flat_map(|b| self.seeds_of(b)).collect();
        let held = self.closure(&seeds);
        features(self.part).iter().map(fid).filter(|id| !held.contains(id)).collect()
    }
}

/// `stepDeeds(part, results, bodyIds)`: what each step did to the picked bodies and to the bodies that went into them: step id → counts
/// `[made, changed, moved, removed]` (`DEEDS` order). A step that made no body has no entry.
pub fn step_deeds(part: &Value, results: &Results, body_ids: &[String]) -> BTreeMap<String, [u32; 4]> {
    let mut anc: HashMap<String, HashSet<String>> = HashMap::new();
    let mut live: HashSet<String> = HashSet::new();
    struct Step<'a> {
        f: &'a Value,
        made: Vec<BodyMade>,
        gone: Vec<String>,
        before: HashSet<String>,
    }
    let mut steps: Vec<Step> = Vec::new();
    for f in features(part) {
        let Some(r) = results.get(&fid(f)) else { continue };
        let Some(made) = &r.made else { continue };
        let gone = r.gone_list();
        if made.is_empty() && gone.is_empty() {
            continue;
        }
        let before = live.clone();
        let mut next: HashMap<String, HashSet<String>> = HashMap::new();
        for m in made {
            let mut s: HashSet<String> = HashSet::from([m.id.clone()]);
            for id in &m.from {
                match anc.get(id) {
                    Some(a) => s.extend(a.iter().cloned()),
                    None => {
                        s.insert(id.clone());
                    }
                }
            }
            next.insert(m.id.clone(), s);
        }
        for (id, set) in next {
            anc.insert(id.clone(), set);
            live.insert(id);
        }
        for id in &gone {
            live.remove(id);
        }
        steps.push(Step { f, made: made.clone(), gone, before });
    }
    let mut want: HashSet<String> = HashSet::new();
    for id in body_ids {
        match anc.get(id) {
            Some(a) => want.extend(a.iter().cloned()),
            None => {
                want.insert(id.clone());
            }
        }
    }
    let mut out: BTreeMap<String, [u32; 4]> = BTreeMap::new();
    for s in &steps {
        let key = fid(s.f);
        let mut add = |k: usize| {
            let e = out.entry(key.clone()).or_insert([0; 4]);
            if let Some(c) = e.get_mut(k) {
                *c += 1;
            }
        };
        for m in &s.made {
            if !want.contains(&m.id) {
                continue;
            }
            let moves = s.f.get("type").and_then(Value::as_str).is_some_and(|t| MOVE_TYPES.contains(&t));
            if !s.before.contains(&m.id) {
                add(0);
            } else if moves && m.from.contains(&m.id) && m.from.len() == 1 {
                add(2);
            } else {
                add(1);
            }
        }
        for id in &s.gone {
            if want.contains(id) {
                add(3);
            }
        }
    }
    out
}
