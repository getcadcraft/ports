//! anim/shapes.js — shape keys on a mesh (0.7 AN.4): each key is a vertex layer `shape.<id>` (three numbers per vertex:
//! how far that vertex moves when the key is at 1); the mesh's own points are the basis. Editing a key keeps the basis in
//! a layer `shape.basis` and which key, per vertex, in `shape.editing`.
//!
//! The mesh keeps layers as `f64`; the JavaScript's layers are `Float32Array`s, so every number written to a layer is
//! rounded to `f32` here before it is stored (`f32r`), and `blend_shapes` returns `f32` like the JS.

use crate::mesh_ws::{AttrType, Domain, Mesh};

pub const PREFIX: &str = "shape.";
pub const BASIS: &str = "shape.basis";
const EDITING: &str = "shape.editing";

/// A value as a `Float32Array` slot holds it.
pub fn f32r(x: f64) -> f64 {
    f64::from(x as f32)
}

/// `/^k\d{1,4}$/`
fn id_ok(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && b.len() <= 5 && b[0] == b'k' && b[1..].iter().all(|c| c.is_ascii_digit())
}

/// `['k1', …]` sorted by number.
pub fn shape_ids(mesh: &Mesh) -> Vec<String> {
    let mut v: Vec<String> =
        mesh.attr_names().into_iter().filter_map(|n| n.strip_prefix(PREFIX).filter(|r| id_ok(r)).map(String::from)).collect();
    v.sort_by(|a, b| {
        let (x, y) = (a[1..].parse::<f64>().unwrap_or(0.0), b[1..].parse::<f64>().unwrap_or(0.0));
        x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal)
    });
    v
}

pub fn next_shape_id(mesh: &Mesh) -> String {
    let have = shape_ids(mesh);
    let mut n = 1;
    while have.iter().any(|h| *h == format!("k{n}")) {
        n += 1;
    }
    format!("k{n}")
}

/// Adds the layer; false when the id is not `k<digits>` or the key exists. Err: the mesh refused the layer (its limit).
pub fn add_shape(mesh: &mut Mesh, id: &str) -> Result<bool, &'static str> {
    let name = format!("{PREFIX}{id}");
    if !id_ok(id) || mesh.has_attr(&name) {
        return Ok(false);
    }
    mesh.add_attr(&name, Domain::Vertex, 3, AttrType::F32, 0.0)?;
    Ok(true)
}

pub fn remove_shape(mesh: &mut Mesh, id: &str) -> bool {
    mesh.remove_attr(&format!("{PREFIX}{id}"))
}

/// The key being edited (its shape is in the mesh's points right now), or None.
pub fn editing(mesh: &Mesh) -> Option<String> {
    if !mesh.has_attr(BASIS) || !mesh.has_attr(EDITING) {
        return None;
    }
    let e = mesh.attr_array(EDITING)?;
    for v in 0..mesh.nv {
        if !mesh.vert_dead(v as i32) && e.get(v).copied().unwrap_or(0.0) > 0.0 {
            return Some(format!("k{}", crate::js::num_str(e[v])));
        }
    }
    None
}

/// Start editing key `id`: every vertex there now is marked with the key's number (a vertex added later reads 0).
pub fn begin_edit(mesh: &mut Mesh, id: &str) -> Result<bool, &'static str> {
    let name = format!("{PREFIX}{id}");
    if mesh.has_attr(BASIS) || !mesh.has_attr(&name) {
        return Ok(false);
    }
    mesh.add_attr(BASIS, Domain::Vertex, 3, AttrType::F32, 0.0)?;
    mesh.add_attr(EDITING, Domain::Vertex, 1, AttrType::F32, 0.0)?;
    let off: Vec<f64> = mesh.attr_array(&name).map(|a| a.to_vec()).unwrap_or_default();
    // `+id.slice(1)`: the number after the first character (NaN stores as 0)
    let k = crate::js::str_num(&id.chars().skip(1).collect::<String>());
    let k = if k.is_nan() { 0.0 } else { f32r(k) };
    for v in 0..mesh.nv {
        let vi = v as i32;
        if mesh.vert_dead(vi) {
            continue;
        }
        let p = mesh.pos(vi);
        mesh.set_attr(BASIS, vi, &[f32r(p[0]), f32r(p[1]), f32r(p[2])])?;
        mesh.set_attr(EDITING, vi, &[k])?;
        let o = |i: usize| off.get(v * 3 + i).copied().unwrap_or(0.0);
        mesh.set_pos(vi, p[0] + o(0), p[1] + o(1), p[2] + o(2));
    }
    Ok(true)
}

