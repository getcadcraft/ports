//! Links inside links, the circle check, the tree the Linked drawings panel shows and the repair of moved files (0.17.0 `xref-nested.js`,
//! 0.14 MW.242): [`expand_links`], [`host_entry`], [`load_link`], [`load_asking`], [`kept_path`] (`keptPath`), [`set_kind`], [`xref_tree`],
//! [`nested_lines`], [`flat_tree`], [`sort_rows`], [`best_file`], [`repair_from_files`], [`mark_missing`].
//!
//! The reference is `async` because a file read is; here the callbacks (`find`, `read`, `ask`) answer at once. A drawing is the JSON the
//! file readers give (as `doc.load` takes it). `unusedTest` of the reference stands on `purge-list.js` `unused(doc)`, which is not in
//! the tree: [`used_blocks`] is its block part (names a drawing's objects, styles, block definitions and links still use).
//! Sorting by text uses the nearest this port has to `Intl.Collator({ numeric, sensitivity: 'base' })` (case ignored).

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

use cc_cad::entity::Obj;
use cc_cad::{Block, Doc, DocError, MODEL, js};
use cc_io_cad::xref_inplace::strip_overlays;
use serde_json::{Value, json};

use crate::lang::Lang;

use crate::cmd::qselect::locale_cmp;
use crate::cmd::xref::{AttachOpts, Attached, XSource, attach_xref_with, is_xref_root, xrefs};

/// Links under this drawing: Plan is 1, Plan|Survey is 2.
pub const MAX_DEPTH: usize = 16;

/// `fileKey(p)`: the file name of a path, lower case.
pub fn file_key(p: &str) -> String {
    let s = p.replace('\\', "/");
    s.rsplit('/').next().unwrap_or("").to_lowercase()
}

/// A file on the way (`{ fileName, path?, linkName? }`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WayEntry {
    pub file_name: String,
    pub path: Option<String>,
    pub link_name: Option<String>,
}

/// A file read for a link: `{ drawing, fileName, path? }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub drawing: Value,
    pub file_name: String,
    pub path: Option<String>,
    /// `ifc` of the record the file was asked with (`askFiles` answers carry it)
    pub ifc: Option<Value>,
}
impl Entry {
    fn way(&self) -> WayEntry {
        WayEntry { file_name: self.file_name.clone(), path: self.path.clone(), link_name: None }
    }
}

fn path_or_name(path: Option<&str>, file_name: &str) -> String {
    path.filter(|p| !p.is_empty()).unwrap_or(file_name).replace('\\', "/").to_lowercase()
}

/// `sameFile(a, b, byName)`: by file name where that is all there is (a browser pick), by full path in Studio.
pub fn same_file(a: &WayEntry, b: &WayEntry, by_name: bool) -> bool {
    if by_name {
        file_key(&a.file_name) == file_key(&b.file_name)
    } else {
        path_or_name(a.path.as_deref(), &a.file_name) == path_or_name(b.path.as_deref(), &b.file_name)
    }
}

fn is_link_block(b: &Value) -> bool {
    b.get("xref").is_some_and(Value::is_object) && b.get("xref").is_some_and(|x| x.get("of").is_none())
}
fn s_of(v: Option<&Value>) -> String {
    v.map_or_else(|| "undefined".to_string(), js::to_js_string)
}
fn arr_of(v: &Value, k: &str) -> Vec<Value> {
    v.get(k).and_then(Value::as_array).cloned().unwrap_or_default()
}
fn with(v: &Value, k: &str, x: Value) -> Value {
    let mut o = v.as_object().cloned().unwrap_or_default();
    o.insert(k.to_string(), x);
    Value::Object(o)
}

/// What a link that is not followed leaves: `missing` has the link's name, its path and its IFC record.
#[derive(Clone, Debug, PartialEq)]
pub struct MissingLink {
    pub name: String,
    pub path: String,
    pub ifc: Option<Value>,
}
/// What [`expand_links`] gives.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Expanded {
    pub drawing: Value,
    pub circles: Vec<Vec<String>>,
    pub missing: Vec<MissingLink>,
    pub deep: Vec<String>,
}
/// `find(linkPath, parentEntry, ifc)`: the file a link names, or None.
pub type Find<'a> = &'a mut dyn FnMut(&str, Option<&WayEntry>, Option<&Value>) -> Option<Entry>;

