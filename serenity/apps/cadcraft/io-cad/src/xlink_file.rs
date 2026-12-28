//! xlink-file.js (CadCraft 0.17.0): how a linked drawing (an external reference) travels through a file. Its parts are blocks named
//! `<root>|<part>`, which other programs cannot hold; they are written as one block CADCRAFT_XLINK_<n> whose first text is a header
//! "CCXLINK:{json}", and put back when the file is read. Also `ifcFromRecord` (xref.js), the choices of a nested IFC link.
#![allow(clippy::arithmetic_side_effects)]

use cc_cad::entity::{Obj, num};
use cc_cad::js;
use serde_json::Value;

pub const XLINK_PREFIX: &str = "CADCRAFT_XLINK_";
const MAX_TEXT: usize = 2_000_000;

/// `isXlinkBlock(name)`
pub fn is_xlink_block(name: &str) -> bool {
    name.to_uppercase().starts_with(XLINK_PREFIX)
}

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}
/// `s.slice(0, n)` (UTF-16 units; a cut through a surrogate pair is rounded down to the character).
fn slice_units(s: &str, n: usize) -> String {
    let mut out = String::new();
    let mut used = 0;
    for c in s.chars() {
        used += c.len_utf16();
        if used > n {
            break;
        }
        out.push(c);
    }
    out
}

/// `ifcFromRecord(text)` (xref.js): the choices of an IFC link kept as "CCIFC:{json}": `{ level, elevation, cut, below, base? }`.
pub fn ifc_from_record(text: &Value) -> Option<Obj> {
    let t = text.as_str()?;
    if !t.starts_with("CCIFC:") || utf16_len(t) > 2000 {
        return None;
    }
    let o: Value = serde_json::from_str(t.get(6..)?).ok()?;
    let level = o.get("level")?.as_str()?;
    let cut = o.get("cut").and_then(Value::as_f64).filter(|c| c.is_finite())?;
    let mut out = Obj::new();
    out.insert("level".into(), Value::String(slice_units(level, 255)));
    out.insert("elevation".into(), num(o.get("elevation").and_then(Value::as_f64).filter(|x| x.is_finite()).unwrap_or(0.0)));
    out.insert("cut".into(), num(cut));
    out.insert("below".into(), Value::Bool(o.get("below") != Some(&Value::Bool(false))));
    if let Some(b) = o.get("base") {
        let fx = b.get("x").and_then(Value::as_f64).filter(|v| v.is_finite());
        let fy = b.get("y").and_then(Value::as_f64).filter(|v| v.is_finite());
        if let (Some(x), Some(y)) = (fx, fy) {
            let mut base = Obj::new();
            base.insert("x".into(), num(x));
            base.insert("y".into(), num(y));
            out.insert("base".into(), Value::Object(base));
        }
    }
    Some(out)
}

/// `xlinkHeader(root, parts, links)`: the header text. `links`: the nested ones, name → `[path, state]` (or `[path, state, ifcRecord]`).
pub fn xlink_header(root: &str, parts: &[String], links: &Obj) -> String {
    let mut o = Obj::new();
    o.insert("root".into(), Value::String(root.into()));
    o.insert("parts".into(), Value::Array(parts.iter().map(|p| Value::String(p.clone())).collect()));
    if !links.is_empty() {
        o.insert("links".into(), Value::Object(links.clone()));
    }
    format!("CCXLINK:{}", js::json_stringify(&Value::Object(o)))
}

/// One nested link a header names: where it came from, its state, and (nested IFC link) its choices.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkInfo {
    pub path: String,
    pub state: String,
    pub ifc: Option<Obj>,
}

/// What `xlinkFromText` reads: the root, its part names, and the nested links by part name.
#[derive(Clone, Debug, PartialEq)]
pub struct XlinkHead {
    pub root: String,
    pub parts: Vec<String>,
    pub links: Vec<(String, LinkInfo)>,
}

