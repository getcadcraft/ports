//! `io/3dm/tess.js` (cc-3dm): triangles for what a `.3dm` file stores as surfaces.
//!
//! Sources, in this order (mode `cached-first`, the default): 1. the render mesh the file saved with a face or an extrusion;
//! 2. our own tessellation, for faces on surfaces `dm3_geom` evaluates (plane, NURBS, revolution, sum) and for extrusions;
//! 3. nothing, counted by surface kind as "not read yet". Mode `ours` skips the saved meshes.
//!
//! Our trimmed-face tessellation: each edge is sampled once on its 3D curve (so the two faces that share it get the same
//! points and the solid closes), each loop is walked in the face's (u, v) plane through its trim curves at those same
//! fractions, the loops are triangulated in (u, v) (earcut), then interior triangle edges are halved while the surface
//! bulges more than `tol` from them or their ends' normals differ by more than ~20°.

use std::collections::{HashMap, HashSet};

use cc_m3d::earcut::earcut;
use cc_m3d::js::{hypot3, max as jmax, min as jmin, or as jor, round as jround, sort_by};

use crate::dm3_cdt::{flip_all, insert_points};
use crate::dm3_geom::{P3, curve_at, curve_ok, normal_at, sample_curve, surface_at, surface_domain, surface_ok};
use crate::dm3_objects::{Brep, Extrusion, MeshRec, Obj};

const MAX_DEPTH: u32 = 8;
const MAX_GRID: f64 = 40000.0;

/// `mode`: `cached-first` (the default) or `ours`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    CachedFirst,
    Ours,
}

/// `stats`: `{ cached, ours {kind → faces}, notRead {kind → faces}, capped, mitered }` (added to).
#[derive(Clone, Debug, Default)]
pub struct Stats {
    pub cached: u64,
    pub ours: Vec<(String, u64)>,
    pub not_read: Vec<(String, u64)>,
    pub capped: u64,
    pub mitered: u64,
}

/// `newStats()`
pub fn new_stats() -> Stats {
    Stats::default()
}

fn bump(list: &mut Vec<(String, u64)>, kind: &str) {
    match list.iter_mut().find(|(k, _)| k == kind) {
        Some((_, n)) => *n += 1,
        None => list.push((kind.to_string(), 1)),
    }
}

/// The triangles of a mesh record, or what `Builder.done()` gives.
#[derive(Clone, Debug, Default)]
pub struct TriMesh {
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
    pub normals: Option<Vec<f64>>,
    pub uvs: Option<Vec<f64>>,
    pub colors: Option<Vec<f64>>,
    pub tri_face: Option<Vec<i32>>,
}

/// `meshTriangles(m)`: a mesh record's faces as triangles (a quad whose last two corners match is a triangle).
pub fn mesh_triangles(m: &MeshRec) -> TriMesh {
    let nv = m.nv;
    let positions: Vec<f64> = (0..nv * 3).map(|i| m.v.get(i).copied().unwrap_or(f64::NAN)).collect();
    let mut idx: Vec<u32> = Vec::new();
    for f in 0..m.nf {
        let g = |k: usize| m.f.get(f * 4 + k).copied().unwrap_or(0);
        let (a, b, c, d) = (g(0), g(1), g(2), g(3));
        if c == d {
            if a != b && b != c && a != c {
                idx.extend([a as u32, b as u32, c as u32]);
            }
        } else {
            if a != b && b != c && a != c {
                idx.extend([a as u32, b as u32, c as u32]);
            }
            if a != c && c != d && a != d {
                idx.extend([a as u32, c as u32, d as u32]);
            }
        }
    }
    let mut out = TriMesh { positions, indices: idx, ..Default::default() };
    if let Some(n) = &m.n {
        out.normals = Some(n.clone());
    }
    if let Some(t) = &m.t {
        out.uvs = Some(t.clone());
    }
    if let Some(c) = &m.c {
        let mut col = vec![0.0f64; nv * 4];
        for (i, x) in col.iter_mut().enumerate() {
            *x = f64::from((f64::from(c.get(i).copied().unwrap_or(0)) / 255.0) as f32);
        }
        for i in 0..nv {
            col[i * 4 + 3] = 1.0;
        }
        out.colors = Some(col);
    }
    out
}

/// Collects triangles from several pieces into one indexed mesh.
#[derive(Default)]
struct Builder {
    p: Vec<f64>,
    n: Vec<f64>,
    i: Vec<usize>,
    tf: Vec<i32>,
}

