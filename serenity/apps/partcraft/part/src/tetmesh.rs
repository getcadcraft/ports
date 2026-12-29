//! tetmesh.js (0.17.0), second half: the graded size field, the BCC background lattice, conforming longest-edge bisection,
//! isosurface stuffing, the boundary finish (snapping and exact-surface projection), interior smoothing and the quadratic
//! (T10) conversion. The BVH, exact-face projection and tet quality measures are in [`crate::tetmesh_bvh`].
//!
//! Spec gaps against the JS: the `onProgress` callback, a caller-supplied `bvh` / `field` / `sizeScale` option are not
//! offered (the mesher builds its own); the elapsed time is real milliseconds; a lattice of more than 2e7 cubes is refused
//! with the "too many" message where the JS would run out of memory.

use crate::i18n::t;
use crate::js;
use crate::surfaces::curvature_radius_with;
use crate::tetmesh_bvh::{
    Bvh, Face, Mesh, MeshQuality, Projectors, V3, exact_face, mesh_quality, project_to_faces, tet_quality, tet_volume,
};
use std::collections::{HashMap, HashSet};
use std::time::Instant;

const ALPHA_LONG: f64 = 0.24999;
const ALPHA_SHORT: f64 = 0.41189;
const ALPHA_MID: f64 = 0.33;

fn ekey(a: usize, b: usize) -> u64 {
    let (a, b) = (a as u64, b as u64);
    if a < b { a * 67108864 + b } else { b * 67108864 + a }
}

fn pv(p: &[f64], i: usize) -> f64 {
    p.get(i).copied().unwrap_or(f64::NAN)
}

fn dist(p: &[f64], a: usize, b: usize) -> f64 {
    js::hypot3(pv(p, 3 * a) - pv(p, 3 * b), pv(p, 3 * a + 1) - pv(p, 3 * b + 1), pv(p, 3 * a + 2) - pv(p, 3 * b + 2))
}

