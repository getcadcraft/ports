//! frame-face.js (0.14 MW.473) — an object's own frame: giving a group or component a new rigid frame F multiplies
//! every coordinate of the definition by F inverse and every placement of it by F, so each copy stays where it was.
//! Failures are `FrameErr` codes the app words (`frame.*`).
//!
//! Not here: the mesh-object path of `rebase` / `carryMods` / `alignFrameToMeshFace` (the Rust `Def` has no `rev`,
//! `shape` or modifier array, and no shown mesh); `rebase` of a mesh object refuses with `frame.mesh_not_ported`.
//! `frame_for` reads a mesh definition's live vertices (`mesh.pos`), not its shown (modified) ones.

use crate::def::{Def, face_normal};
use crate::model::Model;
use crate::model_extra::is_stacked;
use crate::vec::{EPS, M4, P3, apply, apply_dir, cross, dist, dot, invert, len, mmul, mul, norm, sub};

/// A refusal; the code is the JS `Error.code` / message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameErr(pub &'static str);

/// The three axes of a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axes {
    pub x: P3,
    pub y: P3,
    pub z: P3,
}

/// Rigid matrix with columns x, y, z (unit, square to each other) at origin o.
pub fn frame_matrix(o: P3, x: P3, y: P3, z: P3) -> M4 {
    [x[0], x[1], x[2], 0.0, y[0], y[1], y[2], 0.0, z[0], z[1], z[2], 0.0, o[0], o[1], o[2], 1.0]
}

/// Axes of a loop with normal `n`: blue = its normal, red = its longest edge made square to it.
fn axes_of_loop(loop_: &[P3], n: P3) -> Result<Axes, FrameErr> {
    let (mut best, mut bl) = (0usize, -1.0f64);
    for i in 0..loop_.len() {
        let d = dist(loop_[i], loop_[(i + 1) % loop_.len()]);
        if d > bl + 1e-12 {
            bl = d;
            best = i;
        }
    }
    let e0 = sub(loop_[(best + 1) % loop_.len()], loop_[best]);
    let e = sub(e0, mul(n, dot(e0, n)));
    if len(e) < EPS {
        return Err(FrameErr("frame.not_flat"));
    }
    let x = norm(e);
    Ok(Axes { x, y: cross(n, x), z: n })
}

/// The axes (x red, y green, z blue) of a flat face of `def`.
pub fn face_axes(def: &Def, fid: f64) -> Result<Axes, FrameErr> {
    let f = def.faces.get(fid).ok_or(FrameErr("frame.no_face"))?;
    let first = f.loops.first().ok_or(FrameErr("frame.not_flat"))?;
    let loop_: Vec<P3> = first.iter().map(|v| def.verts.get(*v).copied().unwrap_or([f64::NAN; 3])).collect();
    let n = norm(face_normal(def, f));
    if len(n) == 0.0 || len(n).is_nan() {
        return Err(FrameErr("frame.not_flat"));
    }
    for l in &f.loops {
        for v in l {
            let p = def.verts.get(*v).copied().unwrap_or([f64::NAN; 3]);
            if dot(sub(p, loop_[0]), n).abs() > 1e-6 {
                return Err(FrameErr("frame.not_flat"));
            }
        }
    }
    axes_of_loop(&loop_, n)
}

/// FX.1190: the axes of a flat face of a mesh (same rules as `face_axes`).
pub fn mesh_face_axes(mesh: &crate::mesh_ws::Mesh, f: f64) -> Result<Axes, FrameErr> {
    if !(f >= 0.0 && f < mesh.nf as f64) || mesh.face_dead(f as i32) {
        return Err(FrameErr("frame.no_face"));
    }
    if f.fract() != 0.0 {
        // a fractional index reads nothing from the typed arrays: the JS gets a one-corner loop of NaN
        return Err(FrameErr("frame.not_flat"));
    }
    let loop_: Vec<P3> = mesh.face_verts(f as i32).iter().map(|v| mesh.pos(*v)).collect();
    let n = norm(mesh.face_normal(f as i32));
    if len(n) == 0.0 || len(n).is_nan() || loop_.len() < 3 {
        return Err(FrameErr("frame.not_flat"));
    }
    for p in &loop_ {
        if dot(sub(*p, loop_[0]), n).abs() > 1e-6 {
            return Err(FrameErr("frame.not_flat"));
        }
    }
    axes_of_loop(&loop_, n)
}

