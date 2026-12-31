//! `api.layers` for add-ons (0.17.0 `addons/api-layers.js`, add-on API 1.8): the logic of the object, over a [`Doc`]. One
//! implementation with the Layers list and LAYMCH: it calls [`move_to_layer`], [`merge_layers`] and `Doc::set_layer`, so an add-on
//! and a person get the same result and the same undo steps.
//!
//! A refusal (a locked layer, layer 0, the current layer, an unknown name) is a [`Said`] — a catalog key and its variables, the words are
//! the caller's — and the call "returns false"; wrong arguments (a developer's mistake) are an [`ApiError::Bad`] with the reference's
//! text. Not ported: the add-on object itself (`track`, `ctx.print`). The change subscription `doc.on(check)` of `onChange` is [`LayersWatcher`]:
//! it listens to the drawing ([`Doc::subscribe`]) and [`LayersWatcher::poll`] is `check()`.

use std::collections::HashSet;

use cc_cad::entity::{Color, Entity};
use cc_cad::groups::{groups_of, list_groups};
use cc_cad::layertools::{change_layers, merge_layers};
use cc_cad::{Doc, DocError, MODEL, Obj, SpaceId, Subscription, aci_hex, js};
use serde_json::{Value, json};

use crate::layermove::{MoveError, Moved, duplicate_layer_with, find_layer, layer_name_problem, move_to_layer};

/// What the reference throws (`api.layers.<what>`) or the drawing refused.
#[derive(Clone, Debug, PartialEq)]
pub enum ApiError {
    Bad(String),
    Doc(DocError),
}
impl From<DocError> for ApiError {
    fn from(e: DocError) -> Self {
        ApiError::Doc(e)
    }
}
fn bad<T>(what: &str) -> Result<T, ApiError> {
    Err(ApiError::Bad(format!("api.layers.{what}")))
}

/// A sentence the reference prints: its catalog key and variables.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Said {
    pub key: &'static str,
    pub vars: Vec<(&'static str, String)>,
}
fn said(key: &'static str, vars: &[(&'static str, &str)]) -> Said {
    Said { key, vars: vars.iter().map(|(k, v)| (*k, (*v).to_string())).collect() }
}

/// A call that did it, or said why not (the reference prints the sentence and returns false).
#[derive(Clone, Debug, PartialEq)]
pub enum Reply<T> {
    Done(T),
    Said(Said),
}
pub type Out<T> = Result<Reply<T>, ApiError>;

/// What `list()` and `get()` give for a layer.
#[derive(Clone, Debug, PartialEq)]
pub struct LayerInfo {
    pub name: String,
    pub color: Value,
    pub hex: String,
    pub on: bool,
    pub frozen: bool,
    pub locked: bool,
    pub plot: bool,
    pub linetype: String,
    pub lineweight: f64,
    pub transparency: f64,
    pub current: bool,
    pub count: usize,
}

/// `layerIndex(doc, map)`: which object is on which layer (ids bottom of the draw order first) and the sum of those ids, layers in the
/// order they are first met.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LayerIndex {
    pub by_layer: Vec<(String, Vec<u64>, f64)>,
}
impl LayerIndex {
    pub fn ids(&self, layer: &str) -> Option<&[u64]> {
        self.by_layer.iter().find(|(k, _, _)| k == layer).map(|(_, v, _)| v.as_slice())
    }
}
/// `layerIndex(doc, map)` for one space.
pub fn layer_index(doc: &Doc, space: SpaceId) -> LayerIndex {
    let mut out = LayerIndex::default();
    for e in doc.space_entities(space) {
        let Some(id) = e.id else { continue };
        let k = e.layer.as_deref().unwrap_or("0");
        // ids are far below 2^53: the sum is exact, as the reference's number is
        #[allow(clippy::cast_precision_loss)]
        let idf = id as f64;
        match out.by_layer.iter_mut().find(|(n, _, _)| n == k) {
            Some((_, v, s)) => {
                v.push(id);
                *s += idf;
            }
            None => out.by_layer.push((k.to_string(), vec![id], idf)),
        }
    }
    out
}