/// End an edit: the key = the points now − the basis; the points go back to the basis (vertices added meanwhile keep
/// their point, offset 0). → the key's id, or None when nothing was being edited.
pub fn finish_edit(mesh: &mut Mesh) -> Result<Option<String>, &'static str> {
    let Some(id) = editing(mesh) else {
        if mesh.has_attr(BASIS) {
            mesh.remove_attr(BASIS);
            mesh.remove_attr(EDITING);
        }
        return Ok(None);
    };
    let b: Vec<f64> = mesh.attr_array(BASIS).map(|a| a.to_vec()).unwrap_or_default();
    let e: Vec<f64> = mesh.attr_array(EDITING).map(|a| a.to_vec()).unwrap_or_default();
    let name = format!("{PREFIX}{id}");
    for v in 0..mesh.nv {
        let vi = v as i32;
        if mesh.vert_dead(vi) {
            continue;
        }
        if !(e.get(v).copied().unwrap_or(0.0) > 0.0) {
            mesh.set_attr(&name, vi, &[0.0, 0.0, 0.0])?;
            continue;
        }
        let bg = |i: usize| b.get(v * 3 + i).copied().unwrap_or(0.0);
        let (bx, by, bz) = (bg(0), bg(1), bg(2));
        let p = mesh.pos(vi);
        mesh.set_attr(&name, vi, &[f32r(p[0] - bx), f32r(p[1] - by), f32r(p[2] - bz)])?;
        mesh.set_pos(vi, bx, by, bz);
    }
    mesh.remove_attr(BASIS);
    mesh.remove_attr(EDITING);
    Ok(Some(id))
}

/// Back to the basis, the key as it was.
pub fn cancel_edit(mesh: &mut Mesh) -> bool {
    if !mesh.has_attr(BASIS) {
        return false;
    }
    let b: Vec<f64> = mesh.attr_array(BASIS).map(|a| a.to_vec()).unwrap_or_default();
    let e: Vec<f64> = mesh.attr_array(EDITING).map(|a| a.to_vec()).unwrap_or_default();
    for v in 0..mesh.nv {
        let vi = v as i32;
        if !mesh.vert_dead(vi) && e.get(v).copied().unwrap_or(0.0) > 0.0 {
            mesh.set_pos(vi, b[v * 3], b[v * 3 + 1], b[v * 3 + 2]);
        }
    }
    mesh.remove_attr(BASIS);
    mesh.remove_attr(EDITING);
    true
}

/// The key that moves the basis to `positions` (3 per vertex; imports: glTF morph targets, USD blend shapes).
pub fn set_from_positions(mesh: &mut Mesh, id: &str, positions: &[f64]) -> Result<bool, &'static str> {
    let name = format!("{PREFIX}{id}");
    if !mesh.has_attr(&name) && !add_shape(mesh, id)? {
        return Ok(false);
    }
    if positions.len() < mesh.nv * 3 {
        return Ok(false);
    }
    for v in 0..mesh.nv {
        let vi = v as i32;
        if mesh.vert_dead(vi) {
            continue;
        }
        let p = mesh.pos(vi);
        let q = |i: usize| f32r(positions[v * 3 + i]);
        mesh.set_attr(&name, vi, &[f32r(q(0) - p[0]), f32r(q(1) - p[1]), f32r(q(2) - p[2])])?;
    }
    Ok(true)
}

/// Every vertex's point with the keys at `weights` (id, w; keys at 0 cost nothing). `out` is reused when big enough.
pub fn blend_shapes(mesh: &Mesh, weights: &[(String, f64)], out: Option<Vec<f32>>) -> Vec<f32> {
    let n = mesh.nv * 3;
    let mut o = match out {
        Some(o) if o.len() >= n => o,
        _ => vec![0f32; n],
    };
    for v in 0..mesh.nv {
        let p = mesh.pos(v as i32);
        for k in 0..3 {
            o[v * 3 + k] = p[k] as f32;
        }
    }
    for (id, w) in weights {
        if *w == 0.0 || w.is_nan() {
            continue;
        }
        let Some(off) = mesh.attr_array(&format!("{PREFIX}{id}")) else { continue };
        for i in 0..n {
            o[i] = (f64::from(o[i]) + w * off.get(i).copied().unwrap_or(0.0)) as f32;
        }
    }
    o
}
