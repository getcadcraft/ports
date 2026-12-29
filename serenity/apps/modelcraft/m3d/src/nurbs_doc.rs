//! nurbs/doc.js — cc-nurbs (0.8 SU.747b): a patch set, the curves and untrimmed surfaces and the edges whose continuity was
//! asked for, as plain data. Ported from `modelcraft-v0.17.0/app/nurbs/doc.js` (shipped unchanged by ModelCraft and
//! PartCraft). The document model is [`Doc`] (items, links, layers, solids, shells), read from untrusted JSON by
//! [`clean_doc`] / [`from_json`] with every field checked, and written back by [`to_json`]; `add`, `replace`, `remove`,
//! `link`, `set_trim`, `set_patch`, `set_on`, `set_fill`, `fill_set`, the layer queries and `continuity` follow the JS. A
//! solid's exact topology is kept as the validated JSON it came in (`SolidRec::brep_json`) next to the typed [`Brep`].

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use crate::js;
use crate::nurbs_brep::{self as br, Brep};
use crate::nurbs_continuity::{self as g, EDGES, EdgePair, EdgeSpec, PatchReport, Tol};
use crate::nurbs_curve::Curve;
use crate::nurbs_formula::{self as fm, Formula};
use crate::nurbs_json as nj;
use crate::nurbs_moves::{self as mv, Moves};
use crate::nurbs_onsurface::{self as os, On};
use crate::nurbs_solid as sol;
use crate::nurbs_surface::Surface;
use crate::nurbs_trim::{Fail, FailVar, Trim};

/// The file format name and version.
pub const FORMAT: &str = "cadcraft-nurbs";
pub const VERSION: i64 = 1;
/// The continuity names a link may want (MW.1713: G3 from a loft end).
pub const WANTS: [&str; 4] = ["G0", "G1", "G2", "G3"];
const DEPTH: usize = 64;

/// `CAPS`: the limits of a document.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caps {
    pub items: usize,
    pub cvs: usize,
    pub layers: usize,
    pub name: usize,
    pub bytes: usize,
}
/// The default limits: 5000 items, 2 000 000 control points in all, 5000 layers, names of 200, 64 MB.
pub const CAPS: Caps = Caps { items: 5000, cvs: 2_000_000, layers: 5000, name: 200, bytes: 64 * 1024 * 1024 };

/// A layer.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    pub color: Option<String>,
    pub parent: Option<usize>,
    pub hidden: bool,
}

/// A user text of an object or the document (a .3dm's key and value).
#[derive(Clone, Debug, PartialEq)]
pub struct UserText {
    pub key: String,
    pub value: String,
    pub on_geometry: bool,
}

/// What a patch was made from (`cleanPatch`).
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub curves: Vec<String>,
    pub continuity: Vec<String>,
    /// per curve: the neighbour surface and its edge
    pub neighbours: Vec<Option<(String, String)>>,
    pub crown: f64,
}

/// The geometry of an item.
#[derive(Clone, Debug, PartialEq)]
pub enum Geom {
    Curve(Curve),
    Surface(Surface),
}

/// An item of the patch set: a curve or a surface and what is kept on it.
#[derive(Clone, Debug)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub geom: Geom,
    pub key: Option<String>,
    pub formula: Option<Formula>,
    pub on: Option<On>,
    pub patch: Option<Patch>,
    pub fill: Option<String>,
    pub trim: Option<Trim>,
    pub aka: Vec<String>,
    pub moves: Option<Moves>,
    pub layer: Option<usize>,
    pub color: Option<String>,
    pub user_text: Vec<UserText>,
    pub hidden: bool,
    /// Whether the kept moves are known to give the surface (the JS keeps a `WeakSet` of items).
    pub checked: bool,
}

impl Item {
    /// A plain item of `geom`.
    pub fn new(id: &str, name: &str, geom: Geom) -> Item {
        Item {
            id: id.to_string(),
            name: name.to_string(),
            geom,
            key: None,
            formula: None,
            on: None,
            patch: None,
            fill: None,
            trim: None,
            aka: Vec::new(),
            moves: None,
            layer: None,
            color: None,
            user_text: Vec::new(),
            hidden: false,
            checked: false,
        }
    }
    pub fn is_surface(&self) -> bool {
        matches!(self.geom, Geom::Surface(_))
    }
    pub fn is_curve(&self) -> bool {
        matches!(self.geom, Geom::Curve(_))
    }
    pub fn kind(&self) -> &'static str {
        if self.is_curve() { "curve" } else { "surface" }
    }
    pub fn surface(&self) -> Option<&Surface> {
        match &self.geom {
            Geom::Surface(s) => Some(s),
            _ => None,
        }
    }
    pub fn curve(&self) -> Option<&Curve> {
        match &self.geom {
            Geom::Curve(c) => Some(c),
            _ => None,
        }
    }
}

