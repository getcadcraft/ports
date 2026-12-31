//! purge-list.js (CadCraft 0.17.0, MW.1255): what a drawing keeps that nothing uses, and its removal. [`unused`] lists the block definitions,
//! layers, linetypes, text styles, dimension styles, multileader styles, table styles and materials nothing names; [`purge`] removes a pick (or
//! all of them) in one undo step, and with `nested` also what that frees in turn.
//!
//! "Used" means named by anything the drawing still has: an object in the model or on a sheet, an object inside any block definition, another
//! style, a layer (its linetype), or the current settings. Never offered: layer 0 and Defpoints, the current layer, linetype and styles, every
//! "Standard", the built-in linetypes, linked drawings and the layers they bring, CadCraft's own records. `bytes` is about what the item adds to
//! a DXF: the item alone is written by the DXF writer and compared with an empty drawing.
//!
//! Where it differs from the JavaScript: the drawing's block definitions carry no `constr` objects here, a linetype keeps no `shapes` (so a
//! text style named only by a linetype's shape is not seen), and the solids of the 3D model are not on [`Doc`] (`solid_names`: the material
//! name of each solid placement that has one, for the materials kind).
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use std::collections::{HashMap, HashSet};

use cc_cad::doc::{MODEL, StyleTable};
use cc_cad::entity::Entity;
use cc_cad::{Doc, DocError, Obj, js};
use cc_cad_geom::materials;
use cc_cad_geom::tables_doc::table_of;
use serde_json::{Map, Value, json};

/// `KINDS`
pub const KINDS: [&str; 8] = ["block", "layer", "linetype", "textStyle", "dimStyle", "mleaderStyle", "tableStyle", "material"];
/// past this many items of one kind, the rest take the average of the measured ones
pub const MEASURE_LIMIT: usize = 150;

fn low(s: &str) -> String {
    s.to_lowercase()
}
fn is_standard(n: &str) -> bool {
    low(n) == "standard"
}

/// One kind's item: its name and about the bytes it adds to a DXF.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    pub bytes: f64,
}
/// One kind with something to remove: `{ kind, count, bytes, items }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Unused {
    pub kind: &'static str,
    pub count: usize,
    pub bytes: f64,
    pub items: Vec<Item>,
}
/// What [`purge`] did: `{ removed: [{ kind, name }], freed }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Purged {
    pub removed: Vec<(&'static str, String)>,
    pub freed: usize,
}

type Used = HashMap<&'static str, HashSet<String>>;

fn put(u: &mut Used, kind: &'static str, v: Option<&Value>) {
    if let Some(Value::String(s)) = v
        && !s.is_empty()
    {
        u.entry(kind).or_default().insert(low(s));
    }
}