fn en_us(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

// ───────────────────────────────────────────────────────────────────────────────────── size field

/// The options of `sizeField` and `tetMesh`.
#[derive(Clone, Debug)]
pub struct Opts {
    /// Target element size.
    pub h: f64,
    /// Size ÷ radius of curvature (default 0.5).
    pub curv: f64,
    /// Elements through a wall (2).
    pub thick: f64,
    /// Size growth per length (0.5).
    pub grade: f64,
    /// Levels below h the floor lies (3: h/8).
    pub levels: f64,
    /// Largest tet count (0 or unset: 400 000).
    pub max_tets: usize,
    /// Re-stuffing passes at chamfers (3).
    pub feature_passes: usize,
    /// Snap boundary vertices to B-rep edges (true).
    pub snap: bool,
    /// Refine even with no size samples.
    pub force_refine: bool,
}

impl Opts {
    pub fn new(h: f64) -> Opts {
        Opts { h, curv: 0.5, thick: 2.0, grade: 0.5, levels: 3.0, max_tets: 0, feature_passes: 3, snap: true, force_refine: false }
    }
}

/// The target element size at any point (a graded grid of cell h/2 over the box).
#[derive(Clone, Debug)]
pub struct SizeField {
    pub h: f64,
    pub floor: f64,
    pub samples: usize,
    pub grid: Vec<f64>,
    pub dims: [usize; 3],
    pub origin: V3,
    pub cell: f64,
    grade: f64,
}

type Sample = [f64; 4];

impl SizeField {
    fn idx(&self, i: usize, j: usize, k: usize) -> usize {
        i + self.dims[0] * (j + self.dims[1] * k)
    }

    fn put(&mut self, list: &[Sample]) {
        let [nx, ny, nz] = self.dims;
        for &[x, y, z, s] in list {
            let (fi, fj, fk) = (
                js::round((x - self.origin[0]) / self.cell),
                js::round((y - self.origin[1]) / self.cell),
                js::round((z - self.origin[2]) / self.cell),
            );
            if fi.is_nan()
                || fj.is_nan()
                || fk.is_nan()
                || fi < 0.0
                || fj < 0.0
                || fk < 0.0
                || fi >= nx as f64
                || fj >= ny as f64
                || fk >= nz as f64
            {
                continue;
            }
            let (i, j, k) = (fi as usize, fj as usize, fk as usize);
            let dd = js::hypot3(
                x - (self.origin[0] + i as f64 * self.cell),
                y - (self.origin[1] + j as f64 * self.cell),
                z - (self.origin[2] + k as f64 * self.cell),
            );
            let v = s + self.grade * dd;
            let at = self.idx(i, j, k);
            if v < self.grid[at] {
                self.grid[at] = js::max(self.floor, v);
            }
        }
    }

    fn sweep(&mut self) {
        let [nx, ny, nz] = self.dims;
        let mut fwd: Vec<(isize, isize, isize, f64)> = Vec::new();
        let mut bwd: Vec<(isize, isize, isize, f64)> = Vec::new();
        for dk in -1isize..=1 {
            for dj in -1isize..=1 {
                for di in -1isize..=1 {
                    if di != 0 || dj != 0 || dk != 0 {
                        let w = self.grade * self.cell * js::hypot3(di as f64, dj as f64, dk as f64);
                        if dk < 0 || (dk == 0 && (dj < 0 || (dj == 0 && di < 0))) {
                            fwd.push((di, dj, dk, w));
                        } else {
                            bwd.push((di, dj, dk, w));
                        }
                    }
                }
            }
        }
        let step = |g: &mut Vec<f64>, i: usize, j: usize, k: usize, nb: &[(isize, isize, isize, f64)]| {
            let at = i + nx * (j + ny * k);
            let mut v = g[at];
            for &(a, b, c, w) in nb {
                let (ii, jj, kk) = (i as isize + a, j as isize + b, k as isize + c);
                if ii < 0 || jj < 0 || kk < 0 || ii >= nx as isize || jj >= ny as isize || kk >= nz as isize {
                    continue;
                }
                let u = g[ii as usize + nx * (jj as usize + ny * kk as usize)] + w;
                if u < v {
                    v = u;
                }
            }
            g[at] = v;
        };
        for _pass in 0..2 {
            for k in 0..nz {
                for j in 0..ny {
                    for i in 0..nx {
                        step(&mut self.grid, i, j, k, &fwd);
                    }
                }
            }
            for k in (0..nz).rev() {
                for j in (0..ny).rev() {
                    for i in (0..nx).rev() {
                        step(&mut self.grid, i, j, k, &bwd);
                    }
                }
            }
        }
    }

    /// The size wanted at p.
    pub fn at(&self, p: V3) -> f64 {
        let [nx, ny, nz] = self.dims;
        let f = [(p[0] - self.origin[0]) / self.cell, (p[1] - self.origin[1]) / self.cell, (p[2] - self.origin[2]) / self.cell];
        let lim = [nx - 2, ny - 2, nz - 2];
        let mut ijk = [0usize; 3];
        for a in 0..3 {
            let c = js::max(0.0, js::min(lim[a] as f64, f[a].floor()));
            if c.is_nan() {
                return self.h;
            }
            ijk[a] = c as usize;
        }
        let mut v = self.h;
        for c in 0..8usize {
            let ii = (nx - 1).min(ijk[0] + (c & 1));
            let jj = (ny - 1).min(ijk[1] + ((c >> 1) & 1));
            let kk = (nz - 1).min(ijk[2] + ((c >> 2) & 1));
            let g = self.grid[self.idx(ii, jj, kk)];
            if g < v {
                v = g;
            }
        }
        v
    }

    /// `field.scale(f)`: every grid value replaced by f(value, index), kept between the floor and h.
    pub fn scale(&mut self, f: &dyn Fn(f64, usize) -> f64) {
        for i in 0..self.grid.len() {
            self.grid[i] = js::max(self.floor, js::min(self.h, f(self.grid[i], i)));
        }
    }

    /// `field.add(list)`: more samples [x, y, z, size], graded like the first.
    pub fn add(&mut self, list: &[Sample]) {
        self.put(list);
        if !list.is_empty() {
            self.samples += list.len();
            self.sweep();
        }
    }
}

fn face_of(mesh: &Mesh, faces: &[Face], t: usize) -> Option<usize> {
    let f = *mesh.tri_face.as_ref()?.get(t)?;
    if f < 0 || (f as usize) >= faces.len() { None } else { Some(f as usize) }
}

/// `sizeField(mesh, bvh, opts)`.
pub fn size_field(mesh: &Mesh, bvh: &Bvh, faces: &[Face], projs: &mut Projectors, o: &Opts) -> Result<SizeField, String> {
    let (h, curv, thick, grade, levels) = (o.h, o.curv, o.thick, o.grade, o.levels);
    let p = &mesh.positions;
    let ix = &mesh.indices;
    let nt = ix.len() / 3;
    let floor = h / js::pow(2.0, levels);
    let mut samples: Vec<Sample> = Vec::new();
    let cen = |t: usize| -> V3 {
        let (a, b, c) = (3 * ix[3 * t], 3 * ix[3 * t + 1], 3 * ix[3 * t + 2]);
        [
            (pv(p, a) + pv(p, b) + pv(p, c)) / 3.0,
            (pv(p, a + 1) + pv(p, b + 1) + pv(p, c + 1)) / 3.0,
            (pv(p, a + 2) + pv(p, b + 2) + pv(p, c + 2)) / 3.0,
        ]
    };
    let surf_of = |t: usize| -> Option<usize> { face_of(mesh, faces, t).filter(|&f| faces[f].surf.is_some()) };
    if curv > 0.0 && mesh.tri_face.is_some() {
        let mut memo: HashMap<usize, f64> = HashMap::new();
        for t in 0..nt {
            let Some(fi) = surf_of(t) else { continue };
            let c = cen(t);
            let Some(s) = faces[fi].surf.as_ref() else { continue };
            let is_round = matches!(s.type_name(), "sphere" | "torus");
            let r = if is_round {
                match memo.get(&fi) {
                    Some(&r) => r,
                    None => {
                        let r = match projs.get(faces, fi) {
                            Some(pj) => curvature_radius_with(pj, c, 0.0),
                            None => f64::NAN,
                        };
                        memo.insert(fi, r);
                        r
                    }
                }
            } else {
                match projs.get(faces, fi) {
                    Some(pj) => curvature_radius_with(pj, c, js::max(1e-6 * bvh.diag, 0.05 * h)),
                    None => f64::NAN,
                }
            };
            let sz = r * curv;
            if sz < h {
                samples.push([c[0], c[1], c[2], js::max(floor, sz)]);
            }
        }
    }
    if curv > 0.0 {
        let mut edges: HashMap<u64, isize> = HashMap::new();
        for t in 0..nt {
            for k in 0..3 {
                let (a, b) = (ix[3 * t + k], ix[3 * t + (k + 1) % 3]);
                let key = ekey(a, b);
                match edges.get(&key).copied() {
                    None => {
                        edges.insert(key, t as isize);
                    }
                    Some(o) if o >= 0 => {
                        edges.insert(key, -1);
                        let o = o as usize;
                        if let Some(tf) = &mesh.tri_face {
                            if tf.get(o) != tf.get(t) {
                                continue;
                            }
                        }
                        if surf_of(t).is_some() {
                            continue;
                        }
                        let (n1, n2) = (bvh.tri_n(o), bvh.tri_n(t));
                        let ang = js::acos(js::max(-1.0, js::min(1.0, n1[0] * n2[0] + n1[1] * n2[1] + n1[2] * n2[2])));
                        if ang < 1e-3 {
                            continue;
                        }
                        let (c1, c2) = (cen(o), cen(t));
                        let r = js::hypot3(c1[0] - c2[0], c1[1] - c2[1], c1[2] - c2[2]) / ang;
                        let s = r * curv;
                        if s < h {
                            samples.push([
                                (pv(p, 3 * a) + pv(p, 3 * b)) / 2.0,
                                (pv(p, 3 * a + 1) + pv(p, 3 * b + 1)) / 2.0,
                                (pv(p, 3 * a + 2) + pv(p, 3 * b + 2)) / 2.0,
                                js::max(floor, s),
                            ]);
                        }
                    }
                    Some(_) => {}
                }
            }
        }
    }
    if thick > 0.0 {
        for t in 0..nt {
            let (c, n, eps) = (cen(t), bvh.tri_n(t), 1e-7 * bvh.diag);
            for sgn in [-1.0, 1.0] {
                let org = [c[0] + sgn * eps * n[0], c[1] + sgn * eps * n[1], c[2] + sgn * eps * n[2]];
                let d = [sgn * n[0] * h * 2.0 * thick, sgn * n[1] * h * 2.0 * thick, sgn * n[2] * h * 2.0 * thick];
                let mut best = f64::INFINITY;
                bvh.walk(org, d, 0.0, 1.0, &mut |tt, _k, th| {
                    if tt == t {
                        return false;
                    }
                    let m = bvh.tri_n(tt);
                    if m[0] * n[0] + m[1] * n[1] + m[2] * n[2] < -0.5 && th < best {
                        best = th;
                    }
                    false
                });
                if best == f64::INFINITY {
                    continue;
                }
                let dist = best * h * 2.0 * thick;
                let s = if sgn < 0.0 { dist / thick } else { dist / 1.5 };
                if s < h {
                    samples.push([c[0], c[1], c[2], js::max(floor, s)]);
                }
            }
        }
    }
    let (bmin, bmax) = bvh.bbox.ok_or_else(|| t("study.tet.no_surface", &[]))?;
    let cell = h / 2.0;
    let pad = 2.0;
    let origin = [bmin[0] - pad * cell, bmin[1] - pad * cell, bmin[2] - pad * cell];
    let mut dims = [0usize; 3];
    for a in 0..3 {
        let d = js::max(1.0, ((bmax[a] - bmin[a]) / cell).ceil() + 2.0 * pad + 1.0);
        if !(d < 4096.0) {
            return Err(t("study.mesh.too_many", &[]));
        }
        dims[a] = d as usize;
    }
    if dims[0] * dims[1] * dims[2] > 100_000_000 {
        return Err(t("study.mesh.too_many", &[]));
    }
    let mut field = SizeField { h, floor, samples: samples.len(), grid: vec![h; dims[0] * dims[1] * dims[2]], dims, origin, cell, grade };
    field.put(&samples);
    if !samples.is_empty() {
        field.sweep();
    }
    Ok(field)
}

// ───────────────────────────────────────────────────────────────────────────────────── lattice

/// A growable store of points.
#[derive(Clone, Debug, Default)]
pub struct Pts {
    pub a: Vec<f64>,
    pub n: usize,
}

impl Pts {
    pub fn new() -> Pts {
        Pts { a: Vec::new(), n: 0 }
    }
    pub fn push(&mut self, x: f64, y: f64, z: f64) -> usize {
        self.a.extend_from_slice(&[x, y, z]);
        self.n += 1;
        self.n - 1
    }
    pub fn get(&self, i: usize) -> V3 {
        [pv(&self.a, 3 * i), pv(&self.a, 3 * i + 1), pv(&self.a, 3 * i + 2)]
    }
}

/// A BCC lattice over a box.
pub struct Lattice {
    pub pts: Pts,
    pub tets: Vec<usize>,
    pub spacing: V3,
    pub cubes: [usize; 3],
}

/// `bccLattice(bbox, h)`: the box padded one cube; spacing ≤ h.
pub fn bcc_lattice(bmin: V3, bmax: V3, h: f64) -> Result<Lattice, String> {
    let l = [bmax[0] - bmin[0], bmax[1] - bmin[1], bmax[2] - bmin[2]];
    let lmin = js::max(js::min(js::min(l[0], l[1]), l[2]), 1e-9 * js::max(js::max(l[0], l[1]), l[2]));
    let s0 = lmin / (lmin / h - 1e-9).ceil();
    let s = if s0 >= h / 2.0 { s0 } else { h };
    let mut n = [0usize; 3];
    let mut sp = [0.0; 3];
    for a in 0..3 {
        let k = js::max(1.0, js::round(l[a] / s));
        let nn = if (l[a] / (k * s) - 1.0).abs() <= 0.08 { k } else { (l[a] / s).ceil() };
        if !(nn >= 0.0 && nn < 1e6) {
            return Err(t("study.mesh.too_many", &[]));
        }
        n[a] = nn as usize;
        let v = if (l[a] / (nn * s) - 1.0).abs() <= 0.08 { l[a] / nn } else { s };
        sp[a] = if v != 0.0 && !v.is_nan() { v } else { s };
    }
    if (n[0] + 3) as f64 * (n[1] + 3) as f64 * (n[2] + 3) as f64 > 2e7 {
        return Err(t("study.mesh.too_many", &[]));
    }
    let nc = [n[0] + 3, n[1] + 3, n[2] + 3];
    let cc = [n[0] + 2, n[1] + 2, n[2] + 2];
    let mut pts = Pts::new();
    let corner = |i: isize, j: isize, k: isize| -> usize { (i + 1) as usize + nc[0] * ((j + 1) as usize + nc[1] * (k + 1) as usize) };
    let ni = [n[0] as isize, n[1] as isize, n[2] as isize];
    for k in -1..=ni[2] + 1 {
        for j in -1..=ni[1] + 1 {
            for i in -1..=ni[0] + 1 {
                pts.push(bmin[0] + i as f64 * sp[0], bmin[1] + j as f64 * sp[1], bmin[2] + k as f64 * sp[2]);
            }
        }
    }
    let c0 = pts.n;
    let centre = |i: isize, j: isize, k: isize| -> usize { c0 + (i + 1) as usize + cc[0] * ((j + 1) as usize + cc[1] * (k + 1) as usize) };
    for k in -1..=ni[2] {
        for j in -1..=ni[1] {
            for i in -1..=ni[0] {
                pts.push(bmin[0] + (i as f64 + 0.5) * sp[0], bmin[1] + (j as f64 + 0.5) * sp[1], bmin[2] + (k as f64 + 0.5) * sp[2]);
            }
        }
    }
    let mut tets: Vec<usize> = Vec::new();
    let mut add = |pts: &Pts, a: usize, b: usize, c: usize, d: usize| {
        if tet_volume(&pts.a, a, b, c, d) < 0.0 {
            tets.extend_from_slice(&[a, b, d, c]);
        } else {
            tets.extend_from_slice(&[a, b, c, d]);
        }
    };
    for k in -1..=ni[2] {
        for j in -1..=ni[1] {
            for i in -1..=ni[0] {
                let c1 = centre(i, j, k);
                if i < ni[0] {
                    let c2 = centre(i + 1, j, k);
                    let q = [corner(i + 1, j, k), corner(i + 1, j + 1, k), corner(i + 1, j + 1, k + 1), corner(i + 1, j, k + 1)];
                    for m in 0..4 {
                        add(&pts, c1, c2, q[m], q[(m + 1) % 4]);
                    }
                }
                if j < ni[1] {
                    let c2 = centre(i, j + 1, k);
                    let q = [corner(i, j + 1, k), corner(i + 1, j + 1, k), corner(i + 1, j + 1, k + 1), corner(i, j + 1, k + 1)];
                    for m in 0..4 {
                        add(&pts, c1, c2, q[m], q[(m + 1) % 4]);
                    }
                }
                if k < ni[2] {
                    let c2 = centre(i, j, k + 1);
                    let q = [corner(i, j, k + 1), corner(i + 1, j, k + 1), corner(i + 1, j + 1, k + 1), corner(i, j + 1, k + 1)];
                    for m in 0..4 {
                        add(&pts, c1, c2, q[m], q[(m + 1) % 4]);
                    }
                }
            }
        }
    }
    Ok(Lattice { pts, tets, spacing: sp, cubes: n })
}

// ───────────────────────────────────────────────────────────────────────────────────── bisection

const PAIRS: [[usize; 2]; 6] = [[0, 1], [0, 2], [0, 3], [1, 2], [1, 3], [2, 3]];

fn q2(a: &[f64], i: usize, j: usize) -> f64 {
    (pv(a, 3 * i) - pv(a, 3 * j)).powi(2) + (pv(a, 3 * i + 1) - pv(a, 3 * j + 1)).powi(2) + (pv(a, 3 * i + 2) - pv(a, 3 * j + 2)).powi(2)
}

fn longest(pts: &Pts, t: &[usize], e: usize, unit: f64) -> Result<usize, String> {
    let (mut best, mut bl, mut bk) = (None, -1.0, u64::MAX);
    let mut first = true;
    for (p, pr) in PAIRS.iter().enumerate() {
        let (a, b) = (t[4 * e + pr[0]], t[4 * e + pr[1]]);
        let l = js::round(q2(&pts.a, a, b) / unit * 1e7);
        let k = ekey(a, b);
        if l > bl || (l == bl && !first && k < bk) {
            bl = l;
            bk = k;
            best = Some(p);
        }
        first = false;
    }
    best.ok_or_else(|| "internal: a tet with no measurable edge".to_string())
}

/// `bisectRefine(pts, tets, want, {rounds, maxTets})`: conforming longest-edge bisection of the tets for which
/// `want(tetIndex, tets, pts)` is true, repeated up to `rounds` times. Ties in length break by vertex ids.
pub fn bisect_refine(
    pts: &mut Pts,
    tets: Vec<usize>,
    want: &mut dyn FnMut(usize, &[usize], &Pts) -> bool,
    rounds: usize,
    max_tets: usize,
) -> Result<Vec<usize>, String> {
    bisect_refine_tagged(pts, tets, &mut |e, t, p, _g| want(e, t, p), rounds, max_tets, None)
}

/// `bisectRefine` with `tags: { a }` (0.17, used by tetadapt.js): one value per tet, carried to both halves of a split tet and
/// replaced in `tags` at the end. `want(tetIndex, tets, pts, tags)` is asked with the tags as they are in that round.
pub fn bisect_refine_tagged(
    pts: &mut Pts,
    tets: Vec<usize>,
    want: &mut dyn FnMut(usize, &[usize], &Pts, Option<&[usize]>) -> bool,
    rounds: usize,
    max_tets: usize,
    tags: Option<&mut Vec<usize>>,
) -> Result<Vec<usize>, String> {
    let mut g: Option<Vec<usize>> = tags.as_ref().map(|t| (*t).clone());
    let mut mid: HashMap<u64, usize> = HashMap::new();
    let mut unit = 0.0_f64;
    for e in 0..(tets.len() / 4).min(50) {
        unit = js::max(unit, q2(&pts.a, tets[4 * e], tets[4 * e + 1]));
    }
    if unit == 0.0 || unit.is_nan() {
        unit = 1.0;
    }
    let mut tt = tets;
    for _round in 0..rounds {
        let mut marked: HashSet<u64> = HashSet::new();
        let m0 = tt.len() / 4;
        for e in 0..m0 {
            if want(e, &tt, pts, g.as_deref()) {
                let p = longest(pts, &tt, e, unit)?;
                marked.insert(ekey(tt[4 * e + PAIRS[p][0]], tt[4 * e + PAIRS[p][1]]));
            }
        }
        if marked.is_empty() {
            break;
        }
        if m0 + 2 * marked.len() > max_tets {
            break;
        }
        for _guard in 0..200 {
            let mut changed = true;
            while changed {
                changed = false;
                for e in 0..tt.len() / 4 {
                    if !PAIRS.iter().any(|[i, j]| marked.contains(&ekey(tt[4 * e + i], tt[4 * e + j]))) {
                        continue;
                    }
                    let p = longest(pts, &tt, e, unit)?;
                    let k = ekey(tt[4 * e + PAIRS[p][0]], tt[4 * e + PAIRS[p][1]]);
                    if marked.insert(k) {
                        changed = true;
                    }
                }
            }
            let mut nn: Vec<usize> = Vec::new();
            let mut ng: Vec<usize> = Vec::new();
            let mut split = 0;
            for e in 0..tt.len() / 4 {
                let p = longest(pts, &tt, e, unit)?;
                let (i, j) = (PAIRS[p][0], PAIRS[p][1]);
                let (a, b) = (tt[4 * e + i], tt[4 * e + j]);
                let k = ekey(a, b);
                if !marked.contains(&k) {
                    nn.extend_from_slice(&tt[4 * e..4 * e + 4]);
                    if let Some(gg) = &g {
                        ng.push(gg.get(e).copied().unwrap_or(0));
                    }
                    continue;
                }
                let m = match mid.get(&k) {
                    Some(&m) => m,
                    None => {
                        let (x, y, z) = (
                            (pv(&pts.a, 3 * a) + pv(&pts.a, 3 * b)) / 2.0,
                            (pv(&pts.a, 3 * a + 1) + pv(&pts.a, 3 * b + 1)) / 2.0,
                            (pv(&pts.a, 3 * a + 2) + pv(&pts.a, 3 * b + 2)) / 2.0,
                        );
                        let m = pts.push(x, y, z);
                        mid.insert(k, m);
                        m
                    }
                };
                let mut c1 = [tt[4 * e], tt[4 * e + 1], tt[4 * e + 2], tt[4 * e + 3]];
                let mut c2 = c1;
                c1[j] = m;
                c2[i] = m;
                nn.extend_from_slice(&c1);
                nn.extend_from_slice(&c2);
                split += 1;
                if let Some(gg) = &g {
                    let v = gg.get(e).copied().unwrap_or(0);
                    ng.push(v);
                    ng.push(v);
                }
            }
            tt = nn;
            if g.is_some() {
                g = Some(ng);
            }
            if split == 0 {
                break;
            }
        }
    }
    if let (Some(t), Some(gg)) = (tags, g) {
        *t = gg;
    }
    Ok(tt)
}

// ───────────────────────────────────────────────────────────────────────────────────── the mesh

/// Counts reported with a mesh.
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub nodes: usize,
    pub tets: usize,
    pub boundary_tris: usize,
    pub steiner: usize,
    pub background: usize,
    pub snapped: usize,
    pub projected: usize,
    pub smoothed: usize,
    pub volume: f64,
    pub h: f64,
    pub exact_faces: usize,
    pub tess_faces: usize,
    pub tess_types: Vec<String>,
    /// Chamfered boundary triangles found by the last pass that looked (None when the last pass did not).
    pub chamfers: Option<usize>,
    pub feature_passes: usize,
    pub ms: f64,
    pub flat_dropped: usize,
    /// T10 only.
    pub nodes10: Option<usize>,
    pub curved_edges: Option<usize>,
    pub straight_kept: Option<usize>,
    /// Refinement only (tetadapt.js).
    pub refine_rounds: Option<usize>,
    pub refined_new: Option<usize>,
    pub projected_new: Option<usize>,
    pub kept_on_chord: Option<usize>,
}

