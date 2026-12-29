//! acis-cad.js (0.17.0): CadCraft and the 3D solids other programs put in a drawing (3DSOLID, REGION, BODY: ACIS data), the
//! surfaces and the polygon / polyface meshes kept with them. A kept item is a JSON object `{ type, layer, color, acis }`
//! (`planOnly` for a surface) or `{ type: 'POLYLINE_MESH' | 'POLYLINE_PFACE', layer, color, mesh }`.
//!
//! [`kept_from_dwg`] / [`kept_from_dxf`] read them out of the importers' data, [`clean_solids`] checks a file's list,
//! [`placed_solids`] gives the solids to show (a block's once for every reference to it), [`solid_meshes`] reads them with an
//! ACIS reader the caller owns ([`AcisReader`]) and [`items_for_dwg`] / [`solids_for_dwg`] / [`solids_saved`] write them back.
//! A DXF's pairs are `(group code, text)`. The Doc of this tree has no `solids` list: the functions take the list, the blocks
//! and the model space's objects. The meshes' cache on the document (`doc._solidMeshes`) is not kept: every call reads again.

// Index and size arithmetic here follows the JavaScript's loops over file data, bounded by the MAX_* limits above.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing, clippy::cast_possible_truncation, clippy::cast_sign_loss)]

use cc_cad::doc::Layer;
use cc_cad::js;
use cc_cad_geom::acis_plan::{MESH_TYPES, SURFACE_TYPES};
use cc_cad_geom::blockplace::{By, walk_refs};
use cc_m3d::acis_dxf::{acis_from_dxf, acis_from_dxf_data_storage, bytes_to_b64};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

pub const SOLID_TYPES: [&str; 3] = ["3DSOLID", "REGION", "BODY"];
const MAX_MESH: usize = 3_000_000;
const MAX_SOLIDS: usize = 20_000;
const MAX_DATA: usize = 96 * 1024 * 1024;
/// Copies of block solids placed by references, their faces and their triangles.
pub const MAX_PLACED_SOLIDS: usize = 100_000;
pub const MAX_PLACED_FACES: f64 = 200_000.0;
pub const MAX_PLACED_TRIANGLES: f64 = 5_000_000.0;

fn is_plan_type(t: &str) -> bool {
    SOLID_TYPES.contains(&t) || SURFACE_TYPES.contains(&t) || MESH_TYPES.contains(&t)
}

/// `okColor(c)`: none, a whole number 0 to 256, or `#rrggbb`.
pub fn ok_color(c: Option<&Value>) -> bool {
    match c {
        None | Some(Value::Null) => true,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x.fract() == 0.0 && (0.0..=256.0).contains(&x)),
        Some(Value::String(s)) => s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit()),
        Some(_) => false,
    }
}
fn fin(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).filter(|x| x.is_finite()).unwrap_or(0.0)
}
/// `x | 0` for a value.
fn or0(v: Option<&Value>) -> i64 {
    js::int32(js::to_number_opt(v)) as i64
}
fn color_or_null(c: Option<&Value>) -> Value {
    if ok_color(c) { c.cloned().unwrap_or(Value::Null) } else { Value::Null }
}
fn num_json(x: f64) -> Value {
    if x.fract() == 0.0 && x.abs() < 1e15 { json!(x as i64) } else { json!(x) }
}

/// A cc-dwg POLYLINE_MESH / POLYLINE_PFACE entity → the mesh we keep (vertices flat), or None.
pub fn mesh_from_dwg(e: &Value) -> Option<Value> {
    let v = e.get("vertices")?.as_array()?;
    if v.len() < 3 || v.len() * 3 > MAX_MESH {
        return None;
    }
    let mut vertices: Vec<Value> = Vec::with_capacity(v.len() * 3);
    for p in v {
        for k in ["x", "y", "z"] {
            vertices.push(num_json(fin(p.get(k))));
        }
    }
    if e.get("type").and_then(Value::as_str) == Some("POLYLINE_PFACE") {
        let mut faces: Vec<Value> = Vec::new();
        if let Some(fs) = e.get("faces").and_then(Value::as_array) {
            for f in fs {
                let idx = match f.get("indices").filter(|x| js::truthy(Some(x))) {
                    Some(i) => i.as_array(),
                    None => f.as_array(),
                };
                if let Some(a) = idx {
                    faces.push(Value::Array(a.iter().take(4).map(|x| json!(js::int32(js::to_number(x)))).collect()));
                }
            }
        }
        return if faces.is_empty() { None } else { Some(json!({"vertices": vertices, "faces": faces})) };
    }
    let (m, n) = (or0(e.get("m")), or0(e.get("n")));
    if m > 0 && n > 0 && (m * n) as usize == v.len() {
        Some(json!({"vertices": vertices, "m": m, "n": n, "flags": or0(e.get("flags")), "curveType": or0(e.get("curveType")),
            "mDensity": or0(e.get("mDensity")), "nDensity": or0(e.get("nDensity"))}))
    } else {
        None
    }
}

