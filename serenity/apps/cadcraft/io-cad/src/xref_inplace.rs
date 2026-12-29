//! xref-inplace.js (0.17.0): editing a linked drawing in place (REFEDIT on a link). The logic that works on data: why a link
//! cannot be edited ([`link_refusal`]), pairing the link's objects with those of the file as read ([`match_file`]), what the
//! session changed ([`session_edits`]), the linked file's drawing with those edits ([`file_drawing`]), the link's block
//! as the written file reads it ([`as_in_file`]), what a written file lacks ([`missing_from`]), what a reader could not keep
//! ([`not_kept`]) and whether the person's own part of the drawing changed ([`own_state`]).
//!
//! Layers, blocks and objects are JSON objects as a drawing file holds them. Not here: the session itself (`openLinkEdit`,
//! `keepLinkEdit`, `discardLinkEdit` and the `follow` hook), which stands on `Doc.refEdit` and `Doc.editHooks`; the Doc of this
//! tree has neither.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use cc_cad::entity::Entity;
use cc_cad::js;
use cc_cad_geom::geom::M;
use cc_cad_geom::tx::tx_entity;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

fn up(v: &Value) -> String {
    js::to_js_string(v).to_uppercase()
}
fn s_of(v: Option<&Value>) -> String {
    v.map(js::to_js_string).unwrap_or_default()
}
fn list_of<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}
/// `Math.abs(v ?? 1)`
fn num(v: Option<&Value>) -> f64 {
    match v {
        None | Some(Value::Null) => 1.0,
        Some(x) => js::to_number(x).abs(),
    }
}
fn is_root(b: &Value) -> bool {
    b.get("xref").is_some_and(|x| js::truthy(Some(x)) && x.get("of").is_none())
}

/// What `linkRefusal` looks at: the drawing's state and the reference's object and block.
#[derive(Clone, Copy, Debug, Default)]
pub struct RefusalInput<'a> {
    pub ref_edit: bool,
    pub block_edit: bool,
    /// `doc.get(refId)`
    pub entity: Option<&'a Value>,
    /// `doc.blocks.get(entity.block)` when the object is an insert
    pub block: Option<&'a Value>,
    pub live_hook: bool,
}

/// `linkRefusal(doc, refId)`: why this reference cannot be edited, before its file is looked at → a text key, or None.
pub fn link_refusal(i: &RefusalInput) -> Option<&'static str> {
    if i.ref_edit {
        return Some("cmd.refedit.already");
    }
    if i.block_edit {
        return Some("cmd.refedit.bedit");
    }
    let e = i.entity.filter(|e| e.get("type").and_then(Value::as_str) == Some("insert"));
    let blk = match (e, i.block) {
        (Some(_), Some(b)) => Some(b),
        _ => None,
    };
    let Some(blk) = blk.filter(|b| js::truthy(b.get("xref"))) else { return Some("cmd.refedit.noref") };
    let Some(e) = e else { return Some("cmd.refedit.noref") };
    if !is_root(blk) {
        return Some("xref.inplace.nested");
    }
    let x = blk.get("xref");
    if js::truthy(x.and_then(|x| x.get("ifc"))) {
        return Some("xref.inplace.ifc");
    }
    if x.and_then(|x| x.get("loaded")) == Some(&Value::Bool(false)) || list_of(blk, "entities").is_empty() {
        return Some("xref.inplace.unloaded");
    }
    let (sx, sy) = (num(e.get("sx")), num(e.get("sy")));
    if (sx - sy).abs() > 1e-9 * js::max(sx, sy) {
        return Some("xref.inplace.nonuniform");
    }
    if i.live_hook {
        return Some("xref.inplace.live");
    }
    None
}

fn sorted(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
            let mut o = Map::new();
            for k in keys {
                o.insert(k.clone(), sorted(&m[k]));
            }
            Value::Object(o)
        }
        Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
        other => other.clone(),
    }
}

/// `sig(e)`: a text for one object that is the same for the file's object and the link's copy of it.
pub fn sig(e: &Value) -> String {
    let mut o = e.as_object().cloned().unwrap_or_default();
    let layer = if js::truthy(o.get("layer")) { o["layer"].clone() } else { json!("0") };
    o.insert("layer".into(), layer);
    let color = o.get("color").cloned().unwrap_or(Value::Null);
    o.insert("color".into(), color);
    o.shift_remove("id");
    o.shift_remove("key");
    js::json_stringify(&sorted(&Value::Object(o)))
}