/// `nextLayerName(names, fmt)`: `fmt(N)` with N = how many layers there are + 1, raised until no layer has that name (case ignored).
pub fn next_layer_name(names: &[String], fmt: &dyn Fn(u64) -> String) -> String {
    let have: HashSet<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let mut n = u64::try_from(names.len()).unwrap_or(u64::MAX).saturating_add(1);
    loop {
        let s = fmt(n);
        if !have.contains(&s.to_lowercase()) {
            return s;
        }
        n = n.saturating_add(1);
    }
}
/// `newLayerName(doc)`: `nextLayerName` for a drawing; `fmt` makes the name from N (the catalog's `layer.new.name`).
pub fn new_layer_name(doc: &Doc, fmt: &dyn Fn(u64) -> String) -> String {
    let names: Vec<String> = doc.layers.keys().cloned().collect();
    next_layer_name(&names, fmt)
}

fn is_hex6(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s.bytes().skip(1).all(|b| b.is_ascii_hexdigit())
}

/// The layer as `list()` / `get()` show it (`copy` of the reference).
pub fn layer_info(doc: &Doc, name: &str, idx: Option<&LayerIndex>) -> Option<LayerInfo> {
    let l = doc.layers.get(name)?;
    let own;
    let idx = match idx {
        Some(i) => i,
        None => {
            own = layer_index(doc, doc.space);
            &own
        }
    };
    let hex = match &l.color {
        Color::Str(s) if is_hex6(s) => s.to_lowercase(),
        c => {
            let n = match c {
                Color::Num(n) => *n,
                Color::Str(s) => js::str_to_number(s),
                Color::Null => 0.0,
            };
            let n = if n.is_nan() || n == 0.0 { 7.0 } else { n };
            let h = aci_hex(n);
            if h == "ink" { "#000000".to_string() } else { h }
        }
    };
    Some(LayerInfo {
        name: l.name.clone(),
        color: l.color.to_value(),
        hex,
        on: l.on,
        frozen: l.frozen,
        locked: l.locked,
        plot: l.plot,
        linetype: l.linetype.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "Continuous".to_string()),
        lineweight: l.lineweight.filter(|w| w.is_finite()).unwrap_or(-3.0),
        transparency: js::finite(l.extra.get("tr")).unwrap_or(0.0),
        current: doc.current.layer == l.name,
        count: idx.ids(&l.name).map_or(0, <[u64]>::len),
    })
}

/// `list()`: every layer, in the drawing's order.
pub fn list(doc: &Doc) -> Vec<LayerInfo> {
    let idx = layer_index(doc, doc.space);
    doc.layers.keys().filter_map(|n| layer_info(doc, n, Some(&idx))).collect()
}
/// `get(name)`: one layer (case ignored), or None.
pub fn get(doc: &Doc, name: &Value) -> Result<Option<LayerInfo>, ApiError> {
    let Some(name) = name.as_str() else { return bad("get: a layer name") };
    Ok(find_layer(doc, name).and_then(|n| layer_info(doc, &n, None)))
}
/// `current()`
pub fn current(doc: &Doc) -> String {
    doc.current.layer.clone()
}