/// `keptFromDwg(entities, colorOf, used)`: cc-dwg's entities of one space → the solids, surfaces and meshes to keep (those
/// without data are left out). `used` gets the index of each entity kept, so the importer does not draw or count it again.
pub fn kept_from_dwg(entities: &[Value], color_of: &dyn Fn(&Value) -> Value, mut used: Option<&mut Vec<usize>>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for (i, e) in entities.iter().enumerate() {
        if out.len() >= MAX_SOLIDS {
            break;
        }
        let Some(t) = e.get("type").and_then(Value::as_str).filter(|t| is_plan_type(t)) else { continue };
        let c = color_of(e);
        let layer = match e.get("layer") {
            Some(v) if js::truthy(Some(v)) => js::to_js_string(v),
            _ => "0".to_string(),
        };
        let mut base = Map::new();
        base.insert("type".into(), json!(t));
        base.insert("layer".into(), json!(layer));
        base.insert("color".into(), color_or_null(Some(&c)));
        if MESH_TYPES.contains(&t) {
            if let Some(mesh) = mesh_from_dwg(e) {
                base.insert("mesh".into(), mesh);
                out.push(Value::Object(base));
                if let Some(u) = used.as_mut() {
                    u.push(i);
                }
            }
            continue;
        }
        let Some(acis) = e.get("acis").filter(|a| a.get("data").is_some_and(|d| js::truthy(Some(d)))) else { continue };
        if SURFACE_TYPES.contains(&t) {
            base.insert("planOnly".into(), json!(true));
        }
        let format = if acis.get("format").and_then(Value::as_str) == Some("sab") { "sab" } else { "sat" };
        let mut a = Map::new();
        a.insert("format".into(), json!(format));
        if let Some(v) = acis.get("version") {
            a.insert("version".into(), v.clone());
        }
        a.insert("data".into(), json!(acis.get("data").map(js::to_js_string).unwrap_or_default()));
        base.insert("acis".into(), Value::Object(a));
        out.push(Value::Object(base));
        if let Some(u) = used.as_mut() {
            u.push(i);
        }
    }
    out
}

/// `parseInt(s, 10) | 0`
fn parse_int(s: &str) -> i64 {
    let t = js::trim_start(s);
    let (neg, rest) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return 0;
    }
    let v = js::str_to_number(&digits);
    js::int32(if neg { -v } else { v }) as i64
}
/// `parseFloat(s)`, finite or 0 (the `num` of meshFromDxf).
fn parse_float0(s: &str) -> f64 {
    let t = js::trim_start(s);
    let b = t.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let ds = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let mut digits = i - ds;
    if i < b.len() && b[i] == b'.' {
        let mut j = i + 1;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        digits += j - i - 1;
        if digits > 0 {
            i = j;
        }
    }
    if digits == 0 {
        return 0.0;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let es = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > es {
            i = j;
        }
    }
    let x = t[..i].parse::<f64>().unwrap_or(f64::NAN);
    if x.is_finite() { x } else { 0.0 }
}

type Groups = Vec<(i64, String)>;
fn val(g: &[(i64, String)], code: i64) -> Option<String> {
    g.iter().find(|(c, _)| *c == code).map(|(_, v)| js::trim(v).to_string())
}
fn nums(g: &[(i64, String)], code: i64) -> f64 {
    g.iter().find(|(c, _)| *c == code).map(|(_, v)| parse_float0(v)).unwrap_or(0.0)
}

struct Ent {
    typ: String,
    g: Groups,
    verts: Vec<Groups>,
    block: Option<usize>,
}