fn sub(a: &P3, b: &P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn len(a: &P3) -> f64 {
    hypot3(a[0], a[1], a[2])
}
fn dot(a: &P3, b: &P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: &P3, b: &P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: &P3) -> Option<P3> {
    let l = len(a);
    if l > 0.0 { Some([a[0] / l, a[1] / l, a[2] / l]) } else { None }
}

impl Builder {
    fn nv(&self) -> usize {
        self.p.len() / 3
    }
    fn add(&mut self, p: &P3, n: Option<&P3>) -> usize {
        self.p.extend_from_slice(p);
        match n {
            Some(n) => self.n.extend_from_slice(n),
            None => self.n.extend_from_slice(&[0.0, 0.0, 0.0]),
        }
        self.nv() - 1
    }
    fn tri(&mut self, a: usize, b: usize, c: usize, face: i32) {
        if a == b || b == c || a == c {
            return;
        }
        self.i.extend([a, b, c]);
        self.tf.push(face);
    }
    fn mesh(&mut self, m: &MeshRec, face: i32) {
        let t = mesh_triangles(m);
        let base = self.nv();
        let np = t.positions.len();
        let mut i = 0;
        while i + 2 < np {
            let p = [t.positions[i], t.positions[i + 1], t.positions[i + 2]];
            let n = t.normals.as_ref().map(|n| {
                let g = |k: usize| n.get(i + k).copied().unwrap_or(f64::NAN);
                [g(0), g(1), g(2)]
            });
            self.add(&p, n.as_ref());
            i += 3;
        }
        let mut k = 0;
        while k + 2 < t.indices.len() {
            self.tri(base + t.indices[k] as usize, base + t.indices[k + 1] as usize, base + t.indices[k + 2] as usize, face);
            k += 3;
        }
    }
    /// The mesh, with points that coincide joined: positions closer than a billionth of the object's size are one point; its
    /// first normal stays.
    fn done(&self) -> TriMesh {
        let n = self.p.len() / 3;
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for i in 0..n {
            for k in 0..3 {
                lo[k] = jmin(lo[k], self.p[i * 3 + k]);
                hi[k] = jmax(hi[k], self.p[i * 3 + k]);
            }
        }
        let q = jmax(hypot3(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]) * 1e-9, 1e-12);
        let canon = |x: f64| -> u64 {
            let r = jround(x / q);
            if r.is_nan() {
                u64::MAX
            } else if r == 0.0 {
                0
            } else {
                r.to_bits()
            }
        };
        let mut key: HashMap<(u64, u64, u64), usize> = HashMap::new();
        let mut map = vec![0usize; n];
        let (mut pos, mut nor) = (Vec::<f64>::new(), Vec::<f64>::new());
        for i in 0..n {
            let k = (canon(self.p[i * 3]), canon(self.p[i * 3 + 1]), canon(self.p[i * 3 + 2]));
            let j = *key.entry(k).or_insert_with(|| {
                let j = pos.len() / 3;
                pos.extend_from_slice(&self.p[i * 3..i * 3 + 3]);
                nor.extend_from_slice(&self.n[i * 3..i * 3 + 3]);
                j
            });
            map[i] = j;
        }
        let (mut idx, mut tf) = (Vec::<u32>::new(), Vec::<i32>::new());
        let mut t = 0;
        while t + 2 < self.i.len() {
            let (a, b, c) = (map[self.i[t]], map[self.i[t + 1]], map[self.i[t + 2]]);
            if !(a == b || b == c || a == c) {
                idx.extend([a as u32, b as u32, c as u32]);
                tf.push(self.tf[t / 3]);
            }
            t += 3;
        }
        TriMesh {
            positions: pos,
            normals: Some(nor.into_iter().map(|x| f64::from(x as f32)).collect()),
            indices: idx,
            tri_face: Some(tf),
            ..Default::default()
        }
    }
}

// --------------------------------------------------------------------------------------------------------- breps

struct EdgeSamples {
    s: Vec<f64>,
    pts: Vec<P3>,
}

/// `tessellateBrep(b, { tol, mode, maxTriangles, stats })`
pub fn tessellate_brep(b: &Brep, tol: f64, mode: Mode, max_triangles: f64, stats: &mut Stats) -> TriMesh {
    let mut out = Builder::default();
    let mut cache: HashMap<usize, Option<EdgeSamples>> = HashMap::new();
    for (fi, f) in b.f.iter().enumerate() {
        let s = b.s.get(f.si.max(0) as usize).and_then(Option::as_ref);
        if mode != Mode::Ours {
            if let Some(m) = &f.mesh {
                out.mesh(m, fi as i32);
                stats.cached += 1;
                continue;
            }
        }
        if !surface_ok(s) {
            bump(&mut stats.not_read, s.map_or("unknown", Obj::cls));
            continue;
        }
        let Some(s) = s else { continue };
        let before = out.i.len();
        let ok = face(b, f, fi as i32, s, tol, &mut out, &mut cache, max_triangles, stats);
        if !ok {
            out.i.truncate(before);
            out.tf.truncate(before / 3);
            bump(&mut stats.not_read, &format!("{}:trims", s.cls()));
            continue;
        }
        bump(&mut stats.ours, s.cls());
    }
    out.done()
}

