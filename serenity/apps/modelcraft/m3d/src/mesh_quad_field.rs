//! `mesh/quad-field.js` (0.16.0, MW.1199 lane 1) — the work mesh and the direction (cross) field for the quad remesh. A field
//! of crosses (a unit tangent and its three quarter turns) on the surface, smoothed over a hierarchy of coarser graphs (the
//! published idea of W. Jakob et al., "Instant Field-Aligned Meshes", 2015) and pulled toward the stronger curvature
//! direction found by a least-squares fit of the normal curvature over a vertex's neighbours (G. Taubin, 1995).
//!
//! Ported number for number: V8's `Math.hypot`, `Math.cos`, `Math.atan2`, `Math.acos`, the seeded generator and the sorts
//! are the ones the kernel already has, so the field comes out as the JavaScript's does.
//!
//! `rng`/`Rng` (mulberry32), `shuffled`, `turn_match`, `weld`, `split_long`, `graph_of`, `prepare`, `coarsen`,
//! `build_levels`, `tangent`, `curvature`, `solve3`, `sweep_cross`, `cross_field`.

use std::collections::{BTreeSet, HashMap};

use crate::js;
use crate::jsmath::JsMath;
use crate::mesh_modifiers::{DecimateOpts, NearestOnTris, decimate_tris};
use crate::mesh_ws::Mesh;

/// A small seeded generator (mulberry32): the same seed, the same numbers. `seed >>> 0 || 1`.
pub struct Rng {
    s: u32,
}
/// `rng(seed)`: `seed` is any number; it is taken as an unsigned 32-bit integer (`>>> 0`), 0 becoming 1.
pub fn rng(seed: f64) -> Rng {
    let u = to_u32(seed);
    Rng { s: if u == 0 { 1 } else { u } }
}
/// `x >>> 0`.
pub fn to_u32(x: f64) -> u32 {
    if !x.is_finite() {
        return 0;
    }
    let t = x.trunc();
    let m = t.rem_euclid(4294967296.0);
    m as u32
}
impl Rng {
    /// The next number in 0…1.
    pub fn next(&mut self) -> f64 {
        self.s = self.s.wrapping_add(0x6D2B_79F5);
        let mut t = self.s;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4294967296.0
    }
}
/// A shuffled 0…n−1 (seeded).
pub fn shuffled(n: usize, rand: &mut Rng) -> Vec<usize> {
    let mut a: Vec<usize> = (0..n).collect();
    let mut i = n;
    while i > 1 {
        i -= 1;
        let j = (rand.next() * (i + 1) as f64).floor() as usize;
        a.swap(i, j.min(i));
    }
    a
}

/// The quarter turn k (0…3) of the tangent `b` about normal `n` that is nearest the direction `a`, and the turned vector.
pub fn turn_match(a: [f64; 3], b: [f64; 3], n: [f64; 3]) -> (usize, [f64; 3]) {
    let c = [n[1] * b[2] - n[2] * b[1], n[2] * b[0] - n[0] * b[2], n[0] * b[1] - n[1] * b[0]];
    let d0 = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let d1 = a[0] * c[0] + a[1] * c[1] + a[2] * c[2];
    let k = if d0.abs() >= d1.abs() {
        if d0 >= 0.0 { 0 } else { 2 }
    } else if d1 >= 0.0 {
        1
    } else {
        3
    };
    let out = match k {
        0 => b,
        2 => [-b[0], -b[1], -b[2]],
        1 => c,
        _ => [-c[0], -c[1], -c[2]],
    };
    (k, out)
}

fn ek(a: usize, b: usize) -> u64 {
    let (a, b) = if a < b { (a, b) } else { (b, a) };
    ((a as u64) << 32) | b as u64
}

fn g3(p: &[f64], i: usize) -> [f64; 3] {
    [p[i * 3], p[i * 3 + 1], p[i * 3 + 2]]
}

/// One level of the hierarchy: the work mesh itself (finest) or a coarser graph.
#[derive(Clone, Debug, Default)]
pub struct Level {
    pub nv: usize,
    pub pos: Vec<f64>,
    pub normal: Vec<f64>,
    pub area: Vec<f64>,
    pub nbr_start: Vec<usize>,
    pub nbr: Vec<usize>,
    pub border: Vec<u8>,
    /// Two children per node (−1: none); empty on the finest level.
    pub child: Vec<i32>,
    /// The cross of every node, once `cross_field` has run.
    pub o: Vec<f64>,
    /// Where a pinned node is pinned (set by `cross_field` on the finest level, by `position_field` above).
    pub fix_pos: Vec<f64>,
}

/// The work mesh: the finest level plus its triangles; `surface` is the welded source the result is put on.
#[derive(Clone, Debug, Default)]
pub struct Work {
    pub l: Level,
    pub tri: Vec<usize>,
    pub size: f64,
    pub surface_pos: Vec<f64>,
    pub surface_tri: Vec<usize>,
    pub surface_area: f64,
}

/// The mesh's triangles (hidden faces too) as points + indices (every vertex slot, as the JS reads `m.P`).
fn tris_of(m: &Mesh) -> (Vec<f64>, Vec<usize>) {
    let t = m.triangulate(true);
    let tri: Vec<usize> = t.tri.iter().take(t.n * 3).map(|&h| m.half_edge_vertex(h).max(0) as usize).collect();
    let mut pos = Vec::with_capacity(m.nv * 3);
    for v in 0..m.nv {
        let p = m.pos(v as i32);
        pos.extend_from_slice(&p);
    }
    (pos, tri)
}

