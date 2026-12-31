//! Check a drawing for damage and repair it (0.17.0 `audit.js`, ORS.14): [`audit_doc`], [`fix_audit`], [`audit_problems`],
//! [`degenerate`], [`bad_number`], [`check_entity`].
//!
//! The reference walks plain objects; so does this, over each object's JSON ([`Entity::to_value`]), where a number that is not finite
//! is the text `$NaN`, `$Inf` or `$-Inf` (the port's own spelling): those read as non-finite numbers here. The time-sliced variant
//! (`auditDocAsync`, `slices.js`) is a browser scheduler and gives the same findings: not ported. A new key (`fix: patch` of `key`) is
//! made by [`Patch::NewKey`]: [`fix_audit`] takes the key source from its caller, as the reference's random source is not here.

use std::collections::{HashMap, HashSet};

use cc_cad::doc::{Block, Layer, LayerState};
use cc_cad::entity::{Color, Entity, Geo};
use cc_cad::{Doc, DocError, MODEL, Obj, SpaceId, js};
use serde_json::{Value, json};

use crate::linetypes::linetype_names;

pub const AUDIT_KINDS: [&str; 10] = ["nonfinite", "zero", "layer", "block", "style", "linetype", "cycle", "ids", "dim", "hatch"];
const TOL: f64 = 1e-9;
const ABSURD: f64 = 1e15;
const SOFT: [&str; 12] = ["wf", "obl", "ls", "ww", "rot", "lw", "lts", "alpha", "tr", "th", "elev", "z"];
const OPAQUE: [&str; 9] = ["acis", "data", "raw", "xdata", "ccSrc", "mt", "s", "key", "handle"];
// the reference lists `attrs` and `props` too
const OPAQUE_MORE: [&str; 2] = ["attrs", "props"];

fn opaque(k: &str) -> bool {
    OPAQUE.contains(&k) || OPAQUE_MORE.contains(&k)
}

/// A JSON value read as a JS number: the port's `$NaN` / `$Inf` / `$-Inf` texts are the non-finite numbers.
fn marker(v: &Value) -> Option<f64> {
    match v.as_str()? {
        "$NaN" => Some(f64::NAN),
        "$Inf" => Some(f64::INFINITY),
        "$-Inf" => Some(f64::NEG_INFINITY),
        _ => None,
    }
}
/// `typeof v === 'number'`, as a number.
fn as_num(v: Option<&Value>) -> Option<f64> {
    let v = v?;
    v.as_f64().or_else(|| marker(v))
}
/// `fin(v)`: a number, finite, at most 1e15.
fn fin(v: Option<&Value>) -> bool {
    as_num(v).is_some_and(|x| x.is_finite() && x.abs() <= ABSURD)
}
fn pt(p: Option<&Value>) -> bool {
    p.is_some_and(|p| p.is_object() && fin(p.get("x")) && fin(p.get("y")))
}
/// `+e[k]` (a marker is its number).
fn n(e: &Value, k: &str) -> f64 {
    match e.get(k) {
        Some(v) => marker(v).unwrap_or_else(|| js::to_number(v)),
        None => f64::NAN,
    }
}
fn nv(v: Option<&Value>) -> f64 {
    v.map_or(f64::NAN, |v| marker(v).unwrap_or_else(|| js::to_number(v)))
}

/// `badNumber(v, path, depth, top)`: the path of the first bad number of a value (bounded depth; strings and opaque data are not walked).
pub fn bad_number(v: &Value, path: &str, depth: usize, top: bool) -> Option<String> {
    match v {
        Value::Number(_) => (!fin(Some(v))).then(|| path.to_string()),
        Value::String(_) if marker(v).is_some() => Some(path.to_string()),
        Value::Array(a) if depth <= 6 => {
            a.iter().enumerate().find_map(|(i, x)| bad_number(x, &format!("{path}[{i}]"), depth.saturating_add(1), false))
        }
        Value::Object(o) if depth <= 6 => o.iter().find_map(|(k, x)| {
            if top && (opaque(k) || k == "id") {
                return None;
            }
            let p = if path.is_empty() { k.clone() } else { format!("{path}.{k}") };
            bad_number(x, &p, depth.saturating_add(1), false)
        }),
        _ => None,
    }
}