struct Walker<'a> {
    find: Option<Find<'a>>,
    by_name: bool,
    base: usize,
    out: Expanded,
}
impl Walker<'_> {
    fn walk(&mut self, src: &Value, way: &mut Vec<WayEntry>, prefix: &str) -> Value {
        let d = strip_overlays(src);
        let mut blocks = arr_of(&d, "blocks");
        let mut layers = arr_of(&d, "layers");
        let mut have: HashSet<String> = layers.iter().map(|l| s_of(l.get("name")).to_uppercase()).collect();
        let mut taken: HashSet<String> = blocks.iter().map(|b| s_of(b.get("name"))).collect();
        let n = blocks.len();
        for i in 0..n {
            let Some(b) = blocks.get(i).cloned() else { continue };
            if !is_link_block(&b) {
                continue;
            }
            let xr = b.get("xref").cloned().unwrap_or(Value::Null);
            let bname = s_of(b.get("name"));
            let path = xr.get("path").filter(|p| js::truthy(Some(p))).map_or_else(|| bname.clone(), js::to_js_string);
            let name = format!("{prefix}{bname}");
            let set_state = |blocks: &mut Vec<Value>, state: &str, extra: Option<(&str, Value)>| {
                let mut link = Obj::new();
                link.insert("state".into(), json!(state));
                if let Some((k, v)) = extra {
                    link.insert(k.into(), v);
                }
                if let Some(slot) = blocks.get_mut(i) {
                    *slot = with(&b, "xref", with(&xr, "link", Value::Object(link)));
                }
            };
            let circle = |blocks: &mut Vec<Value>, file: &str, way: &[WayEntry], out: &mut Expanded| {
                set_state(blocks, "circle", None);
                let mut c: Vec<String> = way.iter().map(|e| e.file_name.clone()).collect();
                c.push(file.to_string());
                out.circles.push(c);
            };
            let as_entry = WayEntry { file_name: path.clone(), path: None, link_name: None };
            if self.by_name && way.iter().any(|e| same_file(e, &as_entry, true)) {
                circle(&mut blocks, &path, way, &mut self.out);
                continue;
            }
            if way.len().saturating_sub(self.base) >= MAX_DEPTH {
                set_state(&mut blocks, "depth", None);
                self.out.deep.push(name);
                continue;
            }
            let hit = match self.find.as_mut() {
                Some(f) => f(&path, way.last(), xr.get("ifc")),
                None => None,
            };
            let Some(hit) = hit else {
                if b.get("entities").and_then(Value::as_array).is_none_or(Vec::is_empty) {
                    set_state(&mut blocks, "missing", None);
                    self.out.missing.push(MissingLink { name, path, ifc: xr.get("ifc").filter(|i| js::truthy(Some(i))).cloned() });
                }
                continue;
            };
            if way.iter().any(|e| same_file(e, &hit.way(), self.by_name)) {
                circle(&mut blocks, &hit.file_name, way, &mut self.out);
                continue;
            }
            way.push(hit.way());
            let child = self.walk(&hit.drawing, way, &format!("{name}|"));
            way.pop();
            let p = format!("{bname}|");
            let lay = |l: Option<&Value>| -> String {
                match l.filter(|v| js::truthy(Some(v))) {
                    None => "0".into(),
                    Some(v) => {
                        let s = js::to_js_string(v);
                        if s == "0" { s } else { format!("{p}{s}") }
                    }
                }
            };
            let child_blocks = arr_of(&child, "blocks");
            let names: HashSet<String> = child_blocks.iter().map(|x| s_of(x.get("name"))).collect();
            let map_e = |e: &Value| -> Value {
                let mut o = e.as_object().cloned().unwrap_or_default();
                o.insert("layer".into(), json!(lay(e.get("layer"))));
                if let Some(bl) = e.get("block").filter(|v| js::truthy(Some(v))).map(js::to_js_string).filter(|b| names.contains(b)) {
                    o.insert("block".into(), json!(format!("{p}{bl}")));
                }
                Value::Object(o)
            };
            for l in arr_of(&child, "layers") {
                let Some(ln) = l.get("name").filter(|v| js::truthy(Some(v))).map(js::to_js_string) else { continue };
                if ln == "0" || have.contains(&format!("{p}{ln}").to_uppercase()) {
                    continue;
                }
                have.insert(format!("{p}{ln}").to_uppercase());
                layers.push(with(&l, "name", json!(format!("{p}{ln}"))));
            }
            for x in &child_blocks {
                let nn = format!("{p}{}", s_of(x.get("name")));
                if !taken.insert(nn.clone()) {
                    continue;
                }
                let mut o = x.as_object().cloned().unwrap_or_default();
                o.insert("name".into(), json!(nn));
                o.insert("entities".into(), Value::Array(arr_of(x, "entities").iter().map(&map_e).collect()));
                let ad = arr_of(x, "attdefs");
                if !ad.is_empty() {
                    o.insert("attdefs".into(), Value::Array(ad.iter().map(|a| with(a, "layer", json!(lay(a.get("layer"))))).collect()));
                }
                blocks.push(Value::Object(o));
            }
            let insbase = child
                .get("meta")
                .and_then(|m| m.get("insbase"))
                .filter(|v| js::truthy(Some(v)))
                .cloned()
                .unwrap_or_else(|| json!({ "x": 0, "y": 0 }));
            let mut link = Obj::new();
            link.insert("state".into(), json!("loaded"));
            if let Some(f) = hit.path.as_ref().filter(|p| !p.is_empty()) {
                link.insert("found".into(), json!(f));
            }
            let mut nb = b.as_object().cloned().unwrap_or_default();
            nb.insert("base".into(), insbase);
            nb.insert("entities".into(), Value::Array(arr_of(&child, "entities").iter().map(&map_e).collect()));
            nb.insert("xref".into(), with(&xr, "link", Value::Object(link)));
            if let Some(slot) = blocks.get_mut(i) {
                *slot = Value::Object(nb);
            }
        }
        let mut o = d.as_object().cloned().unwrap_or_default();
        o.insert("blocks".into(), Value::Array(blocks));
        o.insert("layers".into(), Value::Array(layers));
        Value::Object(o)
    }
}