fn strip(root: &str, n: &Value) -> Value {
    match n {
        Value::String(s) if s.starts_with(&format!("{root}|")) => json!(s[root.len() + 1..]),
        other => other.clone(),
    }
}

/// `toFileNames(root, e)`: a link's object with the names the linked file knows: "Plan|Walls" → "Walls".
pub fn to_file_names(root: &str, e: &Value) -> Value {
    let mut c = e.as_object().cloned().unwrap_or_default();
    let layer = if js::truthy(c.get("layer")) { c["layer"].clone() } else { json!("0") };
    c.insert("layer".into(), strip(root, &layer));
    c.shift_remove("id");
    c.shift_remove("key");
    if let Some(b) = c.get("block").cloned() {
        c.insert("block".into(), strip(root, &b));
    }
    Value::Object(c)
}

fn overlay_names(raw: &Value) -> HashSet<String> {
    list_of(raw, "blocks")
        .iter()
        .filter(|b| b.get("xref").is_some_and(|x| js::truthy(Some(x)) && x.get("of").is_none() && js::truthy(x.get("overlay"))))
        .map(|b| s_of(b.get("name")))
        .collect()
}

/// `matchFile(raw, doc, name)`: pair the link's objects with those of the file as read now → the index into `raw.entities`
/// of each (in the link's order), or None when the two do not hold the same objects. Overlay links of the file are not part of
/// the link. `link_entities` is the link block's objects.
pub fn match_file(raw: &Value, link_entities: &[Value], name: &str) -> Option<Vec<usize>> {
    let overlay = overlay_names(raw);
    let mut queues: HashMap<String, Vec<usize>> = HashMap::new();
    let mut n = 0;
    for (i, e) in list_of(raw, "entities").iter().enumerate() {
        if e.get("type").and_then(Value::as_str) == Some("insert")
            && e.get("block").and_then(Value::as_str).is_some_and(|b| overlay.contains(b))
        {
            continue;
        }
        queues.entry(sig(e)).or_default().push(i);
        n += 1;
    }
    if n != link_entities.len() {
        return None;
    }
    let mut out = Vec::new();
    for e in link_entities {
        let q = queues.get_mut(&sig(&to_file_names(name, e)))?;
        if q.is_empty() {
            return None;
        }
        out.push(q.remove(0));
    }
    Some(out)
}

/// What the drawing holds, by name, for [`own_state`].
#[derive(Clone, Copy, Debug)]
pub struct Own<'a> {
    pub model: &'a [Value],
    /// `{ name, paper, entities }`
    pub layouts: &'a [Value],
    pub layers: &'a [Value],
    pub blocks: &'a [Value],
}

/// `ownState(doc, name, skip)`: what the drawing holds that is not the link and not the working set: did anything of the
/// person's own change? A text to compare. `skip` holds ids of objects left out.
pub fn own_state(d: &Own, name: &str, skip: Option<&HashSet<String>>) -> String {
    let p = format!("{name}|");
    let mine = |n: &str| n == name || n.starts_with(&p);
    let skipped = |e: &Value| skip.is_some_and(|s| e.get("id").is_some_and(|i| s.contains(&js::to_js_string(i))));
    let list = |l: &[Value]| -> Vec<Value> { l.iter().filter(|e| !skipped(e)).map(|e| json!(sig(e))).collect() };
    let v = json!([
        list(d.model),
        d.layouts.iter().map(|l| json!([l.get("name"), l.get("paper"), list(list_of(l, "entities"))])).collect::<Vec<_>>(),
        d.layers.iter().filter(|l| !mine(&s_of(l.get("name")))).collect::<Vec<_>>(),
        d.blocks
            .iter()
            .filter(|b| !mine(&s_of(b.get("name"))))
            .map(|b| json!([b.get("name"), b.get("base"), list_of(b, "entities").iter().map(|e| json!(sig(e))).collect::<Vec<_>>()]))
            .collect::<Vec<_>>(),
    ]);
    js::json_stringify(&v)
}