/// `edgeSamples(b, ei, tol, cache)`: fractions along the edge's own direction and the points on its 3D curve, or `None`
/// when it has none we read.
fn edge_samples<'a>(b: &Brep, ei: usize, tol: f64, cache: &'a mut HashMap<usize, Option<EdgeSamples>>) -> Option<&'a EdgeSamples> {
    if let std::collections::hash_map::Entry::Vacant(slot) = cache.entry(ei) {
        let mut r = None;
        let e = b.e.get(ei);
        let c = e.and_then(|e| if e.c3i >= 0 { b.c3.get(e.c3i as usize).and_then(Option::as_ref) } else { None });
        if let (Some(e), Some(c)) = (e, c) {
            if curve_ok(Some(c)) {
                let [p0, p1] = e.proxy;
                let sm = sample_curve(c, tol, Some([p0, p1]));
                let span = jor(p1 - p0, 1.0);
                let mut s: Vec<f64> = sm.ts.iter().map(|t| (t - p0) / span).collect();
                let mut pts = sm.pts;
                if e.rev {
                    s = s.iter().map(|x| 1.0 - x).rev().collect();
                    pts.reverse();
                }
                r = Some(EdgeSamples { s, pts });
            }
        }
        slot.insert(r);
    }
    cache.get(&ei).and_then(Option::as_ref)
}

struct Loop {
    outer: bool,
    uv: Vec<[f64; 2]>,
    p: Vec<Option<P3>>,
}

struct Refiner<'a> {
    s: &'a Obj,
    dom: [[f64; 2]; 2],
    out: &'a mut Builder,
    base: usize,
    nb: usize,
    free: bool,
    rev: bool,
    tol: f64,
    vu: Vec<f64>,
    vv: Vec<f64>,
    vn: Vec<Option<P3>>,
    boundary: HashSet<usize>,
    mids: HashMap<(usize, usize), i64>,
    min_len: f64,
    cos_max: f64,
    capped: bool,
    max_triangles: f64,
    fi: i32,
}

impl Refiner<'_> {
    fn pos(&self, i: usize) -> P3 {
        let o = (self.base + i) * 3;
        let g = |k: usize| self.out.p.get(o + k).copied().unwrap_or(f64::NAN);
        [g(0), g(1), g(2)]
    }
    fn nrm(&self, u: f64, v: f64) -> Option<P3> {
        let n = normal_at(self.s, u, v, Some(self.dom));
        match n {
            Some(n) if self.rev => Some([-n[0], -n[1], -n[2]]),
            n => n,
        }
    }
    fn half(&mut self, a: usize, c: usize) -> i64 {
        let key = if a < c { (a, c) } else { (c, a) };
        if let Some(m) = self.mids.get(&key) {
            return *m;
        }
        let mut m: i64 = -1;
        let on_boundary = a < self.nb && c < self.nb && self.boundary.contains(&(key.0 * self.nb + key.1));
        if self.free || !on_boundary {
            let pa = self.pos(a);
            let pc = self.pos(c);
            if len(&sub(&pa, &pc)) > self.min_len {
                let u = (self.vu[a] + self.vu[c]) / 2.0;
                let v = (self.vv[a] + self.vv[c]) / 2.0;
                let pm = surface_at(self.s, u, v);
                let chord = [(pa[0] + pc[0]) / 2.0, (pa[1] + pc[1]) / 2.0, (pa[2] + pc[2]) / 2.0];
                let (na, nc) = (self.vn[a], self.vn[c]);
                let flat_enough = match (na, nc) {
                    (Some(x), Some(y)) => dot(&x, &y) < self.cos_max,
                    _ => false,
                };
                if len(&sub(&pm, &chord)) > self.tol || flat_enough {
                    if (self.out.i.len() as f64) / 3.0 >= self.max_triangles {
                        self.capped = true;
                    } else {
                        let nm = self.nrm(u, v);
                        m = self.out.add(&pm, nm.as_ref()) as i64 - self.base as i64;
                        self.vu.push(u);
                        self.vv.push(v);
                        let nm2 = self.nrm(u, v);
                        self.vn.push(nm2);
                    }
                }
            }
        }
        self.mids.insert(key, m);
        m
    }
    fn emit(&mut self, a: usize, c: usize, d: usize) {
        // the triangle turns the way the surface faces (u × v), flipped for a reversed face
        let ar = (self.vu[c] - self.vu[a]) * (self.vv[d] - self.vv[a]) - (self.vu[d] - self.vu[a]) * (self.vv[c] - self.vv[a]);
        if ar == 0.0 {
            let n = cross(&sub(&self.pos(c), &self.pos(a)), &sub(&self.pos(d), &self.pos(a)));
            if len(&n) == 0.0 {
                return;
            }
        }
        let ccw = ar >= 0.0;
        let (b, fi) = (self.base, self.fi);
        if ccw != self.rev {
            self.out.tri(b + a, b + c, b + d, fi);
        } else {
            self.out.tri(b + a, b + d, b + c, fi);
        }
    }
    fn refine(&mut self, a: usize, c: usize, d: usize, depth: u32) {
        if depth >= MAX_DEPTH {
            self.emit(a, c, d);
            return;
        }
        let mac = self.half(a, c);
        let mcd = self.half(c, d);
        let mda = self.half(d, a);
        let n = i32::from(mac >= 0) + i32::from(mcd >= 0) + i32::from(mda >= 0);
        if n == 0 {
            self.emit(a, c, d);
            return;
        }
        if n == 3 {
            let (mac, mcd, mda) = (mac as usize, mcd as usize, mda as usize);
            self.refine(a, mac, mda, depth + 1);
            self.refine(mac, c, mcd, depth + 1);
            self.refine(mda, mcd, d, depth + 1);
            self.refine(mac, mcd, mda, depth + 1);
            return;
        }
        // one or two sides halved: turn the triangle so the halved sides come first
        let (mut x, mut y, mut z, mut mxy, mut myz, mut mzx) = (a, c, d, mac, mcd, mda);
        let mut r = 0;
        while r < 3 && !(mxy >= 0 && (n == 1 || myz >= 0)) {
            (x, y, z, mxy, myz, mzx) = (y, z, x, myz, mzx, mxy);
            r += 1;
        }
        let _ = mzx;
        if n == 1 {
            let m = mxy as usize;
            self.refine(x, m, z, depth + 1);
            self.refine(m, y, z, depth + 1);
            return;
        }
        let (m1, m2) = (mxy as usize, myz as usize);
        self.refine(m1, y, m2, depth + 1);
        self.refine(x, m1, m2, depth + 1);
        self.refine(x, m2, z, depth + 1);
    }
}