/// `xlinkFromText(text)`: None for anything that is not a header.
pub fn xlink_from_text(text: &Value) -> Option<XlinkHead> {
    let t = text.as_str()?;
    if !t.starts_with("CCXLINK:") || utf16_len(t) > MAX_TEXT {
        return None;
    }
    let o: Value = serde_json::from_str(t.get(8..)?).ok()?;
    let root = o.get("root")?.as_str().filter(|r| !r.is_empty() && utf16_len(r) <= 255)?;
    let parts_in = o.get("parts")?.as_array()?;
    let parts: Vec<String> = parts_in
        .iter()
        .filter_map(Value::as_str)
        .filter(|p| utf16_len(p) <= 255 && p.contains('|'))
        .take(20000)
        .map(String::from)
        .collect();
    let mut links = Vec::new();
    if let Some(l) = o.get("links").and_then(Value::as_object) {
        for (n, v) in l {
            let Some(a) = v.as_array() else { continue };
            let (Some(path), Some(state)) = (a.first().and_then(Value::as_str), a.get(1).and_then(Value::as_str)) else { continue };
            if !parts.contains(n) {
                continue;
            }
            let ifc = a.get(2).and_then(ifc_from_record);
            links.push((n.clone(), LinkInfo { path: slice_units(path, 1024), state: slice_units(state, 16), ifc }));
        }
    }
    Some(XlinkHead { root: root.to_string(), parts, links })
}

/// A block as a reader holds it while it restores links: name, entities (JSON objects), and the external-reference record
/// (`of` = the root it belongs to; `loaded`, `path`, `link`, `ifc`, ...).
#[derive(Clone, Debug, PartialEq)]
pub struct LinkBlock {
    pub name: String,
    pub entities: Vec<Value>,
    pub xref: Option<Obj>,
}

/// `restoreLinks(blocks, heads)`: for each header (`head`, and the index in `blocks` of the CADCRAFT_XLINK block that held it) the
/// root block gets the part's entities back (parts renamed from `<root>$0$<part>` to `<root>|<part>`), the part blocks get their
/// names and links back, and the XLINK blocks are dropped.
pub fn restore_links(blocks: &mut Vec<LinkBlock>, heads: &[(XlinkHead, usize)]) {
    let mut drop: Vec<usize> = Vec::new();
    for (head, blk) in heads {
        if !drop.contains(blk) {
            drop.push(*blk);
        }
        let Some(ri) = blocks.iter().position(|x| x.name == head.root && x.xref.as_ref().is_some_and(|r| !r.contains_key("of"))) else {
            continue;
        };
        if !blocks.get(ri).is_some_and(|r| r.entities.is_empty()) {
            continue;
        }
        let rn: Vec<(String, &String)> = head.parts.iter().map(|p| (p.replace('|', "$0$"), p)).collect();
        let find = |n: &str| rn.iter().rev().find(|(k, _)| k == n).map(|(_, v)| (*v).clone());
        let fix = |e: &Value| -> Value {
            let Some(b) = e.get("block").and_then(Value::as_str).filter(|b| !b.is_empty()) else { return e.clone() };
            match find(b) {
                Some(nb) => {
                    let mut o = e.clone();
                    if let Some(m) = o.as_object_mut() {
                        m.insert("block".into(), Value::String(nb));
                    }
                    o
                }
                None => e.clone(),
            }
        };
        let src: Vec<Value> = blocks.get(*blk).map(|b| b.entities.iter().map(&fix).collect()).unwrap_or_default();
        let root_name = match blocks.get_mut(ri) {
            Some(root) => {
                root.entities = src;
                let mut x = root.xref.clone().unwrap_or_default();
                x.insert("loaded".into(), Value::Bool(true));
                root.xref = Some(x);
                root.name.clone()
            }
            None => continue,
        };
        for x in blocks.iter_mut() {
            let Some(nn) = find(&x.name) else { continue };
            if x.xref.is_some() {
                continue;
            }
            x.name = nn;
            x.entities = x.entities.iter().map(&fix).collect();
            let mut xr = Obj::new();
            xr.insert("of".into(), Value::String(root_name.clone()));
            if let Some((_, l)) = head.links.iter().find(|(n, _)| *n == x.name) {
                xr.insert("path".into(), Value::String(l.path.clone()));
                let mut link = Obj::new();
                link.insert("state".into(), Value::String(l.state.clone()));
                xr.insert("link".into(), Value::Object(link));
                if let Some(i) = &l.ifc {
                    xr.insert("ifc".into(), Value::Object(i.clone()));
                }
            }
            x.xref = Some(xr);
        }
    }
    drop.sort_unstable();
    for i in drop.into_iter().rev() {
        if i < blocks.len() {
            blocks.remove(i);
        }
    }
}