/// `patchOf(spec, where)`: check a patch's types → the stored fields (transparency is stored as `tr`).
pub fn patch_of(spec: &Value, wher: &str) -> Result<Obj, ApiError> {
    if !spec.is_object() && !spec.is_array() {
        return bad(&format!("{wher}: an object"));
    }
    let mut o = Obj::new();
    for k in ["on", "frozen", "locked", "plot"] {
        if let Some(v) = spec.get(k) {
            if !v.is_boolean() {
                return bad(&format!("{wher}: {k} is true or false"));
            }
            o.insert(k.to_string(), v.clone());
        }
    }
    if let Some(c) = spec.get("color") {
        let ok = match c {
            Value::Number(n) => n.as_f64().is_some_and(|f| f.fract() == 0.0 && (1.0..=255.0).contains(&f)),
            Value::String(s) => is_hex6(s),
            _ => false,
        };
        if !ok {
            return bad(&format!("{wher}: color is 1-255 or \"#rrggbb\""));
        }
        o.insert("color".into(), c.clone());
    }
    if let Some(v) = spec.get("linetype") {
        match v.as_str().map(js::trim) {
            Some(s) if !s.is_empty() => o.insert("linetype".into(), json!(s)),
            _ => return bad(&format!("{wher}: linetype is a name")),
        };
    }
    if let Some(v) = spec.get("lineweight") {
        if !v.is_number() {
            return bad(&format!("{wher}: lineweight is a number"));
        }
        o.insert("lineweight".into(), v.clone());
    }
    if let Some(v) = spec.get("transparency") {
        match v.as_f64() {
            Some(f) if v.is_number() && (0.0..=90.0).contains(&f) => o.insert("tr".into(), json!(js::round(f))),
            _ => return bad(&format!("{wher}: transparency is 0-90")),
        };
    }
    Ok(o)
}

/// `setCurrent(name)`: turns the layer on and thaws it too.
pub fn set_current(doc: &mut Doc, name: &Value) -> Out<bool> {
    let Some(name) = name.as_str() else { return bad("setCurrent: a layer name") };
    let Some(n) = find_layer(doc, name) else { return Ok(Reply::Said(said("api.layers.none", &[("layer", &js::slice16(name, 60))]))) };
    doc.set_layer(&n, &Obj::new(), true)?;
    Ok(Reply::Done(true))
}

/// `add(spec)`: a layer by `{ name?, color, on, ... }`; an existing one comes back as it is, never changed. `fmt` makes "Layer N".
pub fn add(doc: &mut Doc, spec: &Value, fmt: &dyn Fn(u64) -> String) -> Result<LayerInfo, ApiError> {
    let name_v = spec.get("name");
    if !(spec.is_object() || spec.is_array()) || name_v.is_some_and(|v| !v.is_string()) {
        return bad("add: { name } (name may be left out: it is then \"Layer N\")");
    }
    let name = match name_v.and_then(Value::as_str) {
        None => new_layer_name(doc, fmt),
        Some(s) => js::trim(s).to_string(),
    };
    if layer_name_problem(&name).is_some() {
        return bad(&format!("add: {} is not a usable layer name", js::slice16(&name, 40)));
    }
    let info_of = |d: &Doc, n: &str| layer_info(d, n, None).ok_or_else(|| ApiError::Doc(DocError::Failed("layer missing".into())));
    if let Some(have) = find_layer(doc, &name) {
        return info_of(doc, &have);
    }
    let mut patch = Obj::new();
    patch.insert("color".into(), json!(7));
    for (k, v) in patch_of(spec, "add")? {
        patch.insert(k, v);
    }
    doc.set_layer(&name, &patch, false)?;
    info_of(doc, &name)
}