/// A requested continuity between two surface edges.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub a: String,
    pub edge_a: String,
    pub b: String,
    pub edge_b: String,
    pub want: String,
}

/// A solid: faces that close a volume, and optionally their exact topology.
#[derive(Clone, Debug)]
pub struct SolidRec {
    pub id: String,
    pub name: String,
    pub faces: Vec<String>,
    pub brep: Option<Brep>,
    /// The topology as JSON, as it was accepted (written back as it is).
    pub brep_json: Option<Value>,
}

/// A stitched sheet (MW.1723): two or more faces sewn into one surface body that is not a solid.
#[derive(Clone, Debug)]
pub struct ShellRec {
    pub id: String,
    pub name: String,
    pub faces: Vec<String>,
    pub closed: bool,
    pub tol: Option<f64>,
    pub open: Vec<sol::OpenPair>,
}

/// A patch set.
#[derive(Clone, Debug)]
pub struct Doc {
    pub unit: String,
    pub layers: Vec<Layer>,
    pub items: Vec<Item>,
    pub links: Vec<Link>,
    /// `None` = the key is left out.
    pub solids: Option<Vec<SolidRec>>,
    pub shells: Option<Vec<ShellRec>>,
    pub user_text: Vec<UserText>,
}

fn fail_n(code: &'static str, k: &'static str, x: f64) -> Fail {
    Fail::with(code, vec![(k, FailVar::Num(x))])
}

/// `newDoc()`.
pub fn new_doc() -> Doc {
    Doc { unit: "mm".into(), layers: Vec::new(), items: Vec::new(), links: Vec::new(), solids: None, shells: None, user_text: Vec::new() }
}

/// `cleanId(x)`: `[A-Za-z0-9_.-]{1,64}`.
pub fn clean_id(x: &Value) -> Option<String> {
    sol::clean_id(x)
}

/// `cleanName(x, max)`: control characters and bidirectional overrides out (names are written into STEP/IGES), cut to `max`.
pub fn clean_name(x: &Value, max: usize) -> String {
    match x.as_str() {
        Some(t) => js::slice16(&strip_controls(t), max),
        None => String::new(),
    }
}

/// The text without control characters and bidirectional overrides.
pub fn strip_controls(t: &str) -> String {
    t.chars()
        .filter(|c| {
            let u = *c as u32;
            !(u <= 0x1f
                || (0x7f..=0x9f).contains(&u)
                || u == 0x200e
                || u == 0x200f
                || (0x202a..=0x202e).contains(&u)
                || (0x2066..=0x2069).contains(&u))
        })
        .collect()
}

/// `cleanUserText(list)`: the user text a .3dm's objects and document carry; `None` when there is none.
pub fn clean_user_text(list: &Value) -> Option<Vec<UserText>> {
    let a = list.as_array()?;
    let mut out = Vec::new();
    for t in a {
        let (Some(k), Some(v)) = (t["key"].as_str(), t["value"].as_str()) else { continue };
        if k.is_empty() {
            continue;
        }
        out.push(UserText { key: js::slice16(k, 200), value: js::slice16(v, 4000), on_geometry: t["on"].as_str() == Some("geometry") });
        if out.len() >= 500 {
            break;
        }
    }
    if out.is_empty() { None } else { Some(out) }
}

pub(crate) fn user_text_json(l: &[UserText]) -> Value {
    Value::Array(
        l.iter()
            .map(|t| {
                let mut m = Map::new();
                m.insert("key".into(), json!(t.key));
                m.insert("value".into(), json!(t.value));
                if t.on_geometry {
                    m.insert("on".into(), json!("geometry"));
                }
                Value::Object(m)
            })
            .collect(),
    )
}

/// `cleanColor(x)`: `#rrggbb`, lower case.
pub fn clean_color(x: &Value) -> Option<String> {
    let t = x.as_str()?;
    let b = t.as_bytes();
    if b.len() == 7 && b[0] == b'#' && b[1..].iter().all(|c| c.is_ascii_hexdigit()) { Some(t.to_ascii_lowercase()) } else { None }
}