/// A linear tet mesh.
#[derive(Clone, Debug)]
pub struct TetMesh {
    pub nodes: Vec<f64>,
    pub tets: Vec<usize>,
    pub btri: Vec<usize>,
    pub bface: Vec<i32>,
    pub quality: MeshQuality,
    pub stats: Stats,
    pub field: SizeField,
}

#[derive(Clone, Copy)]
enum Cut {
    Pt(V3),
    Vert(usize),
}

struct Classes {
    sign: Vec<i8>,
    known: Vec<bool>,
    on_surf: Vec<bool>,
}

impl Classes {
    fn grow(&mut self, n: usize) {
        if n > self.sign.len() {
            self.sign.resize(n, 0);
            self.known.resize(n, false);
            self.on_surf.resize(n, false);
        }
    }
    fn cls(&mut self, v: usize, pts: &Pts, bvh: &Bvh, eps_on: f64) -> i8 {
        self.grow(pts.n);
        if self.known[v] {
            return self.sign[v];
        }
        let p = pts.get(v);
        if bvh.near(p, eps_on) {
            self.sign[v] = -1;
            self.on_surf[v] = true;
        } else {
            self.sign[v] = if bvh.inside(p) { -1 } else { 1 };
        }
        self.known[v] = true;
        self.sign[v]
    }
}