/// The key of a rounded coordinate (`Math.round(x / tol)` as the text the JS keys by: -0 and 0 are the same).
fn rkey(x: f64, tol: f64) -> u64 {
    let r = js::round(x / tol);
    if r == 0.0 {
        0f64.to_bits()
    } else if r.is_nan() {
        f64::NAN.to_bits()
    } else {
        r.to_bits()
    }
}

/// The result of `weld`: points, triangles, and the map from old points to new.
pub struct Welded {
    pub pos: Vec<f64>,
    pub tri: Vec<usize>,
    pub map: Vec<usize>,
}
/// Weld points by place (a grid of tol), drop degenerate triangles.
pub fn weld(pos: &[f64], tri: &[usize], tol: f64) -> Welded {
    let n = pos.len() / 3;
    let mut map: HashMap<(u64, u64, u64), usize> = HashMap::new();
    let mut re = vec![0usize; n];
    let mut out: Vec<f64> = vec![];
    for v in 0..n {
        let key = (rkey(pos[v * 3], tol), rkey(pos[v * 3 + 1], tol), rkey(pos[v * 3 + 2], tol));
        let id = match map.get(&key) {
            Some(&id) => id,
            None => {
                let id = out.len() / 3;
                map.insert(key, id);
                out.extend_from_slice(&pos[v * 3..v * 3 + 3]);
                id
            }
        };
        re[v] = id;
    }
    let mut t2 = vec![];
    for t in 0..tri.len() / 3 {
        let (a, b, c) = (re[tri[t * 3]], re[tri[t * 3 + 1]], re[tri[t * 3 + 2]]);
        if a == b || b == c || a == c {
            continue;
        }
        let u = [out[b * 3] - out[a * 3], out[b * 3 + 1] - out[a * 3 + 1], out[b * 3 + 2] - out[a * 3 + 2]];
        let w = [out[c * 3] - out[a * 3], out[c * 3 + 1] - out[a * 3 + 1], out[c * 3 + 2] - out[a * 3 + 2]];
        let cx = u[1] * w[2] - u[2] * w[1];
        let cy = u[2] * w[0] - u[0] * w[2];
        let cz = u[0] * w[1] - u[1] * w[0];
        if cx * cx + cy * cy + cz * cz < tol * tol * tol * tol {
            continue;
        }
        t2.extend([a, b, c]);
    }
    Welded { pos: out, tri: t2, map: re }
}

/// Every edge longer than `max_len` is split at its middle until none is (at most 12 passes, or `max_verts` points).
pub fn split_long(pos: &[f64], tri: &[usize], max_len: f64, max_verts: f64) -> (Vec<f64>, Vec<usize>) {
    let mut p: Vec<f64> = pos.to_vec();
    let mut t: Vec<usize> = tri.to_vec();
    for _pass in 0..12 {
        let mut mid: HashMap<u64, usize> = HashMap::new();
        let mut any = false;
        let mut nt: Vec<usize> = vec![];
        let mut i = 0;
        while i + 2 < t.len() {
            let (a, b, c) = (t[i], t[i + 1], t[i + 2]);
            i += 3;
            let len = |p: &Vec<f64>, a: usize, b: usize| {
                js::hypot3(p[a * 3] - p[b * 3], p[a * 3 + 1] - p[b * 3 + 1], p[a * 3 + 2] - p[b * 3 + 2])
            };
            let lab = len(&p, a, b) > max_len;
            let lbc = len(&p, b, c) > max_len;
            let lca = len(&p, c, a) > max_len;
            let n = usize::from(lab) + usize::from(lbc) + usize::from(lca);
            if n == 0 {
                nt.extend([a, b, c]);
                continue;
            }
            any = true;
            let mut mp = |p: &mut Vec<f64>, a: usize, b: usize| -> usize {
                let k = ek(a, b);
                if let Some(&v) = mid.get(&k) {
                    return v;
                }
                let v = p.len() / 3;
                mid.insert(k, v);
                let m = [(p[a * 3] + p[b * 3]) / 2.0, (p[a * 3 + 1] + p[b * 3 + 1]) / 2.0, (p[a * 3 + 2] + p[b * 3 + 2]) / 2.0];
                p.extend(m);
                v
            };
            if n == 3 {
                let ab = mp(&mut p, a, b);
                let bc = mp(&mut p, b, c);
                let ca = mp(&mut p, c, a);
                nt.extend([a, ab, ca, b, bc, ab, c, ca, bc, ab, bc, ca]);
            } else if n == 1 {
                if lab {
                    let m = mp(&mut p, a, b);
                    nt.extend([a, m, c, m, b, c]);
                } else if lbc {
                    let m = mp(&mut p, b, c);
                    nt.extend([b, m, a, m, c, a]);
                } else {
                    let m = mp(&mut p, c, a);
                    nt.extend([c, m, b, m, a, b]);
                }
            } else {
                let (mut x, mut y, mut z) = (a, b, c);
                if !lab {
                    (x, y, z) = (b, c, a);
                } else if !lbc {
                    (x, y, z) = (c, a, b);
                }
                let m1 = mp(&mut p, x, y);
                let m2 = mp(&mut p, y, z);
                nt.extend([m1, y, m2, x, m1, z, m1, m2, z]);
            }
        }
        t = nt;
        if !any || (p.len() / 3) as f64 > max_verts {
            break;
        }
    }
    (p, t)
}

