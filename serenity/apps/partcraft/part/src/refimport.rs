//! refimport.js (0.17.0) — 0.14 MW.248: a mesh file imported "as a reference body" (the import feature's `reference: true`). The
//! body is shown, not modelled: no kernel builds it, so it is never in the part's solid, its volume, mass, parts list or print
//! check. This turns the feature's triangles into the part's own coordinates (millimetres, y up) for the view, for "Include
//! reference bodies this time" and for the drawing views' phantom lines.
//!
//! The JS keeps the made bodies in a `WeakMap` keyed by the feature object (a speed-up only); the Rust makes them each time.

use crate::import_place::{self as ip, Place};
use crate::mesh_import::{UNITS, mesh_of};
use crate::{js, jv};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub const LAYER_KINDS: [&str; 6] = ["cuF", "cuB", "maskF", "maskFcu", "maskB", "maskBcu"];

/// `layerSpan(kind, cu, mask, board)` (kicad-layers.js): where a layer lies, `[bottom, top]` in part Y (mm).
pub fn layer_span(kind: &str, cu: f64, mask: f64, board: f64) -> [f64; 2] {
    match kind {
        "cuF" => [-cu, 0.0],
        "cuB" => [-2.0 * cu - board, -cu - board],
        "maskF" => [-cu, -cu + mask],
        "maskFcu" => [0.0, mask],
        "maskB" => [-cu - board - mask, -cu - board],
        _ => [-2.0 * cu - board - mask, -2.0 * cu - board],
    }
}

fn is_import(f: &Value) -> bool {
    jv::is_str(f.get("type"), "import")
}
/// `isBoardLayer(f)`: a board's copper or mask layer.
pub fn is_board_layer(f: &Value) -> bool {
    is_import(f)
        && jv::truthy(f.get("mesh"))
        && f.get("reference") == Some(&Value::Bool(true))
        && f.get("layer").and_then(Value::as_str).is_some_and(|l| LAYER_KINDS.contains(&l))
}
/// `boardLayers(part)`.
pub fn board_layers(part: &Value) -> Vec<&Value> {
    jv::arr(part.get("features")).iter().filter(|f| is_board_layer(f)).collect()
}
/// `isReferenceImport(f)`.
pub fn is_reference_import(f: &Value) -> bool {
    jv::truthy(Some(f))
        && is_import(f)
        && jv::truthy(f.get("mesh"))
        && f.get("reference") == Some(&Value::Bool(true))
        && !jv::truthy(f.get("suppressed"))
}
/// `usesReferenceImport(part)`.
pub fn uses_reference_import(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| {
        jv::truthy(Some(f))
            && is_import(f)
            && jv::truthy(f.get("mesh"))
            && (f.get("reference") == Some(&Value::Bool(true)) || !carved_solids(f).is_empty())
    })
}
/// `solidId(f, k)`: the id of solid `k` of an import (`f7`, `f7:2`, ...).
pub fn solid_id(f: &Value, k: usize) -> String {
    crate::bodies_rows::solid_id(f, k)
}
/// `carvedSolids(f)`: the solids of an import marked as reference bodies on their own.
pub fn carved_solids(f: &Value) -> Vec<usize> {
    let op = if jv::truthy(f.get("op")) { js::str_of(f.get("op")) } else { "add".to_string() };
    if !jv::truthy(Some(f))
        || !is_import(f)
        || !jv::truthy(f.get("mesh"))
        || f.get("reference") == Some(&Value::Bool(true))
        || !f.get("refSolids").is_some_and(Value::is_array)
        || !f.get("solids").is_some_and(Value::is_array)
        || op != "add"
    {
        return Vec::new();
    }
    let n = jv::arr(f.get("solids")).len();
    let set: BTreeSet<usize> = jv::arr(f.get("refSolids"))
        .iter()
        .filter_map(|k| k.as_f64().filter(|x| x.fract() == 0.0 && *x >= 0.0 && (*x as usize) < n).map(|x| x as usize))
        .collect();
    set.into_iter().collect()
}
/// `carvedIds(part)`: the ids of the solids of a part's imports that are carved out as reference bodies.
pub fn carved_ids(part: &Value) -> BTreeSet<String> {
    jv::arr(part.get("features"))
        .iter()
        .filter(|f| jv::truthy(Some(f)) && !jv::truthy(f.get("suppressed")))
        .flat_map(|f| carved_solids(f).into_iter().map(|k| solid_id(f, k)))
        .collect()
}
/// `importReferenceIds(part)`: the ids of every imported reference body.
pub fn import_reference_ids(part: &Value) -> BTreeSet<String> {
    let mut s = carved_ids(part);
    s.extend(jv::arr(part.get("features")).iter().filter(|f| is_reference_import(f)).map(|f| js::str_of(f.get("id"))));
    s
}