fn blank_text(v: Option<&Value>) -> bool {
    match v.and_then(Value::as_str) {
        None => true,
        Some(s) => js::trim(s).is_empty(),
    }
}
fn len_of(v: Option<&Value>) -> usize {
    v.and_then(Value::as_array).map_or(0, Vec::len)
}

/// `degenerate(e)`: does the object draw nothing because it has no size? A short reason, or None.
pub fn degenerate(e: &Value) -> Option<&'static str> {
    let ty = e.get("type").and_then(Value::as_str).unwrap_or("");
    let hyp = |a: f64, b: f64| js::hypot(a, b);
    match ty {
        "line" => (hyp(n(e, "x2") - n(e, "x1"), n(e, "y2") - n(e, "y1")) <= TOL).then_some("length"),
        "circle" | "arc" => (!(n(e, "r") > TOL)).then_some("radius"),
        "poly" => {
            let Some(pts) = e.get("pts").and_then(Value::as_array).filter(|p| p.len() >= 2) else { return Some("points") };
            let a = pts.first()?;
            let all = pts.iter().all(|p| !p.is_null() && hyp(nv(p.get("x")) - nv(a.get("x")), nv(p.get("y")) - nv(a.get("y"))) <= TOL);
            all.then_some("points")
        }
        "ellipse" => (!(hyp(n(e, "mx"), n(e, "my")) > TOL) || !(n(e, "ratio") > 0.0)).then_some("axis"),
        "text" => {
            if !(n(e, "h") > 0.0) {
                Some("height")
            } else {
                blank_text(e.get("s")).then_some("empty")
            }
        }
        "insert" => {
            let zero = |k: &str| e.get(k).and_then(Value::as_f64) == Some(0.0);
            (zero("sx") || zero("sy")).then_some("scale")
        }
        "spline" => {
            let c = match len_of(e.get("fit")) {
                0 => len_of(e.get("ctrl")),
                k => k,
            };
            (c < 2).then_some("points")
        }
        "mleader" => (len_of(e.get("pts")) < 2).then_some("points"),
        "tolerance" => blank_text(e.get("s")).then_some("empty"),
        "xline" | "ray" => (!(hyp(n(e, "dx"), n(e, "dy")) > TOL)).then_some("direction"),
        _ => None,
    }
}

/// How a `patch` entry changes a property.
#[derive(Clone, Debug, PartialEq)]
pub enum Patch {
    /// `undefined`: the property is dropped
    Delete,
    Set(Value),
    /// a new key from the caller's key source (`newKey`)
    NewKey,
}

/// One thing wrong: `{ kind, where, id?, index?, fix, patch?, detail, ... }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub kind: &'static str,
    /// `model`, `layout:<name>`, `block:<name>` or `table`
    pub where_: String,
    pub id: Option<u64>,
    pub index: Option<usize>,
    /// `remove`, `patch`, `layer`, `table` or `reid`
    pub fix: &'static str,
    pub patch: Option<Vec<(String, Patch)>>,
    pub detail: String,
    pub layer_name: Option<String>,
    pub next_id: Option<u64>,
}
impl Finding {
    fn new(kind: &'static str, fix: &'static str, detail: impl Into<String>, patch: Option<Vec<(String, Patch)>>) -> Self {
        Finding { kind, where_: String::new(), id: None, index: None, fix, patch, detail: detail.into(), layer_name: None, next_id: None }
    }
}

/// What the check needs of the drawing (`context(doc)`): the lower-cased names of the styles and linetypes.
pub struct Context {
    pub text_styles: HashSet<String>,
    pub dim_styles: HashSet<String>,
    pub linetypes: HashSet<String>,
}
pub fn context(doc: &Doc) -> Context {
    let mut text_styles: HashSet<String> = doc.text_styles.keys().map(|k| k.to_lowercase()).collect();
    text_styles.insert("standard".into());
    let mut dim_styles: HashSet<String> = doc.dim_styles.keys().map(|k| k.to_lowercase()).collect();
    dim_styles.insert("standard".into());
    let mut linetypes: HashSet<String> = linetype_names(doc).iter().map(|k| k.to_lowercase()).collect();
    linetypes.extend(["bylayer", "byblock", "continuous"].map(String::from));
    Context { text_styles, dim_styles, linetypes }
}