/// The graph, area and normals of triangles.
pub fn graph_of(pos: Vec<f64>, tri: &[usize]) -> Level {
    let nv = pos.len() / 3;
    let nt = tri.len() / 3;
    let mut normal = vec![0.0_f64; nv * 3];
    let mut area = vec![0.0_f64; nv];
    for t in 0..nt {
        let (a, b, c) = (tri[t * 3], tri[t * 3 + 1], tri[t * 3 + 2]);
        let u = [pos[b * 3] - pos[a * 3], pos[b * 3 + 1] - pos[a * 3 + 1], pos[b * 3 + 2] - pos[a * 3 + 2]];
        let w = [pos[c * 3] - pos[a * 3], pos[c * 3 + 1] - pos[a * 3 + 1], pos[c * 3 + 2] - pos[a * 3 + 2]];
        let (cx, cy, cz) = (u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]);
        let ar = js::hypot3(cx, cy, cz) / 2.0;
        for v in [a, b, c] {
            normal[v * 3] += cx;
            normal[v * 3 + 1] += cy;
            normal[v * 3 + 2] += cz;
            area[v] += ar / 3.0;
        }
    }
    for v in 0..nv {
        let l = js::or(js::hypot3(normal[v * 3], normal[v * 3 + 1], normal[v * 3 + 2]), 1.0);
        normal[v * 3] /= l;
        normal[v * 3 + 1] /= l;
        normal[v * 3 + 2] /= l;
    }
    let mut counts: HashMap<u64, u32> = HashMap::new();
    let mut keys: Vec<u64> = vec![];
    for t in 0..nt {
        for k in 0..3 {
            let (a, b) = (tri[t * 3 + k], tri[t * 3 + (k + 1) % 3]);
            let key = ek(a, b);
            let e = counts.entry(key).or_insert_with(|| {
                keys.push(key);
                0
            });
            *e += 1;
        }
    }
    let mut border = vec![0u8; nv];
    let mut deg = vec![0usize; nv];
    for &key in &keys {
        let (a, b) = ((key >> 32) as usize, (key & 0xFFFF_FFFF) as usize);
        deg[a] += 1;
        deg[b] += 1;
        if counts.get(&key).copied() == Some(1) {
            border[a] = 1;
            border[b] = 1;
        }
    }
    let mut nbr_start = vec![0usize; nv + 1];
    for v in 0..nv {
        nbr_start[v + 1] = nbr_start[v] + deg[v];
    }
    let mut fill: Vec<usize> = nbr_start[..nv].to_vec();
    let mut nbr = vec![0usize; nbr_start[nv]];
    for &key in &keys {
        let (a, b) = ((key >> 32) as usize, (key & 0xFFFF_FFFF) as usize);
        nbr[fill[a]] = b;
        fill[a] += 1;
        nbr[fill[b]] = a;
        fill[b] += 1;
    }
    for v in 0..nv {
        nbr[nbr_start[v]..nbr_start[v + 1]].sort_unstable();
    }
    Level { nv, pos, normal, area, nbr_start, nbr, border, ..Default::default() }
}

/// `prepare(mesh, {edge, faces})`: the work mesh. `edge` is s (the settled edge length; 0: none); `faces` the count asked
/// (to reduce a very dense source). The source triangles stay the surface the result is put on.
pub fn prepare(mesh: &Mesh, edge: f64, faces: f64) -> Option<Work> {
    let (spos, stri) = tris_of(mesh);
    let b = mesh.bounds()?;
    let size = js::or(js::max(js::max(b.max[0] - b.min[0], b.max[1] - b.min[1]), b.max[2] - b.min[2]), 1.0);
    let w = weld(&spos, &stri, 1e-9 * size);
    let (surface_pos, surface_tri) = (w.pos.clone(), w.tri.clone());
    let (mut pos, mut tri) = (w.pos, w.tri);
    if js::truthy(faces) && (tri.len() / 3) as f64 > 60.0 * faces {
        let ti: Vec<i32> = tri.iter().map(|&x| x as i32).collect();
        let r = decimate_tris(&pos, &ti, (40.0 * faces) as usize, &DecimateOpts::default());
        let c = weld(&r.pos, &r.tri.iter().map(|&x| x.max(0) as usize).collect::<Vec<_>>(), 1e-9 * size);
        pos = c.pos;
        tri = c.tri;
    }
    if js::truthy(edge) {
        let s = split_long(&pos, &tri, 0.35 * edge, 4e6);
        pos = s.0;
        tri = s.1;
    }
    let l = graph_of(pos, &tri);
    let mut surface_area = 0.0;
    for v in 0..l.nv {
        surface_area += l.area[v];
    }
    Some(Work { l, tri, size, surface_pos, surface_tri, surface_area })
}

