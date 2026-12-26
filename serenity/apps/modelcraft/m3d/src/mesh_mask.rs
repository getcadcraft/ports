//! `mesh/mask.js` (0.16.0, MW.843) — which points are inside a closed shape (a Relief on part of the surface). A point is
//! inside when a ray from it crosses the surface an odd number of times; three fixed skew directions are asked and the
//! majority counts (the third only when the first two differ), so a ray through an edge or a corner does not decide. No
//! random numbers, 64-bit throughout.

use crate::bvh::BoxTree;
use crate::js;
use crate::mesh_modifiers::NearestOnTris;
use crate::mesh_ws::Mesh;
use std::collections::HashMap;

const DIRS: [[f64; 3]; 3] = [
    [0.7548776662466927, 0.5698402909980532, 0.3247179572447461],
    [-0.4371160124702, 0.8192728340781, -0.3709944103295],
    [0.2237012419838, -0.4691735113902, -0.8543017661117],
];

/// A number's identity as JavaScript's `String(x)` sees it (-0 is 0, every NaN the same).
fn jskey(x: f64) -> u64 {
    if x.is_nan() {
        f64::NAN.to_bits()
    } else if x == 0.0 {
        0
    } else {
        x.to_bits()
    }
}

/// `closed(pos, tri)`: every edge (corners at the same place are one) is used an even number of times.
fn closed(pos: &[f64], tri: &[u32]) -> bool {
    let mut ids: HashMap<[u64; 3], usize> = HashMap::new();
    let mut at: HashMap<u32, usize> = HashMap::new();
    let mut edges: HashMap<(usize, usize), u8> = HashMap::new();
    let mut id = |v: u32| -> usize {
        if let Some(&k) = at.get(&v) {
            return k;
        }
        let g = |k: usize| pos.get(v as usize * 3 + k).copied().unwrap_or(f64::NAN);
        let key = [jskey(g(0)), jskey(g(1)), jskey(g(2))];
        let n = ids.len();
        let k = *ids.entry(key).or_insert(n);
        at.insert(v, k);
        k
    };
    let mut t = 0;
    while t + 2 < tri.len() {
        let c = [id(tri[t]), id(tri[t + 1]), id(tri[t + 2])];
        for e in 0..3 {
            let (a, b) = (c[e], c[(e + 1) % 3]);
            if a == b {
                continue;
            }
            let key = if a < b { (a, b) } else { (b, a) };
            *edges.entry(key).or_insert(0) ^= 1;
        }
        t += 3;
    }
    if edges.is_empty() {
        return false;
    }
    edges.values().all(|odd| *odd == 0)
}

/// One closed mesh of a mask (`solidPart`).
pub struct SolidPart {
    pub pos: Vec<f64>,
    pub tri: Vec<u32>,
    t: Vec<f64>,
    flat: Vec<f64>,
    eps: f64,
    min: [f64; 3],
    max: [f64; 3],
    tree: BoxTree,
    near: Option<NearestOnTris>,
}

/// `solidPart(pos, tri)`.
pub fn solid_part(pos: &[f64], tri: &[u32]) -> SolidPart {
    let n = tri.len() / 3;
    let g = |v: u32, k: usize| pos.get(v as usize * 3 + k).copied().unwrap_or(f64::NAN);
    let mut t = vec![0.0; n * 9];
    let mut flat = vec![0.0; n];
    let mut boxes = vec![0.0; n * 6];
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for &v in tri {
        for k in 0..3 {
            let x = g(v, k);
            if x < min[k] {
                min[k] = x;
            }
            if x > max[k] {
                max[k] = x;
            }
        }
    }
    let eps = 1e-9 * js::hypot3(max[0] - min[0], max[1] - min[1], max[2] - min[2]);
    for ti in 0..n {
        let (a, b, c) = (tri[ti * 3], tri[ti * 3 + 1], tri[ti * 3 + 2]);
        for k in 0..3 {
            t[ti * 9 + k] = g(a, k);
            t[ti * 9 + 3 + k] = g(b, k) - g(a, k);
            t[ti * 9 + 6 + k] = g(c, k) - g(a, k);
            boxes[ti * 6 + k] = js::min(js::min(g(a, k), g(b, k)), g(c, k)) - eps;
            boxes[ti * 6 + 3 + k] = js::max(js::max(g(a, k), g(b, k)), g(c, k)) + eps;
        }
        let o = ti * 9;
        flat[ti] = 1e-12
            * js::hypot3(
                t[o + 4] * t[o + 8] - t[o + 5] * t[o + 7],
                t[o + 5] * t[o + 6] - t[o + 3] * t[o + 8],
                t[o + 3] * t[o + 7] - t[o + 4] * t[o + 6],
            );
    }
    SolidPart { pos: pos.to_vec(), tri: tri.to_vec(), t, flat, eps, min, max, tree: BoxTree::new(&boxes), near: None }
}

/// What `maskSolid` returns: the closed meshes, and how many were open.
pub struct MaskSolid {
    pub parts: Vec<SolidPart>,
    pub open: usize,
}