fn tlen(pts: &Pts, tt: &[usize], e: usize) -> f64 {
    let mut l = 0.0;
    for i in 0..4 {
        for j in i + 1..4 {
            l = js::max(l, dist(&pts.a, tt[4 * e + i], tt[4 * e + j]));
        }
    }
    l
}

struct Stuff<'a> {
    pts: &'a Pts,
    sign: &'a [i8],
    on_surf: &'a [bool],
    cut: &'a HashMap<u64, Cut>,
    x: Pts,
    out_idx: HashMap<usize, usize>,
    cut_idx: HashMap<u64, usize>,
    surf_out: Vec<bool>,
    out: Vec<usize>,
    steiner: usize,
    flat: usize,
}

impl Stuff<'_> {
    fn set_surf(&mut self, i: usize, v: bool) {
        if self.surf_out.len() <= i {
            self.surf_out.resize(i + 1, false);
        }
        self.surf_out[i] = v;
    }
    fn is_surf(&self, i: usize) -> bool {
        self.surf_out.get(i).copied().unwrap_or(false)
    }
    fn vid(&mut self, v: usize) -> usize {
        if let Some(&i) = self.out_idx.get(&v) {
            return i;
        }
        let p = self.pts.get(v);
        let i = self.x.push(p[0], p[1], p[2]);
        self.out_idx.insert(v, i);
        let s = self.sign.get(v).copied() == Some(0) || self.on_surf.get(v).copied() == Some(true);
        self.set_surf(i, s);
        i
    }
    fn cid(&mut self, a: usize, b: usize) -> Result<usize, String> {
        let k = ekey(a, b);
        if let Some(&i) = self.cut_idx.get(&k) {
            return Ok(i);
        }
        let Some(&c) = self.cut.get(&k) else { return Err("internal: missing cut point".to_string()) };
        let i = match c {
            Cut::Vert(v) => self.vid(v),
            Cut::Pt(p) => self.x.push(p[0], p[1], p[2]),
        };
        self.set_surf(i, true);
        self.cut_idx.insert(k, i);
        Ok(i)
    }
    fn emit(&mut self, a: usize, b: usize, c: usize, d: usize) {
        if a == b || a == c || a == d || b == c || b == d || c == d {
            self.flat += 1;
            return;
        }
        if self.is_surf(a) && self.is_surf(b) && self.is_surf(c) && self.is_surf(d) && tet_quality(&self.x.a, [a, b, c, d]).min_dih < 5.0 {
            self.flat += 1;
            return;
        }
        if tet_volume(&self.x.a, a, b, c, d) < 0.0 {
            self.out.extend_from_slice(&[a, b, d, c]);
        } else {
            self.out.extend_from_slice(&[a, b, c, d]);
        }
    }
    fn diag_acb(&self, a: usize, b: usize, ca: usize, cb: usize, ga: usize, gb: usize) -> bool {
        let (d1, d2) = (dist(&self.x.a, a, cb), dist(&self.x.a, b, ca));
        if (d1 - d2).abs() > 1e-9 * (d1 + d2) {
            return d1 < d2;
        }
        ga < gb
    }
    fn pyramid(&mut self, z: usize, q: [usize; 4], d02: bool) {
        if d02 {
            self.emit(z, q[0], q[1], q[2]);
            self.emit(z, q[0], q[2], q[3]);
        } else {
            self.emit(z, q[1], q[2], q[3]);
            self.emit(z, q[1], q[3], q[0]);
        }
    }
    fn prism(&mut self, a: [usize; 3], b: [usize; 3], dg: [bool; 3]) {
        let (mut cnt_a, mut cnt_b) = ([0; 3], [0; 3]);
        for k in 0..3 {
            let k1 = (k + 1) % 3;
            if dg[k] {
                cnt_a[k] += 1;
                cnt_b[k1] += 1;
            } else {
                cnt_a[k1] += 1;
                cnt_b[k] += 1;
            }
        }
        for i in 0..3 {
            if cnt_a[i] == 2 {
                self.emit(a[i], b[0], b[1], b[2]);
                let (j, k) = ((i + 1) % 3, (i + 2) % 3);
                self.pyramid(a[i], [a[j], a[k], b[k], b[j]], dg[j]);
                return;
            }
            if cnt_b[i] == 2 {
                self.emit(b[i], a[0], a[1], a[2]);
                let (j, k) = ((i + 1) % 3, (i + 2) % 3);
                self.pyramid(b[i], [a[j], a[k], b[k], b[j]], dg[j]);
                return;
            }
        }
        let mut cxyz = [0.0; 3];
        for (x, slot) in cxyz.iter_mut().enumerate() {
            *slot = (pv(&self.x.a, 3 * a[0] + x)
                + pv(&self.x.a, 3 * a[1] + x)
                + pv(&self.x.a, 3 * a[2] + x)
                + pv(&self.x.a, 3 * b[0] + x)
                + pv(&self.x.a, 3 * b[1] + x)
                + pv(&self.x.a, 3 * b[2] + x))
                / 6.0;
        }
        let c = self.x.push(cxyz[0], cxyz[1], cxyz[2]);
        self.steiner += 1;
        self.emit(c, a[0], a[1], a[2]);
        self.emit(c, b[0], b[1], b[2]);
        for k in 0..3 {
            let k1 = (k + 1) % 3;
            if dg[k] {
                self.emit(c, a[k], a[k1], b[k1]);
                self.emit(c, a[k], b[k1], b[k]);
            } else {
                self.emit(c, a[k], a[k1], b[k]);
                self.emit(c, a[k1], b[k1], b[k]);
            }
        }
    }
}

/// `tetMesh(mesh, faces, opts)`: the whole mesher.
pub fn tet_mesh(mesh: &Mesh, faces: &[Face], o: &Opts) -> Result<TetMesh, String> {
    let t0 = Instant::now();
    let bvh = Bvh::new(mesh);
    if bvh.bbox.is_none() {
        return Err(t("study.tet.no_surface", &[]));
    }
    let h = o.h;
    if !(h > 0.0) {
        return Err(t("study.mesh.size_positive", &[]));
    }
    let eps_on = 1e-8 * bvh.diag;
    let mut projs = Projectors::new(faces.len());
    let mut field = size_field(mesh, &bvh, faces, &mut projs, o)?;
    let passes = o.feature_passes;
    let mut pass = 0;
    let mut res;
    loop {
        res = stuff_once(mesh, faces, &bvh, &field, o, eps_on, &mut projs)?;
        let add: Option<(Vec<Sample>, usize)> = if pass < passes { Some(chamfers(&res, &bvh, &field)) } else { None };
        if let Some((_, n)) = &add {
            res.stats.chamfers = Some(*n);
        }
        let list = add.map(|a| a.0).unwrap_or_default();
        if list.is_empty() {
            res.stats.feature_passes = pass;
            break;
        }
        field.add(&list);
        pass += 1;
    }
    res.stats.ms = t0.elapsed().as_secs_f64() * 1000.0;
    res.field = field;
    Ok(res)
}

fn chamfers(res: &TetMesh, bvh: &Bvh, field: &SizeField) -> (Vec<Sample>, usize) {
    let (nodes, btri) = (&res.nodes, &res.btri);
    let mut out: Vec<Sample> = Vec::new();
    let mut n = 0;
    for t in 0..btri.len() / 3 {
        let v = [btri[3 * t], btri[3 * t + 1], btri[3 * t + 2]];
        let mut c = [0.0; 3];
        for (a, slot) in c.iter_mut().enumerate() {
            *slot = (pv(nodes, 3 * v[0] + a) + pv(nodes, 3 * v[1] + a) + pv(nodes, 3 * v[2] + a)) / 3.0;
        }
        let mut l = 0.0;
        for k in 0..3 {
            l = js::max(l, dist(nodes, v[k], v[(k + 1) % 3]));
        }
        let d = bvh.closest(c, None, f64::INFINITY).d2.sqrt();
        if d <= 0.06 * l {
            continue;
        }
        n += 1;
        let s = l / 2.0;
        if s < field.floor * 1.01 || field.at(c) < s {
            continue;
        }
        out.push([c[0], c[1], c[2], s]);
        for k in v {
            out.push([pv(nodes, 3 * k), pv(nodes, 3 * k + 1), pv(nodes, 3 * k + 2), s]);
        }
    }
    (out, n)
}