/// `expandLinks(drawing, { chain, base, find, byName })`: `drawing` with its attached links filled in. `chain` = the files on the way
/// here, this drawing's own one last; its length minus `base` is the level of `drawing`. The input is not changed.
pub fn expand_links(drawing: &Value, chain: &[WayEntry], base: usize, find: Option<Find<'_>>, by_name: bool) -> Expanded {
    let mut w = Walker { find, by_name, base, out: Expanded::default() };
    let prefix = if chain.len() > base {
        format!("{}|", chain.last().and_then(|e| e.link_name.clone()).unwrap_or_else(|| "undefined".into()))
    } else {
        String::new()
    };
    let mut way = chain.to_vec();
    let d = w.walk(drawing, &mut way, &prefix);
    let mut out = w.out;
    out.drawing = d;
    out
}

/// `hostEntry(doc, hostPath)`: the drawing the person has open, as the first step of a circle ([] for one that has no file yet).
pub fn host_entry(doc: &Doc, host_path: Option<&str>) -> Vec<WayEntry> {
    let file = match host_path.filter(|p| !p.is_empty()) {
        Some(p) => p.replace('\\', "/").rsplit('/').next().unwrap_or("").to_string(),
        None => doc.meta.get("source").filter(|v| js::truthy(Some(v))).map(js::to_js_string).unwrap_or_default(),
    };
    if file.is_empty() {
        return Vec::new();
    }
    vec![WayEntry { file_name: file, path: host_path.filter(|p| !p.is_empty()).map(str::to_string), link_name: None }]
}

/// What `loadLink` takes besides the entry.
#[derive(Default)]
pub struct LoadOpts<'a> {
    pub find: Option<Find<'a>>,
    pub by_name: bool,
    pub host_path: Option<String>,
    pub save_path: Option<String>,
    pub overlay: Option<bool>,
    /// the undo step's name (`XREF` when None)
    pub change: Option<String>,
}
/// What `loadLink` gives: `refused` is a circle with the drawing itself; else the attach result.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loaded {
    pub refused: Option<Vec<String>>,
    pub attached: Option<Attached>,
    pub circles: Vec<Vec<String>>,
    pub missing: Vec<MissingLink>,
    pub deep: Vec<String>,
}

fn strip_ext(file: &str) -> String {
    let base = file.rsplit(['/', '\\']).next().unwrap_or(file);
    match base.rfind('.') {
        Some(i) if i.saturating_add(1) < base.len() => base.get(..i).unwrap_or(base).to_string(),
        _ => base.to_string(),
    }
}

/// `loadLink(doc, name, entry, opts)`: link `entry` into the drawing: as a new link (name None) or into the link `name`, with what it links
/// loaded too. The drawing itself is refused (a circle). One undo step (`opts.change`).
pub fn load_link(doc: &mut Doc, name: Option<&str>, entry: &Entry, opts: LoadOpts<'_>, lang: &Lang) -> Result<Loaded, DocError> {
    let host = host_entry(doc, opts.host_path.as_deref());
    if let Some(h) = host.first()
        && same_file(h, &entry.way(), opts.by_name)
    {
        return Ok(Loaded { refused: Some(vec![h.file_name.clone(), entry.file_name.clone()]), ..Loaded::default() });
    }
    let link_name = name
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .or_else(|| entry.drawing.get("meta").and_then(|m| m.get("linkName")).filter(|v| js::truthy(Some(v))).map(js::to_js_string))
        .unwrap_or_else(|| strip_ext(&entry.file_name));
    let mut chain = host.clone();
    chain.push(WayEntry { link_name: Some(link_name.clone()), ..entry.way() });
    let x = expand_links(&entry.drawing, &chain, host.len(), opts.find, opts.by_name);
    let save = opts.save_path.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| entry.file_name.clone());
    let ao = AttachOpts { overlay: opts.overlay, found: entry.path.clone().unwrap_or_default() };
    let label = opts.change.clone().unwrap_or_else(|| "XREF".to_string());
    let r = doc.change(&label, |d| attach_xref_with(d, XSource::from_value(&x.drawing), &save, name, lang, &ao))?;
    // a new link may have been given another name ("Plan (2)"): the nested names in the messages follow it
    let fix = |n: &str| -> String {
        if n == link_name || n.starts_with(&format!("{link_name}|")) {
            format!("{}{}", r.name, n.get(link_name.len()..).unwrap_or(""))
        } else {
            n.to_string()
        }
    };
    let missing = x.missing.iter().map(|m| MissingLink { name: fix(&m.name), ..m.clone() }).collect();
    let deep = x.deep.iter().map(|n| fix(n)).collect();
    Ok(Loaded { refused: None, attached: Some(r), circles: x.circles, missing, deep })
}

/// `ifcRecord(o)`: `CCIFC:` and the JSON, or '' (the key of one IFC file at one level).
pub fn ifc_record(o: Option<&Value>) -> String {
    match o.filter(|v| js::truthy(Some(v))) {
        Some(v) => format!("CCIFC:{}", js::json_stringify(v)),
        None => String::new(),
    }
}