/// `maskSolid({pos, tri, parts})`: `parts`: where each mesh of the mask ends in `tri` (in triangles; None: one mesh). Each
/// mesh that is closed becomes a part; `open` counts the rest.
pub fn mask_solid(pos: &[f64], tri: &[u32], parts: Option<&[usize]>) -> MaskSolid {
    let whole = [tri.len() / 3];
    let parts = parts.unwrap_or(&whole);
    let mut out = MaskSolid { parts: vec![], open: 0 };
    let mut from = 0usize;
    for &to in parts {
        if to > from {
            let (a, b) = ((from * 3).min(tri.len()), (to * 3).min(tri.len()));
            let mine = &tri[a..b.max(a)];
            if closed(pos, mine) {
                out.parts.push(solid_part(pos, mine));
            } else {
                out.open += 1;
            }
        }
        from = to;
    }
    out
}

/// `crossings(S, p, d)`: 1 odd, 0 even, 2 the point is on the surface.
fn crossings(s: &SolidPart, p: [f64; 3], d: [f64; 3]) -> u8 {
    let (t, flat, eps) = (&s.t, &s.flat, s.eps);
    let mut odd = 0u8;
    let mut on = false;
    s.tree.ray(p, d, f64::INFINITY, |ti| {
        let ti = ti as usize;
        let o = ti * 9;
        let (ax, ay, az, bx, by, bz) = (t[o + 3], t[o + 4], t[o + 5], t[o + 6], t[o + 7], t[o + 8]);
        let (px, py, pz) = (d[1] * bz - d[2] * by, d[2] * bx - d[0] * bz, d[0] * by - d[1] * bx);
        let det = ax * px + ay * py + az * pz;
        if !(det.abs() > flat[ti]) {
            return false;
        }
        let (sx, sy, sz) = (p[0] - t[o], p[1] - t[o + 1], p[2] - t[o + 2]);
        let u = (sx * px + sy * py + sz * pz) / det;
        if u < -1e-12 || u > 1.0 + 1e-12 {
            return false;
        }
        let (qx, qy, qz) = (sy * az - sz * ay, sz * ax - sx * az, sx * ay - sy * ax);
        let v = (d[0] * qx + d[1] * qy + d[2] * qz) / det;
        if v < -1e-12 || u + v > 1.0 + 1e-12 {
            return false;
        }
        let sv = (bx * qx + by * qy + bz * qz) / det;
        if sv.abs() <= eps {
            on = true;
            return true;
        }
        if sv > 0.0 {
            odd ^= 1;
        }
        false
    });
    if on { 2 } else { odd }
}

/// `inside(S, p)`: a point on the surface counts as inside.
pub fn inside(s: &SolidPart, p: [f64; 3]) -> bool {
    for k in 0..3 {
        if p[k] < s.min[k] - s.eps || p[k] > s.max[k] + s.eps {
            return false;
        }
    }
    let a = crossings(s, p, DIRS[0]);
    if a == 2 {
        return true;
    }
    let b = crossings(s, p, DIRS[1]);
    if b == 2 {
        return true;
    }
    if a == b {
        return a == 1;
    }
    crossings(s, p, DIRS[2]) != 0
}

/// `maskWeights(solid, mesh, {side, fade, nearest})`: 0…1 per vertex. `side` "inside" | "outside"; inside any part is inside.
/// With `fade` > 0 (a length) and `nearest` the weight rises smoothly from 0 at the surface to 1 at that distance from it,
/// on the side that gets the pattern (`nearest` stands for modifiers.js `nearestOnTris`).
pub fn mask_weights(solid: &mut MaskSolid, mesh: &Mesh, side: &str, fade: f64, nearest: bool) -> Vec<f64> {
    let mut w_out = vec![0.0; mesh.nv];
    let out = side == "outside";
    let soft = fade > 0.0 && nearest;
    let rise = |d: f64| {
        let x = js::min(1.0, d / fade);
        x * x * (3.0 - 2.0 * x)
    };
    fn distance(s: &mut SolidPart, p: [f64; 3], limit: f64) -> f64 {
        if s.near.is_none() {
            let tri: Vec<i32> = s.tri.iter().map(|&x| x as i32).collect();
            s.near = Some(NearestOnTris::new(&s.pos, &tri));
        }
        match s.near.as_mut() {
            Some(n) => n.within(p, limit),
            None => limit,
        }
    }
    for v in 0..mesh.nv {
        if mesh.vert_dead(v as i32) {
            continue;
        }
        let p = mesh.pos(v as i32);
        let mut w = 0.0;
        if out {
            if solid.parts.iter().any(|s| inside(s, p)) {
                continue;
            }
            w = 1.0;
            if soft {
                let mut d = fade;
                for s in solid.parts.iter_mut() {
                    d = distance(s, p, d);
                }
                w = rise(d);
            }
        } else {
            for s in solid.parts.iter_mut() {
                if !inside(s, p) {
                    continue;
                }
                w = if soft { js::max(w, rise(distance(s, p, fade))) } else { 1.0 };
                if w >= 1.0 {
                    break;
                }
            }
        }
        w_out[v] = w;
    }
    w_out
}
