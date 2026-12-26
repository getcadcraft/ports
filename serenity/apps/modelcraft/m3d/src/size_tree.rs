//! size-map.js (MW.80) — the walk over a model that measures what Save writes, part by part: `defNode`, `sizeTree` (and
//! `sizeTreeAsync`, the same walk in slices with a hand-over between them) and `b64Bytes`. Every part is measured by walking
//! its data and counting the characters `prettyJson` would write, in UTF-8 bytes (a mesh's arrays as base64 text). The pure
//! pieces (`jsonBytes`, `layout`, `largest`) are in `size_map.rs`.

use serde_json::{Value, json};

use crate::def::Def;
use crate::file::def_value;
use crate::model::Model;
use crate::size_map::{line_bytes, str_bytes};

/// `b64Bytes(arr)`: the bytes of an array's base64 text, quotes included.
pub fn b64_bytes(byte_length: usize) -> f64 {
    4.0 * (byte_length as f64 / 3.0).ceil() + 2.0
}

/// A node of the size tree with everything `sizeTree` gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct SizeNode {
    pub name: String,
    pub kind: String,
    pub bytes: f64,
    pub key: Option<String>,
    pub part: Option<String>,
    /// `ref`: (type, id)
    pub reference: Option<(String, Option<String>)>,
    pub thing: Option<bool>,
    pub placed: Option<f64>,
    pub mime: Option<Value>,
    pub empty: Option<bool>,
    pub children: Vec<SizeNode>,
}
impl SizeNode {
    fn new(name: &str, kind: &str, bytes: f64) -> SizeNode {
        SizeNode {
            name: name.into(),
            kind: kind.into(),
            bytes,
            key: None,
            part: None,
            reference: None,
            thing: None,
            placed: None,
            mime: None,
            empty: None,
            children: Vec::new(),
        }
    }
    /// The node as the JS object (properties that are undefined left out).
    pub fn to_value(&self) -> Value {
        let mut o = serde_json::Map::new();
        o.insert("name".into(), json!(self.name));
        o.insert("kind".into(), json!(self.kind));
        o.insert("bytes".into(), json!(self.bytes));
        if let Some(k) = &self.part {
            o.insert("part".into(), json!(k));
        }
        if let Some(k) = &self.key {
            o.insert("key".into(), json!(k));
        }
        if let Some((t, id)) = &self.reference {
            o.insert(
                "ref".into(),
                match id {
                    Some(i) => json!({"t": t, "id": i}),
                    None => json!({"t": t}),
                },
            );
        }
        if let Some(t) = self.thing {
            o.insert("thing".into(), json!(t));
        }
        if let Some(p) = self.placed {
            o.insert("placed".into(), json!(p));
        }
        if let Some(m) = &self.mime {
            o.insert("mime".into(), m.clone());
        }
        o.insert("children".into(), Value::Array(self.children.iter().map(SizeNode::to_value).collect()));
        if let Some(e) = self.empty {
            o.insert("empty".into(), json!(e));
        }
        Value::Object(o)
    }
}

fn sum(list: &[SizeNode]) -> f64 {
    list.iter().map(|c| c.bytes).sum()
}
fn folder(name: &str, kind: &str, children: Vec<SizeNode>, key: &str) -> SizeNode {
    let mut n = SizeNode::new(name, kind, sum(&children));
    n.key = Some(key.into());
    n.children = children;
    n
}
fn by_bytes(v: &mut [SizeNode]) {
    v.sort_by(|a, b| b.bytes.total_cmp(&a.bytes));
}

/// `defNode(d, placedCount, name)`: a definition's own parts as the writer writes them (a mesh's arrays as base64).
pub fn def_node(d: &Def, placed_count: f64, name: &str) -> SizeNode {
    let o = def_value(d);
    let kind = if d.mesh.is_some() {
        "mesh"
    } else if d.kind == "component" {
        "component"
    } else if d.kind == "group" {
        "group"
    } else {
        "geometry"
    };
    const BIG: [&str; 6] = ["verts", "edges", "faces", "insts", "splines", "mesh"];
    let mut kids: Vec<SizeNode> = Vec::new();
    let mut rest = 2.0 + 2.0 + 3.0 + 2.0; // indent, `{\n`, `\n<indent>}`, `,\n`
    let mut total = rest;
    if let Some(map) = o.as_object() {
        for (key, v) in map {
            let b = line_bytes(key, v, 3.0);
            total += b;
            if BIG.contains(&key.as_str()) && b > 40.0 {
                let mut n = SizeNode::new(key, kind, b);
                n.part = Some(key.clone());
                n.key = Some(key.clone());
                kids.push(n);
            } else {
                rest += b;
            }
        }
    }
    if rest != 0.0 {
        let mut n = SizeNode::new("details", "other", rest);
        n.part = Some("details".into());
        n.key = Some("details".into());
        kids.push(n);
    }
    by_bytes(&mut kids);
    let mut n = SizeNode::new(name, kind, total);
    n.reference = Some(("def".into(), Some(d.id.clone())));
    n.thing = Some(true);
    n.placed = Some(placed_count);
    n.children = kids;
    n
}

