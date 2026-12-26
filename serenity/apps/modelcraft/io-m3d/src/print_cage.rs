//! print-mc.js — `cageQuads`: the SubD cage for cc-nurbs (0.9 D9.8): the quads of each selected mesh placement's BASE mesh
//! (not the modifier result), vertices in world space in millimetres, windings kept (a mirrored placement is flipped
//! back). Faces with other than four corners are not quads and are left out.

use cc_m3d::vec::{P3, apply, det3, mmul};
use cc_m3d::{Model, Sel};

const MM: f64 = 1000.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Cage {
    pub verts: Vec<P3>,
    pub quads: Vec<[usize; 4]>,
}

/// `cageQuads(model, {path, sel})` → the cage, or None when no selected placement has quads.
pub fn cage_quads(model: &Model, path: &[f64], sel: &[Sel]) -> Option<Cage> {
    let ctx = model.context(path).or_else(|| model.context(&[]))?;
    let cdef = model.def(&ctx.def)?;
    let mut verts: Vec<P3> = Vec::new();
    let mut quads: Vec<[usize; 4]> = Vec::new();
    for s in sel {
        if !s.is("i") || !cdef.insts.has(s.id) {
            continue;
        }
        let Some(inst) = cdef.insts.get(s.id) else { continue };
        let Some(mesh) = model.def(&inst.def).and_then(|d| d.mesh.as_ref()) else { continue };
        if inst.hidden {
            continue;
        }
        let m = mmul(&ctx.m, &inst.m);
        let mirror = det3(&m) < 0.0;
        let mut at: std::collections::HashMap<i32, usize> = std::collections::HashMap::new();
        for f in 0..mesh.nf as i32 {
            if mesh.face_dead(f) {
                continue;
            }
            let fv = mesh.face_verts(f);
            if fv.len() != 4 {
                continue;
            }
            let mut q = [0usize; 4];
            for (k, v) in fv.iter().enumerate() {
                q[k] = *at.entry(*v).or_insert_with(|| {
                    let w = apply(&m, mesh.pos(*v));
                    verts.push([w[0] * MM, w[1] * MM, w[2] * MM]);
                    verts.len() - 1
                });
            }
            quads.push(if mirror { [q[0], q[3], q[2], q[1]] } else { q });
        }
    }
    if quads.is_empty() { None } else { Some(Cage { verts, quads }) }
}