fn stuff_once(
    mesh: &Mesh,
    faces: &[Face],
    bvh: &Bvh,
    field: &SizeField,
    o: &Opts,
    eps_on: f64,
    projs: &mut Projectors,
) -> Result<TetMesh, String> {
    let h = o.h;
    let (bmin, bmax) = bvh.bbox.ok_or_else(|| t("study.tet.no_surface", &[]))?;
    let lat = bcc_lattice(bmin, bmax, h)?;
    let mut pts = lat.pts.clone();
    let max_tets = if o.max_tets == 0 { 400000 } else { o.max_tets };
    if lat.tets.len() / 4 > max_tets * 8 {
        return Err(t("study.mesh.too_many", &[]));
    }
    let mut cl = Classes { sign: vec![0; pts.n + 1024], known: vec![false; pts.n + 1024], on_surf: vec![false; pts.n + 1024] };
    let lmax0 = js::hypot3(lat.spacing[0], lat.spacing[1], lat.spacing[2]);
    let mut near_memo = vec![0u8; pts.n];
    let mut tt: Vec<usize> = Vec::new();
    for e in 0..lat.tets.len() / 4 {
        let v = &lat.tets[4 * e..4 * e + 4];
        let mut keep = false;
        for &x in v {
            if cl.cls(x, &pts, bvh, eps_on) <= 0 {
                keep = true;
                break;
            }
        }
        if !keep {
            for &x in v {
                if near_memo[x] == 0 {
                    near_memo[x] = if bvh.near(pts.get(x), lmax0) { 1 } else { 2 };
                }
                if near_memo[x] == 1 {
                    keep = true;
                    break;
                }
            }
        }
        if keep {
            tt.extend_from_slice(v);
        }
    }
    if field.samples > 0 || o.force_refine {
        let rounds = (3.0 * o.levels + 3.0) as usize;
        let mut want = |e: usize, tv: &[usize], pts: &Pts| -> bool {
            let l = tlen(pts, tv, e);
            let a = &pts.a;
            let mut s = f64::INFINITY;
            for i in 0..4 {
                let v = tv[4 * e + i];
                s = js::min(s, field.at([pv(a, 3 * v), pv(a, 3 * v + 1), pv(a, 3 * v + 2)]));
            }
            let mut c = [0.0; 3];
            for (k, slot) in c.iter_mut().enumerate() {
                *slot =
                    (pv(a, 3 * tv[4 * e] + k) + pv(a, 3 * tv[4 * e + 1] + k) + pv(a, 3 * tv[4 * e + 2] + k) + pv(a, 3 * tv[4 * e + 3] + k))
                        / 4.0;
            }
            s = js::min(s, field.at(c));
            if l <= 1.1 * s {
                return false;
            }
            for i in 0..4 {
                let v = tv[4 * e + i];
                if cl.cls(v, pts, bvh, eps_on) <= 0 || bvh.near(pts.get(v), l) {
                    return true;
                }
            }
            false
        };
        tt = bisect_refine(&mut pts, tt, &mut want, rounds, max_tets)?;
        let mut kept: Vec<usize> = Vec::new();
        for e in 0..tt.len() / 4 {
            let v = [tt[4 * e], tt[4 * e + 1], tt[4 * e + 2], tt[4 * e + 3]];
            let l = tlen(&pts, &tt, e);
            let mut keep = false;
            for &x in &v {
                if cl.cls(x, &pts, bvh, eps_on) <= 0 {
                    keep = true;
                    break;
                }
            }
            if !keep {
                keep = v.iter().any(|&x| bvh.near(pts.get(x), l));
            }
            if keep {
                kept.extend_from_slice(&v);
            }
        }
        tt = kept;
    }
    if tt.len() / 4 > max_tets {
        return Err(t("study.tet.too_many_background", &[("n", en_us(tt.len() / 4).into()), ("max", en_us(max_tets).into())]));
    }
    for i in 0..tt.len() {
        cl.cls(tt[i], &pts, bvh, eps_on);
    }
    cl.grow(pts.n);
    let alpha = |pts: &Pts, a: usize, b: usize| -> f64 {
        let ap = &pts.a;
        let d = [
            (pv(ap, 3 * a) - pv(ap, 3 * b)).abs() / lat.spacing[0],
            (pv(ap, 3 * a + 1) - pv(ap, 3 * b + 1)).abs() / lat.spacing[1],
            (pv(ap, 3 * a + 2) - pv(ap, 3 * b + 2)).abs() / lat.spacing[2],
        ];
        let l = js::hypot3(d[0], d[1], d[2]);
        let mx = js::max(js::max(d[0], d[1]), d[2]);
        let mn = js::min(js::min(d[0], d[1]), d[2]);
        if mx > 0.95 * l {
            ALPHA_LONG
        } else if mn > 0.45 * l {
            ALPHA_SHORT
        } else {
            ALPHA_MID
        }
    };
    let cut_point = |pts: &Pts, on_surf: &[bool], a: usize, b: usize| -> (f64, V3) {
        let (pa, pb) = (pts.get(a), pts.get(b));
        let d = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
        let mut tmin = 0.0;
        if on_surf[a] {
            let dl = 1e-4;
            let q = [pa[0] + dl * d[0], pa[1] + dl * d[1], pa[2] + dl * d[2]];
            if !bvh.near(q, eps_on) && !bvh.inside(q) {
                return (0.0, pa);
            }
            tmin = dl;
        }
        let hh = bvh.first_hit(pa, d, 1.0, tmin);
        let tq = match hh {
            Some((t, _)) => t,
            None => {
                let (mut lo, mut hi) = (tmin, 1.0);
                for _ in 0..40 {
                    let m = (lo + hi) / 2.0;
                    let p = [pa[0] + m * d[0], pa[1] + m * d[1], pa[2] + m * d[2]];
                    if bvh.near(p, eps_on) || bvh.inside(p) {
                        lo = m;
                    } else {
                        hi = m;
                    }
                }
                (lo + hi) / 2.0
            }
        };
        (tq, [pa[0] + tq * d[0], pa[1] + tq * d[1], pa[2] + tq * d[2]])
    };
    let mut edge_list: Vec<(u64, usize, usize)> = Vec::new();
    let mut seen: HashSet<u64> = HashSet::new();
    for e in 0..tt.len() / 4 {
        for [i, j] in PAIRS {
            let (a, b) = (tt[4 * e + i], tt[4 * e + j]);
            let k = ekey(a, b);
            if seen.insert(k) {
                edge_list.push((k, a.min(b), a.max(b)));
            }
        }
    }
    let mut cut: HashMap<u64, Cut> = HashMap::new();
    let mut warp_to: HashMap<usize, (f64, V3)> = HashMap::new();
    for &(k, a, b) in &edge_list {
        if (cl.sign[a] as i32) * (cl.sign[b] as i32) != -1 {
            continue;
        }
        let (inn, out) = if cl.sign[a] < 0 { (a, b) } else { (b, a) };
        let (tc, pc) = cut_point(&pts, &cl.on_surf, inn, out);
        let al = alpha(&pts, a, b);
        cut.insert(k, if tc > 0.0 { Cut::Pt(pc) } else { Cut::Vert(inn) });
        if tc == 0.0 {
            continue;
        }
        let l = dist(&pts.a, a, b);
        for (v, f) in [(inn, tc), (out, 1.0 - tc)] {
            if f < al {
                let d = f * l;
                let better = match warp_to.get(&v) {
                    Some(w) => d < w.0,
                    None => true,
                };
                if better {
                    warp_to.insert(v, (d, pc));
                }
            }
        }
    }
    for (&v, &(_, p)) in &warp_to {
        pts.a[3 * v] = p[0];
        pts.a[3 * v + 1] = p[1];
        pts.a[3 * v + 2] = p[2];
        cl.sign[v] = 0;
    }
    for &(k, a, b) in &edge_list {
        if cut.contains_key(&k) && (cl.sign[a] == 0 || cl.sign[b] == 0) {
            cut.remove(&k);
        }
    }
    let mut st = Stuff {
        pts: &pts,
        sign: &cl.sign,
        on_surf: &cl.on_surf,
        cut: &cut,
        x: Pts::new(),
        out_idx: HashMap::new(),
        cut_idx: HashMap::new(),
        surf_out: Vec::new(),
        out: Vec::new(),
        steiner: 0,
        flat: 0,
    };
    for e in 0..tt.len() / 4 {
        let v = [tt[4 * e], tt[4 * e + 1], tt[4 * e + 2], tt[4 * e + 3]];
        let s: Vec<i8> = v.iter().map(|&x| cl.sign[x]).collect();
        let neg: Vec<usize> = v.iter().zip(&s).filter(|(_, s)| **s < 0).map(|(x, _)| *x).collect();
        let zer: Vec<usize> = v.iter().zip(&s).filter(|(_, s)| **s == 0).map(|(x, _)| *x).collect();
        let pos: Vec<usize> = v.iter().zip(&s).filter(|(_, s)| **s > 0).map(|(x, _)| *x).collect();
        if v.iter().all(|&x| cl.sign[x] == 0 || cl.on_surf[x]) {
            let mut c = [0.0; 3];
            for (a, slot) in c.iter_mut().enumerate() {
                *slot = (pv(&pts.a, 3 * v[0] + a) + pv(&pts.a, 3 * v[1] + a) + pv(&pts.a, 3 * v[2] + a) + pv(&pts.a, 3 * v[3] + a)) / 4.0;
            }
            if tet_quality(&pts.a, v).min_dih >= 5.0 && bvh.inside(c) {
                let ids: Vec<usize> = v.iter().map(|&x| st.vid(x)).collect();
                st.emit(ids[0], ids[1], ids[2], ids[3]);
            } else {
                st.flat += 1;
            }
            continue;
        }
        if neg.is_empty() {
            continue;
        }
        if pos.is_empty() {
            let ids: Vec<usize> = v.iter().map(|&x| st.vid(x)).collect();
            st.emit(ids[0], ids[1], ids[2], ids[3]);
            continue;
        }
        if neg.len() == 1 {
            let a = neg[0];
            let mut rest: Vec<usize> = zer.iter().map(|&z| st.vid(z)).collect();
            for &p in &pos {
                let c = st.cid(a, p)?;
                rest.push(c);
            }
            let va = st.vid(a);
            if rest.len() == 3 {
                st.emit(va, rest[0], rest[1], rest[2]);
            }
            continue;
        }
        if neg.len() == 2 && pos.len() == 2 {
            let (a, b, p, q) = (neg[0], neg[1], pos[0], pos[1]);
            let (aa, bb) = (st.vid(a), st.vid(b));
            let cap = st.cid(a, p)?;
            let caq = st.cid(a, q)?;
            let cbp = st.cid(b, p)?;
            let cbq = st.cid(b, q)?;
            let d0 = st.diag_acb(aa, bb, cap, cbp, a, b);
            let d2a = st.diag_acb(aa, bb, caq, cbq, a, b);
            let mut opts2: Vec<[bool; 3]> = [true, false].iter().map(|&d1| [d0, d1, !d2a]).collect();
            let len = |i: usize, j: usize| dist(&st.x.a, i, j);
            let key = |u: &[bool; 3]| if u[1] { len(cap, cbq) } else { len(caq, cbp) };
            opts2.sort_by(|u, w| key(u).partial_cmp(&key(w)).unwrap_or(std::cmp::Ordering::Equal));
            let acyc = |dg: &[bool; 3]| {
                let mut c = [0; 6];
                for k in 0..3 {
                    let k1 = (k + 1) % 3;
                    if dg[k] {
                        c[k] += 1;
                        c[3 + k1] += 1;
                    } else {
                        c[k1] += 1;
                        c[3 + k] += 1;
                    }
                }
                c.iter().any(|&x| x == 2)
            };
            let pick = opts2.iter().find(|d| acyc(d)).copied().unwrap_or(opts2[0]);
            st.prism([aa, cap, caq], [bb, cbp, cbq], pick);
            continue;
        }
        if neg.len() == 2 && zer.len() == 1 {
            let (a, b, p) = (neg[0], neg[1], pos[0]);
            let (aa, bb) = (st.vid(a), st.vid(b));
            let cap = st.cid(a, p)?;
            let cbp = st.cid(b, p)?;
            let z = st.vid(zer[0]);
            let d = st.diag_acb(aa, bb, cap, cbp, a, b);
            st.pyramid(z, [aa, bb, cbp, cap], d);
            continue;
        }
        if neg.len() == 3 {
            let (a, b, c, p) = (neg[0], neg[1], neg[2], pos[0]);
            let aa = [st.vid(a), st.vid(b), st.vid(c)];
            let bb = [st.cid(a, p)?, st.cid(b, p)?, st.cid(c, p)?];
            let g = [a, b, c];
            let mut dg = [false; 3];
            for k in 0..3 {
                dg[k] = st.diag_acb(aa[k], aa[(k + 1) % 3], bb[k], bb[(k + 1) % 3], g[k], g[(k + 1) % 3]);
            }
            st.prism(aa, bb, dg);
            continue;
        }
        return Err("internal: unhandled stencil".to_string());
    }
    let (x, out, steiner, flat) = (st.x, st.out, st.steiner, st.flat);
    let background = tt.len() / 4;
    let mut res = finish_mesh(x, out, mesh, faces, bvh, h, steiner, background, o.snap, projs, field)?;
    res.stats.flat_dropped = flat;
    Ok(res)
}