#[allow(clippy::too_many_arguments)]
fn face(
    b: &Brep,
    f: &crate::dm3_objects::BrepFace,
    fi: i32,
    s: &Obj,
    tol: f64,
    out: &mut Builder,
    edge_cache: &mut HashMap<usize, Option<EdgeSamples>>,
    max_triangles: f64,
    stats: &mut Stats,
) -> bool {
    let dom = surface_domain(s);
    let mut loops: Vec<Loop> = Vec::new();
    let free = f.li.is_empty(); // a lone surface (no trims): its whole domain, and nothing beside it to match
    if free {
        let [[u0, u1], [v0, v1]] = dom;
        let n = 8usize;
        let mut uv: Vec<[f64; 2]> = Vec::new();
        let nf = n as f64;
        for k in 0..n {
            uv.push([u0 + (u1 - u0) * k as f64 / nf, v0]);
        }
        for k in 0..n {
            uv.push([u1, v0 + (v1 - v0) * k as f64 / nf]);
        }
        for k in 0..n {
            uv.push([u1 - (u1 - u0) * k as f64 / nf, v1]);
        }
        for k in 0..n {
            uv.push([u0, v1 - (v1 - v0) * k as f64 / nf]);
        }
        let p = vec![None; uv.len()];
        loops.push(Loop { outer: true, uv, p });
    }
    for li in &f.li {
        let Some(l) = b.l.get((*li).max(0) as usize) else { return false };
        if l.kind != 1 && l.kind != 2 {
            continue; // slits and curves on the surface bound nothing
        }
        let mut uv: Vec<[f64; 2]> = Vec::new();
        let mut p3: Vec<Option<P3>> = Vec::new();
        for ti in &l.ti {
            let Some(t) = b.t.get((*ti).max(0) as usize) else { return false };
            let Some(c2) = b.c2.get(t.c2i.max(0) as usize).and_then(Option::as_ref) else { return false };
            if !curve_ok(Some(c2)) {
                return false;
            }
            let [q0, q1] = t.proxy;
            let at = |s: f64| curve_at(c2, if t.rev { q1 - s * (q1 - q0) } else { q0 + s * (q1 - q0) });
            let (mut fr, mut pts): (Vec<f64>, Option<Vec<P3>>);
            let es = if t.ei >= 0 { edge_samples(b, t.ei as usize, tol, edge_cache) } else { None };
            if let Some(es) = es {
                fr = es.s.clone();
                pts = Some(es.pts.clone());
                if t.rev3d {
                    fr = fr.iter().map(|x| 1.0 - x).rev().collect();
                    pts = pts.map(|mut p| {
                        p.reverse();
                        p
                    });
                }
            } else if t.kind == 4 || t.ei < 0 {
                fr = vec![0.0, 1.0]; // singular (a pole): every point of it is one point in space
                let v = b.v.get(t.vi[0].max(0) as usize).filter(|_| t.vi[0] >= 0);
                pts = v.map(|v| vec![*v, *v]);
            } else {
                let tl = jmax(dom[0][1] - dom[0][0], dom[1][1] - dom[1][0]) * 1e-3;
                let d = sample_curve(c2, tl, Some([q0, q1]));
                let den = jor(q1 - q0, 1.0);
                fr = d.ts.iter().map(|x| (x - q0) / den).collect();
                pts = None;
                if t.rev {
                    fr = fr.iter().map(|x| 1.0 - x).rev().collect();
                }
            }
            for k in 0..fr.len().saturating_sub(1) {
                let p = at(fr[k]);
                uv.push([p[0], p[1]]);
                p3.push(pts.as_ref().and_then(|p| p.get(k).copied()));
            }
        }
        // drop repeats (a loop that comes back to a point it just left)
        let mut u2: Vec<[f64; 2]> = Vec::new();
        let mut p2: Vec<Option<P3>> = Vec::new();
        for k in 0..uv.len() {
            let q = uv[k];
            if let Some(prev) = u2.last() {
                if (prev[0] - q[0]).abs() < 1e-12 && (prev[1] - q[1]).abs() < 1e-12 {
                    continue;
                }
            }
            u2.push(q);
            p2.push(p3[k]);
        }
        while u2.len() > 1 && (u2[0][0] - u2[u2.len() - 1][0]).abs() < 1e-12 && (u2[0][1] - u2[u2.len() - 1][1]).abs() < 1e-12 {
            u2.pop();
            p2.pop();
        }
        if u2.len() >= 3 {
            loops.push(Loop { outer: l.kind == 1, uv: u2, p: p2 });
        }
    }
    if loops.is_empty() {
        return false;
    }
    loops.sort_by_key(|l| !l.outer);
    if !loops[0].outer {
        return false;
    }
    // triangulate in (u, v), scaled so a step in u and one in v are about as long on the surface
    let du = jor(dom[0][1] - dom[0][0], 1.0);
    let dv = jor(dom[1][1] - dom[1][0], 1.0);
    let along = |fun: &dyn Fn(f64) -> P3| -> f64 {
        let mut l = 0.0;
        let mut prev: Option<P3> = None;
        for k in 0..=8 {
            let p = fun(f64::from(k) / 8.0);
            if let Some(pr) = prev {
                l += len(&sub(&p, &pr));
            }
            prev = Some(p);
        }
        l
    };
    let vm = dom[1][0] + dv / 2.0;
    let um = dom[0][0] + du / 2.0;
    let lu = jmax(along(&|t| surface_at(s, dom[0][0] + t * du, vm)), 1e-12);
    let lv = jmax(along(&|t| surface_at(s, um, dom[1][0] + t * dv)), 1e-12);
    let ku = lu / du;
    let kv = lv / dv;
    let mut flat: Vec<f64> = Vec::new();
    let mut holes: Vec<usize> = Vec::new();
    let (mut uu, mut vv, mut pp): (Vec<f64>, Vec<f64>, Vec<Option<P3>>) = (Vec::new(), Vec::new(), Vec::new());
    for (li, l) in loops.iter().enumerate() {
        if li != 0 {
            holes.push(uu.len());
        }
        for k in 0..l.uv.len() {
            flat.push(l.uv[k][0] * ku);
            flat.push(l.uv[k][1] * kv);
            uu.push(l.uv[k][0]);
            vv.push(l.uv[k][1]);
            pp.push(l.p[k]);
        }
    }
    let mut tris = earcut(&flat, &holes);
    if tris.is_empty() {
        return false;
    }
    // points inside, on a grid as fine as the surface bends, then Delaunay flips (no fans of slivers to refine)
    let nb = uu.len();
    let (mut xs, mut ys): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
    for k in (0..flat.len()).step_by(2) {
        xs.push(flat[k]);
        ys.push(flat[k + 1]);
    }
    let h = grid_step(s, &dom, tol, lu, lv);
    let pts = match h {
        Some(h) if h != 0.0 && !h.is_nan() => inside_points(&loops, ku, kv, h, &dom),
        _ => Vec::new(),
    };
    tris = if pts.is_empty() { flip_all(&mut xs, &mut ys, &tris) } else { insert_points(&mut xs, &mut ys, &tris, &pts) };
    for k in nb..xs.len() {
        uu.push(xs[k] / ku);
        vv.push(ys[k] / kv);
        pp.push(None);
    }
    // vertices: boundary ones on the edges (shared with the neighbour), the rest on the surface
    let base = out.nv();
    let nrm0 = |u: f64, v: f64| -> Option<P3> {
        let n = normal_at(s, u, v, Some(dom));
        match n {
            Some(n) if f.rev => Some([-n[0], -n[1], -n[2]]),
            n => n,
        }
    };
    let mut vn: Vec<Option<P3>> = Vec::new();
    for k in 0..uu.len() {
        let p = pp[k].unwrap_or_else(|| surface_at(s, uu[k], vv[k]));
        let n = nrm0(uu[k], vv[k]);
        vn.push(n);
        out.add(&p, n.as_ref());
    }
    // the loop sides may not be halved: the face beside them has the same points there
    let mut boundary: HashSet<usize> = HashSet::new();
    let mut start = 0usize;
    for l in &loops {
        let n = l.uv.len();
        for k in 0..n {
            let a = start + k;
            let c = start + (k + 1) % n;
            boundary.insert(a.min(c) * nb + a.max(c));
        }
        start += n;
    }
    let mut rf = Refiner {
        s,
        dom,
        out,
        base,
        nb,
        free,
        rev: f.rev,
        tol,
        vu: uu,
        vv,
        vn,
        boundary,
        mids: HashMap::new(),
        min_len: tol * 2.0,
        cos_max: (20.0 * std::f64::consts::PI / 180.0).cos(),
        capped: false,
        max_triangles,
        fi,
    };
    let mut k = 0;
    while k + 2 < tris.len() {
        rf.refine(tris[k], tris[k + 1], tris[k + 2], 0);
        k += 3;
    }
    if rf.capped {
        stats.capped += 1;
    }
    true
}