/// A DXF polyline mesh (flags 16 / 64) and its VERTEX records → the mesh we keep, or None.
fn mesh_from_dxf(e: &Ent, fl: i64) -> Option<Value> {
    let mut vertices: Vec<f64> = Vec::new();
    let mut faces: Vec<Value> = Vec::new();
    for v in &e.verts {
        let vf = val(v, 70).map(|s| parse_int(&s)).unwrap_or(0);
        if fl & 64 != 0 {
            if vf & 192 == 192 {
                vertices.extend([nums(v, 10), nums(v, 20), nums(v, 30)]);
            } else if vf & 128 != 0 {
                faces.push(Value::Array([71, 72, 73, 74].iter().map(|c| json!(val(v, *c).map(|s| parse_int(&s)).unwrap_or(0))).collect()));
            }
        } else if vf & 64 != 0 {
            vertices.extend([nums(v, 10), nums(v, 20), nums(v, 30)]);
        }
    }
    if vertices.len() < 9 || vertices.len() > MAX_MESH {
        return None;
    }
    let vj: Vec<Value> = vertices.iter().map(|x| num_json(*x)).collect();
    if fl & 64 != 0 {
        return if faces.is_empty() { None } else { Some(json!({"vertices": vj, "faces": faces})) };
    }
    let g = |c: i64| val(&e.g, c).map(|s| parse_int(&s)).unwrap_or(0);
    let (m, n) = (g(71), g(72));
    if m > 0 && n > 0 && (m * n) as f64 == vertices.len() as f64 / 3.0 {
        Some(json!({"vertices": vj, "m": m, "n": n, "flags": fl, "curveType": g(75), "mDensity": g(73), "nDensity": g(74)}))
    } else {
        None
    }
}

fn is_sab(b: &[u8]) -> bool {
    let h: String = b.iter().take(15).map(|c| *c as char).collect();
    h == "ACIS BinaryFile" || h == "ASM BinaryFile4"
}
fn latin1(b: &[u8]) -> String {
    b.iter().map(|c| *c as char).collect()
}
fn model_or_paper_space(n: &str) -> bool {
    let l = n.to_ascii_lowercase();
    l.starts_with("*model_space") || l.starts_with("*paper_space")
}

/// What `keptFromDxf` gives: the model space's items, those in blocks by block name (in the order the blocks were first met),
/// and how many sit in blocks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DxfKept {
    pub kept: Vec<Value>,
    pub blocks: Vec<(String, Vec<Value>)>,
    pub in_blocks: usize,
}