fn clean_layers(x: &Value, caps: &Caps) -> Vec<Layer> {
    let Some(a) = x.as_array() else { return Vec::new() };
    let n = a.len().min(caps.layers);
    let mut out = Vec::new();
    let empty = Map::new();
    for i in 0..n {
        let l = a[i].as_object().unwrap_or(&empty);
        let parent = l
            .get("parent")
            .and_then(nj::int)
            .and_then(|p| if p >= 0 && (p as usize) < n && p as usize != i { Some(p as usize) } else { None });
        let color = l.get("color").and_then(clean_color);
        out.push(Layer {
            name: clean_name(l.get("name").unwrap_or(&Value::Null), caps.name),
            color,
            parent,
            hidden: l.get("hidden").and_then(|v| v.as_bool()) == Some(true),
        });
    }
    out
}

fn layer_chain(doc: &Doc, i: Option<usize>) -> Vec<&Layer> {
    let mut out: Vec<&Layer> = Vec::new();
    let mut seen: Vec<usize> = Vec::new();
    let mut cur = i;
    while let Some(k) = cur {
        let Some(l) = doc.layers.get(k) else { break };
        if out.len() >= DEPTH || seen.contains(&k) {
            break;
        }
        out.push(l);
        seen.push(k);
        cur = l.parent;
    }
    out
}

/// `layerHidden(doc, i)`: the layer or a layer above it is off.
pub fn layer_hidden(doc: &Doc, i: Option<usize>) -> bool {
    layer_chain(doc, i).iter().any(|l| l.hidden)
}
/// `itemHidden(doc, item)`.
pub fn item_hidden(doc: &Doc, it: &Item) -> bool {
    it.hidden || layer_hidden(doc, it.layer)
}
/// `itemColor(doc, item)`: its own colour, else its layer's.
pub fn item_color(doc: &Doc, it: &Item) -> Option<String> {
    it.color.clone().or_else(|| it.layer.and_then(|l| doc.layers.get(l)).and_then(|l| l.color.clone()))
}
/// `layerPath(doc, i)`: `Parent::Child`.
pub fn layer_path(doc: &Doc, i: Option<usize>) -> String {
    let mut c = layer_chain(doc, i);
    c.reverse();
    c.iter().map(|l| l.name.as_str()).collect::<Vec<_>>().join("::")
}
/// `lookOf(item)`: the layer, colour and hidden flag of an item.
pub fn look_of(it: &Item) -> (Option<usize>, Option<String>, bool) {
    (it.layer, it.color.clone(), it.hidden)
}

fn is_key(x: &Value) -> Option<String> {
    let t = x.as_str()?;
    if (1..=40).contains(&t.chars().count()) && t.chars().all(|c| c.is_ascii_alphanumeric()) { Some(t.to_string()) } else { None }
}

/// `cleanPatch(x)`: what a patch was made from (untrusted input: every field checked), or `None`.
pub fn clean_patch(x: &Value) -> Option<Patch> {
    let cs = x["curves"].as_array()?;
    if cs.len() != 3 && cs.len() != 4 {
        return None;
    }
    let mut curves = Vec::new();
    for c in cs {
        curves.push(clean_id(c)?);
    }
    let continuity = (0..curves.len())
        .map(|i| match x["continuity"].as_array().and_then(|a| a.get(i)).and_then(|v| v.as_str()) {
            Some(w) if WANTS.contains(&w) => w.to_string(),
            _ => "G0".to_string(),
        })
        .collect();
    let neighbours = (0..curves.len())
        .map(|i| {
            let n = x["neighbours"].as_array().and_then(|a| a.get(i))?;
            let s = clean_id(&n["surface"])?;
            let e = n["edge"].as_str().filter(|e| EDGES.contains(e))?;
            Some((s, e.to_string()))
        })
        .collect();
    let crown = match x["crown"].as_f64() {
        Some(c) if c.is_finite() && c.abs() <= 1e6 => c,
        _ => 0.0,
    };
    Some(Patch { curves, continuity, neighbours, crown })
}

fn patch_json(p: &Patch) -> Value {
    let mut m = Map::new();
    m.insert("curves".into(), json!(p.curves));
    m.insert("continuity".into(), json!(p.continuity));
    m.insert(
        "neighbours".into(),
        Value::Array(
            p.neighbours.iter().map(|n| n.as_ref().map(|(s, e)| json!({ "surface": s, "edge": e })).unwrap_or(Value::Null)).collect(),
        ),
    );
    if p.crown != 0.0 {
        m.insert("crown".into(), json!(p.crown));
    }
    Value::Object(m)
}