/// `askFiles(missing)`: the nested files asked for, as a person picks them.
pub type AskFn<'a> = &'a mut dyn FnMut(&[MissingLink]) -> Vec<Entry>;
/// `read(path, ifc)` of `repairFromFiles`: the drawing and its file name, or None.
pub type ReadFn<'a> = &'a mut dyn FnMut(&str, Option<&Value>) -> Option<(Value, String)>;
/// The words: `t(key, vars)`.
pub type TFn<'a> = &'a dyn Fn(&str, &[(&str, String)]) -> String;
/// The words of a column the panel makes itself: `textOf(row, column)`.
pub type TextOf<'a> = &'a dyn Fn(&Node, &str) -> String;

/// What `loadAsking` takes as its `opts`.
#[derive(Clone, Debug, Default)]
pub struct AskOpts {
    pub by_name: bool,
    pub host_path: Option<String>,
    pub save_path: Option<String>,
    pub overlay: Option<bool>,
}

/// `loadAsking(doc, name, entry, opts, askFiles)`: [`load_link`] for nested files that cannot be read by path: `ask(missing)` gives the files, round
/// by round as each turns out to link more, until nothing new comes. `sources` is `sourcesOf(doc)`: link name → the entry loaded.
pub fn load_asking(
    doc: &mut Doc,
    name: Option<&str>,
    entry: &Entry,
    opts: &AskOpts,
    mut ask: Option<AskFn<'_>>,
    sources: &mut HashMap<String, Entry>,
    lang: &Lang,
) -> Result<Loaded, DocError> {
    let mut pool: HashMap<String, Entry> = HashMap::new();
    let key_of = |file: &str, ifc: Option<&Value>| format!("{}|{}", file_key(file), ifc_record(ifc));
    let run = |doc: &mut Doc, nm: Option<&str>, pool: &HashMap<String, Entry>| -> Result<Loaded, DocError> {
        let mut find = |path: &str, _p: Option<&WayEntry>, ifc: Option<&Value>| pool.get(&key_of(path, ifc)).cloned();
        let o = LoadOpts {
            find: Some(&mut find),
            by_name: opts.by_name,
            host_path: opts.host_path.clone(),
            save_path: opts.save_path.clone(),
            overlay: opts.overlay,
            change: None,
        };
        load_link(doc, nm, entry, o, lang)
    };
    let mut r = run(doc, name, &pool)?;
    while r.refused.is_none() && !r.missing.is_empty() {
        let Some(ask) = ask.as_mut() else { break };
        let wanted: HashSet<String> = r.missing.iter().map(|m| key_of(&m.path, m.ifc.as_ref())).collect();
        let got: Vec<Entry> = ask(&r.missing)
            .into_iter()
            .filter(|g| wanted.contains(&key_of(&g.file_name, g.ifc.as_ref())) && !pool.contains_key(&key_of(&g.file_name, g.ifc.as_ref())))
            .collect();
        if got.is_empty() {
            break;
        }
        for g in got {
            pool.insert(key_of(&g.file_name, g.ifc.as_ref()), g);
        }
        let nm = r.attached.as_ref().map(|a| a.name.clone());
        r = run(doc, nm.as_deref(), &pool)?;
    }
    if r.refused.is_none()
        && let Some(a) = &r.attached
    {
        sources.insert(a.name.clone(), entry.clone());
    }
    Ok(r)
}

/// `keptPath(old, fileName)`: the path a reloaded link remembers: what it had, when the picked file has that name; else the picked file's name.
pub fn kept_path(old: Option<&str>, file_name: &str) -> String {
    match old.filter(|o| !o.is_empty()) {
        Some(o) if file_key(o) == file_key(file_name) => o.to_string(),
        _ => file_name.to_string(),
    }
}

/// `setKind(doc, name, overlay)`: make a link an overlay, or attached. One undo step; false when it is that already.
pub fn set_kind(doc: &mut Doc, name: &str, overlay: bool) -> Result<bool, DocError> {
    let Some(b) = doc.blocks.get(name).cloned() else { return Ok(false) };
    if !is_xref_root(Some(&b)) {
        return Ok(false);
    }
    let x = b.xref.clone().unwrap_or(Value::Null);
    if x.get("overlay").is_some_and(|o| js::truthy(Some(o))) == overlay {
        return Ok(false);
    }
    let mut o = x.as_object().cloned().unwrap_or_default();
    o.shift_remove("overlay");
    if overlay {
        o.insert("overlay".into(), json!(true));
    }
    doc.change("XREF", |d| d.define_block_owned(Block { xref: Some(Value::Object(o)), ..b }))?;
    Ok(true)
}

/// `markMissing(doc, name)`: a link whose file was looked for and not found says so (session only: files do not keep it).
pub fn mark_missing(doc: &mut Doc, name: &str) -> Result<(), DocError> {
    let Some(b) = doc.blocks.get(name).cloned() else { return Ok(()) };
    if !is_xref_root(Some(&b)) || b.xref.as_ref().and_then(|x| x.get("missing")).is_some_and(|m| js::truthy(Some(m))) {
        return Ok(());
    }
    let mut o = b.xref.as_ref().and_then(Value::as_object).cloned().unwrap_or_default();
    o.insert("missing".into(), json!(true));
    doc.change("XREF", |d| d.define_block_owned(Block { xref: Some(Value::Object(o)), ..b }))
}