/// `keptFromDxf(pairs)`: a DXF's solids, surfaces and meshes: the ENTITIES section's top-level ones (not paper space), those
/// inside BLOCKS, with solid data from their own group 1/3 lines (DXF 2010 and before) or the ACDSDATA section (2013+, by
/// handle); a POLYLINE with flag 16 (M×N mesh) or 64 (polyface) from its VERTEX records.
pub fn kept_from_dxf(pairs: &[(i64, String)]) -> DxfKept {
    #[derive(Clone, Copy, PartialEq)]
    enum Cur {
        None,
        Blk,
        Ent(usize),
        Vert(usize, usize),
    }
    let mut out = DxfKept::default();
    let mut sec = String::new();
    let mut cur = Cur::None;
    let mut ds: Vec<(i64, String)> = Vec::new();
    let mut blk: Option<usize> = None;
    let mut blk_names: Vec<Option<String>> = Vec::new();
    let mut pl: Option<usize> = None;
    let mut ents: Vec<Ent> = Vec::new();
    let mut i = 0;
    while i < pairs.len() {
        let (c, v0) = (&pairs[i].0, &pairs[i].1);
        let c = *c;
        let v = js::trim(v0);
        if c == 0 && v == "SECTION" {
            sec = pairs.get(i + 1).map(|p| js::trim(&p.1).to_string()).unwrap_or_default();
            i += 2;
            cur = Cur::None;
            pl = None;
            continue;
        }
        if c == 0 && v == "ENDSEC" {
            sec.clear();
            cur = Cur::None;
            pl = None;
            i += 1;
            continue;
        }
        if sec == "ACDSDATA" {
            ds.push(pairs[i].clone());
            i += 1;
            continue;
        }
        if sec != "ENTITIES" && sec != "BLOCKS" {
            i += 1;
            continue;
        }
        if c == 0 {
            cur = Cur::None;
            if sec == "BLOCKS" && v == "BLOCK" {
                blk_names.push(None);
                blk = Some(blk_names.len() - 1);
                cur = Cur::Blk;
            } else if sec == "BLOCKS" && v == "ENDBLK" {
                blk = None;
                pl = None;
            } else if v == "VERTEX" && pl.is_some() {
                if let Some(p) = pl {
                    ents[p].verts.push(Vec::new());
                    cur = Cur::Vert(p, ents[p].verts.len() - 1);
                }
            } else if v == "SEQEND" {
                pl = None;
            } else {
                pl = None;
                let blockref = if sec == "BLOCKS" { blk } else { None };
                if is_plan_type(v) && !MESH_TYPES.contains(&v) {
                    ents.push(Ent { typ: v.to_string(), g: Vec::new(), verts: Vec::new(), block: blockref });
                    cur = Cur::Ent(ents.len() - 1);
                } else if v == "POLYLINE" {
                    ents.push(Ent { typ: "POLYLINE".into(), g: Vec::new(), verts: Vec::new(), block: blockref });
                    pl = Some(ents.len() - 1);
                    cur = Cur::Ent(ents.len() - 1);
                }
            }
            i += 1;
            continue;
        }
        if let (Cur::Blk, Some(b)) = (cur, blk)
            && blk_names[b].is_none()
            && c == 2
        {
            blk_names[b] = Some(js::trim(v0).to_string());
            i += 1;
            continue;
        }
        match cur {
            Cur::Ent(e) => ents[e].g.push(pairs[i].clone()),
            Cur::Vert(e, k) => ents[e].verts[k].push(pairs[i].clone()),
            _ => {}
        }
        i += 1;
    }
    let mut store: Option<Vec<(String, Vec<u8>)>> = None;
    let mut count = 0usize;
    let has_model = pairs.iter().any(|(c, v)| *c == 2 && js::trim(v).to_uppercase() == "CADCRAFT_3D");
    for e in &ents {
        if has_model && e.block.is_none() && e.typ == "3DSOLID" && e.g.iter().any(|(c, v)| *c == 1000 && js::trim(v) == "CC3DSOLID") {
            continue;
        }
        if count >= MAX_SOLIDS {
            break;
        }
        if val(&e.g, 67).as_deref() == Some("1") {
            continue;
        }
        let mut block_name: Option<String> = None;
        if let Some(b) = e.block {
            let bn = blk_names[b].clone().unwrap_or_default();
            if bn.is_empty() || model_or_paper_space(&bn) {
                continue;
            }
            block_name = Some(bn);
        }
        let aci = val(&e.g, 62);
        let tc = val(&e.g, 420);
        let tcn = tc.as_ref().map(|t| js::str_to_number(t));
        let color0: Value = match (&tc, tcn) {
            (Some(_), Some(n)) if n.is_finite() => json!(format!("#{:06x}", (js::int32(n) as i64) & 0xff_ffff)),
            _ => match &aci {
                None => Value::Null,
                Some(a) => {
                    let n = js::str_to_number(a);
                    if n == 256.0 { Value::Null } else { json!(js::int32(n.abs())) }
                }
            },
        };
        let color = if ok_color(Some(&color0)) { color0 } else { Value::Null };
        let layer = match val(&e.g, 8) {
            Some(l) if !l.is_empty() => l,
            _ => "0".to_string(),
        };
        let push = |item: Value, out: &mut DxfKept| match &block_name {
            None => out.kept.push(item),
            Some(bn) => {
                match out.blocks.iter_mut().find(|(n, _)| n == bn) {
                    Some((_, l)) => l.push(item),
                    None => out.blocks.push((bn.clone(), vec![item])),
                }
                out.in_blocks += 1;
            }
        };
        if e.typ == "POLYLINE" {
            let fl = val(&e.g, 70).map(|s| parse_int(&s)).unwrap_or(0);
            if fl & (16 | 64) == 0 {
                continue;
            }
            let Some(mesh) = mesh_from_dxf(e, fl) else { continue };
            push(
                json!({"type": if fl & 64 != 0 { "POLYLINE_PFACE" } else { "POLYLINE_MESH" }, "layer": layer, "color": color, "mesh": mesh}),
                &mut out,
            );
            count += 1;
            continue;
        }
        let mut acis: Option<Value> = acis_from_dxf(&e.g).map(|s| json!({"format": s.format, "data": s.data}));
        if acis.is_none() {
            let raw = val(&e.g, 5).unwrap_or_default().to_uppercase();
            let h = {
                let t = raw.trim_start_matches('0');
                if t.is_empty() && !raw.is_empty() { &raw[raw.len() - 1..] } else { t }
            };
            let s = store.get_or_insert_with(|| acis_from_dxf_data_storage(&ds));
            if !h.is_empty()
                && let Some((_, b)) = s.iter().rev().find(|(k, _)| k == h)
            {
                acis = Some(if is_sab(b) {
                    json!({"format": "sab", "data": bytes_to_b64(b)})
                } else {
                    json!({"format": "sat", "data": latin1(b)})
                });
            }
        }
        let Some(acis) = acis else { continue };
        let mut item = Map::new();
        item.insert("type".into(), json!(e.typ));
        item.insert("layer".into(), json!(layer));
        item.insert("color".into(), color);
        if SURFACE_TYPES.contains(&e.typ.as_str()) {
            item.insert("planOnly".into(), json!(true));
        }
        item.insert("acis".into(), acis);
        push(Value::Object(item), &mut out);
        count += 1;
    }
    out
}