/// One reference body: positions in the part's own coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct RefBody {
    pub id: String,
    pub name: String,
    pub colour: Value,
    pub positions: Vec<f32>,
    pub indices: Vec<u32>,
    pub volume: f64,
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub feature: String,
    pub whole: bool,
    pub layer: Option<String>,
}
impl RefBody {
    pub fn to_json(&self) -> Value {
        let mut o = json!({"id": self.id, "name": self.name, "colour": self.colour, "positions": self.positions.iter().map(|x| f64::from(*x)).collect::<Vec<_>>(), "indices": self.indices,
            "volume": jv::num(self.volume), "bbox": {"min": jv::pt3(self.min), "max": jv::pt3(self.max)}, "feature": self.feature, "whole": self.whole});
        if let Some(l) = &self.layer {
            jv::set(&mut o, "layer", l.clone().into());
            if self.colour.is_null() {
                jv::del(&mut o, "colour"); // the JS keeps `colour: undefined`
            }
        }
        o
    }
}

/// `turned(f, range, id, name, colour)`.
fn turned(f: &Value, range: Option<(usize, usize)>, id: &str, name: &str, colour: Value) -> Result<RefBody, crate::mesh_import::MeshError> {
    let src = mesh_of(f.get("mesh").unwrap_or(&Value::Null))?;
    let units = f.get("units").and_then(Value::as_str).unwrap_or("");
    let s = UNITS.iter().find(|(k, _)| *k == units).map_or(1.0, |(_, v)| *v);
    let zup = f.get("up").and_then(Value::as_str) != Some("y");
    let p = &src.positions;
    let mut pos: Vec<f32> = vec![0.0; p.len()];
    for i in (0..p.len().saturating_sub(2)).step_by(3) {
        let (x, y, z) = (p[i] * s, p[i + 1] * s, p[i + 2] * s);
        pos[i] = x as f32;
        pos[i + 1] = (if zup { z } else { y }) as f32;
        pos[i + 2] = (if zup { -y } else { z }) as f32;
    }
    let place = f.get("place").and_then(Place::from_json);
    ip::move_positions(&mut pos, place.as_ref());
    let mut idx: Vec<u32> = match range {
        Some((a, b)) => src.indices.get(a * 3..(b * 3).min(src.indices.len())).map(<[u32]>::to_vec).unwrap_or_default(),
        None => src.indices.clone(),
    };
    if range.is_some() {
        let mut at: Vec<i64> = vec![-1; p.len() / 3];
        let mut used: Vec<f32> = Vec::new();
        for v in &mut idx {
            let k = *v as usize;
            if at.get(k).copied().unwrap_or(-1) < 0 {
                at[k] = (used.len() / 3) as i64;
                used.extend_from_slice(&[pos[k * 3], pos[k * 3 + 1], pos[k * 3 + 2]]);
            }
            *v = at[k] as u32;
        }
        pos = used;
    }
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for &t in &idx {
        for k in 0..3 {
            let v = f64::from(pos.get(t as usize * 3 + k).copied().unwrap_or(f32::NAN));
            lo[k] = js::min(lo[k], v);
            hi[k] = js::max(hi[k], v);
        }
    }
    let g = |i: usize| f64::from(pos.get(i).copied().unwrap_or(f32::NAN));
    let mut vol = 0.0;
    for t in idx.chunks_exact(3) {
        let (a, b, c) = (t[0] as usize * 3, t[1] as usize * 3, t[2] as usize * 3);
        vol += (g(a) * (g(b + 1) * g(c + 2) - g(b + 2) * g(c + 1)) - g(a + 1) * (g(b) * g(c + 2) - g(b + 2) * g(c))
            + g(a + 2) * (g(b) * g(c + 1) - g(b + 1) * g(c)))
            / 6.0;
    }
    Ok(RefBody {
        id: id.to_string(),
        name: name.to_string(),
        colour,
        positions: pos,
        indices: idx,
        volume: vol.abs(),
        min: lo,
        max: hi,
        feature: js::str_of(f.get("id")),
        whole: range.is_none(),
        layer: None,
    })
}

fn default_name(f: &Value) -> String {
    for k in ["name", "file", "id"] {
        if jv::truthy(f.get(k)) {
            return js::str_of(f.get(k));
        }
    }
    js::str_of(f.get("id"))
}

/// `layered(f)`: a layer's mesh is one unit high: put it where the thicknesses say.
fn layered(f: &Value) -> Result<RefBody, crate::mesh_import::MeshError> {
    let mut b = turned(f, None, &js::str_of(f.get("id")), &default_name(f), Value::Null)?;
    let [y0, y1] = layer_span(&js::str_of(f.get("layer")), jv::n(f, "layerCu"), jv::n(f, "layerMask"), jv::n(f, "layerBoard"));
    for i in (1..b.positions.len()).step_by(3) {
        b.positions[i] = (y0 + f64::from(b.positions[i]) * (y1 - y0)) as f32;
    }
    b.min[1] = y0;
    b.max[1] = y1;
    b.volume *= y1 - y0;
    b.colour = f.get("layerColor").cloned().unwrap_or(Value::Null);
    b.layer = Some(js::str_of(f.get("layer")));
    Ok(b)
}