fn dim_needs(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "linear" | "aligned" => &["p1", "p2", "loc"],
        "angular" => &["c", "p1", "p2", "loc"],
        "radius" | "diameter" => &["c", "p1", "loc"],
        "ordinate" | "arc" | "jogged" => &[],
        _ => return None,
    })
}

fn set1(k: &str, v: Patch) -> Option<Vec<(String, Patch)>> {
    Some(vec![(k.to_string(), v)])
}

/// `checkEntity(doc, e, ctx)`: what is wrong with one object. `e` is the object's JSON.
pub fn check_entity(doc: &Doc, e: &Value, ctx: &Context) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    let Some(ty) = e.as_object().and_then(|_| e.get("type")).and_then(Value::as_str) else {
        out.push(Finding::new("nonfinite", "remove", "not an object", None));
        return out;
    };
    if ty == "dim" {
        let kind = e.get("kind");
        let Some(need) = kind.and_then(Value::as_str).and_then(dim_needs) else {
            out.push(Finding::new(
                "dim",
                "remove",
                format!("kind {}", kind.map_or_else(|| "undefined".to_string(), js::to_js_string)),
                None,
            ));
            return out;
        };
        let miss: Vec<&str> = need.iter().copied().filter(|k| !pt(e.get(*k))).collect();
        if !miss.is_empty() {
            out.push(Finding::new("dim", "remove", format!("point {}", miss.join(", ")), None));
            return out;
        }
        if matches!(kind.and_then(Value::as_str), Some("linear" | "aligned")) {
            let c = |p: &str, k: &str| nv(e.get(p).and_then(|o| o.get(k)));
            if js::hypot(c("p2", "x") - c("p1", "x"), c("p2", "y") - c("p1", "y")) <= TOL {
                out.push(Finding::new("zero", "remove", "dimension of no length", None));
                return out;
            }
        }
    }
    let mut blank_loops = false;
    if ty == "hatch" {
        let Some(loops) = e.get("loops").and_then(Value::as_array) else {
            out.push(Finding::new("hatch", "remove", "no boundary", None));
            return out;
        };
        let good: Vec<Value> = loops
            .iter()
            .filter(|l| l.as_array().is_some_and(|a| a.len() >= 6 && a.len() % 2 == 0 && a.iter().all(|x| fin(Some(x)))))
            .cloned()
            .collect();
        if good.is_empty() {
            out.push(Finding::new("hatch", "remove", "no usable boundary", None));
            return out;
        }
        if good.len() != loops.len() {
            out.push(Finding::new(
                "hatch",
                "patch",
                format!("{} bad loop", loops.len().saturating_sub(good.len())),
                set1("loops", Patch::Set(Value::Array(good))),
            ));
        }
        blank_loops = true;
    }
    let bad = if blank_loops {
        let mut c = e.clone();
        if let Some(o) = c.as_object_mut() {
            o.insert("loops".into(), Value::Null);
        }
        bad_number(&c, "", 0, true)
    } else {
        bad_number(e, "", 0, true)
    };
    if let Some(b) = bad {
        if SOFT.contains(&b.as_str()) {
            out.push(Finding::new("nonfinite", "patch", b.clone(), set1(&b, Patch::Delete)));
        } else {
            out.push(Finding::new("nonfinite", "remove", b, None));
            return out;
        }
    }
    if let Some(d) = degenerate(e) {
        out.push(Finding::new("zero", "remove", d, None));
        return out;
    }
    match e.get("layer").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        None => out.push(Finding::new("layer", "patch", "no layer", set1("layer", Patch::Set(json!("0"))))),
        Some(l) if !doc.layers.contains_key(l) => out.push(Finding::new("layer", "layer", l, None)),
        Some(_) => {}
    }
    let block = e.get("block");
    let has_block = |v: Option<&Value>| v.and_then(Value::as_str).is_some_and(|b| doc.blocks.contains_key(b));
    if ty == "insert" && !has_block(block) {
        out.push(Finding::new("block", "remove", block.map_or_else(|| "undefined".to_string(), js::to_js_string), None));
        return out;
    }
    if ty == "dim"
        && let Some(b) = block
        && !has_block(Some(b))
    {
        out.push(Finding::new("block", "patch", js::to_js_string(b), set1("block", Patch::Delete)));
    }
    if ty == "text"
        && let Some(s) = e.get("style")
        && !ctx.text_styles.contains(&js::to_js_string(s).to_lowercase())
    {
        out.push(Finding::new("style", "patch", js::to_js_string(s), set1("style", Patch::Delete)));
    }
    if ty == "dim"
        && let Some(s) = e.get("dimstyle")
        && !ctx.dim_styles.contains(&js::to_js_string(s).to_lowercase())
    {
        out.push(Finding::new("style", "patch", js::to_js_string(s), set1("dimstyle", Patch::Delete)));
    }
    if let Some(lt) = e.get("lt").filter(|v| !v.is_null())
        && !ctx.linetypes.contains(&js::to_js_string(lt).to_lowercase())
    {
        out.push(Finding::new("linetype", "patch", js::to_js_string(lt), set1("lt", Patch::Delete)));
    }
    out
}