/// `sizeTree(model, extra)`: what Save writes, part by part. `head` = the file object Save builds with `defs: 0` (every
/// part but the definitions; pictures under `images`). `slice`/`hand_over` give `sizeTreeAsync`: `hand_over` is called after
/// every `slice` definitions and answers true to abort (→ None).
pub fn size_tree_sliced(model: &Model, head: &Value, slice: usize, hand_over: &mut dyn FnMut() -> bool) -> Option<SizeNode> {
    let used = model.instance_counts();
    let (mut picture, mut component, mut group, mut mesh, mut top, mut parts, mut other) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut frame = 6.0; // the file's own braces, newlines and the last comma
    if let Some(h) = head.as_object() {
        for (key, v) in h {
            if key == "defs" {
                continue;
            }
            if key == "images" {
                let empty = Vec::new();
                let list = v.as_array().unwrap_or(&empty);
                for im in list {
                    let name = im
                        .get("name")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .or_else(|| im.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()))
                        .unwrap_or("picture");
                    let bytes = 2.0 + 2.0 + 3.0 + 2.0 + im.as_object().map_or(0.0, |o| o.iter().map(|(k, x)| line_bytes(k, x, 3.0)).sum());
                    let mut n = SizeNode::new(name, "image", bytes);
                    n.reference = Some(("image".into(), im.get("id").and_then(Value::as_str).map(str::to_string)));
                    n.thing = Some(true);
                    n.mime = im.get("mime").cloned();
                    picture.push(n);
                }
                frame += 1.0 + str_bytes("images") + 2.0 + if list.is_empty() { 2.0 } else { 3.0 } + 2.0;
                continue;
            }
            let b = line_bytes(key, v, 1.0);
            let known = match key.as_str() {
                "materials" => Some(("Materials", "material")),
                "scenes" => Some(("Scenes", "scene")),
                "anim" => Some(("Animation", "anim")),
                "issues" => Some(("Issues", "anim")),
                _ => None,
            };
            let (name, kind, bucket) = match known {
                Some((n, k)) => (n.to_string(), k, true),
                None => (key.clone(), "other", false),
            };
            let mut n = SizeNode::new(&name, kind, b);
            if bucket {
                n.key = Some(key.clone());
            }
            n.thing = Some(true);
            n.reference = Some(("part".into(), Some(key.clone())));
            if bucket { parts.push(n) } else { other.push(n) }
        }
    }
    frame += 1.0 + str_bytes("defs") + 2.0 + 3.0; // `"defs": [` … `]`
    let mut count = 0usize;
    for d in model.defs.values() {
        let placed = used.get(&d.id).copied().filter(|x| *x != 0.0).unwrap_or(0.0);
        if d.id == "root" {
            let mut dn = def_node(d, 0.0, "Top level");
            dn.key = Some("top".into());
            dn.children = dn
                .children
                .iter()
                .filter(|c| c.part.as_deref() != Some("details"))
                .map(|c| {
                    let mut x = c.clone();
                    x.name = c.part.clone().unwrap_or_default();
                    x.key = c.part.clone();
                    x.kind = "geometry".into();
                    x.thing = Some(true);
                    x.reference = Some(("def".into(), Some(d.id.clone())));
                    x
                })
                .collect();
            if let Some(det) = def_node(d, 0.0, "Top level").children.iter().find(|c| c.part.as_deref() == Some("details")) {
                frame += det.bytes;
            }
            dn.bytes = sum(&dn.children);
            dn.kind = "geometry".into();
            dn.thing = Some(false);
            dn.reference = Some(("def".into(), Some("root".into())));
            top.push(dn);
        } else {
            let name = if d.name.is_empty() { d.id.as_str() } else { d.name.as_str() };
            let dn = def_node(d, placed, name);
            match dn.kind.as_str() {
                "component" => component.push(dn),
                "mesh" => mesh.push(dn),
                _ => group.push(dn),
            }
        }
        count += 1;
        if slice != 0 && count % slice == 0 && hand_over() {
            return None;
        }
    }
    for k in [&mut picture, &mut component, &mut group, &mut mesh, &mut top, &mut parts, &mut other] {
        by_bytes(k);
    }
    let mut tops: Vec<SizeNode> = Vec::new();
    if !picture.is_empty() {
        tops.push(folder("Pictures", "image", picture.clone(), "pictures"));
    }
    if !component.is_empty() {
        tops.push(folder("Components", "component", component.clone(), "components"));
    }
    if !group.is_empty() {
        tops.push(folder("Groups", "group", group.clone(), "groups"));
    }
    if !mesh.is_empty() {
        tops.push(folder("Meshes", "mesh", mesh.clone(), "meshes"));
    }
    for t in &top {
        if t.bytes > 0.0 {
            tops.push(t.clone());
        }
    }
    tops.extend(parts);
    if !other.is_empty() || frame != 0.0 {
        let mut f = SizeNode::new("file frame", "other", frame);
        f.key = Some("frame".into());
        let mut kids = other;
        kids.push(f);
        by_bytes(&mut kids);
        tops.push(folder("Other", "other", kids, "other"));
    }
    by_bytes(&mut tops);
    let mut root = folder("This file", "root", tops, "root");
    root.reference = Some(("root".into(), None));
    root.empty = Some(
        picture.is_empty() && component.is_empty() && group.is_empty() && mesh.is_empty() && !top.first().is_some_and(|t| t.bytes > 0.0),
    );
    Some(root)
}

/// `sizeTree(model, extra)`.
pub fn size_tree(model: &Model, head: &Value) -> SizeNode {
    size_tree_sliced(model, head, 0, &mut || false).unwrap_or_else(|| SizeNode::new("This file", "root", 0.0))
}