/// An insertion-ordered map from vertex to the list of faces of its boundary triangles.
#[derive(Default)]
struct VFaces {
    order: Vec<usize>,
    map: HashMap<usize, Vec<i32>>,
}

impl VFaces {
    fn touch(&mut self, v: usize) -> &mut Vec<i32> {
        if !self.map.contains_key(&v) {
            self.order.push(v);
        }
        self.map.entry(v).or_default()
    }
}

fn build_vfaces(btri: &[usize], bface: &[i32]) -> VFaces {
    let mut vf = VFaces::default();
    for t in 0..btri.len() / 3 {
        for k in 0..3 {
            let s = vf.touch(btri[3 * t + k]);
            if bface[t] >= 0 && !s.contains(&bface[t]) {
                s.push(bface[t]);
            }
        }
    }
    vf
}

#[allow(clippy::too_many_arguments)]
fn finish_mesh(
    x: Pts,
    out: Vec<usize>,
    mesh: &Mesh,
    faces: &[Face],
    bvh: &Bvh,
    h: f64,
    steiner: usize,
    background: usize,
    snap: bool,
    projs: &mut Projectors,
    field: &SizeField,
) -> Result<TetMesh, String> {
    let mut used: Vec<i64> = vec![-1; x.n];
    let mut nn = 0usize;
    for &v in &out {
        if used[v] < 0 {
            used[v] = nn as i64;
            nn += 1;
        }
    }
    let mut nodes = vec![0.0; 3 * nn];
    for v in 0..x.n {
        if used[v] >= 0 {
            let u = used[v] as usize;
            nodes[3 * u..3 * u + 3].copy_from_slice(&x.a[3 * v..3 * v + 3]);
        }
    }
    let tets: Vec<usize> = out.iter().map(|&v| used[v] as usize).collect();
    let m = tets.len() / 4;
    const FACES: [[usize; 3]; 4] = [[1, 2, 3], [0, 3, 2], [0, 1, 3], [0, 2, 1]];
    let mut fmap: HashMap<(usize, usize, usize), (usize, [usize; 3])> = HashMap::new();
    let mut seq = 0usize;
    for e in 0..m {
        for fk in FACES {
            let f = [tets[4 * e + fk[0]], tets[4 * e + fk[1]], tets[4 * e + fk[2]]];
            let mut s = f;
            s.sort_unstable();
            let key = (s[0], s[1], s[2]);
            if fmap.remove(&key).is_none() {
                fmap.insert(key, (seq, f));
                seq += 1;
            }
        }
    }
    let mut bl: Vec<(usize, [usize; 3])> = fmap.into_values().collect();
    bl.sort_by_key(|x| x.0);
    let mut btri: Vec<usize> = Vec::with_capacity(bl.len() * 3);
    for (_, f) in &bl {
        btri.extend_from_slice(f);
    }
    let smoothed = improve_interior(&mut nodes, &tets, &btri, 10.0);
    let nb = btri.len() / 3;
    let mut bface = vec![-1i32; nb];
    let tf = mesh.tri_face.as_deref();
    let cen = |nodes: &[f64], t: usize| -> V3 {
        let mut c = [0.0; 3];
        for (a, slot) in c.iter_mut().enumerate() {
            *slot = (pv(nodes, 3 * btri[3 * t] + a) + pv(nodes, 3 * btri[3 * t + 1] + a) + pv(nodes, 3 * btri[3 * t + 2] + a)) / 3.0;
        }
        c
    };
    let assign = |nodes: &[f64], bface: &mut Vec<i32>| {
        for t in 0..nb {
            let c = bvh.closest(cen(nodes, t), None, f64::INFINITY);
            bface[t] = if c.tri >= 0 {
                match tf {
                    Some(tf) => tf.get(c.tri as usize).copied().unwrap_or(0),
                    None => 0,
                }
            } else {
                -1
            };
        }
    };
    assign(&nodes, &mut bface);
    let mut vfaces = build_vfaces(&btri, &bface);
    let mut vtet: HashMap<usize, Vec<usize>> = HashMap::new();
    for e in 0..m {
        for k in 0..4 {
            let v = tets[4 * e + k];
            if vfaces.map.contains_key(&v) {
                vtet.entry(v).or_default().push(e);
            }
        }
    }
    let quad = |nodes: &[f64], e: usize| [tets[4 * e], tets[4 * e + 1], tets[4 * e + 2], tets[4 * e + 3]];
    let ok_around = |nodes: &[f64], v: usize, min_dih: f64| -> bool {
        vtet.get(&v).map(|l| l.as_slice()).unwrap_or(&[]).iter().all(|&e| {
            let q = quad(nodes, e);
            tet_volume(nodes, q[0], q[1], q[2], q[3]) > 0.0 && tet_quality(nodes, q).min_dih >= min_dih
        })
    };
    let move_to = |nodes: &mut Vec<f64>, v: usize, p: V3, min_dih: f64| -> bool {
        let old = [nodes[3 * v], nodes[3 * v + 1], nodes[3 * v + 2]];
        let mut before = f64::INFINITY;
        for &e in vtet.get(&v).map(|l| l.as_slice()).unwrap_or(&[]) {
            before = js::min(before, tet_quality(nodes, quad(nodes, e)).min_dih);
        }
        nodes[3 * v..3 * v + 3].copy_from_slice(&p);
        if ok_around(nodes, v, js::min(min_dih, before)) {
            return true;
        }
        nodes[3 * v..3 * v + 3].copy_from_slice(&old);
        false
    };
    let (mut snapped, mut projected) = (0usize, 0usize);
    if snap {
        if let Some(sg) = mesh.edge_segs.as_ref().filter(|s| !s.is_empty()) {
            let ns = sg.len() / 6;
            let seg_closest = |p: V3| -> (f64, Option<V3>) {
                let (mut best, mut bp) = (f64::INFINITY, None);
                for s in 0..ns {
                    let (ax, ay, az) = (sg[6 * s], sg[6 * s + 1], sg[6 * s + 2]);
                    let (dx, dy, dz) = (sg[6 * s + 3] - ax, sg[6 * s + 4] - ay, sg[6 * s + 5] - az);
                    let l2 = dx * dx + dy * dy + dz * dz;
                    let mut t = if l2 > 0.0 { ((p[0] - ax) * dx + (p[1] - ay) * dy + (p[2] - az) * dz) / l2 } else { 0.0 };
                    t = js::max(0.0, js::min(1.0, t));
                    let (qx, qy, qz) = (ax + t * dx, ay + t * dy, az + t * dz);
                    let d = (p[0] - qx).powi(2) + (p[1] - qy).powi(2) + (p[2] - qz).powi(2);
                    if d < best {
                        best = d;
                        bp = Some([qx, qy, qz]);
                    }
                }
                (best.sqrt(), bp)
            };
            let mut cand: Vec<(f64, usize, V3, f64)> = Vec::new();
            let mut on: Vec<(V3, f64)> = Vec::new();
            for &v in &vfaces.order {
                let fs = &vfaces.map[&v];
                if fs.len() < 2 {
                    continue;
                }
                let p = [nodes[3 * v], nodes[3 * v + 1], nodes[3 * v + 2]];
                let (cd, cp) = seg_closest(p);
                let Some(cp) = cp else { continue };
                let (mut ls, mut ln) = (0.0, 0usize);
                for &e in vtet.get(&v).map(|l| l.as_slice()).unwrap_or(&[]) {
                    for k in 0..4 {
                        let w = tets[4 * e + k];
                        if w != v {
                            ls += js::hypot3(nodes[3 * w] - p[0], nodes[3 * w + 1] - p[1], nodes[3 * w + 2] - p[2]);
                            ln += 1;
                        }
                    }
                }
                let hl = if ln > 0 { ls / ln as f64 } else { h };
                if cd < 1e-7 * bvh.diag {
                    on.push((cp, hl));
                    continue;
                }
                if cd < 0.45 * hl {
                    cand.push((cd, v, cp, hl));
                }
            }
            cand.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            for (_, v, p, hl) in cand {
                if on.iter().any(|(q, hq)| js::hypot3(p[0] - q[0], p[1] - q[1], p[2] - q[2]) < 0.6 * js::min(hl, *hq)) {
                    continue;
                }
                if move_to(&mut nodes, v, p, 12.0) {
                    snapped += 1;
                    on.push((p, hl));
                }
            }
            if snapped > 0 {
                assign(&nodes, &mut bface);
            }
            vfaces = build_vfaces(&btri, &bface);
        }
    }
    for &v in &vfaces.order {
        let list: Vec<usize> = vfaces.map[&v].iter().map(|&f| f as usize).collect();
        if list.is_empty() || list.len() > 3 || !list.iter().all(|&fi| exact_face(faces.get(fi))) {
            continue;
        }
        let p = [nodes[3 * v], nodes[3 * v + 1], nodes[3 * v + 2]];
        let q = project_to_faces(p, &list, faces, bvh, tf, projs, 12);
        let d = js::hypot3(q[0] - p[0], q[1] - p[1], q[2] - p[2]);
        if d < 1e-12 * bvh.diag || d > 0.25 * h {
            continue;
        }
        if move_to(&mut nodes, v, q, 10.0) {
            projected += 1;
        }
    }
    let smoothed2 = improve_interior(&mut nodes, &tets, &btri, 10.0);
    let quality = mesh_quality(&nodes, &tets);
    let mut vol = 0.0;
    for e in 0..m {
        vol += tet_volume(&nodes, tets[4 * e], tets[4 * e + 1], tets[4 * e + 2], tets[4 * e + 3]);
    }
    let (exact_faces, tess_faces, tess_types) = face_counts(&bface, faces);
    Ok(TetMesh {
        nodes,
        tets,
        btri,
        bface,
        quality,
        stats: Stats {
            nodes: nn,
            tets: m,
            boundary_tris: nb,
            steiner,
            background,
            snapped,
            projected,
            smoothed: smoothed + smoothed2,
            volume: vol,
            h,
            exact_faces,
            tess_faces,
            tess_types,
            ..Stats::default()
        },
        field: field.clone(),
    })
}