fn low(s: &str) -> String {
    s.to_lowercase()
}

/// The block names an object draws: itself, a leader's or label's block content, a dimension's arrowheads (`namesOf`).
fn names_of(e: &Value) -> Vec<String> {
    let st = |k: &str| e.get("st").and_then(|s| s.get(k));
    [e.get("block"), e.get("blk").and_then(|b| b.get("name")), st("blk1"), st("blk2"), st("ldrblk"), st("block")]
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

fn any_block(v: &Value, own: &str, block_names: &HashSet<String>, out: &mut HashSet<String>, depth: usize) {
    if depth > 12 {
        return;
    }
    match v {
        Value::String(s) => {
            let k = low(s);
            if k != own && block_names.contains(&k) {
                out.insert(k);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| any_block(x, own, block_names, out, depth.saturating_add(1))),
        Value::Object(o) => o.values().for_each(|x| any_block(x, own, block_names, out, depth.saturating_add(1))),
        _ => {}
    }
}

/// The block part of `purge-list.js` `used(doc)`: the lower-case names of the blocks anything the drawing still has names (objects of every space
/// and of the block editor, block definitions, the styles that draw a block, the current dimension settings, the links and their parts).
pub fn used_blocks(doc: &Doc) -> HashSet<String> {
    let mut u: HashSet<String> = HashSet::new();
    let block_names: HashSet<String> = doc.blocks.keys().map(|k| low(k)).collect();
    let put = |v: Option<&Value>, own: Option<&str>, u: &mut HashSet<String>| {
        if let Some(s) = v.and_then(Value::as_str).filter(|s| !s.is_empty())
            && own != Some(low(s).as_str())
        {
            u.insert(low(s));
        }
    };
    let style = |st: &Value, u: &mut HashSet<String>| {
        if st.is_object() {
            for k in ["blk1", "blk2", "ldrblk", "block"] {
                if let Some(s) = st.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    u.insert(low(s));
                }
            }
        }
    };
    let entity = |e: &cc_cad::entity::Entity, own: Option<&str>, u: &mut HashSet<String>| {
        let v = e.to_value();
        put(v.get("block"), own, u);
        if let Some(n) = v.get("blk").and_then(|b| b.get("name")) {
            put(Some(n), None, u);
        }
        if let Some(st) = v.get("st") {
            style(st, u);
        }
        if let Some(rec) = cc_cad_geom::tables_doc::table_of(e, Some(doc)) {
            for row in &rec.cells {
                for c in row {
                    any_block(c, own.unwrap_or(""), &block_names, u, 0);
                }
            }
        }
    };
    for e in doc.every_entity() {
        entity(e, None, &mut u);
    }
    if doc.space != MODEL && !doc.layouts.iter().any(|l| l.space == doc.space) {
        for e in doc.entities() {
            entity(e, None, &mut u);
        }
    }
    for b in doc.blocks.values() {
        let own = low(&b.name);
        for e in b.entities.iter() {
            entity(e, Some(&own), &mut u);
        }
        if let Some(d) = &b.dyn_ {
            any_block(d, &own, &block_names, &mut u, 0);
        }
        if let Some(bp) = &b.bp {
            any_block(&cc_cad::blockparams::to_value(bp), &own, &block_names, &mut u, 0);
        }
        if let Some(x) = &b.xref {
            u.insert(own.clone());
            if let Some(of) = x.get("of") {
                put(Some(of), None, &mut u);
            }
        }
    }
    style(&Value::Object(doc.current.dim.clone()), &mut u);
    for st in doc.dim_styles.values() {
        style(&Value::Object(st.clone()), &mut u);
    }
    if let Some(ml) = doc.meta.get("mleaderStyles") {
        if let Some(std) = ml.get("std") {
            style(std, &mut u);
            if std.get("content").and_then(Value::as_str) == Some("block") {
                put(std.get("block"), None, &mut u);
            }
        }
        if let Some(list) = ml.get("list").and_then(Value::as_object) {
            list.values().for_each(|s| style(s, &mut u));
        }
    }
    u
}

/// The block definitions nothing uses (the block kind of `unused(doc)`): not `*Model_Space` / `*Paper_Space…`, not `CADCRAFT_…`.
pub fn unused_blocks(doc: &Doc) -> HashSet<String> {
    let used = used_blocks(doc);
    doc.blocks
        .keys()
        .filter(|n| {
            let l = low(n);
            !l.starts_with("*model_space") && !l.starts_with("*paper_space") && !l.starts_with("cadcraft_") && !used.contains(&l)
        })
        .cloned()
        .collect()
}

/// A row of the panel's tree.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub name: String,
    pub short: String,
    pub top: String,
    pub level: usize,
    pub overlay: bool,
    /// `loaded`, `missing`, `unloaded`, `circle`, `depth`
    pub state: String,
    pub unused: bool,
    pub path: String,
    pub found: String,
    pub refs: usize,
    pub children: Vec<Node>,
}