/// A mesh from a file (untrusted) → the checked mesh, or None.
fn clean_mesh(typ: &str, m: Option<&Value>) -> Option<Value> {
    let m = m?;
    let verts = m.get("vertices")?.as_array()?;
    if verts.len() < 9 || verts.len() > MAX_MESH || verts.len() % 3 != 0 || !verts.iter().all(|x| x.as_f64().is_some_and(f64::is_finite)) {
        return None;
    }
    if typ == "POLYLINE_PFACE" {
        let fs = m.get("faces")?.as_array()?;
        if fs.is_empty() || fs.len() > MAX_MESH {
            return None;
        }
        let faces: Vec<Value> = fs
            .iter()
            .filter(|f| f.as_array().is_some_and(|a| a.len() <= 4 && a.iter().all(|x| x.as_f64().is_some_and(|n| n.fract() == 0.0))))
            .cloned()
            .collect();
        return if faces.is_empty() { None } else { Some(json!({"vertices": verts, "faces": faces})) };
    }
    let (mm, nn) = (or0(m.get("m")), or0(m.get("n")));
    if !(mm > 0 && nn > 0) || (mm * nn) as f64 != verts.len() as f64 / 3.0 {
        return None;
    }
    Some(json!({"vertices": verts, "m": mm, "n": nn, "flags": or0(m.get("flags")), "curveType": or0(m.get("curveType")),
        "mDensity": or0(m.get("mDensity")), "nDensity": or0(m.get("nDensity"))}))
}

/// `cleanSolids(list)`: a file's kept solids, surfaces and meshes, checked (types, layer names, colours, data sizes).
pub fn clean_solids(list: &Value) -> Vec<Value> {
    let Some(arr) = list.as_array() else { return Vec::new() };
    let mut out: Vec<Value> = Vec::new();
    let mut total = 0usize;
    for s in arr {
        if out.len() >= MAX_SOLIDS {
            break;
        }
        let Some(t) = s.get("type").and_then(Value::as_str).filter(|t| is_plan_type(t)) else { continue };
        let layer = match s.get("layer") {
            None | Some(Value::Null) => "0".to_string(),
            Some(v) => js::slice16(&js::to_js_string(v), 255),
        };
        let mut base = Map::new();
        base.insert("type".into(), json!(t));
        base.insert("layer".into(), json!(layer));
        base.insert("color".into(), color_or_null(s.get("color")));
        if MESH_TYPES.contains(&t) {
            if let Some(mesh) = clean_mesh(t, s.get("mesh")) {
                base.insert("mesh".into(), mesh);
                out.push(Value::Object(base));
            }
            continue;
        }
        let Some(data) = s.get("acis").and_then(|a| a.get("data")).and_then(Value::as_str).filter(|d| !d.is_empty()) else { continue };
        let len = data.encode_utf16().count();
        total += len;
        if len > MAX_DATA || total > 4 * MAX_DATA {
            continue;
        }
        if SURFACE_TYPES.contains(&t) {
            base.insert("planOnly".into(), json!(true));
        }
        let a = s.get("acis").unwrap_or(&Value::Null);
        let mut am = Map::new();
        am.insert("format".into(), json!(if a.get("format").and_then(Value::as_str) == Some("sab") { "sab" } else { "sat" }));
        if let Some(v) = a.get("version").and_then(Value::as_f64).filter(|v| v.is_finite()) {
            am.insert("version".into(), a["version"].clone());
            let _ = v;
        }
        am.insert("data".into(), json!(data));
        base.insert("acis".into(), Value::Object(am));
        out.push(Value::Object(base));
    }
    out
}

/// `is3d(s)`: an ACIS solid or surface that is not plan-only.
pub fn is_3d(s: &Value) -> bool {
    s.get("acis").is_some_and(|a| js::truthy(Some(a))) && !js::truthy(s.get("planOnly"))
}
/// `holds3d(b)`: a block that keeps some solid to show.
pub fn holds_3d(b: &Value) -> bool {
    b.get("solids").and_then(Value::as_array).is_some_and(|l| l.iter().any(is_3d))
}