/// `cleanDoc(x, caps)`: an untrusted patch set, every field checked; a `nurbs.err.*` code when it cannot be read.
pub fn clean_doc(x: &Value, caps: &Caps) -> Result<Doc, Fail> {
    if !x.is_object() || x["format"].as_str() != Some(FORMAT) {
        return Err(Fail::new("nurbs.err.not_doc"));
    }
    let version = match nj::int(&x["version"]) {
        Some(v) if v >= 1 => v,
        _ => return Err(Fail::new("nurbs.err.doc_version")),
    };
    if version > VERSION {
        return Err(fail_n("nurbs.err.doc_newer", "version", version as f64));
    }
    let xs = match x["items"].as_array() {
        Some(a) if a.len() <= caps.items => a,
        _ => return Err(fail_n("nurbs.err.too_many", "max", caps.items as f64)),
    };
    let mut out = new_doc();
    out.layers = clean_layers(&x["layers"], caps);
    let layers_n = out.layers.len();
    let mut seen: HashSet<String> = HashSet::new();
    let mut total: i64 = 0;
    for (k, it) in xs.iter().enumerate() {
        if !it.is_object() && !it.is_array() {
            return Err(fail_n("nurbs.err.item", "index", k as f64));
        }
        let mut id = clean_id(&it["id"]).filter(|i| !seen.contains(i)).unwrap_or_else(|| format!("n{}", k + 1));
        while seen.contains(&id) {
            id.push('_');
        }
        seen.insert(id.clone());
        let name = clean_name(&it["name"], caps.name);
        let text = clean_user_text(&it["userText"]).unwrap_or_default();
        let left = caps.cvs as i64 - total;
        let color = clean_color(&it["color"]);
        let layer = nj::int(&it["layer"]).and_then(|l| if l >= 0 && (l as usize) < layers_n { Some(l as usize) } else { None });
        let max_cvs = left.max(0) as usize;
        let kind = it["kind"].as_str();
        let item = if kind == Some("curve") {
            let cv = nj::clean_curve(&it["curve"], max_cvs)?;
            total += cv.cvs.len() as i64;
            let mut item = Item::new(&id, &name, Geom::Curve(cv));
            item.formula = fm::clean_formula(&it["formula"]);
            item.on = os::clean_on(&it["on"]);
            item.key = is_key(&it["key"]);
            item
        } else if kind == Some("surface") {
            let sf = nj::clean_surface(&it["surface"], max_cvs)?;
            total += (sf.cvs.len() * sf.cvs[0].len()) as i64;
            let trim = if it["trim"].is_null() { None } else { nj::clean_trim(&it["trim"], &sf)? };
            let key = is_key(&it["key"]);
            let mut aka: Vec<String> = Vec::new();
            if let Some(a) = it["aka"].as_array() {
                for n in a.iter().take(64) {
                    let c = clean_name(n, caps.name);
                    if !c.is_empty() && c != name && !aka.contains(&c) {
                        aka.push(c);
                    }
                }
            }
            let patch = clean_patch(&it["patch"]);
            let fill = clean_id(&it["fill"]);
            let moves = if it["moves"].is_null() { None } else { mv::clean(&it["moves"], &sf) };
            let mut item = Item::new(&id, &name, Geom::Surface(sf));
            item.key = key;
            item.patch = patch;
            item.fill = fill;
            item.trim = trim;
            item.aka = aka;
            item.moves = moves;
            item
        } else {
            return Err(fail_n("nurbs.err.item", "index", k as f64));
        };
        let mut item = item;
        item.layer = layer;
        item.color = color;
        item.user_text = text;
        item.hidden = it["hidden"].as_bool() == Some(true);
        out.items.push(item);
        if total > caps.cvs as i64 {
            return Err(fail_n("nurbs.err.too_many", "max", caps.cvs as f64));
        }
    }
    let ids: HashMap<&str, &Item> = out.items.iter().map(|i| (i.id.as_str(), i)).collect();
    let mut links = Vec::new();
    if let Some(ls) = x["links"].as_array() {
        for l in ls.iter().take(caps.items * 4) {
            if !l.is_object() {
                continue;
            }
            let (Some(a), Some(b)) = (l["a"].as_str().and_then(|k| ids.get(k)), l["b"].as_str().and_then(|k| ids.get(k))) else { continue };
            if !a.is_surface() || !b.is_surface() || l["a"] == l["b"] {
                continue;
            }
            let (Some(ea), Some(eb)) =
                (l["edgeA"].as_str().filter(|e| EDGES.contains(e)), l["edgeB"].as_str().filter(|e| EDGES.contains(e)))
            else {
                continue;
            };
            let want = match l["want"].as_str() {
                Some(w) if WANTS.contains(&w) => w,
                _ => "G0",
            };
            links.push(Link { a: a.id.clone(), edge_a: ea.to_string(), b: b.id.clone(), edge_b: eb.to_string(), want: want.to_string() });
        }
    }
    out.links = links;
    let solids = sol::clean_solids(&x["solids"], &out.items);
    let sheets = sol::clean_shells(&x["shells"], &out.items, &solids);
    if !solids.is_empty() {
        out.solids = Some(solids);
    }
    if !sheets.is_empty() {
        out.shells = Some(sheets);
    }
    if let Some(t) = clean_user_text(&x["userText"]) {
        out.user_text = t;
    }
    Ok(out)
}