/// `unusedTest(doc)`: "nothing draws this link any more", true only when that is certain.
struct UnusedTest {
    drawn: HashSet<String>,
    holders: HashMap<String, HashSet<String>>,
    styles: String,
    idle: Option<HashSet<String>>,
}
impl UnusedTest {
    fn new(doc: &Doc) -> Self {
        let mut drawn = HashSet::new();
        let mut holders: HashMap<String, HashSet<String>> = HashMap::new();
        for e in doc.every_entity() {
            drawn.extend(names_of(&e.to_value()));
        }
        if doc.space != MODEL && !doc.layouts.iter().any(|l| l.space == doc.space) {
            for e in doc.entities() {
                drawn.extend(names_of(&e.to_value()));
            }
        }
        for b in doc.blocks.values() {
            for e in b.entities.iter() {
                for n in names_of(&e.to_value()) {
                    holders.entry(n).or_default().insert(b.name.clone());
                }
            }
        }
        let styles = js::json_stringify(&json!([
            doc.dim_styles.values().map(|o| Value::Object(o.clone())).collect::<Vec<_>>(),
            if doc.current.dim.is_empty() { Value::Null } else { Value::Object(doc.current.dim.clone()) },
            doc.meta.get("mleaderStyles").cloned().unwrap_or(Value::Null)
        ]));
        UnusedTest { drawn, holders, styles, idle: None }
    }
    fn check(&mut self, doc: &Doc, name: &str, parts: &[String], own: Option<&HashSet<String>>) -> bool {
        for n in std::iter::once(name).chain(parts.iter().map(String::as_str)) {
            if self.drawn.contains(n) || self.styles.contains(&js::json_stringify(&json!(n))) {
                return false;
            }
            let hs: Vec<String> = self.holders.get(n).map(|h| h.iter().cloned().collect()).unwrap_or_default();
            for h in hs {
                if own.is_some_and(|o| o.contains(&h)) || h == n {
                    continue;
                }
                let idle = self.idle.get_or_insert_with(|| unused_blocks(doc));
                if !idle.contains(&h) {
                    return false;
                }
            }
        }
        true
    }
}

fn link_of(b: &Block) -> Option<&Value> {
    b.xref.as_ref().and_then(|x| x.get("link")).filter(|l| js::truthy(Some(l)))
}

/// `xrefTree(doc)`: the links of the drawing as the panel lists them: the nested ones under the link that holds them.
pub fn xref_tree(doc: &Doc) -> Vec<Node> {
    let mut out = Vec::new();
    let mut test: Option<UnusedTest> = None;
    for l in xrefs(doc) {
        let Some(root) = doc.blocks.get(&l.name) else { continue };
        let x = root.xref.clone().unwrap_or(Value::Null);
        let parts: Vec<&Block> = doc
            .blocks
            .values()
            .filter(|b| b.xref.as_ref().and_then(|x| x.get("of")).is_some_and(|of| js::to_js_string(of) == l.name))
            .collect();
        let mut inside: Vec<&Block> = vec![root];
        inside.extend(parts.iter().copied());
        let mut arena: Vec<Node> = parts
            .iter()
            .filter(|b| link_of(b).is_some())
            .map(|b| {
                let refs = inside
                    .iter()
                    .map(|p| p.entities.iter().filter(|e| matches!(&e.geo, cc_cad::entity::Geo::Insert(i) if i.block == b.name)).count())
                    .sum::<usize>();
                let lk = link_of(b);
                let unused = refs == 0 && test.get_or_insert_with(|| UnusedTest::new(doc)).check(doc, &b.name, &[], None);
                Node {
                    name: b.name.clone(),
                    short: b.name.rsplit('|').next().unwrap_or("").to_string(),
                    top: l.name.clone(),
                    level: b.name.split('|').count(),
                    overlay: false,
                    state: lk.and_then(|l| l.get("state")).map(js::to_js_string).unwrap_or_default(),
                    unused,
                    path: b
                        .xref
                        .as_ref()
                        .and_then(|x| x.get("path"))
                        .filter(|p| js::truthy(Some(p)))
                        .map(js::to_js_string)
                        .unwrap_or_default(),
                    found: lk.and_then(|l| l.get("found")).filter(|p| js::truthy(Some(p))).map(js::to_js_string).unwrap_or_default(),
                    refs,
                    children: Vec::new(),
                }
            })
            .collect();
        arena.sort_by(|a, b| a.level.cmp(&b.level).then_with(|| crate::cmd::qselect::locale_cmp_plain(&a.name, &b.name)));
        let state = if l.loaded {
            "loaded"
        } else if x.get("missing").is_some_and(|m| js::truthy(Some(m))) {
            "missing"
        } else {
            "unloaded"
        };
        let mut node = Node {
            name: l.name.clone(),
            short: l.name.clone(),
            top: l.name.clone(),
            level: 1,
            overlay: x.get("overlay").is_some_and(|o| js::truthy(Some(o))),
            state: state.to_string(),
            path: l.path.clone(),
            found: x.get("found").filter(|p| js::truthy(Some(p))).map(js::to_js_string).unwrap_or_default(),
            refs: l.refs,
            ..Node::default()
        };
        let part_names: Vec<String> = parts.iter().map(|b| b.name.clone()).collect();
        let own: HashSet<String> = std::iter::once(l.name.clone()).chain(part_names.iter().cloned()).collect();
        node.unused = l.refs == 0 && test.get_or_insert_with(|| UnusedTest::new(doc)).check(doc, &l.name, &part_names, Some(&own));
        // the parent of each nested one: the nearest earlier one that holds it, else the link itself
        let mut seen: HashMap<String, usize> = HashMap::new();
        let mut parent: Vec<Option<usize>> = Vec::new();
        for (i, n) in arena.iter().enumerate() {
            let pn = n.name.rfind('|').map_or("", |k| n.name.get(..k).unwrap_or(""));
            parent.push(if pn == l.name { None } else { seen.get(pn).copied() });
            seen.insert(n.name.clone(), i);
        }
        let mut kids: Vec<Vec<usize>> = vec![Vec::new(); arena.len()];
        let mut top_kids: Vec<usize> = Vec::new();
        for (i, p) in parent.iter().enumerate() {
            match p {
                Some(p) => kids.get_mut(*p).map(|k| k.push(i)).unwrap_or(()),
                None => top_kids.push(i),
            }
        }
        let mut done: Vec<Option<Node>> = arena.into_iter().map(Some).collect();
        for i in (0..done.len()).rev() {
            let mine: Vec<Node> =
                kids.get(i).map(|k| k.iter().filter_map(|c| done.get_mut(*c).and_then(Option::take)).collect()).unwrap_or_default();
            if let Some(Some(n)) = done.get_mut(i) {
                n.children = mine;
            }
        }
        node.children = top_kids.iter().filter_map(|c| done.get_mut(*c).and_then(Option::take)).collect();
        out.push(node);
    }
    out
}