/// One coarser level: each vertex paired with its nearest unpaired neighbour.
pub fn coarsen(l: &Level) -> Level {
    let (nv, pos, normal, area) = (l.nv, &l.pos, &l.normal, &l.area);
    let mut node = vec![-1i64; nv];
    let mut order: Vec<usize> = (0..nv).collect();
    js::sort_by(&mut order, |&a, &b| {
        let d = area[a] - area[b];
        if js::truthy(d) { d } else { a as f64 - b as f64 }
    });
    let mut nn = 0usize;
    let mut kids: Vec<i32> = vec![];
    for &v in &order {
        if node[v] >= 0 {
            continue;
        }
        let mut best: i64 = -1;
        let mut bd = f64::INFINITY;
        for k in l.nbr_start[v]..l.nbr_start[v + 1] {
            let j = l.nbr[k];
            if node[j] >= 0 {
                continue;
            }
            let d = js::hypot3(pos[v * 3] - pos[j * 3], pos[v * 3 + 1] - pos[j * 3 + 1], pos[v * 3 + 2] - pos[j * 3 + 2]);
            if d < bd {
                bd = d;
                best = j as i64;
            }
        }
        node[v] = nn as i64;
        if best >= 0 {
            node[best as usize] = nn as i64;
        }
        kids.extend([v as i32, best as i32]);
        nn += 1;
    }
    let mut p = vec![0.0_f64; nn * 3];
    let mut n = vec![0.0_f64; nn * 3];
    let mut ar = vec![0.0_f64; nn];
    for i in 0..nn {
        let a = kids[i * 2] as usize;
        let b = kids[i * 2 + 1];
        let wa = area[a];
        let wb = if b >= 0 { area[b as usize] } else { 0.0 };
        let ws = js::or(wa + wb, 1.0);
        for k in 0..3 {
            let pb = if b >= 0 { pos[b as usize * 3 + k] * wb } else { 0.0 };
            p[i * 3 + k] = (pos[a * 3 + k] * wa + pb) / ws;
            let nb = if b >= 0 { normal[b as usize * 3 + k] * wb } else { 0.0 };
            n[i * 3 + k] = normal[a * 3 + k] * wa + nb;
        }
        let ln = js::or(js::hypot3(n[i * 3], n[i * 3 + 1], n[i * 3 + 2]), 1.0);
        n[i * 3] /= ln;
        n[i * 3 + 1] /= ln;
        n[i * 3 + 2] /= ln;
        ar[i] = wa + wb;
    }
    let mut adj: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); nn];
    for v in 0..nv {
        for k in l.nbr_start[v]..l.nbr_start[v + 1] {
            let (a, b) = (node[v] as usize, node[l.nbr[k]] as usize);
            if a != b {
                adj[a].insert(b);
            }
        }
    }
    let mut ns = vec![0usize; nn + 1];
    for i in 0..nn {
        ns[i + 1] = ns[i] + adj[i].len();
    }
    let mut nb: Vec<usize> = Vec::with_capacity(ns[nn]);
    for set in &adj {
        nb.extend(set.iter().copied());
    }
    let mut border = vec![0u8; nn];
    for i in 0..nn {
        let a = kids[i * 2] as usize;
        let b = kids[i * 2 + 1];
        border[i] = u8::from(l.border[a] != 0 || (b >= 0 && l.border[b as usize] != 0));
    }
    Level { nv: nn, pos: p, normal: n, area: ar, nbr_start: ns, nbr: nb, border, child: kids, ..Default::default() }
}

/// The levels, finest first, until under about 200 nodes.
pub fn build_levels(work: &Work) -> Vec<Level> {
    let mut levels = vec![work.l.clone()];
    while levels[levels.len() - 1].nv > 200 {
        let c = coarsen(&levels[levels.len() - 1]);
        if c.nv as f64 > levels[levels.len() - 1].nv as f64 * 0.9 {
            break;
        }
        levels.push(c);
    }
    levels
}

/// Unit tangent: `v` with its normal part (the normal at `n[o..]`) taken off.
pub fn tangent(n: &[f64], o: usize, v: [f64; 3]) -> [f64; 3] {
    let d = v[0] * n[o] + v[1] * n[o + 1] + v[2] * n[o + 2];
    let mut x = v[0] - d * n[o];
    let mut y = v[1] - d * n[o + 1];
    let mut z = v[2] - d * n[o + 2];
    let l = js::hypot3(x, y, z);
    if l < 1e-12 {
        let ax = if n[o].abs() < 0.9 { 1.0 } else { 0.0 };
        let ay = if ax != 0.0 { 0.0 } else { 1.0 };
        x = ay * n[o + 2] - 0.0 * n[o + 1];
        y = 0.0 * n[o] - ax * n[o + 2];
        z = ax * n[o + 1] - ay * n[o];
        let l2 = js::or(js::hypot3(x, y, z), 1.0);
        return [x / l2, y / l2, z / l2];
    }
    [x / l, y / l, z / l]
}

/// A 3×3 linear system (Cramer); zero when the determinant vanishes.
pub fn solve3(m: &[f64; 9], r: &[f64; 3]) -> [f64; 3] {
    let [a, b, c, d, e, f, g, h, i] = *m;
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    if det.abs() < 1e-30 {
        return [0.0, 0.0, 0.0];
    }
    let inv = [
        (e * i - f * h),
        (c * h - b * i),
        (b * f - c * e),
        (f * g - d * i),
        (a * i - c * g),
        (c * d - a * f),
        (d * h - e * g),
        (b * g - a * h),
        (a * e - b * d),
    ];
    [
        (inv[0] * r[0] + inv[1] * r[1] + inv[2] * r[2]) / det,
        (inv[3] * r[0] + inv[4] * r[1] + inv[5] * r[2]) / det,
        (inv[6] * r[0] + inv[7] * r[1] + inv[8] * r[2]) / det,
    ]
}