fn item_json(it: &Item) -> Value {
    let mut m = Map::new();
    m.insert("id".into(), json!(it.id));
    m.insert("name".into(), json!(it.name));
    m.insert("kind".into(), json!(it.kind()));
    match &it.geom {
        Geom::Curve(c) => {
            m.insert("curve".into(), nj::curve_json(c));
            if let Some(k) = &it.key {
                m.insert("key".into(), json!(k));
            }
            if let Some(f) = &it.formula {
                m.insert("formula".into(), json!({ "x": f.x, "y": f.y, "z": f.z, "t0": f.t0, "t1": f.t1, "names": f.names, "tol": f.tol }));
            }
            if let Some(o) = &it.on {
                m.insert("on".into(), on_json(o));
            }
        }
        Geom::Surface(s) => {
            m.insert("surface".into(), nj::surface_json(s));
            if let Some(k) = &it.key {
                m.insert("key".into(), json!(k));
            }
            if let Some(p) = &it.patch {
                m.insert("patch".into(), patch_json(p));
            }
            if let Some(f) = &it.fill {
                m.insert("fill".into(), json!(f));
            }
            if let Some(t) = &it.trim {
                m.insert("trim".into(), nj::trim_json(t));
            }
            if !it.aka.is_empty() {
                m.insert("aka".into(), json!(it.aka));
            }
            if let Some(mo) = &it.moves {
                m.insert("moves".into(), mv::moves_json(mo));
            }
        }
    }
    if let Some(l) = it.layer {
        m.insert("layer".into(), json!(l));
    }
    if let Some(c) = &it.color {
        m.insert("color".into(), json!(c));
    }
    if !it.user_text.is_empty() {
        m.insert("userText".into(), user_text_json(&it.user_text));
    }
    if it.hidden {
        m.insert("hidden".into(), json!(true));
    }
    Value::Object(m)
}

fn on_json(o: &On) -> Value {
    let mut m = Map::new();
    m.insert("surface".into(), json!(o.surface));
    if let Some(uv) = &o.uv {
        m.insert("uv".into(), Value::Array(uv.iter().map(|q| json!([q[0], q[1]])).collect()));
        m.insert("closed".into(), json!(o.closed));
        m.insert("tol".into(), json!(o.tol));
        if let Some(t) = &o.start_to {
            m.insert("startTo".into(), json!(t));
            m.insert("startMatch".into(), json!(o.start_match));
        }
        if let Some(t) = &o.end_to {
            m.insert("endTo".into(), json!(t));
            m.insert("endMatch".into(), json!(o.end_match));
        }
    }
    Value::Object(m)
}