/// `set(name, patch)`: change a layer (and rename it, which moves its objects in the same step).
pub fn set(doc: &mut Doc, name: &Value, patch: &Value) -> Out<LayerInfo> {
    let Some(name) = name.as_str() else { return bad("set: a layer name") };
    let mut o = patch_of(patch, "set")?;
    let Some(n) = find_layer(doc, name) else { return Ok(Reply::Said(said("api.layers.none", &[("layer", &js::slice16(name, 60))]))) };
    let off = o.get("on") == Some(&json!(false)) || o.get("frozen") == Some(&json!(true));
    if n == doc.current.layer && off {
        return Ok(Reply::Said(said("api.layers.current", &[("layer", &n)])));
    }
    let mut to: Option<String> = None;
    if let Some(pn) = patch.get("name") {
        let Some(pn) = pn.as_str() else { return bad("set: name is a string") };
        let w = js::trim(pn);
        if w != n {
            if n == "0" {
                return Ok(Reply::Said(said("cmd.rename.zero", &[])));
            }
            if layer_name_problem(w).is_some() {
                return Ok(Reply::Said(said("api.layers.badname", &[("name", &js::slice16(w, 60))])));
            }
            if find_layer(doc, w).is_some_and(|f| f != n) {
                return Ok(Reply::Said(said("api.layers.taken", &[("layer", w)])));
            }
            to = Some(w.to_string());
        }
    }
    let target = to.clone().unwrap_or_else(|| n.clone());
    if !o.is_empty() || to.is_some() {
        if let Some(t) = &to {
            o.insert("name".into(), json!(t));
        }
        doc.set_layer(&n, &o, false)?;
    }
    match layer_info(doc, &target, None) {
        Some(i) => Ok(Reply::Done(i)),
        None => Err(ApiError::Doc(DocError::Failed("layer missing".into()))),
    }
}

/// `objectCount(name)`: the objects on the layer in the model, on every sheet and in every block.
fn object_count(doc: &Doc, name: &str) -> usize {
    let a = doc.every_entity().filter(|e| e.layer.as_deref() == Some(name)).count();
    let b = doc.blocks.values().flat_map(|b| b.entities.iter()).filter(|e| e.layer.as_deref() == Some(name)).count();
    a.saturating_add(b)
}

/// `remove(name, { moveTo })`: take a layer away; its objects go to `moveTo` (merged), or the call says it is busy.
pub fn remove(doc: &mut Doc, name: &Value, move_to: Option<&Value>) -> Out<bool> {
    let Some(name) = name.as_str() else { return bad("remove: a layer name") };
    let Some(n) = find_layer(doc, name) else { return Ok(Reply::Said(said("api.layers.none", &[("layer", &js::slice16(name, 60))]))) };
    if n == "0" {
        return Ok(Reply::Said(said("api.layers.zero", &[])));
    }
    if n == doc.current.layer {
        return Ok(Reply::Said(said("api.layers.current", &[("layer", &n)])));
    }
    if doc.layers.get(&n).is_some_and(|l| l.locked) {
        return Ok(Reply::Said(said("api.layers.locked", &[("layer", &n)])));
    }
    if object_count(doc, &n) > 0 {
        let Some(mv) = move_to.filter(|v| !v.is_null()) else { return Ok(Reply::Said(said("api.layers.busy", &[("layer", &n)]))) };
        let Some(mv) = mv.as_str() else { return bad("remove: moveTo is a layer name") };
        let to = match find_layer(doc, mv) {
            Some(t) if t != n => t,
            _ => return Ok(Reply::Said(said("api.layers.none", &[("layer", &js::slice16(mv, 60))]))),
        };
        return match merge_layers(doc, std::slice::from_ref(&n), &to)? {
            Ok(_) => Ok(Reply::Done(true)),
            Err(_) => Ok(Reply::Said(said("api.layers.none", &[("layer", &to)]))),
        };
    }
    change_layers(doc, "LAYER", |s| s.list.retain(|l| l.name != n))?;
    Ok(Reply::Done(true))
}

/// `of(ids)`: the layer of each object of the open space that exists.
pub fn of(doc: &Doc, ids: &[u64]) -> Vec<(u64, String)> {
    ids.iter().filter_map(|&id| doc.get(id).map(|e| (id, e.layer.clone().unwrap_or_else(|| "0".to_string())))).collect()
}