/// The stronger curvature direction d (3 per vertex) and weight w (0…1) of every vertex of a level.
#[derive(Clone, Debug, Default)]
pub struct Curv {
    pub d: Vec<f64>,
    pub w: Vec<f64>,
}

fn frame_of(n: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let ux0 = if n[0].abs() < 0.9 { 1.0 } else { 0.0 };
    let uy0 = if ux0 != 0.0 { 0.0 } else { 1.0 };
    let (mut ux, mut uy, mut uz) = (uy0 * n[2], -ux0 * n[2], ux0 * n[1] - uy0 * n[0]);
    let ul = js::or(js::hypot3(ux, uy, uz), 1.0);
    ux /= ul;
    uy /= ul;
    uz /= ul;
    let v = [n[1] * uz - n[2] * uy, n[2] * ux - n[0] * uz, n[0] * uy - n[1] * ux];
    ([ux, uy, uz], v)
}

/// `curvature(L, reach, size)`.
pub fn curvature(l: &Level, reach: f64, size: f64) -> Curv {
    let (nv, pos, normal, ns, nbr) = (l.nv, &l.pos, &l.normal, &l.nbr_start, &l.nbr);
    let mut t = vec![0.0_f64; nv * 6];
    for i in 0..nv {
        let n = g3(normal, i);
        let (u, v) = frame_of(n);
        let (ux, uy, uz, vx, vy, vz) = (u[0], u[1], u[2], v[0], v[1], v[2]);
        let mut m = [0.0_f64; 9];
        let mut r = [0.0_f64; 3];
        for q in ns[i]..ns[i + 1] {
            let j = nbr[q];
            let (ex, ey, ez) = (pos[j * 3] - pos[i * 3], pos[j * 3 + 1] - pos[i * 3 + 1], pos[j * 3 + 2] - pos[i * 3 + 2]);
            let l2 = ex * ex + ey * ey + ez * ez;
            if l2 < 1e-30 {
                continue;
            }
            let k = -2.0 * (n[0] * ex + n[1] * ey + n[2] * ez) / l2;
            let mut tx = ex * ux + ey * uy + ez * uz;
            let mut ty = ex * vx + ey * vy + ez * vz;
            let tl = js::hypot2(tx, ty);
            if tl < 1e-12 {
                continue;
            }
            tx /= tl;
            ty /= tl;
            let f = [tx * tx, 2.0 * tx * ty, ty * ty];
            for rr in 0..3 {
                r[rr] += f[rr] * k;
                for c in 0..3 {
                    m[rr * 3 + c] += f[rr] * f[c];
                }
            }
        }
        for rr in 0..3 {
            m[rr * 3 + rr] += 1e-6;
        }
        let sol = solve3(&m, &r);
        let (a, b, c) = (sol[0], sol[1], sol[2]);
        t[i * 6] = a * ux * ux + 2.0 * b * ux * vx + c * vx * vx;
        t[i * 6 + 1] = a * uy * uy + 2.0 * b * uy * vy + c * vy * vy;
        t[i * 6 + 2] = a * uz * uz + 2.0 * b * uz * vz + c * vz * vz;
        t[i * 6 + 3] = a * ux * uy + b * (ux * vy + uy * vx) + c * vx * vy;
        t[i * 6 + 4] = a * ux * uz + b * (ux * vz + uz * vx) + c * vx * vz;
        t[i * 6 + 5] = a * uy * uz + b * (uy * vz + uz * vy) + c * vy * vz;
    }
    let mut me = 0.0;
    let mut mc = 0.0;
    for i in 0..nv {
        for q in ns[i]..ns[i + 1] {
            let j = nbr[q];
            me += js::hypot3(pos[i * 3] - pos[j * 3], pos[i * 3 + 1] - pos[j * 3 + 1], pos[i * 3 + 2] - pos[j * 3 + 2]);
            mc += 1.0;
        }
    }
    me = if js::truthy(mc) { me / mc } else { 1.0 };
    let rounds = js::max(1.0, js::min(6.0, js::round(reach / js::or(me, 1.0))));
    let rounds = if rounds.is_nan() { 0 } else { rounds as usize };
    let mut a = t;
    let mut b = vec![0.0_f64; nv * 6];
    for _ in 0..rounds {
        for i in 0..nv {
            let cnt = (ns[i + 1] - ns[i] + 1) as f64;
            for k in 0..6 {
                let mut s = a[i * 6 + k];
                for q in ns[i]..ns[i + 1] {
                    s += a[nbr[q] * 6 + k];
                }
                b[i * 6 + k] = s / cnt;
            }
        }
        std::mem::swap(&mut a, &mut b);
    }
    let mut d = vec![0.0_f64; nv * 3];
    let mut w = vec![0.0_f64; nv];
    for i in 0..nv {
        let n = g3(normal, i);
        let (u, v) = frame_of(n);
        let (ux, uy, uz, vx, vy, vz) = (u[0], u[1], u[2], v[0], v[1], v[2]);
        let mul = |px: f64, py: f64, pz: f64| {
            [
                a[i * 6] * px + a[i * 6 + 3] * py + a[i * 6 + 4] * pz,
                a[i * 6 + 3] * px + a[i * 6 + 1] * py + a[i * 6 + 5] * pz,
                a[i * 6 + 4] * px + a[i * 6 + 5] * py + a[i * 6 + 2] * pz,
            ]
        };
        let mu = mul(ux, uy, uz);
        let mv = mul(vx, vy, vz);
        let aa = mu[0] * ux + mu[1] * uy + mu[2] * uz;
        let bb = mu[0] * vx + mu[1] * vy + mu[2] * vz;
        let cc = mv[0] * vx + mv[1] * vy + mv[2] * vz;
        let tr = (aa + cc) / 2.0;
        let df = js::hypot2((aa - cc) / 2.0, bb);
        let (k1, k2) = (tr + df, tr - df);
        let th = 0.5 * (2.0 * bb).jatan2(aa - cc);
        let big = k1.abs() >= k2.abs();
        let ang = if big { th } else { th + core::f64::consts::PI / 2.0 };
        let (ca, sa) = (ang.jcos(), ang.jsin());
        d[i * 3] = ca * ux + sa * vx;
        d[i * 3 + 1] = ca * uy + sa * vy;
        d[i * 3 + 2] = ca * uz + sa * vz;
        w[i] = js::min(1.0, (k1 - k2).abs() * size / 2.0);
    }
    Curv { d, w }
}