/// `toJSON(doc)` as a JSON value (the JS writes it with `JSON.stringify`).
pub fn to_json(doc: &Doc) -> Value {
    let mut m = Map::new();
    m.insert("format".into(), json!(FORMAT));
    m.insert("version".into(), json!(VERSION));
    m.insert("unit".into(), json!(doc.unit));
    m.insert("items".into(), Value::Array(doc.items.iter().map(item_json).collect()));
    m.insert(
        "links".into(),
        Value::Array(
            doc.links.iter().map(|l| json!({ "a": l.a, "edgeA": l.edge_a, "b": l.b, "edgeB": l.edge_b, "want": l.want })).collect(),
        ),
    );
    if !doc.layers.is_empty() {
        m.insert(
            "layers".into(),
            Value::Array(
                doc.layers
                    .iter()
                    .map(|l| {
                        let mut o = Map::new();
                        o.insert("name".into(), json!(l.name));
                        if let Some(c) = &l.color {
                            o.insert("color".into(), json!(c));
                        }
                        if let Some(p) = l.parent {
                            o.insert("parent".into(), json!(p));
                        }
                        if l.hidden {
                            o.insert("hidden".into(), json!(true));
                        }
                        Value::Object(o)
                    })
                    .collect(),
            ),
        );
    }
    if let Some(sl) = &doc.solids {
        m.insert(
            "solids".into(),
            Value::Array(
                sl.iter()
                    .map(|b| {
                        let mut o = Map::new();
                        o.insert("id".into(), json!(b.id));
                        o.insert("name".into(), json!(b.name));
                        o.insert("faces".into(), json!(b.faces));
                        if let Some(bj) = &b.brep_json {
                            o.insert("brep".into(), bj.clone());
                        }
                        Value::Object(o)
                    })
                    .collect(),
            ),
        );
    }
    if let Some(sh) = &doc.shells {
        m.insert(
            "shells".into(),
            Value::Array(
                sh.iter()
                    .map(|b| {
                        let mut o = Map::new();
                        o.insert("id".into(), json!(b.id));
                        o.insert("name".into(), json!(b.name));
                        o.insert("faces".into(), json!(b.faces));
                        o.insert("closed".into(), json!(b.closed));
                        if let Some(t) = b.tol {
                            o.insert("tol".into(), json!(t));
                        }
                        if !b.open.is_empty() {
                            o.insert(
                                "open".into(),
                                Value::Array(
                                    b.open
                                        .iter()
                                        .map(|(x, y, k)| match k {
                                            Some(k) => json!([x, y, k]),
                                            None => json!([x, y]),
                                        })
                                        .collect(),
                                ),
                            );
                        }
                        Value::Object(o)
                    })
                    .collect(),
            ),
        );
    }
    if !doc.user_text.is_empty() {
        m.insert("userText".into(), user_text_json(&doc.user_text));
    }
    Value::Object(m)
}

/// `toJSON(doc)`: the JSON text.
pub fn to_json_text(doc: &Doc) -> String {
    to_json(doc).to_string()
}

/// `fromJSON(text, caps)`.
pub fn from_json(text: &str, caps: &Caps) -> Result<Doc, Fail> {
    if text.encode_utf16().count() > caps.bytes {
        return Err(Fail::new("nurbs.err.too_big"));
    }
    let x: Value = serde_json::from_str(text).map_err(|_| Fail::new("nurbs.err.not_doc"))?;
    clean_doc(&x, caps)
}

/// `item(doc, id)`.
pub fn item<'a>(doc: &'a Doc, id: &str) -> Option<&'a Item> {
    doc.items.iter().find(|i| i.id == id)
}
/// `surfaces(doc)`.
pub fn surfaces(doc: &Doc) -> Vec<&Item> {
    doc.items.iter().filter(|i| i.is_surface()).collect()
}
/// `curves(doc)`.
pub fn curves(doc: &Doc) -> Vec<&Item> {
    doc.items.iter().filter(|i| i.is_curve()).collect()
}

fn next_id(doc: &Doc, kind: &str) -> String {
    let pre = if kind == "curve" { "c" } else { "s" };
    let mut n = doc.items.len() + 1;
    while doc.items.iter().any(|i| i.id == format!("{pre}{n}")) {
        n += 1;
    }
    format!("{pre}{n}")
}

/// `add(doc, kind, geom, { name, id })`: the document with the new item, and its id.
pub fn add(doc: &Doc, geom: Geom, name: &str, id: Option<&str>) -> (Doc, String) {
    let kind = if matches!(geom, Geom::Curve(_)) { "curve" } else { "surface" };
    let nid = match id {
        Some(i) if clean_id(&json!(i)).is_some() && item(doc, i).is_none() => i.to_string(),
        _ => next_id(doc, kind),
    };
    let it = Item::new(&nid, &clean_name(&json!(name), CAPS.name), geom);
    let mut d = doc.clone();
    d.items.push(it);
    (d, nid)
}