/// `gridStep(S, dom, tol, Lu, Lv)`: the grid step (in the scaled (u, v) plane, about surface length) for a face, from the
/// most the surface bends, so a chord stays within `tol` (sagitta L²κ/8) and turns at most ~20°; `None` for a flat face.
fn grid_step(s: &Obj, dom: &[[f64; 2]; 2], tol: f64, lu: f64, lv: f64) -> Option<f64> {
    let n = 8usize;
    let mut nn: Vec<Option<P3>> = Vec::new();
    let mut pp: Vec<P3> = Vec::new();
    for i in 0..=n {
        for j in 0..=n {
            let u = dom[0][0] + (dom[0][1] - dom[0][0]) * i as f64 / n as f64;
            let v = dom[1][0] + (dom[1][1] - dom[1][0]) * j as f64 / n as f64;
            nn.push(normal_at(s, u, v, Some(*dom)));
            pp.push(surface_at(s, u, v));
        }
    }
    let mut ks: Vec<f64> = Vec::new();
    let at = |i: usize, j: usize| i * (n + 1) + j;
    let near = jmin(lu, lv) / n as f64 / 4.0; // pairs closer than this sit at a pole or a pinch: their normals say nothing
    for i in 0..=n {
        for j in 0..=n {
            for (a, b) in [(i + 1, j), (i, j + 1)] {
                if a > n || b > n {
                    continue;
                }
                let (n0, n1) = (nn[at(i, j)], nn[at(a, b)]);
                let d = len(&sub(&pp[at(i, j)], &pp[at(a, b)]));
                let (Some(n0), Some(n1)) = (n0, n1) else { continue };
                if d <= near || d.is_nan() {
                    continue;
                }
                let ang = jmax(-1.0, jmin(1.0, dot(&n0, &n1))).acos();
                ks.push(ang / d);
            }
        }
    }
    // the grid follows how the face bends over most of it; the edge halving after it handles the tight places (an apex)
    sort_by(&mut ks, |a, b| a - b);
    let k = if ks.is_empty() { 0.0 } else { ks[((ks.len() as f64) * 0.75).floor() as usize] };
    if k < 1e-9 {
        return None;
    }
    let mut h = jmin((8.0 * tol / k).sqrt(), 0.349 / k);
    let big = jmax(lu, lv);
    h = jmax(jmax(h, big / 400.0), ((lu * lv) / MAX_GRID).sqrt());
    if h < big { Some(h) } else { None }
}