/// `nestedLines(r, t)`: what to tell the person after links were loaded: circles, depth, nested files not at hand. `t(key, vars)` gives the words.
pub fn nested_lines(r: &Loaded, t: TFn<'_>) -> Vec<String> {
    let circle = |c: &Vec<String>| t("xref.nest.circle", &[("chain", c.join(" \u{2192} "))]);
    let mut out: Vec<String> = Vec::new();
    if let Some(c) = &r.refused {
        out.push(circle(c));
    }
    out.extend(r.circles.iter().map(circle));
    out.extend(r.deep.iter().map(|n| t("xref.nest.deep", &[("name", n.clone()), ("max", MAX_DEPTH.to_string())])));
    out.extend(r.missing.iter().map(|m| t("xref.nest.missing", &[("name", m.name.clone()), ("path", m.path.clone())])));
    out
}

/// `flatTree(list)`: every node, each followed by its children.
pub fn flat_tree(list: &[Node]) -> Vec<&Node> {
    let mut out = Vec::new();
    for n in list {
        out.push(n);
        out.extend(flat_tree(&n.children));
    }
    out
}

/// `stateRank(n)`: sorting by state: not found and not used first, then the others that do not show.
pub fn state_rank(n: &Node) -> i32 {
    if n.state == "missing" {
        0
    } else if n.unused {
        1
    } else {
        match n.state.as_str() {
            "unloaded" => 2,
            "circle" => 3,
            "depth" => 4,
            _ => 5,
        }
    }
}
/// `insideOf(n)`: the link that holds a nested one ('' for a link of this drawing).
pub fn inside_of(n: &Node) -> String {
    if n.level > 1 { n.name.rfind('|').map_or_else(String::new, |k| n.name.get(..k).unwrap_or("").to_string()) } else { String::new() }
}

fn collate(a: &str, b: &str) -> Ordering {
    locale_cmp(&a.to_lowercase(), &b.to_lowercase())
}