/// `replace(doc, id, geom)`: a curve edited by hand is no longer the formula it was made from; nor is a surface its kept moves.
pub fn replace(doc: &Doc, id: &str, geom: Geom) -> Result<Doc, Fail> {
    let it = item(doc, id).ok_or_else(|| Fail::new("nurbs.err.no_item"))?;
    if it.kind() != (if matches!(geom, Geom::Curve(_)) { "curve" } else { "surface" }) {
        return Err(Fail::new("nurbs.err.not_curve"));
    }
    let mut d = doc.clone();
    for i in d.items.iter_mut().filter(|i| i.id == id) {
        i.geom = geom.clone();
        i.formula = None;
        i.on = None;
        i.patch = None;
        i.moves = None;
        i.checked = false;
    }
    Ok(d)
}

/// `setPatch(doc, id, patch)`.
pub fn set_patch(doc: &Doc, id: &str, patch: &Value) -> Doc {
    let x = clean_patch(patch);
    let mut d = doc.clone();
    for i in d.items.iter_mut().filter(|i| i.id == id) {
        i.patch = x.clone();
        i.checked = false;
    }
    d
}

/// `setOn(doc, id, on)`: keep on a curve which surface it was drawn on, and the places clicked.
pub fn set_on(doc: &Doc, id: &str, on: &Value) -> Result<Doc, Fail> {
    match item(doc, id) {
        Some(it) if it.is_curve() => {}
        _ => return Err(Fail::new("nurbs.err.no_item")),
    }
    let x = os::clean_on(on);
    let mut d = doc.clone();
    for i in d.items.iter_mut().filter(|i| i.id == id) {
        i.on = x.clone();
        i.checked = false;
    }
    Ok(d)
}

/// `setTrim(doc, id, trim)`: set (or with `None` clear) a surface's trim.
pub fn set_trim(doc: &Doc, id: &str, trim: Option<&Value>) -> Result<Doc, Fail> {
    let it = match item(doc, id) {
        Some(it) if it.is_surface() => it,
        _ => return Err(Fail::new("nurbs.err.no_item")),
    };
    let sf = it.surface().ok_or_else(|| Fail::new("nurbs.err.no_item"))?;
    let t = match trim {
        Some(x) if !x.is_null() => nj::clean_trim(x, sf)?,
        _ => None,
    };
    let mut d = doc.clone();
    for i in d.items.iter_mut().filter(|i| i.id == id) {
        i.trim = t.clone();
        i.checked = false;
    }
    Ok(d)
}

/// `setTrim` with a trim already clean.
pub fn set_trim_to(doc: &Doc, id: &str, trim: Option<Trim>) -> Result<Doc, Fail> {
    match item(doc, id) {
        Some(it) if it.is_surface() => {}
        _ => return Err(Fail::new("nurbs.err.no_item")),
    }
    let mut d = doc.clone();
    for i in d.items.iter_mut().filter(|i| i.id == id) {
        i.trim = trim.clone();
        i.checked = false;
    }
    Ok(d)
}

/// `remove(doc, id)`: also drops its links; a face taken out of a solid drops the solid group, out of a sheet leaves the others
/// sewn (and the sheet open).
pub fn remove(doc: &Doc, id: &str) -> Doc {
    let mut out = doc.clone();
    out.items.retain(|i| i.id != id);
    out.links.retain(|l| l.a != id && l.b != id);
    if let Some(sl) = &doc.solids {
        let keep: Vec<SolidRec> = sl.iter().filter(|b| !b.faces.iter().any(|f| f == id)).cloned().collect();
        out.solids = if keep.is_empty() { None } else { Some(keep) };
    }
    if let Some(sh) = &doc.shells {
        let mut list: Vec<ShellRec> = sh
            .iter()
            .map(|b| {
                if b.faces.iter().any(|f| f == id) {
                    ShellRec { faces: b.faces.iter().filter(|f| *f != id).cloned().collect(), closed: false, ..b.clone() }
                } else {
                    b.clone()
                }
            })
            .filter(|b| b.faces.len() >= 2)
            .collect();
        list = list
            .into_iter()
            .map(|b| {
                if !b.open.iter().any(|r| r.0 == id || r.1 == id) {
                    return b;
                }
                let left: Vec<sol::OpenPair> = b.open.iter().filter(|r| r.0 != id && r.1 != id).cloned().collect();
                ShellRec { open: left, ..b }
            })
            .collect();
        out.shells = if list.is_empty() { None } else { Some(list) };
    }
    out
}