/// `anyBlock(v, own)`: a record of any shape: every string that is a block's name keeps it.
fn any_block(u: &mut Used, names: &HashSet<String>, v: &Value, own: &str, depth: usize) {
    if depth > 12 {
        return;
    }
    match v {
        Value::String(s) => {
            let k = low(s);
            if k != own && names.contains(&k) {
                u.entry("block").or_default().insert(k);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| any_block(u, names, x, own, depth + 1)),
        Value::Object(o) => o.values().for_each(|x| any_block(u, names, x, own, depth + 1)),
        _ => {}
    }
}

fn style(u: &mut Used, st: Option<&Value>) {
    let Some(Value::Object(st)) = st else { return };
    put(u, "textStyle", st.get("txsty"));
    put(u, "textStyle", st.get("tstyle"));
    for k in ["blk1", "blk2", "ldrblk", "block"] {
        put(u, "block", st.get(k));
    }
    for k in ["lt", "ltype", "ltex1", "ltex2"] {
        put(u, "linetype", st.get(k));
    }
}

/// `deep(v)`: a style record of any shape: its text style fields.
fn deep(u: &mut Used, v: &Value, depth: usize) {
    if depth > 8 {
        return;
    }
    let Value::Object(o) = v else { return };
    for (k, x) in o {
        match x {
            Value::String(_) => {
                if matches!(low(k).as_str(), "textstyle" | "tstyle" | "txsty") {
                    put(u, "textStyle", Some(x));
                }
            }
            _ => deep(u, x, depth + 1),
        }
    }
}

fn layer_words(v: Option<&Value>, out: &mut Vec<String>, depth: usize) {
    match v {
        Some(Value::String(s)) => out.push(s.clone()),
        Some(Value::Object(o)) if depth < 5 => o.values().for_each(|x| layer_words(Some(x), out, depth + 1)),
        Some(Value::Array(a)) if depth < 5 => a.iter().for_each(|x| layer_words(Some(x), out, depth + 1)),
        _ => {}
    }
}

/// `used(doc)`: every name the drawing still uses, by kind (lower case).
fn used(doc: &Doc) -> Used {
    let mut u: Used = HashMap::new();
    let seed = |u: &mut Used, kind: &'static str, names: &[&str]| {
        u.insert(kind, names.iter().map(|s| (*s).to_string()).collect());
    };
    seed(&mut u, "block", &[]);
    seed(&mut u, "layer", &["0", "defpoints"]);
    seed(&mut u, "linetype", &["continuous", "bylayer", "byblock"]);
    for k in ["textStyle", "dimStyle", "mleaderStyle", "tableStyle"] {
        seed(&mut u, k, &["standard"]);
    }
    let block_names: HashSet<String> = doc.blocks.keys().map(|n| low(n)).collect();
    let entity = |u: &mut Used, e: &Entity, own: Option<&str>| {
        let v = e.to_value();
        entity_value(u, &v, own);
        if let Some(rec) = table_of(e, Some(doc)) {
            let rec = rec.to_value();
            put(u, "tableStyle", rec.get("style").and_then(|s| s.get("name")));
            if let Some(s) = rec.get("style") {
                deep(u, s, 0);
            }
            if let Some(c) = rec.get("cells") {
                any_block(u, &block_names, c, own.unwrap_or(""), 0);
            }
        }
    };
    for e in doc.every_entity() {
        entity(&mut u, e, None);
    }
    // the block editor's objects
    if doc.space != MODEL && !doc.layouts.iter().any(|l| l.space == doc.space) {
        for e in doc.space_entities(doc.space) {
            entity(&mut u, e, None);
        }
    }
    for b in doc.blocks.values() {
        let own = low(&b.name);
        for e in b.entities.iter() {
            entity(&mut u, e, Some(&own));
        }
        for d in b.attdefs.iter().flatten() {
            put(&mut u, "layer", d.get("layer"));
            put(&mut u, "textStyle", d.get("style"));
            put(&mut u, "linetype", d.get("lt"));
        }
        if let Some(d) = &b.dyn_ {
            any_block(&mut u, &block_names, d, &own, 0);
        }
        if let Some(bp) = &b.bp {
            any_block(&mut u, &block_names, &cc_cad::blockparams::to_value(bp), &own, 0);
        }
        if let Some(x) = b.xref.as_ref().filter(|x| js::truthy(Some(x))) {
            // a linked drawing and its parts stay
            u.entry("block").or_default().insert(own.clone());
            put(&mut u, "block", x.get("of"));
        }
    }
    // linked drawings' layers are named "Link|Layer": in use while the link is
    let links: Vec<String> = doc
        .blocks
        .values()
        .filter(|b| b.xref.as_ref().is_some_and(|x| js::truthy(Some(x)) && x.get("of").is_none()))
        .map(|b| format!("{}|", low(&b.name)))
        .collect();
    for n in doc.layers.keys() {
        if links.iter().any(|p| low(n).starts_with(p)) {
            u.entry("layer").or_default().insert(low(n));
        }
    }
    // current settings
    let c = &doc.current;
    put(&mut u, "layer", Some(&Value::String(c.layer.clone())));
    put(&mut u, "linetype", c.linetype.as_ref().map(|s| Value::String(s.clone())).as_ref());
    put(&mut u, "textStyle", c.text_style.as_ref().map(|s| Value::String(s.clone())).as_ref());
    put(&mut u, "dimStyle", c.dimstyle.as_ref().map(|s| Value::String(s.clone())).as_ref());
    style(&mut u, Some(&Value::Object(c.dim.clone())));
    put(&mut u, "tableStyle", doc.meta.get("tableStyle"));
    // styles and layers name other things
    for l in doc.layers.values() {
        put(&mut u, "linetype", l.linetype.as_ref().map(|s| Value::String(s.clone())).as_ref());
    }
    for st in doc.dim_styles.values() {
        style(&mut u, Some(&Value::Object(st.clone())));
    }
    if let Some(ml) = doc.meta.get("mleaderStyles").filter(|m| js::truthy(Some(m))) {
        put(&mut u, "mleaderStyle", ml.get("cur"));
        if let Some(std) = ml.get("std").filter(|s| js::truthy(Some(s))) {
            style(&mut u, Some(std));
            if std.get("content").and_then(Value::as_str) == Some("block") {
                put(&mut u, "block", std.get("block"));
            }
        }
        if let Some(Value::Object(list)) = ml.get("list") {
            for st in list.values() {
                style(&mut u, Some(st));
            }
        }
    }
    if let Some(Value::Array(ts)) = doc.meta.get("tableStyles") {
        for st in ts {
            deep(&mut u, st, 0);
        }
    }
    // settings that put new objects on a layer of their own (layer by kind) keep that layer
    let mut words = Vec::new();
    layer_words(doc.meta.get("kindLayers"), &mut words, 0);
    for n in words {
        put(&mut u, "layer", Some(&Value::String(n)));
    }
    u
}

