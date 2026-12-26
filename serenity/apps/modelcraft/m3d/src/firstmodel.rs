//! firstmodel.js (0.6 LC.21) — the guided first model: four steps from an empty view to a model ready for a 3D
//! printer, every step read from the model. A mesh definition is read from its live mesh (the Rust `Def` has no
//! separate shown mesh), and the per-mesh memo of `meshShells` / `keepShells` is not kept: shells are recomputed.

use crate::def::{Def, edge_faces, ef_get, face_tris};
use crate::mesh_ws::Mesh;
use crate::model::Model;
use crate::vec::{M4, cross, dot};
use std::collections::HashSet;

pub const GUIDE_STEPS: [&str; 4] = ["face", "solid", "group", "print"];
/// m³ (a 0.1 mm cube): anything smaller is a flat leftover, not a solid.
pub const VOL_EPS: f64 = 1e-12;

/// A piece joined by edges: its faces, whether it is closed and its signed volume (None when open).
#[derive(Clone, Debug, PartialEq)]
pub struct Shell {
    pub faces: Vec<f64>,
    pub closed: bool,
    pub volume: Option<f64>,
}

/// `shells(def)`.
pub fn shells(def: &Def) -> Vec<Shell> {
    if let Some(m) = &def.mesh {
        return mesh_shells(m);
    }
    let ef = edge_faces(def);
    let mut seen: HashSet<u64> = HashSet::new();
    let mut out = Vec::new();
    for start in def.faces.keys() {
        if seen.contains(&start.to_bits()) {
            continue;
        }
        seen.insert(start.to_bits());
        let mut faces = vec![start];
        let mut stack = vec![start];
        let mut closed = true;
        while let Some(fid) = stack.pop() {
            let Some(f) = def.faces.get(fid) else { continue };
            for l in &f.loops {
                for i in 0..l.len() {
                    let (a, b) = (l[i], l[(i + 1) % l.len()]);
                    let fs = ef_get(&ef, a, b);
                    if fs.len() != 2 {
                        closed = false;
                    }
                    for g in fs {
                        if seen.insert(g.to_bits()) {
                            faces.push(*g);
                            stack.push(*g);
                        }
                    }
                }
            }
        }
        let mut volume = None;
        if closed {
            let mut v = 0.0;
            for fid in &faces {
                let Some(f) = def.faces.get(*fid) else { continue };
                for [a, b, c] in face_tris(def, f) {
                    let p = |id: f64| def.verts.get(id).copied().unwrap_or([f64::NAN; 3]);
                    v += dot(p(a), cross(p(b), p(c))) / 6.0;
                }
            }
            volume = Some(v);
        }
        out.push(Shell { faces, closed, volume });
    }
    out
}

/// `meshShells(mesh)`: pieces joined through shared edges (half-edge twins), closed when no edge of the piece is open.
pub fn mesh_shells(mesh: &Mesh) -> Vec<Shell> {
    let mut piece: Vec<i64> = vec![-1; mesh.nf];
    let mut out: Vec<Shell> = Vec::new();
    for f0 in 0..mesh.nf {
        if mesh.face_dead(f0 as i32) || piece[f0] >= 0 {
            continue;
        }
        let k = out.len() as i64;
        let mut faces = vec![f0 as f64];
        let mut closed = true;
        piece[f0] = k;
        let mut stack = vec![f0];
        while let Some(f) = stack.pop() {
            for h in mesh.face_corners(f as i32) {
                let g = mesh.half_edge_twin(h);
                if g < 0 {
                    closed = false;
                    continue;
                }
                let f2 = mesh.half_edge_face(g);
                if f2 >= 0 && piece[f2 as usize] < 0 {
                    piece[f2 as usize] = k;
                    faces.push(f64::from(f2));
                    stack.push(f2 as usize);
                }
            }
        }
        out.push(Shell { faces, closed, volume: if closed { Some(0.0) } else { None } });
    }
    if out.iter().any(|s| s.closed) {
        let t = mesh.triangulate(true);
        for i in 0..t.n {
            let Some(s) = usize::try_from(piece[t.face[i] as usize]).ok().and_then(|k| out.get_mut(k)) else { continue };
            if !s.closed {
                continue;
            }
            let p = |j: usize| mesh.pos(mesh.half_edge_vertex(t.tri[i * 3 + j]));
            let (a, b, c) = (p(0), p(1), p(2));
            let add = (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6.0;
            s.volume = Some(s.volume.unwrap_or(0.0) + add);
        }
    }
    out
}

fn has_solid(def: &Def) -> bool {
    shells(def).iter().any(|s| s.closed && s.volume.is_some_and(|v| v.abs() > VOL_EPS))
}
fn has_face(def: &Def) -> bool {
    match &def.mesh {
        Some(m) => m.face_count() > 0,
        None => !def.faces.is_empty(),
    }
}

/// What `guideFacts` says: the four booleans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    pub face: bool,
    pub solid: bool,
    pub group: bool,
    pub print: bool,
}

/// `guideFacts(model, {ready})`: face = a face anywhere shown; solid = a closed piece with volume; group = a shown
/// group or component holding one; print = `ready` (and a group).
pub fn guide_facts(model: &Model, ready: bool) -> Facts {
    let (mut face, mut solid, mut group) = (false, false, false);
    let id = ident();
    model.walk_shown("root", &id, &mut |def: &Def, _m: &M4, path: &[f64], _c: Option<&str>| {
        if has_face(def) {
            face = true;
        }
        if has_solid(def) {
            solid = true;
            if !path.is_empty() {
                group = true;
            }
        }
        true
    });
    Facts { face, solid, group, print: ready && group }
}

fn ident() -> M4 {
    crate::vec::ident()
}

/// `guideStep(model, {ready})`: the index of the first step not done (4 = all done).
pub fn guide_step(model: &Model, ready: bool) -> usize {
    let f = guide_facts(model, ready);
    [f.face, f.solid, f.group, f.print].iter().position(|d| !d).unwrap_or(GUIDE_STEPS.len())
}