fn insert_block(e: &Entity) -> Option<&str> {
    match &e.geo {
        Geo::Insert(i) => Some(i.block.as_str()),
        _ => None,
    }
}

/// A block that closes a circle: the insert at `index` of `block` leads to `to`, a block being drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cycle {
    pub block: String,
    pub index: usize,
    pub to: String,
}
/// `cycles(doc)`: the references that close a circle of blocks (a depth-first walk, kept off the call stack).
pub fn cycles(doc: &Doc) -> Vec<Cycle> {
    let mut out = Vec::new();
    let mut state: HashMap<String, u8> = HashMap::new();
    for root in doc.blocks.keys() {
        if state.contains_key(root) {
            continue;
        }
        state.insert(root.clone(), 1);
        let mut stack: Vec<(String, usize)> = vec![(root.clone(), 0)];
        while let Some((name, i)) = stack.last().cloned() {
            let ent = doc.blocks.get(&name).and_then(|b| b.entities.get(i));
            let Some(top) = stack.last_mut() else { break };
            let Some(e) = ent else {
                state.insert(name, 2);
                stack.pop();
                continue;
            };
            top.1 = i.saturating_add(1);
            let Some(to) = insert_block(e).filter(|t| doc.blocks.contains_key(*t)) else { continue };
            match state.get(to) {
                Some(1) => out.push(Cycle { block: name.clone(), index: i, to: to.to_string() }),
                None => {
                    state.insert(to.to_string(), 1);
                    stack.push((to.to_string(), 0));
                }
                _ => {}
            }
        }
    }
    out
}

/// What [`audit_doc`] found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub findings: Vec<Finding>,
    /// kind → how many, in the order the kinds first came up
    pub counts: Vec<(&'static str, usize)>,
    pub total: usize,
    pub checked: usize,
}

fn spaces(doc: &Doc) -> Vec<(String, SpaceId)> {
    let mut v = vec![("model".to_string(), MODEL)];
    v.extend(doc.layouts.iter().map(|l| (format!("layout:{}", l.name), l.space)));
    v
}