/// `setFill(doc, ids)`: mark surfaces as one linked set (the faces of one Fill hole), named by the first of them.
pub fn set_fill(doc: &Doc, ids: &[String]) -> Doc {
    let mut d = doc.clone();
    for i in d.items.iter_mut() {
        if ids.contains(&i.id) {
            i.fill = ids.first().cloned();
            i.checked = false;
        }
    }
    d
}

/// `fillSet(doc, id)`: the ids of the set a surface belongs to (itself alone when it is in none).
pub fn fill_set(doc: &Doc, id: &str) -> Vec<String> {
    match item(doc, id) {
        Some(it) => match &it.fill {
            Some(f) => doc.items.iter().filter(|i| i.fill.as_deref() == Some(f.as_str())).map(|i| i.id.clone()).collect(),
            None => vec![id.to_string()],
        },
        None => Vec::new(),
    }
}

/// `link(doc, a, edgeA, b, edgeB, want)`: ask for a continuity between two surface edges.
pub fn link(doc: &Doc, a: &str, edge_a: &str, b: &str, edge_b: &str, want: &str) -> Result<Doc, Fail> {
    if !WANTS.contains(&want) {
        return Err(Fail::new("nurbs.err.continuity"));
    }
    match (item(doc, a), item(doc, b)) {
        (Some(ia), Some(ib)) if ia.is_surface() && ib.is_surface() && a != b => {}
        _ => return Err(Fail::new("nurbs.err.no_item")),
    }
    if !EDGES.contains(&edge_a) || !EDGES.contains(&edge_b) {
        return Err(Fail::new("nurbs.err.edge"));
    }
    let same = |l: &Link| {
        (l.a == a && l.edge_a == edge_a && l.b == b && l.edge_b == edge_b)
            || (l.a == b && l.edge_a == edge_b && l.b == a && l.edge_b == edge_a)
    };
    let mut d = doc.clone();
    d.links.retain(|l| !same(l));
    d.links.push(Link { a: a.into(), edge_a: edge_a.into(), b: b.into(), edge_b: edge_b.into(), want: want.into() });
    Ok(d)
}

/// `continuity(doc, { tol, samples })`: every link measured (want as set) plus every other shared edge found (want G0), as
/// Problems keyed by item id.
pub fn continuity(doc: &Doc, tol: &Tol, samples: usize) -> Result<(PatchReport, Vec<Value>), Fail> {
    let list = surfaces(doc);
    let idx: HashMap<&str, usize> = list.iter().enumerate().map(|(i, it)| (it.id.as_str(), i)).collect();
    let geo: Vec<Surface> = list.iter().filter_map(|it| it.surface().cloned()).collect();
    let mut edges: Vec<EdgeSpec> = Vec::new();
    for l in &doc.links {
        if let (Some(a), Some(b)) = (idx.get(l.a.as_str()), idx.get(l.b.as_str())) {
            edges.push(EdgeSpec {
                pair: EdgePair { a: *a, edge_a: l.edge_a.clone(), b: *b, edge_b: l.edge_b.clone() },
                want: Some(l.want.clone()),
            });
        }
    }
    let key = |e: &EdgePair| {
        let mut k = [format!("{}{}", e.a, e.edge_a), format!("{}{}", e.b, e.edge_b)];
        k.sort_by(|x, y| x.encode_utf16().cmp(y.encode_utf16()));
        k.join("|")
    };
    let mut have: HashSet<String> = edges.iter().map(|e| key(&e.pair)).collect();
    for e in g::shared_edges(&geo, js::max(tol.g0 * 10.0, 1e-6)) {
        let k = key(&e);
        if !have.contains(&k) {
            have.insert(k);
            edges.push(EdgeSpec { pair: e, want: Some("G0".into()) });
        }
    }
    let report = g::patch_report(&geo, tol, samples, None, Some(edges)).map_err(Fail::new)?;
    let ids: Vec<String> = list.iter().map(|it| it.id.clone()).collect();
    let problems = g::problems(&report, Some(&ids), None);
    Ok((report, problems))
}

/// The brep items of a solid's faces.
pub fn brep_items(doc: &Doc, faces: &[String]) -> Vec<br::Item> {
    faces
        .iter()
        .filter_map(|f| item(doc, f))
        .filter_map(|i| i.surface().map(|s| br::Item { surface: s.clone(), trim: i.trim.clone() }))
        .collect()
}
