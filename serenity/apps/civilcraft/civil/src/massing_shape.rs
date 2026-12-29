//! massing.js (0.17.0) `measureMass` and `shapedMesh`: the two functions the 3D site view needs beyond `massMesh`.
//!
//! - [`measure_mass`]: one mass on one ground (`elev(x, y)` → z or none): its ground, ground floor level `z0`, cut and fill and levels.
//! - [`shaped_mesh`]: a mass drawn as a SHAPE given for it instead of its plain volume (a host that has the building's real model sets
//!   one). The shape moves and turns with the mass: the move of its middle, and the turn of its first edge when it still has the same
//!   number of corners. Untrusted: sizes and numbers are checked; a shape that fails is ignored (none: draw the volume).

use serde_json::Value;

use crate::js::JsMath;
use crate::massing::{Ground, Mass, Mesh, base_level, base_volumes, ground_under, levels};

/// `measureMass`'s result.
#[derive(Clone, Debug)]
pub struct Measure {
    pub ground: Option<Ground>,
    pub z0: f64,
    pub z_bottom: f64,
    pub fill: f64,
    pub cut: f64,
    pub levels: Vec<Value>,
}

/// `measureMass(m, elevAt)`: `elev` none = no ground (z0 = 0).
pub fn measure_mass(m: &Mass, elev: Option<&dyn Fn(f64, f64) -> Option<f64>>) -> Measure {
    let g = elev.and_then(|e| ground_under(m, e, 40));
    let z0 = if g.is_some() { base_level(m, g.as_ref()) } else { 0.0 };
    let (fill, cut) = if g.is_some() { base_volumes(g.as_ref(), z0) } else { (0.0, 0.0) };
    let z_bottom = g.as_ref().map_or(z0, |g| g.min.min(z0));
    Measure { ground: g, z0, z_bottom, fill, cut, levels: levels(m, z0) }
}

/// `SHAPE_MAX_TRIANGLES`.
pub const SHAPE_MAX_TRIANGLES: usize = 200_000;

fn fin(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite())
}

/// `shapedMesh(shape, m, z0)`: `shape = { ref: [{x, y}], positions: [x, y, z …], indices }`; flat faces (three corners of their own per triangle).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn shaped_mesh(shape: Option<&Value>, m: &Mass, z0: f64) -> Option<Mesh> {
    let shape = shape.filter(|s| s.is_object())?;
    let rf = shape.get("ref").and_then(Value::as_array).filter(|r| r.len() >= 3)?;
    let pos = shape.get("positions").and_then(Value::as_array)?;
    let ind = shape.get("indices").and_then(Value::as_array)?;
    let (nt, nv) = (ind.len() / 3, pos.len() / 3);
    if nt == 0 || nt > SHAPE_MAX_TRIANGLES || nv == 0 {
        return None;
    }
    let mut refp: Vec<(f64, f64)> = Vec::with_capacity(rf.len());
    for p in rf {
        refp.push((fin(p.get("x"))?, fin(p.get("y"))?));
    }
    let mid = |l: &[(f64, f64)]| -> (f64, f64) {
        let (mut x, mut y) = (0.0, 0.0);
        for p in l {
            x += p.0;
            y += p.1;
        }
        (x / l.len() as f64, y / l.len() as f64)
    };
    let mpts: Vec<(f64, f64)> = m.pts.iter().map(|p| (p.x, p.y)).collect();
    let a = mid(&refp);
    let b = mid(&mpts);
    let mut rot = 0.0;
    if refp.len() == mpts.len()
        && let (Some(r0), Some(r1), Some(m0), Some(m1)) = (refp.first(), refp.get(1), mpts.first(), mpts.get(1))
    {
        let ang = |p0: &(f64, f64), p1: &(f64, f64)| (p1.1 - p0.1).jatan2(p1.0 - p0.0);
        rot = ang(m0, m1) - ang(r0, r1);
    }
    let (c, s) = (rot.jcos(), rot.jsin());
    let num = |i: usize| pos.get(i).and_then(Value::as_f64).unwrap_or(f64::NAN);
    let at = |i: usize| -> [f64; 3] {
        let (x, y) = (num(i * 3) - a.0, num(i * 3 + 1) - a.1);
        [b.0 + c * x - s * y, b.1 + s * x + c * y, z0 + num(i * 3 + 2)]
    };
    let mut positions: Vec<f32> = vec![0.0; nt * 9];
    let mut normals: Vec<f32> = vec![0.0; nt * 9];
    let mut indices: Vec<u32> = vec![0; nt * 3];
    for t in 0..nt {
        let ix = |k: usize| ind.get(t * 3 + k).and_then(Value::as_f64).unwrap_or(f64::NAN);
        let (ia, ib, ic) = (ix(0), ix(1), ix(2));
        let ok = |v: f64| v >= 0.0 && v < nv as f64;
        if !(ok(ia) && ok(ib) && ok(ic)) {
            return None;
        }
        let (p, q, r) = (at(ia as usize), at(ib as usize), at(ic as usize));
        if ![p, q, r].iter().all(|v| v.iter().all(|x| x.is_finite())) {
            return None;
        }
        let (ux, uy, uz) = (q[0] - p[0], q[1] - p[1], q[2] - p[2]);
        let (vx, vy, vz) = (r[0] - p[0], r[1] - p[1], r[2] - p[2]);
        let (mut nx, mut ny, mut nz) = (uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
        let nl0 = crate::js::hypot3(nx, ny, nz);
        let nl = if nl0 != 0.0 && !nl0.is_nan() { nl0 } else { 1.0 };
        nx /= nl;
        ny /= nl;
        nz /= nl;
        for (k, v) in [p, q, r].iter().enumerate() {
            for (j, x) in v.iter().enumerate() {
                if let Some(o) = positions.get_mut(t * 9 + k * 3 + j) {
                    *o = *x as f32;
                }
            }
            for (j, x) in [nx, ny, nz].iter().enumerate() {
                if let Some(o) = normals.get_mut(t * 9 + k * 3 + j) {
                    *o = *x as f32;
                }
            }
            if let Some(o) = indices.get_mut(t * 3 + k) {
                *o = (t * 3 + k) as u32;
            }
        }
    }
    Some(Mesh { positions, normals, indices })
}