/// `insidePoints(loops, ku, kv, h, dom)`: grid points inside the face's loops (even-odd), at least half a step from every side.
fn inside_points(loops: &[Loop], ku: f64, kv: f64, h: f64, dom: &[[f64; 2]; 2]) -> Vec<[f64; 2]> {
    let mut segs: Vec<[f64; 4]> = Vec::new();
    for l in loops {
        for k in 0..l.uv.len() {
            let a = l.uv[k];
            let b = l.uv[(k + 1) % l.uv.len()];
            segs.push([a[0] * ku, a[1] * kv, b[0] * ku, b[1] * kv]);
        }
    }
    let (x0, x1, y0, y1) = (dom[0][0] * ku, dom[0][1] * ku, dom[1][0] * kv, dom[1][1] * kv);
    let lo = [jmin(x0, x1), jmin(y0, y1)];
    let hi = [jmax(x0, x1), jmax(y0, y1)];
    let nx = ((hi[0] - lo[0]) / h).floor();
    let ny = ((hi[1] - lo[1]) / h).floor();
    if nx < 1.0 && ny < 1.0 {
        return Vec::new();
    }
    let gx = (hi[0] - lo[0]) / (nx + 1.0);
    let gy = (hi[1] - lo[1]) / (ny + 1.0);
    // the sides in buckets by row, for the distance test
    let rows = jmax(1.0, ny + 1.0);
    let nb = if rows.is_finite() && rows < 1e8 { rows as usize + 2 } else { return Vec::new() };
    let mut bucket: Vec<Vec<usize>> = vec![Vec::new(); nb];
    let row_of = |y: f64| jmax(0.0, jmin(rows + 1.0, ((y - lo[1]) / gy).floor()));
    for (k, sg) in segs.iter().enumerate() {
        let a = row_of(jmin(sg[1], sg[3]));
        let b = row_of(jmax(sg[1], sg[3]));
        let mut r = a;
        while r <= b {
            if let Some(v) = bucket.get_mut(r as usize) {
                v.push(k);
            }
            r += 1.0;
        }
    }
    let mut out: Vec<[f64; 2]> = Vec::new();
    let mut j = 1.0;
    while j <= ny {
        let y = lo[1] + j * gy;
        let r = row_of(y);
        let mut near: Vec<usize> = Vec::new();
        if r >= 1.0 {
            if let Some(v) = bucket.get((r - 1.0) as usize) {
                near.extend(v);
            }
        }
        if let Some(v) = bucket.get(r as usize) {
            near.extend(v);
        }
        if let Some(v) = bucket.get((r + 1.0) as usize) {
            near.extend(v);
        }
        // crossings of this row by every side (even-odd)
        let mut xs: Vec<f64> = Vec::new();
        for sg in &segs {
            let [ax, ay, bx, by] = *sg;
            if (ay > y) != (by > y) {
                xs.push(ax + (y - ay) * (bx - ax) / (by - ay));
            }
        }
        sort_by(&mut xs, |a, b| a - b);
        let mut i = 1.0;
        while i <= nx {
            let x = lo[0] + i * gx;
            let c = xs.iter().take_while(|v| **v < x).count();
            i += 1.0;
            if c % 2 == 0 {
                continue;
            }
            let mut ok = true;
            for k in &near {
                let [ax, ay, bx, by] = segs[*k];
                let (dx, dy) = (bx - ax, by - ay);
                let l = dx * dx + dy * dy;
                let t = if l != 0.0 && !l.is_nan() { jmax(0.0, jmin(1.0, ((x - ax) * dx + (y - ay) * dy) / l)) } else { 0.0 };
                if cc_m3d::js::hypot2(x - ax - t * dx, y - ay - t * dy) < 0.5 * jmin(gx, gy) {
                    ok = false;
                    break;
                }
            }
            if ok {
                out.push([x, y]);
            }
        }
        j += 1.0;
    }
    out
}