/// One object of the link as the session holds it.
#[derive(Clone, Debug)]
pub struct SessionItem {
    pub id: i64,
    /// the object as the link's block holds it
    pub orig: Value,
    /// None: removed; Some(None): untouched (still the copy placed at the start); Some(Some(x)): the object now
    pub now: Option<Option<Value>>,
}

/// What `sessionEdits` gives: the working set back in the link's own space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionEdits {
    /// the link's block, host names
    pub entities: Vec<Value>,
    pub removed: Vec<usize>,
    /// (index in the link, the changed object)
    pub changed: Vec<(usize, Value)>,
    pub added: Vec<Value>,
}

fn back(x: &Value, inv: &M) -> Value {
    let e = tx_entity(&Entity::from_value(x), inv);
    let mut v = e.to_value();
    if let Some(o) = v.as_object_mut() {
        o.shift_remove("id");
        o.shift_remove("key");
    }
    v
}

/// `sessionEdits(doc)`: `inv` is the inverse of the matrix that placed the link's copies, `root` the link's name, `items` the
/// link's objects and `others` the session's other ids (`re.ids`, in order) with the object each has now (None: gone).
pub fn session_edits(root: &str, inv: &M, items: &[SessionItem], others: &[(i64, Option<Value>)]) -> SessionEdits {
    let mut out = SessionEdits::default();
    let mut known: HashSet<i64> = HashSet::new();
    for (i, it) in items.iter().enumerate() {
        known.insert(it.id);
        match &it.now {
            None => out.removed.push(i),
            Some(None) => out.entities.push(it.orig.clone()),
            Some(Some(now)) => {
                let mut c = back(now, inv);
                if let (Some(h), Some(o)) = (it.orig.get("handle"), c.as_object_mut()) {
                    o.insert("handle".into(), h.clone());
                }
                out.changed.push((i, c.clone()));
                out.entities.push(c);
            }
        }
    }
    for (id, now) in others {
        let Some(now) = now else { continue };
        if known.contains(id) {
            continue;
        }
        let mut c = back(now, inv);
        if let Some(o) = c.as_object_mut()
            && !js::truthy(o.get("layer"))
        {
            o.insert("layer".into(), json!(root));
        }
        out.added.push(c.clone());
        out.entities.push(c);
    }
    out
}

fn spell(list: &[Value]) -> impl Fn(&str) -> String {
    let mut m: HashMap<String, String> = HashMap::new();
    for x in list {
        m.insert(up(x.get("name").unwrap_or(&Value::Null)), s_of(x.get("name")));
    }
    move |n: &str| m.get(&n.to_uppercase()).cloned().unwrap_or_else(|| n.to_string())
}

/// The drawing's lookups `fileDrawing` makes: the link's layers and blocks by name and the drawing's linetypes.
pub struct Lookups<'a> {
    pub layer: &'a dyn Fn(&str) -> Option<Value>,
    pub block: &'a dyn Fn(&str) -> Option<Value>,
    pub linetype: &'a dyn Fn(&str) -> Option<Value>,
}