/// Where a reference puts a block's solid: the 2D affine, the height and the Z scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct At {
    pub m: [f64; 6],
    pub z: f64,
    pub zs: f64,
}

/// A solid to show.
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedSolid {
    /// the kept item
    pub s: Value,
    /// None: model space
    pub at: Option<At>,
    pub layer: String,
    pub layers: Vec<String>,
    pub color: Value,
    pub color_layer: String,
}

/// `placedSolids(src)`: the solids to show: model space's, and a block's once for every model-space reference to it, nested
/// ones included; layer 0 takes the reference's layer and ByBlock the reference's colour, as on the plan. `skip` leaves out
/// the model-space references of hidden objects.
pub fn placed_solids(solids: &[Value], blocks: &[Value], entities: &[Value], skip: Option<&dyn Fn(&Value) -> bool>) -> Vec<PlacedSolid> {
    let mut out: Vec<PlacedSolid> = Vec::new();
    for s in solids {
        if is_3d(s) {
            let layer = s.get("layer").map(js::to_js_string).unwrap_or_else(|| "undefined".into());
            out.push(PlacedSolid {
                s: s.clone(),
                at: None,
                layer: layer.clone(),
                layers: vec![layer.clone()],
                color: s.get("color").cloned().unwrap_or(Value::Null),
                color_layer: layer,
            });
        }
    }
    if !blocks.iter().any(holds_3d) {
        return out;
    }
    let by_name: HashMap<&str, &Value> = blocks.iter().filter_map(|b| b.get("name").and_then(Value::as_str).map(|n| (n, b))).collect();
    let block_of = |n: &str| by_name.get(n).copied();
    let own = out.len();
    let has: &dyn Fn(&Value) -> bool = &holds_3d;
    let mut visit = |r: &cc_cad_geom::blockplace::Placed<'_>| -> bool {
        if let Some(list) = r.block.get("solids").and_then(Value::as_array) {
            for s in list {
                if !is_3d(s) || out.len() - own >= MAX_PLACED_SOLIDS {
                    continue;
                }
                let sl = s.get("layer").map(js::to_js_string).unwrap_or_else(|| "undefined".into());
                let layer = if sl == "0" { r.layer.clone() } else { sl };
                let layers = if r.layers.contains(&layer) {
                    r.layers.clone()
                } else {
                    let mut v = r.layers.clone();
                    v.push(layer.clone());
                    v
                };
                let by = if s.get("color").and_then(Value::as_f64) == Some(0.0) { r.by.clone() } else { None };
                let color = match &by {
                    Some(By::Color(c)) => c.clone(),
                    Some(By::Layer(_)) => Value::Null,
                    None => s.get("color").cloned().unwrap_or(Value::Null),
                };
                let color_layer = match &by {
                    Some(By::Layer(l)) => l.clone(),
                    _ => layer.clone(),
                };
                out.push(PlacedSolid { s: s.clone(), at: Some(At { m: r.m, z: r.z, zs: r.zs }), layer, layers, color, color_layer });
            }
        }
        out.len() - own < MAX_PLACED_SOLIDS
    };
    walk_refs(entities, &block_of, Some(has), skip, &mut visit);
    out
}

/// `solidShown(doc, item)`: false while a layer it is on, or a reference's layer, is off or frozen.
pub fn solid_shown(layers: &dyn Fn(&str) -> Option<Layer>, x: &PlacedSolid) -> bool {
    let names: Vec<&String> = if x.layers.is_empty() { vec![&x.layer] } else { x.layers.iter().collect() };
    names.iter().all(|n| layers(n).is_none_or(|l| l.on && !l.frozen))
}

/// A tessellated body as an ACIS reader gives it (the parts `placeBody` reads).
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub positions: Vec<f64>,
    pub triangles: Vec<u32>,
    /// the body's faces: objects with `loops` (lists of points) or anything else, kept as they are
    pub faces: Vec<Value>,
    pub volume: Option<f64>,
    pub area: f64,
    pub bbox: [f64; 6],
}