/// `faceCounts(bface, faces)`: how many faces the boundary uses have an exact surface, how many follow the tessellation,
/// and the types of those.
pub fn face_counts(bface: &[i32], faces: &[Face]) -> (usize, usize, Vec<String>) {
    let mut seen: HashSet<i32> = HashSet::new();
    let mut used: Vec<i32> = Vec::new();
    for &f in bface {
        if f != -1 && seen.insert(f) {
            used.push(f);
        }
    }
    let mut exact = 0;
    let mut tess: Vec<String> = Vec::new();
    for fi in used {
        let f = if fi >= 0 { faces.get(fi as usize) } else { None };
        if exact_face(f) {
            exact += 1;
        } else {
            tess.push(match f {
                Some(f) if !f.ty.is_empty() => f.ty.clone(),
                Some(_) => "other".to_string(),
                None => "unknown".to_string(),
            });
        }
    }
    let mut types: Vec<String> = Vec::new();
    for t in &tess {
        if !types.contains(t) {
            types.push(t.clone());
        }
    }
    (exact, tess.len(), types)
}

/// `improveInterior(nodes, tets, btri, minDih)`: interior vertices of tets whose smallest dihedral angle is under `min_dih`
/// moved to the centre of their neighbours (or part way, or off the plane of a bad tet's opposite face) when that raises the
/// worst angle around them (3 sweeps). Returns the number of vertices moved.
pub fn improve_interior(nodes: &mut [f64], tets: &[usize], btri: &[usize], min_dih: f64) -> usize {
    let m = tets.len() / 4;
    let nn = nodes.len() / 3;
    let mut on_b = vec![false; nn];
    for &v in btri {
        if v < nn {
            on_b[v] = true;
        }
    }
    let mut vt: Vec<Vec<usize>> = vec![Vec::new(); nn];
    for e in 0..m {
        for k in 0..4 {
            if let Some(l) = vt.get_mut(tets[4 * e + k]) {
                l.push(e);
            }
        }
    }
    let quad = |e: usize| [tets[4 * e], tets[4 * e + 1], tets[4 * e + 2], tets[4 * e + 3]];
    let worst = |nodes: &[f64], v: usize| -> f64 {
        let mut w = 180.0;
        for &e in &vt[v] {
            let q = quad(e);
            if tet_volume(nodes, q[0], q[1], q[2], q[3]) <= 0.0 {
                return -1.0;
            }
            w = js::min(w, tet_quality(nodes, q).min_dih);
        }
        w
    };
    let mut moved = 0;
    for _sweep in 0..3 {
        let mut cand: Vec<usize> = Vec::new();
        let mut in_cand = vec![false; nn];
        for e in 0..m {
            if tet_quality(nodes, quad(e)).min_dih < min_dih {
                for k in 0..4 {
                    let v = tets[4 * e + k];
                    if v < nn && !on_b[v] && !in_cand[v] {
                        in_cand[v] = true;
                        cand.push(v);
                    }
                }
            }
        }
        if cand.is_empty() {
            break;
        }
        for v in cand {
            let mut nb: Vec<usize> = Vec::new();
            let mut in_nb: HashSet<usize> = HashSet::new();
            for &e in &vt[v] {
                for k in 0..4 {
                    let w = tets[4 * e + k];
                    if w != v && in_nb.insert(w) {
                        nb.push(w);
                    }
                }
            }
            let sz = nb.len() as f64;
            let mut c = [0.0; 3];
            for &w in &nb {
                for (a, slot) in c.iter_mut().enumerate() {
                    *slot += nodes[3 * w + a] / sz;
                }
            }
            let p0 = [nodes[3 * v], nodes[3 * v + 1], nodes[3 * v + 2]];
            let w0 = worst(nodes, v);
            let mut best = w0;
            let mut bp: Option<V3> = None;
            let mut ls = 0.0;
            for &w in &nb {
                ls += js::hypot3(nodes[3 * w] - p0[0], nodes[3 * w + 1] - p0[1], nodes[3 * w + 2] - p0[2]) / sz;
            }
            let mut tries: Vec<V3> = [1.0, 0.5, 0.25]
                .iter()
                .map(|&f| [p0[0] + f * (c[0] - p0[0]), p0[1] + f * (c[1] - p0[1]), p0[2] + f * (c[2] - p0[2])])
                .collect();
            for &e in &vt[v] {
                if tet_quality(nodes, quad(e)).min_dih >= min_dih {
                    continue;
                }
                let o: Vec<usize> = quad(e).iter().copied().filter(|&x| x != v).collect();
                let pp: Vec<V3> = o.iter().map(|&x| [pv(nodes, 3 * x), pv(nodes, 3 * x + 1), pv(nodes, 3 * x + 2)]).collect();
                let nan = [f64::NAN; 3];
                let (p_0, p_1, p_2) =
                    (pp.first().copied().unwrap_or(nan), pp.get(1).copied().unwrap_or(nan), pp.get(2).copied().unwrap_or(nan));
                let u = [p_1[0] - p_0[0], p_1[1] - p_0[1], p_1[2] - p_0[2]];
                let w2 = [p_2[0] - p_0[0], p_2[1] - p_0[1], p_2[2] - p_0[2]];
                let n = [u[1] * w2[2] - u[2] * w2[1], u[2] * w2[0] - u[0] * w2[2], u[0] * w2[1] - u[1] * w2[0]];
                let nl0 = js::hypot3(n[0], n[1], n[2]);
                let nl = if nl0 != 0.0 { nl0 } else { 1.0 };
                let sg = js::sign(n[0] * (p0[0] - p_0[0]) + n[1] * (p0[1] - p_0[1]) + n[2] * (p0[2] - p_0[2]));
                let sgn = if sg != 0.0 && !sg.is_nan() { sg } else { 1.0 };
                for f in [0.05, 0.1, 0.2, 0.3] {
                    tries.push([p0[0] + sgn * f * ls * n[0] / nl, p0[1] + sgn * f * ls * n[1] / nl, p0[2] + sgn * f * ls * n[2] / nl]);
                }
            }
            for tr in tries {
                nodes[3 * v..3 * v + 3].copy_from_slice(&tr);
                let w = worst(nodes, v);
                if w > best + 1e-9 {
                    best = w;
                    bp = Some(tr);
                }
            }
            let p = bp.unwrap_or(p0);
            nodes[3 * v..3 * v + 3].copy_from_slice(&p);
            if bp.is_some() {
                moved += 1;
            }
        }
    }
    moved
}