/// `objects(name, { space })`: the ids on a layer, bottom of the draw order first; the open space, "model", or a sheet by name.
pub fn objects(doc: &Doc, name: &Value, space: Option<&str>) -> Result<Vec<u64>, ApiError> {
    let Some(name) = name.as_str() else { return bad("objects: a layer name") };
    let sp = match space {
        None => Some(doc.space),
        Some("model") => Some(MODEL),
        Some(s) => doc.layouts.iter().find(|l| l.name == s).map(|l| l.space),
    };
    let (Some(sp), Some(n)) = (sp, find_layer(doc, name)) else { return Ok(Vec::new()) };
    Ok(layer_index(doc, sp).ids(&n).map(<[u64]>::to_vec).unwrap_or_default())
}

/// `withGroupMates(doc, ids, map)`: the ids plus every other member of each group they belong to.
pub fn with_group_mates(doc: &Doc, ids: &[u64], space: SpaceId) -> Vec<u64> {
    let mut out: Vec<u64> = Vec::new();
    let mut seen: HashSet<u64> = HashSet::new();
    for &i in ids {
        if seen.insert(i) {
            out.push(i);
        }
    }
    let mut groups = None;
    for &id in ids {
        let Some(e) = doc.get_in(space, id).filter(|e: &&Entity| e.extra.contains_key("xd")) else { continue };
        for g in groups_of(e) {
            let all = groups.get_or_insert_with(|| list_groups(doc, space));
            if let Some(gr) = all.iter().find(|x| x.name == g.name) {
                for &m in &gr.ids {
                    if seen.insert(m) {
                        out.push(m);
                    }
                }
            }
        }
    }
    out
}

/// `moveSaid(r, copy)`: the sentences for a result of `moveToLayer` (the catalog's `layermove.*`; `n` is a count).
pub fn move_said(r: &Moved, copy: bool) -> Vec<Said> {
    let mut out = Vec::new();
    let n = if copy { r.copied } else { r.moved };
    let ns = |n: usize| n.to_string();
    if n > 0 {
        out.push(said(if copy { "layermove.copied" } else { "layermove.moved" }, &[("n", &ns(n)), ("layer", &r.layer)]));
    } else if r.same > 0 && r.locked == 0 && r.held == 0 {
        out.push(said("layermove.same", &[("layer", &r.layer)]));
    } else if r.locked == 0 && r.held == 0 {
        out.push(said("layermove.nothing", &[]));
    }
    if r.locked > 0 {
        out.push(said("layermove.locked", &[("n", &ns(r.locked))]));
    }
    if r.held > 0 {
        out.push(said("layermove.held", &[("n", &ns(r.held))]));
    }
    out
}

/// What `move(ids, name, opts)` did: the count (None = it returned false) and what it printed.
#[derive(Clone, Debug, PartialEq)]
pub struct MoveReply {
    pub moved: Option<usize>,
    pub said: Vec<Said>,
}

/// `moveToLayer(doc, ids, layer, { create, copy, groups })` as the API calls it, or the sentence of its `error`.
pub fn move_ids(doc: &mut Doc, ids: &[u64], name: &str, create: bool, groups: bool, label: &str) -> Result<Result<Moved, Said>, ApiError> {
    let list = if groups { with_group_mates(doc, ids, doc.space) } else { ids.to_vec() };
    match move_to_layer(doc, &list, name, create, false, label) {
        Ok(m) => Ok(Ok(m)),
        Err(MoveError::NoLayer) => Ok(Err(said("cmd.layer.none", &[("layer", js::trim(name))]))),
        Err(MoveError::BadName) => Ok(Err(said("layermove.badname", &[("name", &js::slice16(js::trim(name), 60))]))),
        Err(MoveError::Doc(e)) => Err(e.into()),
    }
}

/// `move(ids, name, { create, groups })`: the number moved, or false after saying why.
pub fn move_(doc: &mut Doc, ids: &[u64], name: &Value, create: bool, groups: bool, label: &str) -> Result<MoveReply, ApiError> {
    let Some(name) = name.as_str() else { return bad("move: a layer name") };
    let r = match move_ids(doc, ids, name, create, groups, label)? {
        Ok(r) => r,
        Err(s) => return Ok(MoveReply { moved: None, said: vec![s] }),
    };
    let n = r.moved;
    if n == 0 && (r.locked > 0 || r.held > 0) {
        return Ok(MoveReply { moved: None, said: move_said(&r, false) });
    }
    let said = if r.locked > 0 || r.held > 0 { move_said(&Moved { moved: 0, same: 0, ..r }, false) } else { Vec::new() };
    Ok(MoveReply { moved: Some(n), said })
}