const FIXED_WEIGHT: f64 = 3.0;

/// One smoothing sweep of the crosses of a level (Gauss-Seidel, seeded order). `fixed`: 1 = never changed.
pub fn sweep_cross(l: &Level, o: &mut [f64], fixed: &[u8], dcur: &[f64], wcur: &[f64], order: &[usize], pull: f64) {
    let (normal, ns, nbr) = (&l.normal, &l.nbr_start, &l.nbr);
    for &i in order {
        if fixed[i] != 0 {
            continue;
        }
        let n = g3(normal, i);
        let (mut sx, mut sy, mut sz) = (o[i * 3], o[i * 3 + 1], o[i * 3 + 2]);
        for q in ns[i]..ns[i + 1] {
            let j = nbr[q];
            let (_, turned) = turn_match([sx, sy, sz], g3(o, j), g3(normal, j));
            let wt = if fixed[j] != 0 { FIXED_WEIGHT } else { 1.0 };
            sx += turned[0] * wt;
            sy += turned[1] * wt;
            sz += turned[2] * wt;
        }
        if wcur[i] > 0.0 {
            let deg = (ns[i + 1] - ns[i]) as f64;
            let (_, turned) = turn_match([sx, sy, sz], g3(dcur, i), n);
            let f = pull * deg * wcur[i];
            sx += turned[0] * f;
            sy += turned[1] * f;
            sz += turned[2] * f;
        }
        let dd = sx * n[0] + sy * n[1] + sz * n[2];
        sx -= dd * n[0];
        sy -= dd * n[1];
        sz -= dd * n[2];
        let l = js::hypot3(sx, sy, sz);
        if l > 1e-12 {
            o[i * 3] = sx / l;
            o[i * 3 + 1] = sy / l;
            o[i * 3 + 2] = sz / l;
        }
    }
}

/// A segment (a guide or an edge to follow): two points in the mesh's space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
    pub a: [f64; 3],
    pub b: [f64; 3],
}

/// What `cross_field` is given (`crossField(work, {edge, guides, sharpEdges, seed, pull})`).
#[derive(Clone, Debug)]
pub struct FieldOpts<'a> {
    pub edge: f64,
    pub guides: &'a [Seg],
    pub sharp_edges: &'a [Seg],
    pub seed: f64,
    pub pull: f64,
}

/// The cross field and what it was made from.
#[derive(Clone, Debug, Default)]
pub struct Field {
    /// The finest level's crosses.
    pub dir: Vec<f64>,
    /// Pinned flags of every level (`fixed_` in the JS); `fixed[0]` is the finest.
    pub fixed: Vec<Vec<u8>>,
    pub singular: usize,
    pub levels: Vec<Level>,
    pub fix_dir: Vec<Vec<f64>>,
    pub curv: Vec<Curv>,
}

struct Pins {
    f0: Vec<u8>,
    fd: Vec<f64>,
    fp0: Vec<f64>,
}
impl Pins {
    fn set_fix(&mut self, normal: &[f64], v: usize, d: [f64; 3], at: Option<[f64; 3]>) {
        let t = tangent(normal, v * 3, d);
        if self.f0[v] != 0 {
            let dt = (self.fd[v * 3] * t[0] + self.fd[v * 3 + 1] * t[1] + self.fd[v * 3 + 2] * t[2]).abs();
            let ang = js::min(1.0, dt).jacos();
            let off = js::min(ang, core::f64::consts::PI / 2.0 - ang);
            if off > 20.0 * core::f64::consts::PI / 180.0 {
                self.f0[v] = 2;
            }
            return;
        }
        self.f0[v] = 1;
        self.fd[v * 3..v * 3 + 3].copy_from_slice(&t);
        if let Some(a) = at {
            self.fp0[v * 3..v * 3 + 3].copy_from_slice(&a);
        }
    }
}