/// `referenceImports(part)` → every reference body of the part's imports, in feature order.
pub fn reference_imports(part: &Value) -> Vec<RefBody> {
    let mut out = Vec::new();
    for f in jv::arr(part.get("features")) {
        let whole = is_reference_import(f);
        let carved = if !whole && jv::truthy(Some(f)) && !jv::truthy(f.get("suppressed")) { carved_solids(f) } else { Vec::new() };
        if !whole && carved.is_empty() {
            continue;
        }
        let mut bodies: Vec<RefBody> = Vec::new();
        let made: Result<(), crate::mesh_import::MeshError> = (|| {
            if whole && is_board_layer(f) {
                if !jv::truthy(f.get("layerHidden")) {
                    bodies.push(layered(f)?);
                }
            } else if whole {
                bodies.push(turned(f, None, &js::str_of(f.get("id")), &default_name(f), Value::Null)?);
            } else {
                let solids = jv::arr(f.get("solids"));
                let mut at = 0usize;
                let first: Vec<usize> = solids
                    .iter()
                    .map(|s| {
                        let a = at;
                        at += jv::as_num(s.get("tris")).unwrap_or(0.0) as usize;
                        a
                    })
                    .collect();
                for &k in &carved {
                    let s = &solids[k];
                    let n = jv::as_num(s.get("tris")).unwrap_or(0.0) as usize;
                    let name = if jv::truthy(s.get("name")) { js::str_of(s.get("name")) } else { format!("{} {}", default_name(f), k + 1) };
                    let colour = if jv::truthy(s.get("colour")) { s["colour"].clone() } else { Value::Null };
                    bodies.push(turned(f, Some((first[k], first[k] + n)), &solid_id(f, k), &name, colour)?);
                }
            }
            Ok(())
        })();
        if made.is_err() {
            bodies.clear();
        }
        out.extend(bodies);
    }
    out
}

/// `addReferenceMeshes(mesh, list)`: `mesh` (a regen's mesh as JSON, or None) with the reference bodies' triangles added (no edge
/// lines, no face names).
pub fn add_reference_meshes(mesh: Option<&Value>, list: &[RefBody]) -> Option<Value> {
    if list.is_empty() {
        return mesh.cloned();
    }
    let mut positions: Vec<Value> = Vec::new();
    let mut indices: Vec<Value> = Vec::new();
    let mut put = |p: &[Value], i: &[Value]| {
        let base = (positions.len() / 3) as f64;
        positions.extend_from_slice(p);
        indices.extend(i.iter().map(|x| jv::num(jv::as_num(Some(x)).unwrap_or(f64::NAN) + base)));
    };
    if let Some(m) = mesh {
        let p32: Vec<Value> =
            jv::arr(m.get("positions")).iter().map(|x| jv::num(f64::from(jv::as_num(Some(x)).unwrap_or(f64::NAN) as f32))).collect();
        put(&p32, jv::arr(m.get("indices")));
    }
    for b in list {
        let p: Vec<Value> = b.positions.iter().map(|x| jv::num(f64::from(*x))).collect();
        let i: Vec<Value> = b.indices.iter().map(|x| json!(*x)).collect();
        put(&p, &i);
    }
    let nt = indices.len() / 3;
    let mut tri_face: Vec<Value> = vec![json!(-1); nt];
    let mut tri_feature: Vec<Value> = vec![json!(-1); nt];
    if let Some(m) = mesh {
        for (k, x) in jv::arr(m.get("triFace")).iter().enumerate().take(nt) {
            tri_face[k] = x.clone();
        }
        for (k, x) in jv::arr(m.get("triFeature")).iter().enumerate().take(nt) {
            tri_feature[k] = x.clone();
        }
    }
    let mut out = mesh.cloned().unwrap_or_else(|| json!({}));
    jv::set(&mut out, "positions", Value::Array(positions));
    jv::set(&mut out, "indices", Value::Array(indices));
    jv::set(&mut out, "triFace", Value::Array(tri_face));
    jv::set(&mut out, "triFeature", Value::Array(tri_feature));
    jv::set(&mut out, "featIds", mesh.and_then(|m| m.get("featIds")).filter(|x| jv::truthy(Some(x))).cloned().unwrap_or_else(|| json!([])));
    for k in ["edgeSegs", "segEdge", "cornerNormals", "triStyle", "styles"] {
        jv::del(&mut out, k);
    }
    Some(out)
}