/// `duplicate(name, { objects })`: the copy's name, or the sentence why not. One undo step.
pub fn duplicate(doc: &mut Doc, name: &Value, objects: bool, word: &str, label: &str) -> Out<String> {
    let Some(name) = name.as_str() else { return bad("duplicate: a layer name") };
    match duplicate_layer_with(doc, name, word, label, objects)? {
        Some((n, _)) => Ok(Reply::Done(n)),
        None => Ok(Reply::Said(said("cmd.layer.none", &[("layer", &js::slice16(name, 60))]))),
    }
}

/// What `onChange` compares after each change of the drawing (`signature()`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signature {
    pub table: String,
    pub cur: String,
    pub objs: String,
}
/// `signature()`: the layer table (as JSON, for comparison only), the current layer and who is on which layer.
pub fn signature(doc: &Doc) -> Signature {
    let table: Vec<Value> = doc
        .layers
        .values()
        .map(|l| {
            json!({ "name": l.name, "color": l.color.to_value(), "on": l.on, "frozen": l.frozen, "locked": l.locked, "plot": l.plot,
                          "linetype": l.linetype, "lineweight": l.lineweight, "extra": l.extra })
        })
        .collect();
    let ix = layer_index(doc, doc.space);
    let objs = ix.by_layer.iter().map(|(k, v, s)| format!("{k}:{}:{}", v.len(), js::num_to_string(*s))).collect::<Vec<_>>().join("|");
    Signature { table: js::json_stringify(&Value::Array(table)), cur: doc.current.layer.clone(), objs }
}
/// `check()`'s kinds: what differs from the last signature (empty when there was none: the first look only records it).
pub fn changed_kinds(last: Option<&Signature>, now: &Signature) -> Vec<&'static str> {
    let Some(was) = last else { return Vec::new() };
    let mut k = Vec::new();
    if was.table != now.table {
        k.push("layers");
    }
    if was.cur != now.cur {
        k.push("current");
    }
    if was.objs != now.objs {
        k.push("objects");
    }
    k
}

/// `onChange(fn)`'s listener (`start` / `check` / `stop`): the layer table, the current layer and who is on which layer are compared after each
/// change of the drawing. The JavaScript calls `check` from `doc.on`; here the owner calls [`LayersWatcher::poll`] when it is idle and gets
/// what `fn(kinds[0], kinds)` would have got.
#[derive(Debug)]
pub struct LayersWatcher {
    sub: Subscription,
    last: Option<Signature>,
}
impl LayersWatcher {
    /// `start()`: record the signature and listen.
    pub fn start(doc: &mut Doc) -> LayersWatcher {
        let last = Some(signature(doc));
        LayersWatcher { sub: doc.subscribe(), last }
    }
    /// `check()`: the kinds that changed ("layers", "current", "objects") since the last look; empty when the drawing did not change, a change is
    /// open (the events wait for it to end), or nothing the watcher compares moved. The first kind is what `fn` gets as its first argument.
    pub fn poll(&mut self, doc: &mut Doc) -> Vec<&'static str> {
        if doc.in_change() {
            return Vec::new();
        }
        if doc.poll(&self.sub).is_empty() {
            return Vec::new();
        }
        let now = signature(doc);
        let kinds = changed_kinds(self.last.as_ref(), &now);
        self.last = Some(now);
        kinds
    }
    /// `stop()` (the last `off()`): stop listening.
    pub fn stop(self, doc: &mut Doc) {
        doc.unsubscribe(self.sub);
    }
}