// ───────────────────────────────────────────────────────────────────────────────────── quadratic

const T10_EDGES: [[usize; 2]; 6] = [[0, 1], [1, 2], [0, 2], [0, 3], [1, 3], [2, 3]];

/// `t10DetJ(X, el)`: Jacobian determinants of a T10 at its corners and the 4 Gauss points.
pub fn t10_det_j(x: &[f64], el: &[usize]) -> Vec<f64> {
    let g = 0.1381966011250105;
    let g2 = 0.5854101966249685;
    let pts: [V3; 8] = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [g, g, g], [g2, g, g], [g, g2, g], [g, g, g2]];
    pts.iter()
        .map(|&[px, py, pz]| {
            let l = [1.0 - px - py - pz, px, py, pz];
            let dl: [V3; 4] = [[-1.0, -1.0, -1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
            let mut j = [0.0; 9];
            let mut add = |node: usize, d: V3| {
                for r in 0..3 {
                    for c in 0..3 {
                        j[3 * r + c] += pv(x, 3 * node + r) * d[c];
                    }
                }
            };
            for i in 0..4 {
                let f = 4.0 * l[i] - 1.0;
                add(el[i], [f * dl[i][0], f * dl[i][1], f * dl[i][2]]);
            }
            for (k, [i, jj]) in T10_EDGES.iter().enumerate() {
                let d = [0, 1, 2].map(|c| 4.0 * (l[*i] * dl[*jj][c] + l[*jj] * dl[*i][c]));
                add(el[4 + k], d);
            }
            j[0] * (j[4] * j[8] - j[5] * j[7]) - j[1] * (j[3] * j[8] - j[5] * j[6]) + j[2] * (j[3] * j[7] - j[4] * j[6])
        })
        .collect()
}

/// A quadratic tet mesh: the linear one with midside nodes.
#[derive(Clone, Debug)]
pub struct TetMesh10 {
    pub linear: TetMesh,
    /// Corner nodes then midside nodes.
    pub nodes: Vec<f64>,
    pub corners: usize,
    pub tets10: Vec<usize>,
    pub btri6: Vec<usize>,
    pub stats: Stats,
}

/// `toT10(tm, mesh, faces, bvh)`: a node at each edge's middle; boundary edges' nodes go onto the exact surface (or the face's
/// tessellation; both faces alternately on an edge) unless an element would fold.
pub fn to_t10(tm: &TetMesh, mesh: &Mesh, faces: &[Face], bvh: &Bvh) -> TetMesh10 {
    let (nodes, tets, btri, bface) = (&tm.nodes, &tm.tets, &tm.btri, &tm.bface);
    let m = tets.len() / 4;
    let nn = nodes.len() / 3;
    let mut emap: HashMap<u64, usize> = HashMap::new();
    let mut list: Vec<usize> = Vec::new();
    let mut tets10 = vec![0usize; 10 * m];
    for e in 0..m {
        for k in 0..4 {
            tets10[10 * e + k] = tets[4 * e + k];
        }
        for (k, [i, j]) in T10_EDGES.iter().enumerate() {
            let (a, b) = (tets[4 * e + i], tets[4 * e + j]);
            let key = ekey(a, b);
            let id = match emap.get(&key) {
                Some(&id) => id,
                None => {
                    let id = nn + list.len() / 2;
                    emap.insert(key, id);
                    list.push(a);
                    list.push(b);
                    id
                }
            };
            tets10[10 * e + 4 + k] = id;
        }
    }
    let mut x = vec![0.0; 3 * (nn + list.len() / 2)];
    x[..nodes.len()].copy_from_slice(nodes);
    for i in 0..list.len() / 2 {
        for c in 0..3 {
            x[3 * (nn + i) + c] = (nodes[3 * list[2 * i] + c] + nodes[3 * list[2 * i + 1] + c]) / 2.0;
        }
    }
    let nb = btri.len() / 3;
    let mut btri6 = vec![0usize; 6 * nb];
    let mut ef_order: Vec<u64> = Vec::new();
    let mut ef: HashMap<u64, Vec<i32>> = HashMap::new();
    for t in 0..nb {
        for k in 0..3 {
            let (a, b) = (btri[3 * t + k], btri[3 * t + (k + 1) % 3]);
            let key = ekey(a, b);
            btri6[6 * t + k] = btri[3 * t + k];
            btri6[6 * t + 3 + k] = emap.get(&key).copied().unwrap_or(0);
            if !ef.contains_key(&key) {
                ef_order.push(key);
            }
            let s = ef.entry(key).or_default();
            if bface[t] >= 0 && !s.contains(&bface[t]) {
                s.push(bface[t]);
            }
        }
    }
    let mut around: HashMap<usize, Vec<usize>> = HashMap::new();
    for e in 0..m {
        for k in 4..10 {
            let v = tets10[10 * e + k];
            if v >= nn && ef.contains_key(&ekey(list[2 * (v - nn)], list[2 * (v - nn) + 1])) {
                around.entry(v).or_default().push(e);
            }
        }
    }
    let mut projs = Projectors::new(faces.len());
    let tf = mesh.tri_face.as_deref();
    let (mut curved, mut kept) = (0usize, 0usize);
    let min_det = |x: &[f64], e: usize| t10_det_j(x, &tets10[10 * e..10 * e + 10]).into_iter().fold(f64::INFINITY, js::min);
    for key in ef_order {
        let fs = &ef[&key];
        if fs.is_empty() || fs.len() > 3 {
            continue;
        }
        let Some(&id) = emap.get(&key) else { continue };
        let p = [x[3 * id], x[3 * id + 1], x[3 * id + 2]];
        let fl: Vec<usize> = fs.iter().map(|&f| f as usize).collect();
        let q = project_to_faces(p, &fl, faces, bvh, tf, &mut projs, 12);
        let d = js::hypot3(q[0] - p[0], q[1] - p[1], q[2] - p[2]);
        if d < 1e-12 * bvh.diag {
            continue;
        }
        let els: &[usize] = around.get(&id).map(|l| l.as_slice()).unwrap_or(&[]);
        let before: Vec<f64> = els.iter().map(|&e| min_det(&x, e)).collect();
        x[3 * id..3 * id + 3].copy_from_slice(&q);
        if els.iter().enumerate().all(|(i, &e)| min_det(&x, e) > 0.2 * before[i]) {
            curved += 1;
        } else {
            x[3 * id..3 * id + 3].copy_from_slice(&p);
            kept += 1;
        }
    }
    let mut stats = tm.stats.clone();
    stats.nodes10 = Some(x.len() / 3);
    stats.curved_edges = Some(curved);
    stats.straight_kept = Some(kept);
    TetMesh10 { linear: tm.clone(), nodes: x, corners: nn, tets10, btri6, stats }
}