fn move_pts(v: &Value, m: &[f64; 6], z: f64, zs: f64) -> Value {
    match v {
        Value::Array(a) if a.first().is_some_and(Value::is_number) => {
            let g = |i: usize| a.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
            let (x, y, zz) = (g(0), g(1), g(2));
            let num = |n: f64| serde_json::Number::from_f64(n).map(Value::Number).unwrap_or(Value::Null);
            Value::Array(vec![num(m[0] * x + m[2] * y + m[4]), num(m[1] * x + m[3] * y + m[5]), num(z + zs * zz)])
        }
        Value::Array(a) => Value::Array(a.iter().map(|x| move_pts(x, m, z, zs)).collect()),
        other => other.clone(),
    }
}

/// `placeBody(body, at)`: a body of a block's solid where a reference puts it: new points, the same faces; a mirrored copy
/// keeps its outside out.
pub fn place_body(body: &Body, at: &At) -> Body {
    let [a, b, c, d, e, f] = at.m;
    let (z, zs) = (at.z, at.zs);
    let p = &body.positions;
    let mut pos = vec![0.0; p.len()];
    let mut bx = [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    let mut i = 0;
    while i + 2 < p.len() {
        pos[i] = a * p[i] + c * p[i + 1] + e;
        pos[i + 1] = b * p[i] + d * p[i + 1] + f;
        pos[i + 2] = z + zs * p[i + 2];
        for k in 0..3 {
            bx[k] = js::min(bx[k], pos[i + k]);
            bx[k + 3] = js::max(bx[k + 3], pos[i + k]);
        }
        i += 3;
    }
    let det = (a * d - b * c) * zs;
    let mut tri = body.triangles.clone();
    if det < 0.0 {
        let mut i = 0;
        while i + 2 < tri.len() {
            tri.swap(i + 1, i + 2);
            i += 3;
        }
    }
    let mut area = 0.0;
    let mut i = 0;
    while i + 2 < tri.len() {
        let (p0, q, r) = (3 * tri[i] as usize, 3 * tri[i + 1] as usize, 3 * tri[i + 2] as usize);
        let g = |k: usize| pos.get(k).copied().unwrap_or(f64::NAN);
        let (ux, uy, uz) = (g(q) - g(p0), g(q + 1) - g(p0 + 1), g(q + 2) - g(p0 + 2));
        let (vx, vy, vz) = (g(r) - g(p0), g(r + 1) - g(p0 + 1), g(r + 2) - g(p0 + 2));
        area += js::hypot(js::hypot(uy * vz - uz * vy, uz * vx - ux * vz), ux * vy - uy * vx) / 2.0;
        i += 3;
    }
    let faces: Vec<Value> = body
        .faces
        .iter()
        .map(|x| match x.get("loops").filter(|l| js::truthy(Some(l))) {
            Some(Value::Array(ls)) => {
                let mut o = x.clone();
                o["loops"] = Value::Array(ls.iter().map(|l| move_pts(l, &at.m, z, zs)).collect());
                o
            }
            _ => x.clone(),
        })
        .collect();
    Body {
        positions: pos,
        triangles: tri,
        faces,
        volume: body.volume.map(|v| if v.is_finite() { v * det.abs() } else { v }),
        area,
        bbox: bx,
    }
}

/// What an ACIS reader gives for one solid (`cc.readAcis`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub faces: f64,
    pub triangles: f64,
    pub drawn: f64,
    pub bodies: Vec<Body>,
    /// the triangle limit cut the solid (`r.limited`), with the count asked for and used (`r.asked`, `r.used`)
    pub limited: bool,
    pub asked: f64,
    pub used: f64,
    /// what it could not draw, name → count
    pub not_drawn: Vec<(String, f64)>,
}

/// The ACIS reader (`cc-acis`): the caller owns it.
pub trait AcisReader {
    fn read_acis(&self, acis: &Value) -> Reading;
}

/// One body to show.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshItem {
    pub body: Body,
    pub layer: String,
    pub layers: Vec<String>,
    pub color: Value,
    pub color_layer: String,
}

/// What `solidMeshes` gives.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SolidMeshes {
    pub list: Vec<MeshItem>,
    pub solids: usize,
    pub faces: f64,
    pub drawn: f64,
    pub triangles: f64,
    pub left: usize,
    pub limited: Option<(f64, f64)>,
    pub not_drawn: Vec<(String, f64)>,
}