/// The part of `entity(e, own)` that reads the object as plain data.
fn entity_value(u: &mut Used, e: &Value, own: Option<&str>) {
    let Value::Object(o) = e else { return };
    put(u, "layer", o.get("layer"));
    put(u, "linetype", o.get("lt"));
    if let Some(Value::Array(frz)) = o.get("frz") {
        for n in frz {
            put(u, "layer", Some(n));
        }
    }
    if let Some(Value::Object(lov)) = o.get("lov") {
        for (n, v) in lov {
            put(u, "layer", Some(&Value::String(n.clone())));
            let lt = v.get("lt").filter(|x| !x.is_null()).or_else(|| v.get("linetype"));
            put(u, "linetype", lt);
        }
    }
    if let Some(b) = o.get("block") {
        let same = own.is_some_and(|o| js::to_js_string(b).to_lowercase() == o);
        if !same {
            put(u, "block", Some(b));
        }
    }
    put(u, "block", o.get("blk").and_then(|b| b.get("name")));
    let ty = o.get("type").and_then(Value::as_str).unwrap_or("");
    if matches!(ty, "text" | "mtext" | "attdef") || o.get("attdef").is_some_and(|a| js::truthy(Some(a))) {
        put(u, "textStyle", o.get("style"));
    }
    put(u, "textStyle", o.get("textStyle"));
    put(u, "dimStyle", o.get("dimstyle"));
    put(u, "mleaderStyle", o.get("mls"));
    style(u, o.get("st"));
}