/// `auditDoc(doc)`: check every object of the model, the sheets and the blocks, the layers' linetypes, the ids and the id counter.
pub fn audit_doc(doc: &Doc) -> Report {
    let ctx = context(doc);
    let mut findings: Vec<Finding> = Vec::new();
    let mut checked = 0usize;
    let mut ids: HashMap<u64, String> = HashMap::new();
    let mut keys: HashSet<String> = HashSet::new();
    let mut handles: HashSet<String> = HashSet::new();
    let mut max_id = 0u64;
    let push = |findings: &mut Vec<Finding>, wher: &str, id: Option<u64>, index: Option<usize>, list: Vec<Finding>| {
        for mut f in list {
            f.where_ = wher.to_string();
            f.id = id;
            f.index = index;
            findings.push(f);
        }
    };
    for (wher, sp) in spaces(doc) {
        let Some(map) = doc.space_map(sp) else { continue };
        for (&id, e) in map.iter() {
            checked = checked.saturating_add(1);
            let v = e.to_value();
            push(&mut findings, &wher, Some(id), None, check_entity(doc, &v, &ctx));
            max_id = max_id.max(id);
            let mut ids_f = |fix: &'static str, detail: String, patch: Option<Vec<(String, Patch)>>| {
                let mut f = Finding::new("ids", fix, detail, patch);
                f.where_ = wher.clone();
                f.id = Some(id);
                findings.push(f);
            };
            if e.id != Some(id) {
                ids_f("reid", format!("id {} kept as {id}", e.id.map_or_else(|| "undefined".to_string(), |x| x.to_string())), None);
            } else if let Some(w) = ids.get(&id) {
                ids_f("reid", format!("id {id} also in {w}"), None);
            } else {
                ids.insert(id, wher.clone());
            }
            if let Some(k) = v.get("key")
                && !keys.insert(js::to_js_string(k))
            {
                ids_f("patch", "key".into(), set1("key", Patch::NewKey));
            }
            if let Some(h) = v.get("handle") {
                let h = js::to_js_string(h).to_uppercase();
                if !handles.insert(h.clone()) {
                    ids_f("patch", format!("handle {h}"), set1("handle", Patch::Delete));
                }
            }
        }
    }
    if doc.next_id <= max_id {
        let mut f = Finding::new("ids", "table", format!("next id {} is not past {max_id}", doc.next_id), None);
        f.where_ = "table".into();
        f.next_id = Some(max_id.saturating_add(1));
        findings.push(f);
    }
    for b in doc.blocks.values() {
        for (index, e) in b.entities.iter().enumerate() {
            checked = checked.saturating_add(1);
            let wher = format!("block:{}", b.name);
            push(&mut findings, &wher, None, Some(index), check_entity(doc, &e.to_value(), &ctx));
        }
    }
    for c in cycles(doc) {
        let mut f = Finding::new("cycle", "remove", format!("{} \u{2192} {}", c.block, c.to), None);
        f.where_ = format!("block:{}", c.block);
        f.index = Some(c.index);
        findings.push(f);
    }
    for l in doc.layers.values() {
        if let Some(lt) = l.linetype.as_deref().filter(|s| !s.is_empty())
            && !ctx.linetypes.contains(&lt.to_lowercase())
        {
            let mut f = Finding::new("linetype", "table", format!("{}: {lt}", l.name), None);
            f.where_ = "table".into();
            f.layer_name = Some(l.name.clone());
            findings.push(f);
        }
    }
    let mut counts: Vec<(&'static str, usize)> = Vec::new();
    for f in &findings {
        match counts.iter_mut().find(|(k, _)| *k == f.kind) {
            Some((_, c)) => *c = c.saturating_add(1),
            None => counts.push((f.kind, 1)),
        }
    }
    let total = findings.len();
    Report { findings, counts, total, checked }
}

/// What [`fix_audit`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fixed {
    pub fixed: Vec<(&'static str, usize)>,
    pub removed: usize,
    pub repaired: usize,
    pub total: usize,
}

fn patched(e: &Value, patch: &[(String, Patch)], new_key: &mut dyn FnMut() -> String) -> Value {
    let mut o: Obj = e.as_object().cloned().unwrap_or_default();
    for (k, p) in patch {
        match p {
            Patch::Delete => {
                o.shift_remove(k);
            }
            Patch::Set(v) => {
                o.insert(k.clone(), v.clone());
            }
            Patch::NewKey => {
                o.insert(k.clone(), Value::String(new_key()));
            }
        }
    }
    Value::Object(o)
}