/// `solidMeshes(doc, cc)`: the solids to show as meshes, read with `reader` (a block's solid is read once, then placed).
pub fn solid_meshes(placed: &[PlacedSolid], reader: &dyn AcisReader) -> SolidMeshes {
    let mut out = SolidMeshes::default();
    let (mut p_faces, mut p_tri) = (0.0, 0.0);
    let mut reads: Vec<(String, Reading)> = Vec::new();
    for p in placed {
        let key = js::json_stringify(p.s.get("acis").unwrap_or(&Value::Null));
        let idx = match reads.iter().position(|(k, _)| *k == key) {
            Some(i) => i,
            None => {
                reads.push((key, reader.read_acis(p.s.get("acis").unwrap_or(&Value::Null))));
                reads.len() - 1
            }
        };
        let r = &reads[idx].1;
        if p.at.is_some() {
            if p_faces + r.faces > MAX_PLACED_FACES || p_tri + r.triangles > MAX_PLACED_TRIANGLES {
                out.left += 1;
                continue;
            }
            p_faces += r.faces;
            p_tri += r.triangles;
        }
        out.triangles += r.triangles;
        if r.limited && out.limited.is_none() {
            out.limited = Some((r.asked, r.used));
        }
        for (name, n) in &r.not_drawn {
            match out.not_drawn.iter_mut().find(|(k, _)| k == name) {
                Some(slot) => slot.1 += n,
                None => out.not_drawn.push((name.clone(), *n)),
            }
        }
        out.faces += r.faces;
        out.drawn += r.drawn;
        if !r.bodies.is_empty() {
            out.solids += 1;
        }
        for body in &r.bodies {
            let b = match &p.at {
                Some(at) => place_body(body, at),
                None => body.clone(),
            };
            out.list.push(MeshItem {
                body: b,
                layer: p.layer.clone(),
                layers: p.layers.clone(),
                color: p.color.clone(),
                color_layer: p.color_layer.clone(),
            });
        }
    }
    out
}

/// `itemsForDwg(list, color)`: kept items as cc-dwg model entities, written as they came (surfaces are not written: planOnly).
pub fn items_for_dwg(list: &[Value], color: &dyn Fn(&Value) -> Value) -> Vec<Value> {
    let mut out = Vec::new();
    for s in list {
        if js::truthy(s.get("planOnly")) {
            continue;
        }
        let typ = s.get("type").cloned().unwrap_or(Value::Null);
        let layer = match s.get("layer") {
            Some(v) if js::truthy(Some(v)) => v.clone(),
            _ => json!("0"),
        };
        let col = color(s.get("color").unwrap_or(&Value::Null));
        if let Some(mesh) = s.get("mesh").filter(|m| js::truthy(Some(m))) {
            let vs = mesh.get("vertices").and_then(Value::as_array).cloned().unwrap_or_default();
            let mut v = Vec::new();
            let mut i = 0;
            while i + 2 < vs.len() {
                v.push(json!({"x": vs[i], "y": vs[i + 1], "z": vs[i + 2]}));
                i += 3;
            }
            if typ == json!("POLYLINE_PFACE") {
                out.push(json!({"type": typ, "layer": layer, "color": col, "flags": 64, "vertices": v, "faces": mesh.get("faces").cloned().unwrap_or(Value::Null)}));
            } else {
                let mut o = Map::new();
                o.insert("type".into(), typ);
                o.insert("layer".into(), layer);
                o.insert("color".into(), col);
                for k in ["flags", "curveType", "m", "n", "mDensity", "nDensity"] {
                    if let Some(x) = mesh.get(k) {
                        o.insert(k.into(), x.clone());
                    }
                }
                o.insert("vertices".into(), Value::Array(v));
                out.push(Value::Object(o));
            }
        } else if let Some(a) = s.get("acis").filter(|a| js::truthy(Some(a))) {
            let mut am = Map::new();
            am.insert("format".into(), a.get("format").cloned().unwrap_or(Value::Null));
            if let Some(v) = a.get("version") {
                am.insert("version".into(), v.clone());
            }
            am.insert("data".into(), a.get("data").cloned().unwrap_or(Value::Null));
            out.push(json!({"type": typ, "layer": layer, "color": col, "acis": Value::Object(am)}));
        }
    }
    out
}

/// `solidsForDwg(doc, color)`: the kept model-space items as cc-dwg model entities.
pub fn solids_for_dwg(solids: &[Value], color: &dyn Fn(&Value) -> Value) -> Vec<Value> {
    items_for_dwg(solids, color)
}

/// `solidsSaved(doc)`: how many kept items a DXF cannot hold (ACIS solids and meshes; surfaces were never written).
pub fn solids_saved(solids: &[Value]) -> usize {
    solids.iter().filter(|s| !js::truthy(s.get("planOnly"))).count()
}