/// `candidates(doc)`: the names of each kind that nothing uses.
fn candidates(doc: &Doc, solid_names: &[String]) -> Vec<(&'static str, Vec<String>)> {
    let u = used(doc);
    let free = |kind: &str, names: Vec<String>| -> Vec<String> {
        names
            .into_iter()
            .filter(|n| !u.get(kind).is_some_and(|s| s.contains(&low(n))) && !(kind != "block" && kind != "layer" && is_standard(n)))
            .collect()
    };
    let ml: Vec<String> = doc
        .meta
        .get("mleaderStyles")
        .and_then(|m| m.get("list"))
        .and_then(Value::as_object)
        .map(|o| o.keys().cloned().collect())
        .unwrap_or_default();
    let ts: Vec<String> = doc
        .meta
        .get("tableStyles")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|s| s.get("name").map_or_else(|| "undefined".to_string(), js::to_js_string)).collect())
        .unwrap_or_default();
    let blocks: Vec<String> = doc.blocks.keys().filter(|n| !is_space_block(n) && !low(n).starts_with("cadcraft_")).cloned().collect();
    vec![
        ("block", free("block", blocks)),
        ("layer", free("layer", doc.layers.keys().cloned().collect())),
        ("linetype", free("linetype", doc.linetypes.keys().cloned().collect())),
        ("textStyle", free("textStyle", doc.text_styles.keys().cloned().collect())),
        ("dimStyle", free("dimStyle", doc.dim_styles.keys().cloned().collect())),
        ("mleaderStyle", free("mleaderStyle", ml)),
        ("tableStyle", free("tableStyle", ts)),
        ("material", materials::unused(doc, solid_names)),
    ]
}
/// `/^\*(model|paper)_space/i`
fn is_space_block(n: &str) -> bool {
    let l = low(n);
    l.starts_with("*model_space") || l.starts_with("*paper_space")
}

/// `only(doc, kind, name)`: a drawing holding only this item (with no name: an empty drawing), as the DXF writer sees it.
fn only(doc: &Doc, kind: &str, name: &str) -> Doc {
    let mut d = Doc::new();
    if let Some(u) = doc.meta.get("units").filter(|u| js::truthy(Some(u))) {
        d.meta.insert("units".into(), u.clone());
    }
    let k = name.to_string();
    match kind {
        "block" => {
            if let Some(b) = doc.blocks.get(&k) {
                d.blocks.insert(k, b.clone());
            }
        }
        "layer" => {
            if let Some(l) = doc.layers.get(&k) {
                d.layers.insert(k, l.clone());
            }
        }
        "linetype" => {
            if let Some(l) = doc.linetypes.get(&k) {
                d.linetypes.insert(k, l.clone());
            }
        }
        "textStyle" => {
            if let Some(l) = doc.text_styles.get(&k) {
                d.text_styles.insert(k, l.clone());
            }
        }
        "dimStyle" => {
            if let Some(l) = doc.dim_styles.get(&k) {
                d.dim_styles.insert(k, l.clone());
            }
        }
        "mleaderStyle" => {
            let st = doc.meta.get("mleaderStyles").and_then(|m| m.get("list")).and_then(|l| l.get(name)).cloned();
            let mut list = Map::new();
            list.insert(k, st.unwrap_or(Value::Null));
            d.meta.insert("mleaderStyles".into(), json!({ "list": list }));
        }
        "tableStyle" => {
            let keep: Vec<Value> = doc
                .meta
                .get("tableStyles")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter(|s| s.get("name").and_then(Value::as_str) == Some(name)).cloned().collect())
                .unwrap_or_default();
            d.meta.insert("tableStyles".into(), Value::Array(keep));
        }
        "material" => {
            d.meta.insert("materials".into(), json!({ "list": [materials::material_of(doc, name).unwrap_or(Value::Null)] }));
        }
        _ => {}
    }
    d
}

/// `written(d)`: the length of the DXF text the writer makes of a drawing (None when it cannot).
fn written(d: &Doc) -> Option<f64> {
    crate::dxf2000::write_dxf2000(d).ok().map(|(t, _)| t.encode_utf16().count() as f64)
}

fn json_len(v: &Value) -> f64 {
    js::json_stringify(v).encode_utf16().count() as f64
}