/// `sortRows(rows, column, dir, textOf)`: the flat list in the order of one column (name, inside, kind, state, watch, lock, path, found, refs);
/// `dir` 1 or -1. `text_of(row, column)` gives the words shown for the columns the panel makes itself. Equal rows stay in name order.
pub fn sort_rows<'a>(rows: &[&'a Node], column: &str, dir: i32, text_of: Option<TextOf<'_>>) -> Vec<&'a Node> {
    enum K {
        N(f64),
        S(String),
    }
    let of = |n: &Node| -> K {
        match column {
            "name" => K::S(n.short.clone()),
            "inside" => K::S(inside_of(n)),
            "state" => K::N(f64::from(state_rank(n))),
            "path" => K::S(n.path.clone()),
            "found" => K::S(n.found.clone()),
            "refs" => K::N(f64::from(u32::try_from(n.refs).unwrap_or(u32::MAX))),
            c => K::S(text_of.map_or_else(String::new, |f| f(n, c))),
        }
    };
    let mut v: Vec<&Node> = rows.to_vec();
    v.sort_by(|a, b| {
        let c = match (of(a), of(b)) {
            (K::N(x), K::N(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
            (K::S(x), K::S(y)) => collate(&x, &y),
            _ => Ordering::Equal,
        };
        let c = if dir < 0 { c.reverse() } else { c };
        c.then_with(|| collate(&a.name, &b.name))
    });
    v
}

/// `bestFile(paths, wanted)`: files found in a folder → what a wanted path means: the file of that name whose folders match it best.
pub fn best_file(paths: &[String], wanted: &str) -> Option<String> {
    let key = file_key(wanted);
    let parts = |p: &str| -> Vec<String> { p.replace('\\', "/").to_lowercase().split('/').rev().map(str::to_string).collect() };
    let w = parts(wanted);
    let score = |p: &str| -> usize { parts(p).iter().zip(&w).take_while(|(a, b)| a == b).count() };
    let depth = |p: &str| p.split(['/', '\\']).count();
    let mut c: Vec<&String> = paths.iter().filter(|p| file_key(p) == key).collect();
    c.sort_by(|a, b| {
        score(b).cmp(&score(a)).then_with(|| depth(a).cmp(&depth(b))).then_with(|| crate::cmd::qselect::locale_cmp_plain(a, b))
    });
    c.first().map(|s| (*s).clone())
}

/// What [`repair_from_files`] did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Repaired {
    pub repaired: usize,
    pub total: usize,
    pub circles: Vec<Vec<String>>,
}

/// `repairFromFiles(doc, { paths, read, savePath, fullPath, sources, byName, hostPath })`: repair every link that is not loaded whose file is among `paths`
/// (of a picked folder, or just file names). `read(path, ifc)` → the drawing and its file name, or None; `save_path(path)` is what the drawing remembers;
/// `full_path(path)` where it was found. `sources`: the links loaded this session, for repairing what is nested in one already loaded.
#[allow(clippy::too_many_arguments)]
pub fn repair_from_files(
    doc: &mut Doc,
    paths: &[String],
    read: ReadFn<'_>,
    save_path: &dyn Fn(&str) -> String,
    full_path: &dyn Fn(&str) -> String,
    sources: &mut HashMap<String, Entry>,
    by_name: bool,
    host_path: Option<&str>,
    lang: &Lang,
) -> Result<Repaired, DocError> {
    let mut cache: HashMap<String, Option<Entry>> = HashMap::new();
    let mut entry_of = |p: &str, ifc: Option<&Value>, read: ReadFn<'_>| -> Option<Entry> {
        let key = format!("{p}|{}", ifc_record(ifc));
        let got = cache
            .entry(key)
            .or_insert_with(|| read(p, ifc).map(|(drawing, file_name)| Entry { drawing, file_name, path: None, ifc: ifc.cloned() }));
        got.clone().map(|e| Entry { path: Some(full_path(p)), ..e })
    };
    let broken = |doc: &Doc| -> Vec<String> {
        let t = xref_tree(doc);
        flat_tree(&t).iter().filter(|n| n.state == "missing" || n.state == "unloaded").map(|n| n.name.clone()).collect()
    };
    let was = broken(doc);
    let mut circles: Vec<Vec<String>> = Vec::new();
    let mut tops: Vec<String> = Vec::new();
    {
        let t = xref_tree(doc);
        for n in flat_tree(&t) {
            if was.contains(&n.name) && !tops.contains(&n.top) {
                tops.push(n.top.clone());
            }
        }
    }
    for name in tops {
        let tree = xref_tree(doc);
        let Some(node) = tree.iter().find(|n| n.name == name) else { continue };
        let ifc = doc.blocks.get(&name).and_then(|b| b.xref.as_ref()).and_then(|x| x.get("ifc")).cloned();
        let (entry, save);
        if node.state != "loaded" {
            let p = best_file(paths, if node.path.is_empty() { &name } else { &node.path });
            let got = p.as_deref().and_then(|p| entry_of(p, ifc.as_ref(), read));
            let Some(e) = got else {
                mark_missing(doc, &name)?;
                continue;
            };
            entry = e;
            save = p.as_deref().map(save_path).unwrap_or_default();
        } else {
            let p = best_file(paths, &node.path);
            let got = sources.get(&name).cloned().or_else(|| p.as_deref().and_then(|p| entry_of(p, ifc.as_ref(), read)));
            let any = flat_tree(&node.children).iter().any(|c| c.state == "missing" && best_file(paths, &c.path).is_some());
            let Some(e) = got.filter(|_| any) else { continue };
            entry = e;
            save = node.path.clone();
        }
        let r = {
            let mut cache_find = |wanted: &str, _p: Option<&WayEntry>, ifc: Option<&Value>| -> Option<Entry> {
                let p = best_file(paths, wanted)?;
                entry_of(&p, ifc, read)
            };
            let o = LoadOpts {
                find: Some(&mut cache_find),
                by_name,
                host_path: host_path.map(str::to_string),
                save_path: Some(save),
                overlay: None,
                change: None,
            };
            load_link(doc, Some(&name), &entry, o, lang)?
        };
        if let Some(c) = r.refused {
            circles.push(c);
            continue;
        }
        circles.extend(r.circles);
        sources.insert(name, entry);
    }
    let now: HashSet<String> = {
        let t = xref_tree(doc);
        flat_tree(&t).iter().filter(|n| n.state == "loaded" || n.state == "circle").map(|n| n.name.clone()).collect()
    };
    Ok(Repaired { repaired: was.iter().filter(|n| now.contains(*n)).count(), total: was.len(), circles })
}