/// What `fileDrawing` gives.
#[derive(Clone, Debug, PartialEq)]
pub enum FileDrawing {
    Drawing {
        drawing: Value,
        edits: SessionEdits,
    },
    /// (text key, what)
    Problem(&'static str, String),
}

/// `fileDrawing(raw, doc, match)`: the linked file's drawing with the session's edits: `raw` (the full read) is not changed.
/// Layers and blocks the file does not have yet come from the link's own ("Plan|X" → "X").
pub fn file_drawing(raw: &Value, root: &str, edits: SessionEdits, matched: &[usize], look: &Lookups) -> FileDrawing {
    let layer_name = spell(list_of(raw, "layers"));
    let block_name = spell(list_of(raw, "blocks"));
    let to_file = |e: &Value| -> Value {
        let mut c = to_file_names(root, e);
        if let Some(o) = c.as_object_mut() {
            let l = layer_name(&s_of(o.get("layer")));
            o.insert("layer".into(), json!(l));
            if let Some(b) = o.get("block").cloned() {
                o.insert("block".into(), json!(block_name(&js::to_js_string(&b))));
            }
        }
        c
    };
    let mut changed: Vec<(usize, Value)> = Vec::new();
    for (i, c) in &edits.changed {
        let Some(&k) = matched.get(*i) else { continue };
        match changed.iter_mut().find(|(j, _)| *j == k) {
            Some(slot) => slot.1 = c.clone(),
            None => changed.push((k, c.clone())),
        }
    }
    let removed: HashSet<usize> = edits.removed.iter().filter_map(|i| matched.get(*i).copied()).collect();
    let mut entities: Vec<Value> = Vec::new();
    for (i, e) in list_of(raw, "entities").iter().enumerate() {
        if removed.contains(&i) {
            continue;
        }
        match changed.iter().find(|(j, _)| *j == i) {
            Some((_, c)) => entities.push(to_file(c)),
            None => entities.push(e.clone()),
        }
    }
    let added: Vec<Value> = edits.added.iter().map(&to_file).collect();
    entities.extend(added.iter().cloned());
    let mut layers: Vec<Value> = list_of(raw, "layers").to_vec();
    let mut blocks: Vec<Value> = list_of(raw, "blocks").to_vec();
    let mut have: HashSet<String> = layers.iter().map(|l| up(l.get("name").unwrap_or(&Value::Null))).collect();
    let mut have_block: HashSet<String> = blocks.iter().map(|b| up(b.get("name").unwrap_or(&Value::Null))).collect();
    let mut linetypes: Vec<Value> = list_of(raw, "linetypes").to_vec();
    let mut have_lt: HashSet<String> = linetypes.iter().map(|l| up(l.get("name").unwrap_or(&Value::Null))).collect();
    let mut problem: Option<(&'static str, String)> = None;

    fn need_lt(n: Option<&Value>, look: &Lookups, linetypes: &mut Vec<Value>, have_lt: &mut HashSet<String>) {
        let Some(n) = n.filter(|n| js::truthy(Some(n))) else { return };
        let name = js::to_js_string(n);
        if have_lt.contains(&name.to_uppercase()) {
            return;
        }
        if let Some(l) = (look.linetype)(&name) {
            linetypes.push(l);
            have_lt.insert(name.to_uppercase());
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn need(
        e: &Value,
        root: &str,
        look: &Lookups,
        layers: &mut Vec<Value>,
        have: &mut HashSet<String>,
        blocks: &mut Vec<Value>,
        have_block: &mut HashSet<String>,
        linetypes: &mut Vec<Value>,
        have_lt: &mut HashSet<String>,
        problem: &mut Option<(&'static str, String)>,
    ) {
        // needLayer
        if let Some(n) = e.get("layer").filter(|n| js::truthy(Some(n))) {
            let name = js::to_js_string(n);
            if name != "0" && !have.contains(&name.to_uppercase()) {
                let l = (look.layer)(&format!("{root}|{name}"));
                let mut o = match &l {
                    Some(Value::Object(m)) => m.clone(),
                    _ => {
                        let mut m = Map::new();
                        m.insert("color".into(), json!(7));
                        m
                    }
                };
                o.insert("name".into(), json!(name));
                layers.push(Value::Object(o));
                have.insert(name.to_uppercase());
                need_lt(l.as_ref().and_then(|l| l.get("linetype")), look, linetypes, have_lt);
            }
        }
        need_lt(e.get("linetype"), look, linetypes, have_lt);
        let Some(bn) = e.get("block") else { return };
        if have_block.contains(&up(bn)) {
            return;
        }
        let b = (look.block)(&format!("{root}|{}", js::to_js_string(bn)));
        let ok = b
            .as_ref()
            .is_some_and(|b| b.get("xref").and_then(|x| x.get("of")).is_some_and(|of| js::to_js_string(of) == root && of.is_string()));
        let Some(b) = b.filter(|_| ok) else {
            *problem = Some(("xref.inplace.save.block", js::to_js_string(bn)));
            return;
        };
        have_block.insert(up(bn));
        let inner: Vec<Value> = list_of(&b, "entities").iter().map(|x| to_file_names(root, x)).collect();
        let mut plain = b.as_object().cloned().unwrap_or_default();
        plain.shift_remove("xref");
        plain.insert("name".into(), bn.clone());
        plain.insert("entities".into(), Value::Array(inner.clone()));
        if js::truthy(b.get("attdefs")) {
            let defs: Vec<Value> = list_of(&b, "attdefs")
                .iter()
                .map(|d| {
                    let mut d = d.as_object().cloned().unwrap_or_default();
                    let l = strip(root, d.get("layer").unwrap_or(&Value::Null));
                    d.insert("layer".into(), l);
                    Value::Object(d)
                })
                .collect();
            plain.insert("attdefs".into(), Value::Array(defs));
        }
        blocks.push(Value::Object(plain));
        for x in &inner {
            need(x, root, look, layers, have, blocks, have_block, linetypes, have_lt, problem);
        }
    }
    let todo: Vec<Value> = changed.iter().map(|(_, c)| to_file(c)).chain(added.iter().cloned()).collect();
    for e in &todo {
        need(e, root, look, &mut layers, &mut have, &mut blocks, &mut have_block, &mut linetypes, &mut have_lt, &mut problem);
    }
    if let Some((k, w)) = problem {
        return FileDrawing::Problem(k, w);
    }
    let mut drawing = raw.as_object().cloned().unwrap_or_default();
    drawing.insert("entities".into(), Value::Array(entities));
    drawing.insert("layers".into(), Value::Array(layers));
    drawing.insert("blocks".into(), Value::Array(blocks));
    if !linetypes.is_empty() {
        drawing.insert("linetypes".into(), Value::Array(linetypes));
    }
    FileDrawing::Drawing { drawing: Value::Object(drawing), edits }
}

/// `stripOverlays(src)` (xref.js): a drawing without its overlay links: their blocks, references and layers.
pub fn strip_overlays(src: &Value) -> Value {
    let gone = overlay_names(src);
    if gone.is_empty() {
        return src.clone();
    }
    let ups: Vec<String> = gone.iter().map(|n| format!("{}|", n.to_uppercase())).collect();
    let dep = |n: &Value| {
        let s = js::to_js_string(n).to_uppercase();
        ups.iter().any(|p| s.starts_with(p))
    };
    let keep = |l: &[Value]| -> Vec<Value> {
        l.iter()
            .filter(|e| {
                !(e.get("type").and_then(Value::as_str) == Some("insert")
                    && e.get("block").and_then(Value::as_str).is_some_and(|b| gone.contains(b)))
            })
            .cloned()
            .collect()
    };
    let mut o = src.as_object().cloned().unwrap_or_default();
    o.insert("entities".into(), Value::Array(keep(list_of(src, "entities"))));
    let blocks: Vec<Value> = list_of(src, "blocks")
        .iter()
        .filter(|b| {
            let name = s_of(b.get("name"));
            let of = b.get("xref").and_then(|x| x.get("of")).map(js::to_js_string);
            !gone.contains(&name) && !of.is_some_and(|of| gone.contains(&of)) && !dep(b.get("name").unwrap_or(&Value::Null))
        })
        .map(|b| {
            let mut b = b.as_object().cloned().unwrap_or_default();
            let k = keep(b.get("entities").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]));
            b.insert("entities".into(), Value::Array(k));
            Value::Object(b)
        })
        .collect();
    o.insert("blocks".into(), Value::Array(blocks));
    let layers: Vec<Value> = list_of(src, "layers").iter().filter(|l| !dep(l.get("name").unwrap_or(&Value::Null))).cloned().collect();
    o.insert("layers".into(), Value::Array(layers));
    Value::Object(o)
}

/// `defineBlock(b)`: the block of this name is replaced, or added.
fn define_block(blocks: &mut Vec<Value>, b: Value) {
    let n = s_of(b.get("name"));
    match blocks.iter_mut().find(|x| s_of(x.get("name")) == n) {
        Some(slot) => *slot = b,
        None => blocks.push(b),
    }
}

/// `asInFile(doc, root, drawing)`: the link's block (and its own blocks) as the written file reads, so that the two hold the
/// same objects. `blocks` is the drawing's block list. Links inside the link and what they loaded stay as they are.
pub fn as_in_file(blocks: &mut Vec<Value>, root: &str, drawing: &Value) {
    let src = strip_overlays(drawing);
    let p = format!("{root}|");
    let own: HashMap<String, String> =
        list_of(&src, "blocks").iter().map(|b| (s_of(b.get("name")), format!("{p}{}", s_of(b.get("name"))))).collect();
    let lay = |n: Option<&Value>| -> Value {
        match n {
            Some(v) if js::truthy(Some(v)) && js::to_js_string(v) != "0" => json!(format!("{p}{}", js::to_js_string(v))),
            _ => json!("0"),
        }
    };
    let map = |e: &Value| -> Value {
        let mut c = e.as_object().cloned().unwrap_or_default();
        c.insert("layer".into(), lay(e.get("layer")));
        c.shift_remove("id");
        if let Some(b) = c.get("block").and_then(Value::as_str).and_then(|b| own.get(b)) {
            c.insert("block".into(), json!(b));
        }
        Value::Object(c)
    };
    for b in list_of(&src, "blocks") {
        if js::truthy(b.get("xref")) {
            continue;
        }
        let mut o = Map::new();
        o.insert("name".into(), json!(format!("{p}{}", s_of(b.get("name")))));
        o.insert("base".into(), if js::truthy(b.get("base")) { b["base"].clone() } else { json!({"x": 0, "y": 0}) });
        o.insert("entities".into(), Value::Array(list_of(b, "entities").iter().map(&map).collect()));
        if !list_of(b, "attdefs").is_empty() {
            let defs: Vec<Value> = list_of(b, "attdefs")
                .iter()
                .map(|d| {
                    let mut d = d.as_object().cloned().unwrap_or_default();
                    d.insert("layer".into(), lay(d.get("layer")));
                    Value::Object(d)
                })
                .collect();
            o.insert("attdefs".into(), Value::Array(defs));
        }
        o.insert("xref".into(), json!({"of": root}));
        define_block(blocks, Value::Object(o));
    }
    let cur = blocks.iter().find(|b| s_of(b.get("name")) == root).cloned().unwrap_or(Value::Null);
    let mut o = cur.as_object().cloned().unwrap_or_default();
    o.insert("entities".into(), Value::Array(list_of(&src, "entities").iter().map(&map).collect()));
    define_block(blocks, Value::Object(o));
}

/// `linkLayer(doc, root, layer)`: the link's layer of a host layer's name, made (pushed on `list`, the drawing's layer list)
/// with that layer's look when the link has none. Layer 0 is the same in both.
pub fn link_layer(list: &mut Vec<Value>, root: &str, layer: Option<&str>) -> String {
    let layer = layer.unwrap_or("");
    if layer.is_empty() || layer == "0" || layer.starts_with(&format!("{root}|")) {
        return if layer.is_empty() { "0".into() } else { layer.into() };
    }
    let want = format!("{root}|{layer}");
    if let Some(had) = list.iter().find(|l| s_of(l.get("name")).to_uppercase() == want.to_uppercase()) {
        return s_of(had.get("name"));
    }
    let look = list.iter().find(|l| s_of(l.get("name")) == layer).cloned();
    let mut o = Map::new();
    for (k, v) in [
        ("color", json!(7)),
        ("on", json!(true)),
        ("frozen", json!(false)),
        ("locked", json!(false)),
        ("plot", json!(true)),
        ("linetype", json!("Continuous")),
        ("lineweight", json!(-3)),
    ] {
        o.insert(k.into(), v);
    }
    if let Some(Value::Object(m)) = look {
        for (k, v) in m {
            o.insert(k, v);
        }
    }
    o.insert("name".into(), json!(want));
    list.push(Value::Object(o));
    want
}

/// `linkBlock(doc, root, block, seen)`: a block of this drawing put into the link (as "Plan|Door") when something drawn in
/// the session refers to it.
pub fn link_block(blocks: &mut Vec<Value>, layers: &mut Vec<Value>, root: &str, block: &str, seen: &mut HashSet<String>) -> String {
    if block.is_empty() || block.starts_with(&format!("{root}|")) || block == root {
        return block.to_string();
    }
    let want = format!("{root}|{block}");
    if blocks.iter().any(|b| s_of(b.get("name")) == want) {
        return want;
    }
    let Some(b) = blocks.iter().find(|b| s_of(b.get("name")) == block).cloned() else { return block.to_string() };
    if js::truthy(b.get("xref")) || seen.contains(block) {
        return block.to_string();
    }
    seen.insert(block.to_string());
    let mut fixed: Vec<Value> = Vec::new();
    for e in list_of(&b, "entities") {
        let mut c = e.as_object().cloned().unwrap_or_default();
        let l = link_layer(layers, root, e.get("layer").filter(|l| js::truthy(Some(l))).map(js::to_js_string).as_deref());
        c.insert("layer".into(), json!(l));
        if let Some(bn) = e.get("block") {
            let nb = link_block(blocks, layers, root, &js::to_js_string(bn), seen);
            c.insert("block".into(), json!(nb));
        }
        fixed.push(Value::Object(c));
    }
    let mut o = b.as_object().cloned().unwrap_or_default();
    o.insert("name".into(), json!(want));
    o.insert("entities".into(), Value::Array(fixed));
    if js::truthy(b.get("attdefs")) {
        let mut defs = Vec::new();
        for d in list_of(&b, "attdefs") {
            let mut d = d.as_object().cloned().unwrap_or_default();
            let l = link_layer(layers, root, d.get("layer").filter(|l| js::truthy(Some(l))).map(js::to_js_string).as_deref());
            d.insert("layer".into(), json!(l));
            defs.push(Value::Object(d));
        }
        o.insert("attdefs".into(), Value::Array(defs));
    }
    o.insert("xref".into(), json!({"of": root}));
    define_block(blocks, Value::Object(o));
    want
}

/// `missingFrom(meant, back)`: what the written file (read again) lacks against the drawing that was meant to be written →
/// words; empty = nothing lost.
pub fn missing_from(meant: &Value, back: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let (be, me) = (list_of(back, "entities").len(), list_of(meant, "entities").len());
    if be < me {
        out.push(format!("objects {be}/{me}"));
    }
    let layouts: HashMap<String, &Value> =
        list_of(back, "layouts").iter().map(|l| (up(l.get("name").unwrap_or(&Value::Null)), l)).collect();
    for l in list_of(meant, "layouts") {
        let got = layouts.get(&up(l.get("name").unwrap_or(&Value::Null)));
        if got.is_none_or(|g| list_of(g, "entities").len() < list_of(l, "entities").len()) {
            out.push(format!("layout {}", s_of(l.get("name"))));
        }
    }
    let blocks: HashMap<String, &Value> = list_of(back, "blocks").iter().map(|b| (up(b.get("name").unwrap_or(&Value::Null)), b)).collect();
    for b in list_of(meant, "blocks") {
        let name = s_of(b.get("name"));
        if name.starts_with('*') || (js::truthy(b.get("xref")) && list_of(b, "entities").is_empty()) {
            continue;
        }
        let got = blocks.get(&name.to_uppercase());
        if got.is_none_or(|g| list_of(g, "entities").len() < list_of(b, "entities").len()) {
            out.push(format!("block {name}"));
        }
    }
    let layers: HashSet<String> = list_of(back, "layers").iter().map(|l| up(l.get("name").unwrap_or(&Value::Null))).collect();
    for l in list_of(meant, "layers") {
        if js::truthy(l.get("name")) && !layers.contains(&up(&l["name"])) {
            out.push(format!("layer {}", s_of(l.get("name"))));
        }
    }
    out
}

/// `notKept(raw)`: what the reader could not keep of a file → "TYPE ×n, …" ('' = all of it was read). Such a file is not
/// written over.
pub fn not_kept(raw: &Value) -> String {
    let r = raw.get("report");
    let mut list: Vec<String> = Vec::new();
    if let Some(m) = r.and_then(|r| r.get("skipped")).and_then(Value::as_object) {
        for (k, n) in m {
            if js::to_number(n) > 0.0 {
                list.push(format!("{k} ×{}", js::to_js_string(n)));
            }
        }
    }
    if let Some(n) = r.and_then(|r| r.get("olesSkipped")).filter(|n| js::truthy(Some(n))) {
        list.push(format!("OLE ×{}", js::to_js_string(n)));
    }
    if let Some(n) = r.and_then(|r| r.get("xrecSkipped")).filter(|n| js::truthy(Some(n))) {
        list.push(format!("XRECORD ×{}", js::to_js_string(n)));
    }
    list.join(", ")
}