/// `sizer(doc)(kind, names)`: about how many bytes each name adds to a DXF.
fn sizes(doc: &Doc, kind: &str, names: &[String], empty: &mut Option<f64>) -> Vec<f64> {
    let mut out = Vec::new();
    let mut sum = 0.0;
    for (i, name) in names.iter().enumerate() {
        if i >= MEASURE_LIMIT {
            out.push(js::round(sum / MEASURE_LIMIT as f64));
            continue;
        }
        let mut n = 0.0;
        if empty.is_none() {
            *empty = written(&Doc::new());
        }
        if let (Some(e), Some(w)) = (*empty, written(&only(doc, kind, name))) {
            n = w - e;
        }
        if n <= 0.0 {
            n = match kind {
                "block" => doc.blocks.get(&name.to_string()).map_or(0.0, |b| json_len(&b.to_value())),
                "layer" => doc.layers.get(&name.to_string()).map_or(0.0, |l| json_len(&layer_json(l))),
                _ => json_len(&Value::String(name.clone())),
            };
        }
        sum += n;
        out.push(n);
    }
    out
}
fn layer_json(l: &cc_cad::Layer) -> Value {
    let mut m = Map::new();
    m.insert("name".into(), json!(l.name));
    m.insert("color".into(), l.color.to_value());
    m.insert("on".into(), json!(l.on));
    m.insert("frozen".into(), json!(l.frozen));
    m.insert("locked".into(), json!(l.locked));
    m.insert("plot".into(), json!(l.plot));
    if let Some(t) = &l.linetype {
        m.insert("linetype".into(), json!(t));
    }
    if let Some(w) = l.lineweight {
        m.insert("lineweight".into(), json!(w));
    }
    for (k, v) in &l.extra {
        m.insert(k.clone(), v.clone());
    }
    Value::Object(m)
}

/// `unused(doc, { sizes })`: the kinds with something to remove only.
pub fn unused(doc: &Doc, with_sizes: bool, solid_names: &[String]) -> Vec<Unused> {
    let c = candidates(doc, solid_names);
    let mut empty = None;
    let mut out = Vec::new();
    for kind in KINDS {
        let Some((_, names)) = c.iter().find(|(k, _)| *k == kind) else { continue };
        let mut names = names.clone();
        // localeCompare(b, undefined, { numeric: true })
        names.sort_by(|a, b| numeric_locale_compare(a, b));
        if names.is_empty() {
            continue;
        }
        let bytes = if with_sizes { sizes(doc, kind, &names, &mut empty) } else { vec![0.0; names.len()] };
        out.push(Unused {
            kind,
            count: names.len(),
            bytes: bytes.iter().sum(),
            items: names.into_iter().zip(bytes).map(|(name, bytes)| Item { name, bytes }).collect(),
        });
    }
    out
}

/// `a.localeCompare(b, undefined, { numeric: true })`: digit runs by value, letters without regard to case first, then lower before upper case.
fn numeric_locale_compare(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    fn chunks(s: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for c in s.chars() {
            let d = c.is_ascii_digit();
            match out.last_mut() {
                Some((is_d, t)) if *is_d == d => t.push(c),
                _ => out.push((d, c.to_string())),
            }
        }
        out
    }
    let (ca, cb) = (chunks(a), chunks(b));
    for (x, y) in ca.iter().zip(&cb) {
        let o = if x.0 && y.0 {
            let (nx, ny) = (x.1.trim_start_matches('0'), y.1.trim_start_matches('0'));
            nx.len().cmp(&ny.len()).then_with(|| nx.cmp(ny))
        } else {
            low(&x.1).cmp(&low(&y.1))
        };
        if o != Ordering::Equal {
            return o;
        }
    }
    ca.len().cmp(&cb.len()).then_with(|| low(a).cmp(&low(b))).then_with(|| a.cmp(b).reverse())
}