// ------------------------------------------------------------------------------------------------------ extrusions

/// `tessellateExtrusion(e, { tol, mode, stats })`: walls along the path from each profile, caps from the closed ones (outer
/// with its holes); `None` when the extrusion cannot be read.
pub fn tessellate_extrusion(e: &Extrusion, tol: f64, mode: Mode, stats: &mut Stats) -> Option<TriMesh> {
    if mode != Mode::Ours {
        if let Some(m) = &e.mesh {
            let mut out = Builder::default();
            out.mesh(m, 0);
            stats.cached += 1;
            return Some(out.done());
        }
    }
    let profiles: Vec<&Obj> = match e.profile.as_deref() {
        Some(Obj::PolyCurve(pc)) if e.count > 1 => pc.segs.iter().collect(),
        Some(p) => vec![p],
        None => Vec::new(),
    };
    if profiles.is_empty() || !profiles.iter().all(|p| curve_ok(Some(p))) {
        bump(&mut stats.not_read, "extrusion");
        return None;
    }
    let (Some(t), Some(uu)) = (unit(&sub(&e.path[1], &e.path[0])), unit(&e.up)) else {
        bump(&mut stats.not_read, "extrusion");
        return None;
    };
    let Some(x) = unit(&cross(&uu, &t)) else {
        bump(&mut stats.not_read, "extrusion");
        return None;
    };
    let y = cross(&t, &x);
    let at = |s: f64| -> P3 { [0, 1, 2].map(|k| e.path[0][k] + (e.path[1][k] - e.path[0][k]) * s) };
    let p0 = at(e.t[0]);
    let p1 = at(e.t[1]);
    let place = |o: &P3, q: &[f64; 2]| -> P3 {
        [o[0] + q[0] * x[0] + q[1] * y[0], o[1] + q[0] * x[1] + q[1] * y[1], o[2] + q[0] * x[2] + q[1] * y[2]]
    };
    if e.mitered {
        stats.mitered += 1;
    }
    let mut out = Builder::default();
    struct Ring {
        ring: Vec<P3>,
        closed: bool,
    }
    let mut rings: Vec<Ring> = Vec::new();
    for (k, pc) in profiles.iter().enumerate() {
        let pts = sample_curve(pc, tol, None).pts;
        let n = pts.len();
        let closed = n > 2 && cc_m3d::js::hypot2(pts[0][0] - pts[n - 1][0], pts[0][1] - pts[n - 1][1]) <= jmax(tol, 1e-9);
        let mut ring: Vec<P3> = if closed { pts[..n - 1].to_vec() } else { pts.clone() };
        let m = ring.len();
        let mut area = 0.0;
        for (i, p) in ring.iter().enumerate() {
            let q = ring[(i + 1) % m];
            area += p[0] * q[1] - q[0] * p[1];
        }
        if closed && ((k == 0) != (area > 0.0)) {
            ring.reverse(); // outer turns left, holes right: walls face out
        }
        rings.push(Ring { ring, closed });
    }
    let mut face_id: i32 = 0;
    for r in &rings {
        let n = r.ring.len();
        let segs = if r.closed { n } else { n.saturating_sub(1) };
        // a new face where the profile turns sharply (a corner of a rectangle), one face along a smooth run
        let mut prev_dir: Option<P3> = None;
        for i in 0..segs {
            let a = r.ring[i];
            let c = r.ring[(i + 1) % n];
            let Some(dir) = unit(&[c[0] - a[0], c[1] - a[1], 0.0]) else { continue };
            if prev_dir.is_none_or(|pd| dot(&dir, &pd) < (30.0 * std::f64::consts::PI / 180.0).cos()) {
                face_id += 1;
            }
            prev_dir = Some(dir);
            let nn = [dir[1] * x[0] - dir[0] * y[0], dir[1] * x[1] - dir[0] * y[1], dir[1] * x[2] - dir[0] * y[2]];
            let i0 = out.add(&place(&p0, &[a[0], a[1]]), Some(&nn));
            let i1 = out.add(&place(&p0, &[c[0], c[1]]), Some(&nn));
            let i2 = out.add(&place(&p1, &[c[0], c[1]]), Some(&nn));
            let i3 = out.add(&place(&p1, &[a[0], a[1]]), Some(&nn));
            out.tri(i0, i1, i2, face_id);
            out.tri(i0, i2, i3, face_id);
        }
    }
    let cap_rings: Vec<&Ring> = rings.iter().filter(|r| r.closed).collect();
    let capped = if e.old_caps { rings.first().is_some_and(|r| r.closed) } else { true };
    if !cap_rings.is_empty() && rings[0].closed && capped {
        let mut flat: Vec<f64> = Vec::new();
        let mut holes: Vec<usize> = Vec::new();
        let mut pts: Vec<P3> = Vec::new();
        for (k, r) in cap_rings.iter().enumerate() {
            if k != 0 {
                holes.push(pts.len());
            }
            for p in &r.ring {
                flat.push(p[0]);
                flat.push(p[1]);
                pts.push(*p);
            }
        }
        let tris = earcut(&flat, &holes);
        let neg_t = [-t[0], -t[1], -t[2]];
        for (end, o, nn) in [(0usize, &p0, &neg_t), (1usize, &p1, &t)] {
            if !e.cap[end] && !e.old_caps {
                continue;
            }
            face_id += 1;
            let base = out.nv();
            for p in &pts {
                out.add(&place(o, &[p[0], p[1]]), Some(nn));
            }
            let mut k = 0;
            while k + 2 < tris.len() {
                let (a, c, d) = (tris[k], tris[k + 1], tris[k + 2]);
                k += 3;
                let (Some(pa), Some(pc), Some(pd)) = (pts.get(a), pts.get(c), pts.get(d)) else { continue };
                let ar = (pc[0] - pa[0]) * (pd[1] - pa[1]) - (pd[0] - pa[0]) * (pc[1] - pa[1]);
                let up = (ar > 0.0) == (end == 1);
                if up {
                    out.tri(base + a, base + c, base + d, face_id);
                } else {
                    out.tri(base + a, base + d, base + c, face_id);
                }
            }
        }
    }
    bump(&mut stats.ours, "extrusion");
    Some(out.done())
}