/// The frame (origin at the lowest corner of the box in these axes) for axes of def `def_id`; None when it holds nothing.
pub fn frame_for(model: &Model, def_id: &str, ax: &Axes) -> Option<M4> {
    model.bbox(def_id, &crate::vec::ident())?;
    let mut lo = [f64::INFINITY; 3];
    model.walk(def_id, &crate::vec::ident(), &mut |d: &Def, wm: &M4, _path: &[f64], _color: Option<&str>| {
        let pts: Vec<P3> = match &d.mesh {
            Some(m) => (0..m.nv as i32).filter(|v| !m.vert_dead(*v)).map(|v| m.pos(v)).collect(),
            None => d.verts.values().copied().collect(),
        };
        for p in pts {
            let q = apply(wm, p);
            lo = [lo[0].min(dot(q, ax.x)), lo[1].min(dot(q, ax.y)), lo[2].min(dot(q, ax.z))];
        }
        true
    });
    if !lo[0].is_finite() {
        return None;
    }
    let o = [0, 1, 2].map(|k| ax.x[k] * lo[0] + ax.y[k] * lo[1] + ax.z[k] * lo[2]);
    Some(frame_matrix(o, ax.x, ax.y, ax.z))
}

/// The orthonormal turn of a placement matrix (its columns made square: Gram-Schmidt), for Reset frame.
pub fn axes_of_placement(m: &M4) -> Axes {
    let x = norm(apply_dir(m, [1.0, 0.0, 0.0]));
    let y = apply_dir(m, [0.0, 1.0, 0.0]);
    let y = norm(sub(y, mul(x, dot(y, x))));
    Axes { x, y, z: cross(x, y) }
}

/// Re-base definition `def_id` with frame F (new coordinates → old); every placement of it anywhere gets m·F, so
/// nothing moves in the model. Edits in place; call inside `Model::change`.
pub fn rebase(model: &mut Model, def_id: &str, f: &M4) -> Result<(), FrameErr> {
    let Some(def) = model.defs.get(def_id) else { return Err(FrameErr("frame.no_object")) };
    if def_id == "root" {
        return Err(FrameErr("frame.no_object"));
    }
    if is_stacked(def) || def.dyn_.is_some() {
        return Err(FrameErr("frame.stacked"));
    }
    if def.mesh.is_some() {
        return Err(FrameErr("frame.mesh_not_ported"));
    }
    let fi = invert(f);
    if let Some(def) = model.defs.get_mut(def_id) {
        let ids: Vec<f64> = def.verts.keys().collect();
        for id in ids {
            if let Some(p) = def.verts.get(id).copied() {
                def.verts.set(id, apply(&fi, p));
            }
        }
        for sp in def.splines.values_mut() {
            sp.pts = sp.pts.iter().map(|p| apply(&fi, *p)).collect();
        }
        for inst in def.insts.values_mut() {
            inst.m = mmul(&fi, &inst.m);
        }
    }
    for (_, d) in model.defs.iter_mut() {
        for inst in d.insts.values_mut() {
            if inst.def == def_id {
                inst.m = mmul(&inst.m, f);
            }
        }
        if d.id == def_id {
            d.ek = None;
        }
    }
    Ok(())
}

/// Align the frame of `def_id` to axes given in its own coordinates.
pub fn align_frame_to_axes(model: &mut Model, def_id: &str, ax: &Axes) -> Result<(), FrameErr> {
    if !model.defs.has(def_id) {
        return Err(FrameErr("frame.no_object"));
    }
    let f = frame_for(model, def_id, ax).ok_or(FrameErr("frame.empty"))?;
    rebase(model, def_id, &f)
}

/// Align the frame of `def_id` to face `fid` of that definition.
pub fn align_frame_to_face(model: &mut Model, def_id: &str, fid: f64) -> Result<(), FrameErr> {
    let Some(def) = model.defs.get(def_id) else { return Err(FrameErr("frame.no_object")) };
    let ax = face_axes(def, fid)?;
    let f = frame_for(model, def_id, &ax).ok_or(FrameErr("frame.empty"))?;
    rebase(model, def_id, &f)
}

/// Reset the frame of `def_id` as seen from placement matrix `m`: level with the parent axes, at the box's lowest corner.
pub fn reset_frame(model: &mut Model, def_id: &str, m: Option<&M4>) -> Result<(), FrameErr> {
    let m = m.ok_or(FrameErr("frame.no_object"))?;
    if !model.defs.has(def_id) {
        return Err(FrameErr("frame.no_object"));
    }
    let f = frame_for(model, def_id, &axes_of_placement(m)).ok_or(FrameErr("frame.empty"))?;
    rebase(model, def_id, &f)
}