fn on_seg(l0: &Level, seg: &Seg, v: usize) -> [f64; 3] {
    let (a, b) = (seg.a, seg.b);
    let (ex, ey, ez) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    let l2 = js::or(ex * ex + ey * ey + ez * ez, 1.0);
    let t =
        js::max(0.0, js::min(1.0, ((l0.pos[v * 3] - a[0]) * ex + (l0.pos[v * 3 + 1] - a[1]) * ey + (l0.pos[v * 3 + 2] - a[2]) * ez) / l2));
    [a[0] + ex * t, a[1] + ey * t, a[2] + ez * t]
}

/// `crossField(work, opts)`: the cross field (see the module notes).
pub fn cross_field(work: &Work, opts: &FieldOpts) -> Field {
    let mut rand = rng(opts.seed);
    let mut levels = build_levels(work);
    let nl = levels.len();
    let edge = opts.edge;
    let n0 = work.l.nv;
    let mut pins = Pins { f0: vec![0u8; n0], fd: vec![0.0; n0 * 3], fp0: work.l.pos.clone() };
    {
        let l0 = &work.l;
        for v in 0..n0 {
            if l0.border[v] == 0 {
                continue;
            }
            let (mut bx, mut by, mut bz, mut c) = (0.0, 0.0, 0.0, 0usize);
            let mut first: Option<[f64; 3]> = None;
            for q in l0.nbr_start[v]..l0.nbr_start[v + 1] {
                let j = l0.nbr[q];
                if l0.border[j] == 0 {
                    continue;
                }
                let (mut ex, mut ey, mut ez) =
                    (l0.pos[j * 3] - l0.pos[v * 3], l0.pos[j * 3 + 1] - l0.pos[v * 3 + 1], l0.pos[j * 3 + 2] - l0.pos[v * 3 + 2]);
                let l = js::or(js::hypot3(ex, ey, ez), 1.0);
                ex /= l;
                ey /= l;
                ez /= l;
                let f = *first.get_or_insert([ex, ey, ez]);
                let sg = if ex * f[0] + ey * f[1] + ez * f[2] < 0.0 { -1.0 } else { 1.0 };
                bx += sg * ex;
                by += sg * ey;
                bz += sg * ez;
                c += 1;
            }
            if c != 0 {
                let bl = js::or(js::hypot3(bx, by, bz), 1.0);
                let mut straight = true;
                for q in l0.nbr_start[v]..l0.nbr_start[v + 1] {
                    let j = l0.nbr[q];
                    if l0.border[j] == 0 {
                        continue;
                    }
                    let (ex, ey, ez) =
                        (l0.pos[j * 3] - l0.pos[v * 3], l0.pos[j * 3 + 1] - l0.pos[v * 3 + 1], l0.pos[j * 3 + 2] - l0.pos[v * 3 + 2]);
                    if (ex * bx + ey * by + ez * bz).abs() / (js::or(js::hypot3(ex, ey, ez), 1.0) * bl)
                        < (20.0 * core::f64::consts::PI / 180.0).jcos()
                    {
                        straight = false;
                    }
                }
                if straight {
                    pins.set_fix(&l0.normal, v, [bx, by, bz], None);
                }
            }
        }
        if !opts.sharp_edges.is_empty() || !opts.guides.is_empty() {
            let ti: Vec<i32> = work.tri.iter().map(|&x| x as i32).collect();
            let near = NearestOnTris::new(&l0.pos, &ti);
            let all: Vec<Seg> = opts.guides.iter().chain(opts.sharp_edges.iter()).copied().collect();
            for g in &all {
                let d = [g.b[0] - g.a[0], g.b[1] - g.a[1], g.b[2] - g.a[2]];
                let l = js::hypot3(d[0], d[1], d[2]);
                if l < 1e-12 {
                    continue;
                }
                let steps = js::max(1.0, (l / (js::or(edge, l) / 4.0)).ceil());
                let ew = js::or(edge, l) * 0.3;
                let l2 = l * l;
                for v in 0..n0 {
                    let t = js::max(
                        0.0,
                        js::min(
                            1.0,
                            ((l0.pos[v * 3] - g.a[0]) * d[0] + (l0.pos[v * 3 + 1] - g.a[1]) * d[1] + (l0.pos[v * 3 + 2] - g.a[2]) * d[2])
                                / l2,
                        ),
                    );
                    if js::hypot3(
                        l0.pos[v * 3] - g.a[0] - d[0] * t,
                        l0.pos[v * 3 + 1] - g.a[1] - d[1] * t,
                        l0.pos[v * 3 + 2] - g.a[2] - d[2] * t,
                    ) <= ew
                    {
                        let at = on_seg(l0, g, v);
                        pins.set_fix(&l0.normal, v, d, Some(at));
                    }
                }
                let nsteps = if steps.is_finite() { steps as usize } else { 0 };
                for k in 0..=nsteps {
                    let kf = k as f64;
                    let p = [g.a[0] + d[0] * kf / steps, g.a[1] + d[1] * kf / steps, g.a[2] + d[2] * kf / steps];
                    if let Some(r) = near.nearest(p) {
                        for kk in 0..3 {
                            let v = work.tri[r.t * 3 + kk];
                            let at = on_seg(l0, g, v);
                            pins.set_fix(&l0.normal, v, d, Some(at));
                        }
                    }
                }
            }
        }
    }
    for v in 0..n0 {
        if pins.f0[v] == 2 {
            pins.f0[v] = 0;
        }
    }
    let mut fixed: Vec<Vec<u8>> = vec![pins.f0];
    let mut fix_dir: Vec<Vec<f64>> = vec![pins.fd];
    levels[0].fix_pos = pins.fp0;
    for l in 1..nl {
        let lv = &levels[l];
        let mut f = vec![0u8; lv.nv];
        let mut d = vec![0.0_f64; lv.nv * 3];
        for i in 0..lv.nv {
            for k in 0..2 {
                let c = lv.child[i * 2 + k];
                if c < 0 {
                    continue;
                }
                let c = c as usize;
                if fixed[l - 1][c] != 0 {
                    f[i] = 1;
                    d[i * 3..i * 3 + 3].copy_from_slice(&fix_dir[l - 1][c * 3..c * 3 + 3]);
                    break;
                }
            }
            if f[i] != 0 {
                let t = tangent(&lv.normal, i * 3, [d[i * 3], d[i * 3 + 1], d[i * 3 + 2]]);
                d[i * 3..i * 3 + 3].copy_from_slice(&t);
            }
        }
        fixed.push(f);
        fix_dir.push(d);
    }
    let reach = js::or(edge, 0.1);
    let curv: Vec<Curv> = levels.iter().map(|lv| curvature(lv, reach, work.size)).collect();
    let mut o: Vec<f64> = vec![];
    for l in (0..nl).rev() {
        let n = levels[l].nv;
        let cv = &curv[l];
        let mut cur = vec![0.0_f64; n * 3];
        if l == nl - 1 {
            let lv = &levels[l];
            let mut done = vec![false; n];
            let mut queue: Vec<usize> = vec![];
            for i in 0..n {
                if fixed[l][i] != 0 {
                    cur[i * 3..i * 3 + 3].copy_from_slice(&fix_dir[l][i * 3..i * 3 + 3]);
                    done[i] = true;
                    queue.push(i);
                }
            }
            for i in 0..n {
                if !done[i] && cv.w[i] > 0.5 {
                    let t = tangent(&lv.normal, i * 3, [cv.d[i * 3], cv.d[i * 3 + 1], cv.d[i * 3 + 2]]);
                    cur[i * 3..i * 3 + 3].copy_from_slice(&t);
                    done[i] = true;
                    queue.push(i);
                }
            }
            for start in 0..n {
                if queue.is_empty() && !done[start] {
                    let rv = [rand.next() - 0.5, rand.next() - 0.5, rand.next() - 0.5];
                    let t = tangent(&lv.normal, start * 3, rv);
                    cur[start * 3..start * 3 + 3].copy_from_slice(&t);
                    done[start] = true;
                    queue.push(start);
                }
                let mut qi = 0;
                while qi < queue.len() {
                    let i = queue[qi];
                    qi += 1;
                    for q in lv.nbr_start[i]..lv.nbr_start[i + 1] {
                        let j = lv.nbr[q];
                        if done[j] {
                            continue;
                        }
                        let t = tangent(&lv.normal, j * 3, [cur[i * 3], cur[i * 3 + 1], cur[i * 3 + 2]]);
                        cur[j * 3..j * 3 + 3].copy_from_slice(&t);
                        done[j] = true;
                        queue.push(j);
                    }
                }
                queue.clear();
            }
        } else {
            let par = &levels[l + 1];
            for i in 0..par.nv {
                for k in 0..2 {
                    let c = par.child[i * 2 + k];
                    if c < 0 {
                        continue;
                    }
                    let c = c as usize;
                    let t = tangent(&levels[l].normal, c * 3, [o[i * 3], o[i * 3 + 1], o[i * 3 + 2]]);
                    cur[c * 3..c * 3 + 3].copy_from_slice(&t);
                }
            }
        }
        for i in 0..n {
            if fixed[l][i] != 0 {
                cur[i * 3..i * 3 + 3].copy_from_slice(&fix_dir[l][i * 3..i * 3 + 3]);
            }
        }
        let order = shuffled(n, &mut rand);
        let sweeps = if l == 0 { 20.0 } else { js::max(6.0, js::min(400.0, js::round(60000.0 / n as f64))) };
        let total = sweeps as usize + if l == 0 { 6 } else { 0 };
        for _ in 0..total {
            sweep_cross(&levels[l], &mut cur, &fixed[l], &cv.d, &cv.w, &order, opts.pull);
        }
        levels[l].o = cur.clone();
        o = cur;
    }
    let mut singular = 0usize;
    for t in 0..work.tri.len() / 3 {
        let (a, b, c) = (work.tri[t * 3], work.tri[t * 3 + 1], work.tri[t * 3 + 2]);
        let seq = [a, b, c, a];
        let mut sum = 0usize;
        for k in 0..3 {
            let (i, j) = (seq[k], seq[k + 1]);
            let (kk, _) = turn_match(g3(&o, i), g3(&o, j), g3(&work.l.normal, j));
            sum += kk;
        }
        if sum % 4 != 0 {
            singular += 1;
        }
    }
    Field { dir: o, fixed, singular, levels, fix_dir, curv }
}