/// `fixAudit(doc, { label, kinds })`: repair what [`audit_doc`] finds, in one undo step. `kinds`: only these (None = all). It runs the
/// check itself. `new_key` gives a fresh key for a repeated one.
pub fn fix_audit(doc: &mut Doc, label: &str, kinds: Option<&[&str]>, new_key: &mut dyn FnMut() -> String) -> Result<Fixed, DocError> {
    let report = audit_doc(doc);
    let todo: Vec<&Finding> = report.findings.iter().filter(|f| kinds.is_none_or(|k| k.contains(&f.kind))).collect();
    let mut res = Fixed::default();
    if todo.is_empty() {
        return Ok(res);
    }
    let space_of = |d: &Doc, wher: &str| -> Option<SpaceId> {
        if wher == "model" {
            return Some(MODEL);
        }
        let name = wher.strip_prefix("layout:")?;
        d.layouts.iter().find(|l| l.name == name).map(|l| l.space)
    };
    let mut fixed_n: Vec<(&'static str, usize)> = Vec::new();
    let mut done = |f: &Finding, res: &mut Fixed| {
        match fixed_n.iter_mut().find(|(k, _)| *k == f.kind) {
            Some((_, c)) => *c = c.saturating_add(1),
            None => fixed_n.push((f.kind, 1)),
        }
        res.total = res.total.saturating_add(1);
    };
    doc.change(label, |d| {
        let mut by_space: Vec<((String, u64), Vec<&Finding>)> = Vec::new();
        for f in &todo {
            let Some(id) = f.id else { continue };
            if f.where_.starts_with("block:") {
                continue;
            }
            let key = (f.where_.clone(), id);
            match by_space.iter_mut().find(|(k, _)| *k == key) {
                Some((_, l)) => l.push(f),
                None => by_space.push((key, vec![f])),
            }
        }
        let mut new_layers: Vec<String> = Vec::new();
        for ((wher, id), list) in &by_space {
            let Some(sp) = space_of(d, wher) else { continue };
            let Some(e) = d.get_in(sp, *id).cloned() else { continue };
            if list.iter().any(|f| f.fix == "remove") {
                d.remove_in(*id, sp)?;
                res.removed = res.removed.saturating_add(1);
                list.iter().for_each(|f| done(f, &mut res));
                continue;
            }
            let mut cur = e.to_value();
            let (mut reid, mut changed) = (false, false);
            for f in list {
                match f.fix {
                    "patch" => {
                        if let Some(p) = &f.patch {
                            cur = patched(&cur, p, new_key);
                            changed = true;
                        }
                    }
                    "layer" => new_layers.push(f.detail.clone()),
                    "reid" => reid = true,
                    _ => {}
                }
                done(f, &mut res);
            }
            let next = Entity::from_value(&cur);
            if reid {
                d.remove_in(*id, sp)?;
                let mut c = next;
                c.id = None;
                c.extra.remove("id");
                d.add_in_id(c, sp)?;
            } else if changed {
                d.replace_in(*id, next, sp)?;
            }
            res.repaired = res.repaired.saturating_add(1);
        }
        let mut by_block: Vec<(String, Vec<&Finding>)> = Vec::new();
        for f in &todo {
            let Some(name) = f.where_.strip_prefix("block:") else { continue };
            match by_block.iter_mut().find(|(k, _)| k == name) {
                Some((_, l)) => l.push(f),
                None => by_block.push((name.to_string(), vec![f])),
            }
        }
        for (name, list) in &by_block {
            let Some(b) = d.blocks.get(name).cloned() else { continue };
            let mut drop: HashSet<usize> = HashSet::new();
            let mut patches: HashMap<usize, Vec<(String, Patch)>> = HashMap::new();
            for f in list {
                let Some(ix) = f.index else { continue };
                match f.fix {
                    "remove" => {
                        drop.insert(ix);
                    }
                    "patch" => patches.entry(ix).or_default().extend(f.patch.clone().unwrap_or_default()),
                    "layer" => new_layers.push(f.detail.clone()),
                    _ => {}
                }
                done(f, &mut res);
            }
            let mut entities: Vec<Entity> = Vec::new();
            for (i, e) in b.entities.iter().enumerate() {
                if drop.contains(&i) {
                    res.removed = res.removed.saturating_add(1);
                } else if let Some(p) = patches.get(&i) {
                    entities.push(Entity::from_value(&patched(&e.to_value(), p, new_key)));
                    res.repaired = res.repaired.saturating_add(1);
                } else {
                    entities.push(e.clone());
                }
            }
            let nb = Block { entities: entities.into(), ..b };
            d.define_block_owned(nb)?;
        }
        let tables: Vec<&&Finding> = todo.iter().filter(|f| f.fix == "table").collect();
        if !new_layers.is_empty() || tables.iter().any(|f| f.layer_name.is_some()) {
            let mut st: LayerState = d.layer_state();
            for nl in &new_layers {
                if !st.list.iter().any(|l| &l.name == nl) {
                    st.list.push(Layer {
                        name: nl.clone(),
                        color: Color::Num(7.0),
                        on: true,
                        frozen: false,
                        locked: false,
                        plot: true,
                        linetype: Some("Continuous".into()),
                        lineweight: Some(-3.0),
                        new_vp_frozen: None,
                        extra: Obj::new(),
                    });
                    res.repaired = res.repaired.saturating_add(1);
                }
            }
            for f in &tables {
                if let Some(ln) = &f.layer_name {
                    if let Some(l) = st.list.iter_mut().find(|x| &x.name == ln) {
                        l.linetype = Some("Continuous".into());
                        res.repaired = res.repaired.saturating_add(1);
                    }
                    done(f, &mut res);
                }
            }
            d.set_layer_state(&st)?;
        }
        for f in &tables {
            if let Some(nx) = f.next_id.filter(|x| *x > 0) {
                d.next_id = d.next_id.max(nx);
                res.repaired = res.repaired.saturating_add(1);
                done(f, &mut res);
            }
        }
        Ok(())
    })?;
    res.fixed = fixed_n;
    Ok(res)
}

/// One Problem of the shared panel (`auditProblems`): one per kind, with the fix `{ action: 'audit', args: { kind } }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub code: String,
    /// `note` or `warning`
    pub severity: &'static str,
    pub key: String,
    pub n: usize,
    pub text: String,
    /// up to 50 objects (`{ kind: 'entity', id }`), else the drawing file
    pub about: Vec<(String, String)>,
    pub fix_action: &'static str,
    pub fix_kind: &'static str,
    pub fix_text: String,
}
const MAX_ABOUT: usize = 50;
/// `skip(e)` of `auditProblems`: the objects another source already reports (given the object's JSON, or None).
pub type SkipFn<'a> = &'a dyn Fn(Option<&Value>) -> bool;
/// `auditProblems(doc, { t, skip })`: the findings as Problems. `say(key, n)` gives the words (`audit.kind.<kind>` with `n`, and `audit.fix`).
pub fn audit_problems(doc: &Doc, say: &dyn Fn(&str, Option<usize>) -> String, skip: Option<SkipFn<'_>>) -> Vec<Problem> {
    let r = audit_doc(doc);
    let mut out = Vec::new();
    for kind in AUDIT_KINDS {
        let mut list: Vec<&Finding> = r.findings.iter().filter(|f| f.kind == kind).collect();
        if let (Some(skip), "zero") = (skip, kind) {
            list.retain(|f| {
                let Some(id) = f.id.filter(|_| !f.where_.starts_with("block:")) else { return true };
                let sp = if f.where_ == "model" {
                    Some(MODEL)
                } else {
                    f.where_.strip_prefix("layout:").and_then(|n| doc.layouts.iter().find(|l| l.name == n)).map(|l| l.space)
                };
                let v = sp.and_then(|s| doc.get_in(s, id)).map(Entity::to_value);
                !skip(v.as_ref())
            });
        }
        if list.is_empty() {
            continue;
        }
        let mut about: Vec<(String, String)> = list
            .iter()
            .filter(|f| f.id.is_some() && !f.where_.starts_with("block:"))
            .take(MAX_ABOUT)
            .filter_map(|f| f.id.map(|i| ("entity".to_string(), i.to_string())))
            .collect();
        if about.is_empty() {
            about.push(("file".into(), "drawing".into()));
        }
        let key = format!("audit.kind.{kind}");
        out.push(Problem {
            code: format!("audit.{kind}"),
            severity: if matches!(kind, "layer" | "style" | "linetype") { "note" } else { "warning" },
            text: say(&key, Some(list.len())),
            key,
            n: list.len(),
            about,
            fix_action: "audit",
            fix_kind: kind,
            fix_text: say("audit.fix", None),
        });
    }
    out
}