fn remove(doc: &mut Doc, kind: &str, names: &[String]) -> Result<(), DocError> {
    if names.is_empty() {
        return Ok(());
    }
    let gone: HashSet<&str> = names.iter().map(String::as_str).collect();
    match kind {
        "block" => {
            for n in &gone {
                doc.remove_block(n)?;
            }
        }
        "layer" => {
            let mut s = doc.layer_state();
            s.list.retain(|l| !gone.contains(l.name.as_str()));
            doc.set_layer_state(&s)?;
        }
        "linetype" => {
            for n in &gone {
                doc.set_style(StyleTable::Linetypes, n, None)?;
            }
        }
        "textStyle" => {
            for n in &gone {
                doc.set_style(StyleTable::TextStyles, n, None)?;
            }
        }
        "dimStyle" => {
            for n in &gone {
                doc.set_style(StyleTable::DimStyles, n, None)?;
            }
        }
        "mleaderStyle" => {
            let mut ml = doc.meta.get("mleaderStyles").cloned().unwrap_or(Value::Null);
            if let Some(Value::Object(list)) = ml.get_mut("list") {
                list.retain(|k, _| !gone.contains(k.as_str()));
            }
            let mut m = Obj::new();
            m.insert("mleaderStyles".into(), ml);
            doc.set_meta(&m)?;
        }
        "material" => {
            for n in &gone {
                materials::remove_material(doc, n)?;
            }
        }
        "tableStyle" => {
            let list: Vec<Value> = doc
                .meta
                .get("tableStyles")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter(|s| !s.get("name").and_then(Value::as_str).is_some_and(|n| gone.contains(n))).cloned().collect())
                .unwrap_or_default();
            let mut m = Obj::new();
            m.insert("tableStyles".into(), Value::Array(list));
            doc.set_meta(&m)?;
        }
        _ => {}
    }
    Ok(())
}

/// `purge(doc, picks | null, { nested })`: remove the unused things (`picks` = `(kind, name)`; None = all) in one undo step. A pick that is used
/// now is never removed. `freed` counts what the removal left unused in turn (when not `nested`).
pub fn purge(doc: &mut Doc, picks: Option<&[(String, String)]>, nested: bool, solid_names: &[String]) -> Result<Purged, DocError> {
    let first = candidates(doc, solid_names);
    let key = |k: &str, n: &str| format!("{k}\u{0}{n}");
    let before: HashSet<String> = first.iter().flat_map(|(k, names)| names.iter().map(move |n| key(k, n))).collect();
    let want: HashSet<String> = match picks {
        Some(p) => p.iter().map(|(k, n)| key(k, n)).filter(|k| before.contains(k)).collect(),
        None => before.clone(),
    };
    let mut removed: Vec<(&'static str, String)> = Vec::new();
    let fresh_of = |doc: &Doc| -> Vec<(&'static str, Vec<String>)> {
        candidates(doc, solid_names)
            .into_iter()
            .map(|(k, names)| (k, names.into_iter().filter(|n| !before.contains(&key(k, n))).collect()))
            .collect()
    };
    doc.change("PURGE", |doc| {
        for kind in KINDS {
            let names: Vec<String> = first
                .iter()
                .find(|(k, _)| *k == kind)
                .map(|(_, n)| n.iter().filter(|n| want.contains(&key(kind, n))).cloned().collect())
                .unwrap_or_default();
            remove(doc, kind, &names)?;
            removed.extend(names.into_iter().map(|n| (kind, n)));
        }
        if !nested || removed.is_empty() {
            return Ok(());
        }
        // what the removal freed, and what that frees in turn
        loop {
            let mut again = false;
            for (kind, names) in fresh_of(doc) {
                if names.is_empty() {
                    continue;
                }
                remove(doc, kind, &names)?;
                removed.extend(names.into_iter().map(|n| (kind, n)));
                again = true;
            }
            if !again {
                break;
            }
        }
        Ok(())
    })?;
    let freed = if !nested && !removed.is_empty() { fresh_of(doc).iter().map(|(_, n)| n.len()).sum() } else { 0 };
    Ok(Purged { removed, freed })
}
