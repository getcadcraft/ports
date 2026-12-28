//! nurbs/reverse.js — cc-nurbs (0.9 SU.1082): REVERSE ENGINEERING. A scanned triangle mesh goes in; trimmed NURBS faces
//! come out, each with its fit error measured against the mesh. Ported from `modelcraft-v0.17.0/app/nurbs/reverse.js`
//! (shipped unchanged by ModelCraft and PartCraft). The same seeded sampling, the same limits and the same order of
//! every random draw as the JS, so the same mesh gives the same faces.
//!
//! Differences from the JS, all on input the JS cannot sensibly meet:
//!  * a triangle that names a vertex that does not exist is dropped (the JS reads `undefined` and carries NaN on);
//!  * `intoDoc` takes the patch set directly (the JS is handed `doc.js`'s `add` and `setTrim` to avoid an import cycle);
//!  * the JS reads a `const set` before its declaration when a leftover piece is a whole torus (a temporal-dead-zone
//!    ReferenceError, reached only when no earlier pass has already taken that torus); here the set is made first.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use serde_json::{Value, json};

use crate::js;
use crate::jsmath::JsMath;
use crate::nurbs_basis as ba;
use crate::nurbs_construct as k;
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{self as t, Fail, FailVar, Trim};
use crate::nurbs_vec as v;

type P3 = [f64; 3];
type M3 = [[f64; 3]; 3];

const RAD: f64 = std::f64::consts::PI / 180.0;
const PI: f64 = std::f64::consts::PI;
const TAU: f64 = 2.0 * std::f64::consts::PI;

// ------------------------------------------------------------------------------------------------ vectors

fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: P3, x: f64) -> P3 {
    [a[0] * x, a[1] * x, a[2] * x]
}
fn dot(a: P3, b: P3) -> f64 {
    let mut s = 0.0;
    for i in 0..3 {
        s += a[i] * b[i];
    }
    s
}
fn len(a: P3) -> f64 {
    dot(a, a).sqrt()
}
fn dist(a: P3, b: P3) -> f64 {
    let mut s = 0.0;
    for i in 0..3 {
        let d = a[i] - b[i];
        s += d * d;
    }
    s.sqrt()
}
fn cross(a: P3, b: P3) -> P3 {
    v::cross(a, b)
}
fn norm(a: P3) -> P3 {
    let r = v::norm(&a);
    [r[0], r[1], r[2]]
}
fn perp(a: P3) -> P3 {
    v::perp(a)
}
fn p3(a: &[f64]) -> P3 {
    [a[0], a[1], a[2]]
}

fn fail(code: &'static str) -> Fail {
    Fail::new(code)
}

// ------------------------------------------------------------------------------------------------ the generator

/// The seeded generator of `rng(seed)` (a 32-bit mixer): the same sequence as the JS.
#[derive(Clone, Debug)]
pub struct Rng {
    a: u32,
}

impl Rng {
    pub fn new(seed: f64) -> Rng {
        let s = js_u32(seed);
        Rng { a: if s == 0 { 1 } else { s } }
    }
    pub fn next(&mut self) -> f64 {
        self.a = self.a.wrapping_add(0x6D2B_79F5);
        let mut t = self.a;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        f64::from(t ^ (t >> 14)) / 4294967296.0
    }
}

/// `x >>> 0` for a number.
fn js_u32(x: f64) -> u32 {
    if !x.is_finite() {
        return 0;
    }
    let m = x.trunc().rem_euclid(4294967296.0);
    m as u32
}

// ------------------------------------------------------------------------------------------------ the mesh

/// A triangle mesh: `positions` x, y, z flat; `indices` three per triangle.
#[derive(Clone, Debug)]
pub struct Mesh<'a> {
    pub positions: &'a [f64],
    pub indices: &'a [usize],
}

/// The welded mesh: positions, triangles, normals, areas and centres, neighbours across shared edges.
#[derive(Clone, Debug)]
pub struct Prepared {
    pub p: Vec<f64>,
    pub tri: Vec<usize>,
    pub nrm: Vec<f64>,
    pub area: Vec<f64>,
    pub cen: Vec<f64>,
    pub nt: usize,
    pub nb: Vec<Vec<usize>>,
    pub size: f64,
    pub total: f64,
    pub lo: P3,
    pub hi: P3,
}

/// `prepare(mesh, maxTriangles)`: weld, drop degenerate triangles, normals and areas, neighbours.
pub fn prepare(mesh: &Mesh, max_triangles: f64) -> Result<Prepared, Fail> {
    let (p0, i0) = (mesh.positions, mesh.indices);
    if i0.len() < 3 || p0.len() < 9 {
        return Err(fail("nurbs.err.scan_empty"));
    }
    if i0.len() as f64 / 3.0 > max_triangles {
        return Err(Fail::with("nurbs.err.scan_big", vec![("max", FailVar::Num(max_triangles))]));
    }
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    if p0.len() % 3 != 0 {
        return Err(fail("nurbs.err.scan_empty"));
    }
    for ch in p0.chunks(3) {
        for kk in 0..3 {
            let x = ch[kk];
            if !x.is_finite() {
                return Err(fail("nurbs.err.scan_empty"));
            }
            if x < lo[kk] {
                lo[kk] = x;
            }
            if x > hi[kk] {
                hi[kk] = x;
            }
        }
    }
    let size = js::max(1e-9, js::hypot3(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]));
    let q = size * 1e-7;
    let nv0 = p0.len() / 3;
    let mut map: HashMap<(i64, i64, i64), usize> = HashMap::new();
    let mut remap = vec![0usize; nv0];
    let mut pp: Vec<f64> = Vec::new();
    for i in 0..nv0 {
        let key = (
            js::round((p0[i * 3] - lo[0]) / q) as i64,
            js::round((p0[i * 3 + 1] - lo[1]) / q) as i64,
            js::round((p0[i * 3 + 2] - lo[2]) / q) as i64,
        );
        let id = match map.get(&key) {
            Some(id) => *id,
            None => {
                let id = pp.len() / 3;
                map.insert(key, id);
                pp.extend_from_slice(&[p0[i * 3], p0[i * 3 + 1], p0[i * 3 + 2]]);
                id
            }
        };
        remap[i] = id;
    }
    let mut tri: Vec<usize> = Vec::new();
    let mut nrm: Vec<f64> = Vec::new();
    let mut area: Vec<f64> = Vec::new();
    let mut cen: Vec<f64> = Vec::new();
    for ch in i0.as_chunks::<3>().0 {
        let (ia, ib, ic) = (ch[0], ch[1], ch[2]);
        if ia >= nv0 || ib >= nv0 || ic >= nv0 {
            continue;
        }
        let (a, b, cc) = (remap[ia], remap[ib], remap[ic]);
        if a == b || b == cc || a == cc {
            continue;
        }
        let pa = [pp[a * 3], pp[a * 3 + 1], pp[a * 3 + 2]];
        let pb = [pp[b * 3], pp[b * 3 + 1], pp[b * 3 + 2]];
        let pc = [pp[cc * 3], pp[cc * 3 + 1], pp[cc * 3 + 2]];
        let n = cross(sub(pb, pa), sub(pc, pa));
        let l = len(n);
        if l < 1e-12 * size * size {
            continue;
        }
        tri.extend_from_slice(&[a, b, cc]);
        nrm.extend_from_slice(&[n[0] / l, n[1] / l, n[2] / l]);
        area.push(l / 2.0);
        cen.extend_from_slice(&[(pa[0] + pb[0] + pc[0]) / 3.0, (pa[1] + pb[1] + pc[1]) / 3.0, (pa[2] + pb[2] + pc[2]) / 3.0]);
    }
    let nt = tri.len() / 3;
    if nt < 1 {
        return Err(fail("nurbs.err.scan_empty"));
    }
    // edge -> the triangles that use it, in the order the JS Map holds them
    let mut eidx: HashMap<(usize, usize), usize> = HashMap::new();
    let mut elist: Vec<Vec<usize>> = Vec::new();
    for tt in 0..nt {
        for kk in 0..3 {
            let a = tri[tt * 3 + kk];
            let b = tri[tt * 3 + (kk + 1) % 3];
            let key = (a.min(b), a.max(b));
            match eidx.get(&key) {
                Some(ix) => elist[*ix].push(tt),
                None => {
                    eidx.insert(key, elist.len());
                    elist.push(vec![tt]);
                }
            }
        }
    }
    let mut nb: Vec<Vec<usize>> = vec![Vec::new(); nt];
    for e in &elist {
        if e.len() == 2 {
            nb[e[0]].push(e[1]);
            nb[e[1]].push(e[0]);
        }
    }
    let mut total = 0.0;
    for a in &area {
        total += a;
    }
    Ok(Prepared { p: pp, tri, nrm, area, cen, nt, nb, size, total, lo, hi })
}

impl Prepared {
    fn pt(&self, i: usize) -> P3 {
        [self.p[i * 3], self.p[i * 3 + 1], self.p[i * 3 + 2]]
    }
    fn nv(&self, t: usize) -> P3 {
        [self.nrm[t * 3], self.nrm[t * 3 + 1], self.nrm[t * 3 + 2]]
    }
    fn cn(&self, t: usize) -> P3 {
        [self.cen[t * 3], self.cen[t * 3 + 1], self.cen[t * 3 + 2]]
    }
}

/// A connected piece: its triangles and total area.
#[derive(Clone, Debug)]
pub struct Comp {
    pub tris: Vec<usize>,
    pub area: f64,
}

/// `components(M, inSet)`: connected pieces of the flagged triangles, by shared edges; largest area first.
fn components(m: &Prepared, in_set: &[bool]) -> Vec<Comp> {
    let mut seen = vec![false; m.nt];
    let mut out: Vec<Comp> = Vec::new();
    for st in 0..m.nt {
        if !in_set[st] || seen[st] {
            continue;
        }
        let mut list = vec![st];
        seen[st] = true;
        let mut h = 0;
        while h < list.len() {
            for &n in &m.nb[list[h]] {
                if in_set[n] && !seen[n] {
                    seen[n] = true;
                    list.push(n);
                }
            }
            h += 1;
        }
        let mut a = 0.0;
        for &t in &list {
            a += m.area[t];
        }
        out.push(Comp { tris: list, area: a });
    }
    out.sort_by(|x, y| cmp_diff(y.area - x.area));
    out
}

/// A JS comparator's number as an ordering (NaN counts as 0).
fn cmp_diff(d: f64) -> std::cmp::Ordering {
    if d < 0.0 {
        std::cmp::Ordering::Less
    } else if d > 0.0 {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}

// ------------------------------------------------------------------------------------------------ small linear algebra

/// `eigen3(A)`: eigenvalues ascending and the eigenvectors (Jacobi), in that order.
pub fn eigen3(a0: &M3) -> ([f64; 3], [P3; 3]) {
    let mut a = *a0;
    let mut vv: M3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _sweep in 0..30 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off < 1e-300 {
            break;
        }
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-300 {
                continue;
            }
            let th = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let th1 = if th == 0.0 || th.is_nan() { 1.0 } else { th };
            let t = th1.signum() / (th.abs() + (th * th + 1.0).sqrt());
            let cc = 1.0 / (t * t + 1.0).sqrt();
            let ss = t * cc;
            for kk in 0..3 {
                let (x, y) = (a[kk][p], a[kk][q]);
                a[kk][p] = cc * x - ss * y;
                a[kk][q] = ss * x + cc * y;
            }
            for kk in 0..3 {
                let (x, y) = (a[p][kk], a[q][kk]);
                a[p][kk] = cc * x - ss * y;
                a[q][kk] = ss * x + cc * y;
            }
            for kk in 0..3 {
                let (x, y) = (vv[kk][p], vv[kk][q]);
                vv[kk][p] = cc * x - ss * y;
                vv[kk][q] = ss * x + cc * y;
            }
        }
    }
    let mut idx = [0usize, 1, 2];
    idx.sort_by(|&i, &j| cmp_diff(a[i][i] - a[j][j]));
    (
        [a[idx[0]][idx[0]], a[idx[1]][idx[1]], a[idx[2]][idx[2]]],
        [
            [vv[0][idx[0]], vv[1][idx[0]], vv[2][idx[0]]],
            [vv[0][idx[1]], vv[1][idx[1]], vv[2][idx[1]]],
            [vv[0][idx[2]], vv[1][idx[2]], vv[2][idx[2]]],
        ],
    )
}

fn outer3(acc: &mut M3, x: P3, w: f64) {
    for i in 0..3 {
        for j in 0..3 {
            acc[i][j] += w * x[i] * x[j];
        }
    }
}
fn zero3() -> M3 {
    [[0.0; 3]; 3]
}

/// `V.solve` on a small system given as rows; the solution's rows.
fn solve(a: Vec<Vec<f64>>, b: Vec<Vec<f64>>) -> Option<Vec<Vec<f64>>> {
    v::solve(&a, &b)
}
fn mat_rows(a: &M3) -> Vec<Vec<f64>> {
    a.iter().map(|r| r.to_vec()).collect()
}

fn verts_of(m: &Prepared, tris: &[usize]) -> Vec<usize> {
    let mut seen: HashSet<usize> = HashSet::new();
    let mut out = Vec::new();
    for &t in tris {
        for kk in 0..3 {
            let vi = m.tri[t * 3 + kk];
            if seen.insert(vi) {
                out.push(vi);
            }
        }
    }
    out
}

// ------------------------------------------------------------------------------------------------ the models

/// A surface model found in the mesh.
#[derive(Clone, Debug, PartialEq)]
pub enum Model {
    /// A plane: a point, the normal, and two in-plane axes (zero until refined).
    Plane { o: P3, n: P3, e1: P3, e2: P3 },
    /// A cylinder: axis direction, a point on the axis, radius.
    Cyl { a: P3, c: P3, r: f64 },
    /// A sphere.
    Sph { c: P3, r: f64 },
    /// A cone: apex, axis direction, half angle.
    Cone { apex: P3, a: P3, alpha: f64 },
    /// A torus: centre of the tube circle's middle, axis, major radius, tube radius.
    Tor { c: P3, a: P3, big: f64, r: f64 },
}

impl Model {
    /// The JS `kind` string.
    pub fn kind(&self) -> &'static str {
        match self {
            Model::Plane { .. } => "plane",
            Model::Cyl { .. } => "cylinder",
            Model::Sph { .. } => "sphere",
            Model::Cone { .. } => "cone",
            Model::Tor { .. } => "torus",
        }
    }
}

fn plane_from(pts: &[P3]) -> Model {
    let mut cc = [0.0, 0.0, 0.0];
    for p in pts {
        cc[0] += p[0];
        cc[1] += p[1];
        cc[2] += p[2];
    }
    cc[0] /= pts.len() as f64;
    cc[1] /= pts.len() as f64;
    cc[2] /= pts.len() as f64;
    let mut cov = zero3();
    for p in pts {
        outer3(&mut cov, sub(*p, cc), 1.0);
    }
    let (_, e) = eigen3(&cov);
    Model::Plane { o: cc, n: e[0], e1: e[2], e2: e[1] }
}
fn plane_fit(m: &Prepared, tris: &[usize]) -> Model {
    let pts: Vec<P3> = verts_of(m, tris).iter().map(|&i| m.pt(i)).collect();
    plane_from(&pts)
}

fn plane_inliers(m: &Prepared, md: &Model, tol: f64, cos_a: f64, in_set: &[bool], out: &mut [bool]) {
    let Model::Plane { o, n, .. } = md else { return };
    for tt in 0..m.nt {
        if !in_set[tt] {
            continue;
        }
        if dot(m.nv(tt), *n).abs() < cos_a {
            continue;
        }
        let mut ok = true;
        let mut kk = 0;
        while kk < 3 && ok {
            ok = dot(sub(m.pt(m.tri[tt * 3 + kk]), *o), *n).abs() <= tol;
            kk += 1;
        }
        if ok {
            out[tt] = true;
        }
    }
}

fn cyl_frame(a: P3) -> (P3, P3) {
    let e1 = perp(a);
    (e1, cross(a, e1))
}

/// `circleFit(pts, a, origin)`: the circle in the plane square to the axis through the projected points (Kasa).
fn circle_fit(pts: &[P3], a: P3, origin: P3) -> Option<(P3, f64)> {
    let (e1, e2) = cyl_frame(a);
    let xs: Vec<[f64; 2]> = pts
        .iter()
        .map(|p| {
            let d = sub(*p, origin);
            [dot(d, e1), dot(d, e2)]
        })
        .collect();
    let mut ata = [[0.0f64; 3]; 3];
    let mut atb = [0.0f64; 3];
    for [x, y] in &xs {
        let r = [2.0 * x, 2.0 * y, 1.0];
        let b = x * x + y * y;
        for i in 0..3 {
            atb[i] += r[i] * b;
            for j in 0..3 {
                ata[i][j] += r[i] * r[j];
            }
        }
    }
    let s = solve(mat_rows(&ata), atb.iter().map(|x| vec![*x]).collect())?;
    let (cx, cy) = (s[0][0], s[1][0]);
    let r2 = s[2][0] + cx * cx + cy * cy;
    if !(r2 > 0.0) {
        return None;
    }
    Some((add(origin, add(mul(e1, cx), mul(e2, cy))), r2.sqrt()))
}

fn cyl_from_two(m: &Prepared, t1: usize, t2: usize, size: f64, tol: f64) -> Option<Model> {
    let (n1, n2) = (m.nv(t1), m.nv(t2));
    let a = cross(n1, n2);
    let l = len(a);
    if l < (10.0 * RAD).jsin() {
        return None;
    }
    let ax = mul(a, 1.0 / l);
    let (e1, e2) = cyl_frame(ax);
    let (p1, p2) = (m.cn(t1), m.cn(t2));
    let f = |p: P3| [dot(p, e1), dot(p, e2)];
    let (q1, q2, d1, d2) = (f(p1), f(p2), f(n1), f(n2));
    let det = d1[0] * -d2[1] - (-d2[0]) * d1[1];
    if det.abs() < 1e-9 {
        return None;
    }
    let (rx, ry) = (q2[0] - q1[0], q2[1] - q1[1]);
    let ss = (rx * -d2[1] - (-d2[0]) * ry) / det;
    let cx = q1[0] + ss * d1[0];
    let cy = q1[1] + ss * d1[1];
    let r = js::hypot2(q1[0] - cx, q1[1] - cy);
    if !(r > 3.0 * tol) || r > 10.0 * size {
        return None;
    }
    Some(Model::Cyl { a: ax, c: add(mul(e1, cx), mul(e2, cy)), r })
}
fn cyl_dist(md: &Model, p: P3) -> f64 {
    let Model::Cyl { a, c: cc, r } = md else { return f64::NAN };
    let d = sub(p, *cc);
    let z = dot(d, *a);
    (len(sub(d, mul(*a, z))) - r).abs()
}
fn cyl_inliers(m: &Prepared, md: &Model, tol: f64, cos_a: f64, in_set: &[bool], out: &mut [bool]) {
    let Model::Cyl { a, c: cc, .. } = md else { return };
    let sin_a = (1.0 - cos_a * cos_a).sqrt();
    for tt in 0..m.nt {
        if !in_set[tt] {
            continue;
        }
        let n = m.nv(tt);
        if dot(n, *a).abs() > sin_a {
            continue;
        }
        let mut ok = true;
        let mut kk = 0;
        while kk < 3 && ok {
            ok = cyl_dist(md, m.pt(m.tri[tt * 3 + kk])) <= tol;
            kk += 1;
        }
        if !ok {
            continue;
        }
        let d = sub(m.cn(tt), *cc);
        let rad = norm(sub(d, mul(*a, dot(d, *a))));
        if dot(n, rad).abs() >= cos_a {
            out[tt] = true;
        }
    }
}
/// `cylRefine(M, tris, m)` with the model's axis and a point on it.
fn cyl_refine(m: &Prepared, tris: &[usize], a0: P3, c0: P3) -> Option<Model> {
    let mut cov = zero3();
    for &t in tris {
        outer3(&mut cov, m.nv(t), m.area[t]);
    }
    let ax = eigen3(&cov).1[0];
    let pts: Vec<P3> = verts_of(m, tris).iter().map(|&i| m.pt(i)).collect();
    let o = c0;
    let a = if dot(ax, a0) < 0.0 { mul(ax, -1.0) } else { ax };
    let (cc, r) = circle_fit(&pts, a, o)?;
    Some(cyl_polish(&pts, a, cc, r))
}
/// `cylPolish(pts, m0)`: Gauss-Newton on the true distances (axis tilt, axis position, radius).
fn cyl_polish(pts: &[P3], a0: P3, c0: P3, r0: f64) -> Model {
    let (mut a, mut cc, mut r) = (a0, c0, r0);
    let rms = |a2: P3, c2: P3, r2: f64| {
        let mut s = 0.0;
        for p in pts {
            let d = sub(*p, c2);
            let z = dot(d, a2);
            let e = len(sub(d, mul(a2, z))) - r2;
            s += e * e;
        }
        (s / pts.len() as f64).sqrt()
    };
    let mut best = rms(a, cc, r);
    for _it in 0..6 {
        let (e1, e2) = cyl_frame(a);
        let mut h = [[0.0f64; 5]; 5];
        let mut g = [0.0f64; 5];
        for p in pts {
            let d = sub(*p, cc);
            let z = dot(d, a);
            let q = sub(d, mul(a, z));
            let rho = len(q);
            if rho < 1e-12 {
                continue;
            }
            let u = mul(q, 1.0 / rho);
            let (u1, u2) = (dot(u, e1), dot(u, e2));
            let jj = [-z * u1, -z * u2, -u1, -u2, -1.0];
            let res = rho - r;
            for i in 0..5 {
                g[i] += jj[i] * res;
                for j in 0..5 {
                    h[i][j] += jj[i] * jj[j];
                }
            }
        }
        let Some(dx) = solve(h.iter().map(|r| r.to_vec()).collect(), g.iter().map(|x| vec![-x]).collect()) else { break };
        let a2 = norm(add(a, add(mul(e1, dx[0][0]), mul(e2, dx[1][0]))));
        let c2 = add(cc, add(mul(e1, dx[2][0]), mul(e2, dx[3][0])));
        let r2 = r + dx[4][0];
        if !(r2 > 0.0) || !r2.is_finite() {
            break;
        }
        let nr = rms(a2, c2, r2);
        if !(nr <= best) {
            break;
        }
        a = a2;
        cc = c2;
        r = r2;
        best = nr;
    }
    Model::Cyl { a, c: cc, r }
}

/// `lineMid(p1, d1, p2, d2)`: the midpoint of the closest points of two lines, or None when they run parallel.
fn line_mid(p1: P3, d1: P3, p2: P3, d2: P3) -> Option<P3> {
    let w = sub(p1, p2);
    let (a, b, cc, d, e) = (dot(d1, d1), dot(d1, d2), dot(d2, d2), dot(d1, w), dot(d2, w));
    let den = a * cc - b * b;
    if den.abs() < 1e-12 {
        return None;
    }
    let ss = (b * e - cc * d) / den;
    let tt = (a * e - b * d) / den;
    Some(mul(add(add(p1, mul(d1, ss)), add(p2, mul(d2, tt))), 0.5))
}
fn sph_from_two(m: &Prepared, t1: usize, t2: usize, size: f64, tol: f64) -> Option<Model> {
    let (n1, n2) = (m.nv(t1), m.nv(t2));
    if len(cross(n1, n2)) < (10.0 * RAD).jsin() {
        return None;
    }
    let (p1, p2) = (m.cn(t1), m.cn(t2));
    let cc = line_mid(p1, n1, p2, n2)?;
    let (r1, r2) = (dist(cc, p1), dist(cc, p2));
    let r = (r1 + r2) / 2.0;
    if !(r > 3.0 * tol) || r > 10.0 * size || (r1 - r2).abs() > js::max(2.0 * tol, 0.02 * r) {
        return None;
    }
    Some(Model::Sph { c: cc, r })
}
fn sph_dist(md: &Model, p: P3) -> f64 {
    let Model::Sph { c: cc, r } = md else { return f64::NAN };
    (dist(p, *cc) - r).abs()
}
fn sph_inliers(m: &Prepared, md: &Model, tol: f64, cos_a: f64, in_set: &[bool], out: &mut [bool]) {
    let Model::Sph { c: cc, .. } = md else { return };
    for tt in 0..m.nt {
        if !in_set[tt] {
            continue;
        }
        let mut ok = true;
        let mut kk = 0;
        while kk < 3 && ok {
            ok = sph_dist(md, m.pt(m.tri[tt * 3 + kk])) <= tol;
            kk += 1;
        }
        if !ok || sph_dist(md, m.cn(tt)) > 2.0 * tol {
            continue;
        }
        let rad = norm(sub(m.cn(tt), *cc));
        if dot(m.nv(tt), rad).abs() >= cos_a {
            out[tt] = true;
        }
    }
}
/// `sphRefine`: algebraic sphere fit on centred points, then three Gauss-Newton steps on the true distances.
fn sph_refine(m: &Prepared, tris: &[usize]) -> Option<Model> {
    let pts: Vec<P3> = verts_of(m, tris).iter().map(|&i| m.pt(i)).collect();
    if pts.len() < 6 {
        return None;
    }
    let mut o = [0.0, 0.0, 0.0];
    for p in &pts {
        o[0] += p[0];
        o[1] += p[1];
        o[2] += p[2];
    }
    o[0] /= pts.len() as f64;
    o[1] /= pts.len() as f64;
    o[2] /= pts.len() as f64;
    let mut ata = [[0.0f64; 4]; 4];
    let mut atb = [0.0f64; 4];
    for p in &pts {
        let q = sub(*p, o);
        let r = [2.0 * q[0], 2.0 * q[1], 2.0 * q[2], 1.0];
        let b = dot(q, q);
        for i in 0..4 {
            atb[i] += r[i] * b;
            for j in 0..4 {
                ata[i][j] += r[i] * r[j];
            }
        }
    }
    let s = solve(ata.iter().map(|r| r.to_vec()).collect(), atb.iter().map(|x| vec![*x]).collect())?;
    let mut cc = add(o, [s[0][0], s[1][0], s[2][0]]);
    let mut r = js::max(0.0, s[3][0] + s[0][0].powi(2) + s[1][0].powi(2) + s[2][0].powi(2)).sqrt();
    if !(r > 0.0) {
        return None;
    }
    for _it in 0..3 {
        let mut h = [[0.0f64; 4]; 4];
        let mut g = [0.0f64; 4];
        for p in &pts {
            let d = sub(*p, cc);
            let l = len(d);
            if l < 1e-12 {
                continue;
            }
            let u = mul(d, 1.0 / l);
            let res = l - r;
            let jj = [-u[0], -u[1], -u[2], -1.0];
            for i in 0..4 {
                g[i] += jj[i] * res;
                for j in 0..4 {
                    h[i][j] += jj[i] * jj[j];
                }
            }
        }
        let Some(dx) = solve(h.iter().map(|r| r.to_vec()).collect(), g.iter().map(|x| vec![-x]).collect()) else { break };
        cc = add(cc, [dx[0][0], dx[1][0], dx[2][0]]);
        r += dx[3][0];
    }
    if !(r > 0.0) || !r.is_finite() || cc.iter().any(|x| !x.is_finite()) {
        return None;
    }
    Some(Model::Sph { c: cc, r })
}

fn cone_from_three(m: &Prepared, t1: usize, t2: usize, t3: usize, size: f64) -> Option<Model> {
    let n = [m.nv(t1), m.nv(t2), m.nv(t3)];
    let p = [m.cn(t1), m.cn(t2), m.cn(t3)];
    let a0 = cross(sub(n[0], n[1]), sub(n[1], n[2]));
    let l = len(a0);
    if l < 1e-3 {
        return None;
    }
    cone_build(&n, &p, mul(a0, 1.0 / l), &[1.0, 1.0, 1.0], size)
}
/// `coneBuild(n, p, a0, w, size, tol)`: axis `a0` and weighted normals/points → the cone, or None.
fn cone_build(n: &[P3], p: &[P3], a0: P3, w: &[f64], size: f64) -> Option<Model> {
    let mut kk = 0.0;
    let mut ws = 0.0;
    for i in 0..n.len() {
        kk += w[i] * dot(n[i], a0);
        ws += w[i];
    }
    kk /= ws;
    let a = if kk > 0.0 { mul(a0, -1.0) } else { a0 };
    let sin_a = kk.abs();
    if sin_a < (3.0 * RAD).jsin() || sin_a > (80.0 * RAD).jsin() {
        return None;
    }
    let mut am = zero3();
    let mut b = [0.0, 0.0, 0.0];
    for i in 0..n.len() {
        outer3(&mut am, n[i], w[i]);
        let d = dot(n[i], p[i]) * w[i];
        b[0] += n[i][0] * d;
        b[1] += n[i][1] * d;
        b[2] += n[i][2] * d;
    }
    let x = solve(mat_rows(&am), b.iter().map(|q| vec![*q]).collect())?;
    let apex = [x[0][0], x[1][0], x[2][0]];
    if apex.iter().any(|q| !q.is_finite()) || dist(apex, p[0]) > 10.0 * size {
        return None;
    }
    Some(Model::Cone { apex, a, alpha: sin_a.jasin() })
}
fn cone_dist(md: &Model, p: P3) -> f64 {
    let Model::Cone { apex, a, alpha } = md else { return f64::NAN };
    let d = sub(p, *apex);
    let z = dot(d, *a);
    let rho = len(sub(d, mul(*a, z)));
    if z < 0.0 { len(d) } else { (rho * alpha.jcos() - z * alpha.jsin()).abs() }
}
fn cone_inliers(m: &Prepared, md: &Model, tol: f64, cos_a: f64, in_set: &[bool], out: &mut [bool]) {
    let Model::Cone { apex, a, alpha } = md else { return };
    let (ca, sa) = (alpha.jcos(), alpha.jsin());
    for tt in 0..m.nt {
        if !in_set[tt] {
            continue;
        }
        let mut ok = true;
        let mut kk = 0;
        while kk < 3 && ok {
            ok = cone_dist(md, m.pt(m.tri[tt * 3 + kk])) <= tol;
            kk += 1;
        }
        if !ok || cone_dist(md, m.cn(tt)) > 2.0 * tol {
            continue;
        }
        let d = sub(m.cn(tt), *apex);
        let rad = norm(sub(d, mul(*a, dot(d, *a))));
        if dot(m.nv(tt), sub(mul(rad, ca), mul(*a, sa))) >= cos_a {
            out[tt] = true;
        }
    }
}
/// `coneRefine`: the normals of a cone lie on one plane; the best such plane gives the axis and angle.
fn cone_refine(m: &Prepared, tris: &[usize]) -> Option<Model> {
    let mut mu = [0.0, 0.0, 0.0];
    let mut ws = 0.0;
    for &t in tris {
        mu = add(mu, mul(m.nv(t), m.area[t]));
        ws += m.area[t];
    }
    mu = mul(mu, 1.0 / ws);
    let mut cov = zero3();
    for &t in tris {
        outer3(&mut cov, sub(m.nv(t), mu), m.area[t]);
    }
    let a0 = eigen3(&cov).1[0];
    let (mut n, mut p, mut w) = (Vec::new(), Vec::new(), Vec::new());
    for &t in tris {
        n.push(m.nv(t));
        p.push(m.cn(t));
        w.push(m.area[t]);
    }
    cone_build(&n, &p, a0, &w, m.size)
}

// ------------------------------------------------------------------------------------------------ torus

/// `meridian(m, p)`: (rho, h, radial unit) about an axis `(c, a)`.
fn meridian(cc: P3, a: P3, p: P3) -> (f64, f64, P3) {
    let d = sub(p, cc);
    let h = dot(d, a);
    let q = sub(d, mul(a, h));
    let rho = len(q);
    (rho, h, if rho > 1e-12 { mul(q, 1.0 / rho) } else { perp(a) })
}
fn tor_signed(md: &Model, p: P3) -> f64 {
    let Model::Tor { c: cc, a, big, r } = md else { return f64::NAN };
    let (rho, h, _) = meridian(*cc, *a, p);
    js::hypot2(rho - big, h) - r
}
fn tor_dist(md: &Model, p: P3) -> f64 {
    tor_signed(md, p).abs()
}
fn tor_inliers(m: &Prepared, md: &Model, tol: f64, cos_a: f64, in_set: &[bool], out: &mut [bool]) {
    let Model::Tor { c: cc, a, big, .. } = md else { return };
    for tt in 0..m.nt {
        if !in_set[tt] {
            continue;
        }
        let mut ok = true;
        let mut kk = 0;
        while kk < 3 && ok {
            ok = tor_dist(md, m.pt(m.tri[tt * 3 + kk])) <= tol;
            kk += 1;
        }
        if !ok || tor_dist(md, m.cn(tt)) > 2.0 * tol {
            continue;
        }
        let p = m.cn(tt);
        let (_, _, er) = meridian(*cc, *a, p);
        let tube = add(*cc, mul(er, *big));
        let rad = norm(sub(p, tube));
        if dot(m.nv(tt), rad).abs() >= cos_a {
            out[tt] = true;
        }
    }
}
/// `torFromTwo(M, ax, t1, t2, tol, rmax)`: a ring torus about a known axis from two triangles.
fn tor_from_two(m: &Prepared, axc: P3, axa: P3, t1: usize, t2: usize, tol: f64, rmax: f64) -> Option<Model> {
    let mer = |t: usize| -> Option<(P3, [f64; 2])> {
        let p = m.cn(t);
        let (rho, h, er) = meridian(axc, axa, p);
        let n = m.nv(t);
        let n2 = [dot(n, er), dot(n, axa)];
        let l = js::hypot2(n2[0], n2[1]);
        if l < 0.95 { None } else { Some(([rho, h, 0.0], [n2[0] / l, n2[1] / l])) }
    };
    let a = mer(t1)?;
    let b = mer(t2)?;
    if (a.1[0] * b.1[1] - a.1[1] * b.1[0]).abs() < (8.0 * RAD).jsin() {
        return None;
    }
    let c2 = line_mid(a.0, [a.1[0], a.1[1], 0.0], b.0, [b.1[0], b.1[1], 0.0])?;
    let r1 = js::hypot2(a.0[0] - c2[0], a.0[1] - c2[1]);
    let r2 = js::hypot2(b.0[0] - c2[0], b.0[1] - c2[1]);
    let r = (r1 + r2) / 2.0;
    if !(r > 3.0 * tol) || r > rmax || (r1 - r2).abs() > js::max(2.0 * tol, 0.03 * r) || !(c2[0] > r) {
        return None;
    }
    Some(Model::Tor { c: add(axc, mul(axa, c2[1])), a: axa, big: c2[0], r })
}
/// `torRefine`: Levenberg-Marquardt on the vertex distances (axis tilt 2, centre 3, R, r).
fn tor_refine(m: &Prepared, tris: &[usize], m0: &Model) -> Option<Model> {
    let mut pts: Vec<P3> = verts_of(m, tris).iter().map(|&i| m.pt(i)).collect();
    if pts.len() < 8 {
        return None;
    }
    if pts.len() > 2500 {
        let kk = (pts.len() as f64 / 2500.0).ceil() as usize;
        pts = pts.into_iter().enumerate().filter(|(i, _)| i % kk == 0).map(|(_, p)| p).collect();
    }
    let apply = |md: &Model, x: &[f64; 7]| -> Model {
        let Model::Tor { c: cc, a, big, r } = md else { return md.clone() };
        let (e1, e2) = cyl_frame(*a);
        Model::Tor { a: norm(add(*a, add(mul(e1, x[0]), mul(e2, x[1])))), c: add(*cc, [x[2], x[3], x[4]]), big: big + x[5], r: r + x[6] }
    };
    let cost = |md: &Model| {
        let mut s = 0.0;
        for p in &pts {
            let e = tor_signed(md, *p);
            s += e * e;
        }
        s
    };
    let mut md = m0.clone();
    let mut best = cost(&md);
    let mut lam = 1e-3;
    let Model::Tor { big: bg, r: rr, .. } = &md else { return None };
    let sc = 1e-6 * (bg + rr);
    let hs = [1e-6, 1e-6, sc, sc, sc, sc, sc];
    for _it in 0..12 {
        let res: Vec<f64> = pts.iter().map(|p| tor_signed(&md, *p)).collect();
        let mut jm = vec![[0.0f64; 7]; pts.len()];
        for j in 0..7 {
            let mut x = [0.0f64; 7];
            x[j] = hs[j];
            let mj = apply(&md, &x);
            for (i, p) in pts.iter().enumerate() {
                jm[i][j] = (tor_signed(&mj, *p) - res[i]) / hs[j];
            }
        }
        let mut h = [[0.0f64; 7]; 7];
        let mut g = [0.0f64; 7];
        for i in 0..pts.len() {
            for a in 0..7 {
                g[a] += jm[i][a] * res[i];
                for b in 0..7 {
                    h[a][b] += jm[i][a] * jm[i][b];
                }
            }
        }
        let mut improved = false;
        let mut tries = 0;
        while tries < 6 && !improved {
            tries += 1;
            let am: Vec<Vec<f64>> =
                (0..7).map(|a| (0..7).map(|b| if a == b { h[a][b] * (1.0 + lam) + 1e-18 } else { h[a][b] }).collect()).collect();
            let Some(dx) = solve(am, g.iter().map(|x| vec![-x]).collect()) else {
                lam *= 10.0;
                continue;
            };
            let mut xs = [0.0f64; 7];
            for i in 0..7 {
                xs[i] = dx[i][0];
            }
            let m2 = apply(&md, &xs);
            let Model::Tor { big: b2, r: r2, .. } = &m2 else { return None };
            if !(*r2 > 0.0) || !(*b2 > *r2) || !b2.is_finite() {
                lam *= 10.0;
                continue;
            }
            let c2 = cost(&m2);
            if c2 < best {
                md = m2;
                best = c2;
                lam = js::max(1e-9, lam / 10.0);
                improved = true;
            } else {
                lam *= 10.0;
            }
        }
        if !improved {
            break;
        }
    }
    Some(md)
}

/// `torFromRegion(M, tris, tol)`: the torus a set of triangles lies on, with no axis known (line geometry: every normal
/// line of a surface of revolution meets its axis).
fn tor_from_region(m: &Prepared, tris0: &[usize], tol: f64) -> Option<Model> {
    if tris0.len() < 8 {
        return None;
    }
    let tris: Vec<usize> = if tris0.len() > 4000 {
        let kk = (tris0.len() as f64 / 4000.0).ceil() as usize;
        tris0.iter().enumerate().filter(|(i, _)| i % kk == 0).map(|(_, t)| *t).collect()
    } else {
        tris0.to_vec()
    };
    let mut o = [0.0, 0.0, 0.0];
    let mut ws = 0.0;
    for &t in &tris {
        o = add(o, mul(m.cn(t), m.area[t]));
        ws += m.area[t];
    }
    o = mul(o, 1.0 / ws);
    let mut sc = 0.0;
    for &t in &tris {
        sc += m.area[t] * dot(sub(m.cn(t), o), sub(m.cn(t), o));
    }
    sc = (sc / ws).sqrt();
    if !(sc > 0.0) {
        return None;
    }
    let (mut aa, mut ab, mut bb) = (zero3(), zero3(), zero3());
    for &t in &tris {
        let n = m.nv(t);
        let mm = cross(mul(sub(m.cn(t), o), 1.0 / sc), n);
        let w = m.area[t] / ws;
        outer3(&mut aa, mm, w);
        outer3(&mut bb, n, w);
        for i in 0..3 {
            for j in 0..3 {
                ab[i][j] += w * mm[i] * n[j];
            }
        }
    }
    let rhs: Vec<Vec<f64>> = (0..3).map(|i| vec![ab[0][i], ab[1][i], ab[2][i]]).collect();
    let x = solve(mat_rows(&bb), rhs)?;
    let mut sm = zero3();
    for i in 0..3 {
        for j in 0..3 {
            sm[i][j] = aa[i][j] - (ab[i][0] * x[0][j] + ab[i][1] * x[1][j] + ab[i][2] * x[2][j]);
        }
    }
    let a = norm(eigen3(&sm).1[0]);
    let b = [0, 1, 2].map(|i| -(x[i][0] * a[0] + x[i][1] * a[1] + x[i][2] * a[2]));
    let q = add(o, mul(cross(a, b), sc));
    let mer: Vec<P3> = verts_of(m, &tris)
        .iter()
        .map(|&i| {
            let (rho, h, _) = meridian(q, a, m.pt(i));
            [rho, h, 0.0]
        })
        .collect();
    let (cc, r) = circle_fit(&mer, [0.0, 0.0, 1.0], [0.0, 0.0, 0.0])?;
    if !(cc[0] > r) || !(r > 3.0 * tol) || cc[0] > 10.0 * m.size {
        return None;
    }
    let start = Model::Tor { a, c: add(q, mul(a, cc[1])), big: cc[0], r };
    let md = tor_refine(m, &tris, &start)?;
    let Model::Tor { big, r, .. } = &md else { return None };
    if *r > 3.0 * tol && *r <= m.size && *big <= 10.0 * m.size { Some(md) } else { None }
}

/// The widest empty stretch of a set of angles on the circle.
#[derive(Clone, Copy, Debug)]
struct Span {
    start: f64,
    span: f64,
    full: bool,
}
fn angular_span(list: &[f64]) -> Span {
    let mut angs = list.to_vec();
    angs.sort_by(|x, y| cmp_diff(x - y));
    let mut gap = TAU - (angs[angs.len() - 1] - angs[0]);
    let mut gi: i64 = -1;
    for i in 0..angs.len().saturating_sub(1) {
        if angs[i + 1] - angs[i] > gap {
            gap = angs[i + 1] - angs[i];
            gi = i as i64;
        }
    }
    let full = gap < 12.0 * RAD;
    Span { start: if gi < 0 { angs[0] } else { angs[gi as usize + 1] }, span: if full { TAU } else { TAU - gap }, full }
}
fn offset_of(a: f64, a0: f64) -> f64 {
    let mut d = (a - a0) % TAU;
    if d < 0.0 {
        d += TAU;
    }
    d
}

/// `torTurns(M, m, tris)`: a real bend or ring turns well round both its circles.
fn tor_turns(m: &Prepared, md: &Model, tris: &[usize]) -> bool {
    let Model::Tor { c: cc, a, big, .. } = md else { return false };
    let (e1, e2) = cyl_frame(*a);
    let (mut ring, mut tube) = (Vec::new(), Vec::new());
    for i in verts_of(m, tris) {
        let d = sub(m.pt(i), *cc);
        let (h, x, y) = (dot(d, *a), dot(d, e1), dot(d, e2));
        ring.push(y.jatan2(x));
        tube.push(h.jatan2(js::hypot2(x, y) - big));
    }
    angular_span(&ring).span >= 20.0 * RAD && angular_span(&tube).span >= 60.0 * RAD
}
/// `torWhole(M, tris, tol, cosA)`: the whole piece as one torus, when no simpler surface explains it.
fn tor_whole(m: &Prepared, tris: &[usize], tol: f64, cos_a: f64) -> Option<Model> {
    let md = tor_from_region(m, tris, tol)?;
    let vs = verts_of(m, tris);
    let within = |d: &dyn Fn(&Model, P3) -> f64, x: &Model| vs.iter().all(|&i| d(x, m.pt(i)) <= tol);
    if !within(&tor_dist, &md) || !tor_turns(m, &md, tris) {
        return None;
    }
    let mut in_set = vec![false; m.nt];
    let mut out = vec![false; m.nt];
    for &t in tris {
        in_set[t] = true;
    }
    tor_inliers(m, &md, tol, cos_a, &in_set, &mut out);
    let (mut a, mut got) = (0.0, 0.0);
    for &t in tris {
        a += m.area[t];
        if out[t] {
            got += m.area[t];
        }
    }
    if got < 0.98 * a {
        return None;
    }
    if let Some(sph) = sph_refine(m, tris) {
        if within(&sph_dist, &sph) {
            return None;
        }
    }
    let po = match plane_fit(m, tris) {
        Model::Plane { o, .. } => o,
        _ => return None,
    };
    if let Some(cyl) = cyl_refine(m, tris, [0.0, 0.0, 1.0], po) {
        if within(&cyl_dist, &cyl) {
            return None;
        }
    }
    if let Some(cone) = cone_refine(m, tris) {
        if within(&cone_dist, &cone) {
            return None;
        }
    }
    Some(md)
}
/// `smoothPatch(M, seed, inSet, max)`: neighbouring triangles round `seed`, without crossing a sharp edge (35 degrees).
fn smooth_patch(m: &Prepared, seed: usize, in_set: &[bool], max: usize) -> Vec<usize> {
    let mut list = vec![seed];
    let mut seen: HashSet<usize> = HashSet::new();
    seen.insert(seed);
    let cc = (35.0 * RAD).jcos();
    let mut h = 0;
    while h < list.len() && list.len() < max {
        let cur = list[h];
        for &n in &m.nb[cur] {
            if in_set[n] && !seen.contains(&n) && dot(m.nv(n), m.nv(cur)) >= cc {
                seen.insert(n);
                list.push(n);
            }
        }
        h += 1;
    }
    list
}

// ------------------------------------------------------------------------------------------------ boundary loops and (u, v)

/// `boundaryLoops(M, tris, inSet)`: the boundary of a piece followed into closed loops of vertices.
fn boundary_loops(m: &Prepared, tris: &[usize], in_set: &[bool]) -> Vec<Vec<usize>> {
    // vertex -> neighbour vertices over boundary edges, in the order a JS Map holds them
    let mut eidx: HashMap<usize, usize> = HashMap::new();
    let mut ekeys: Vec<usize> = Vec::new();
    let mut elist: Vec<Vec<usize>> = Vec::new();
    let mut push = |a: usize, b: usize| match eidx.get(&a) {
        Some(ix) => elist[*ix].push(b),
        None => {
            eidx.insert(a, elist.len());
            ekeys.push(a);
            elist.push(vec![b]);
        }
    };
    for &t in tris {
        for kk in 0..3 {
            let a = m.tri[t * 3 + kk];
            let b = m.tri[t * 3 + (kk + 1) % 3];
            let mut shared = false;
            for &n in &m.nb[t] {
                if in_set[n] {
                    let mut cnt = 0;
                    for j in 0..3 {
                        let vv = m.tri[n * 3 + j];
                        if vv == a || vv == b {
                            cnt += 1;
                        }
                    }
                    if cnt == 2 {
                        shared = true;
                        break;
                    }
                }
            }
            if !shared {
                push(a, b);
                push(b, a);
            }
        }
    }
    let mut loops: Vec<Vec<usize>> = Vec::new();
    let mut used: HashSet<(usize, usize)> = HashSet::new();
    let ek = |a: usize, b: usize| (a.min(b), a.max(b));
    for (ki, &start) in ekeys.iter().enumerate() {
        for &first in &elist[ki] {
            if used.contains(&ek(start, first)) {
                continue;
            }
            let mut lp = vec![start];
            let mut cur = first;
            used.insert(ek(start, first));
            let mut guard = 0u64;
            while cur != start && {
                let g = guard < 1_000_000;
                guard += 1;
                g
            } {
                lp.push(cur);
                let next = eidx.get(&cur).and_then(|ix| elist[*ix].iter().find(|x| !used.contains(&ek(cur, **x))).copied());
                let Some(next) = next else { break };
                used.insert(ek(cur, next));
                cur = next;
            }
            if cur == start && lp.len() >= 3 {
                loops.push(lp);
            }
        }
    }
    loops
}

/// The outcome of `trimFrom` and the full-turn trims: the trim (or none) and a note.
#[derive(Clone, Debug, Default)]
pub struct TrimRes {
    pub trim: Option<Trim>,
    pub note: Option<&'static str>,
}

type UvOf = dyn Fn(usize) -> [f64; 2];

/// `trimFrom(M, s, tris, inSet, uvOf, fill)`: the trim from the piece's boundary loops in (u, v).
fn trim_from(m: &Prepared, sf: &Surface, tris: &[usize], in_set: &[bool], uv_of: &UvOf) -> TrimRes {
    let loops: Vec<Vec<[f64; 2]>> = boundary_loops(m, tris, in_set).iter().map(|l| l.iter().map(|&vi| uv_of(vi)).collect()).collect();
    if loops.is_empty() {
        return TrimRes { trim: None, note: Some("no_boundary") };
    }
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    let dec = |l: &Vec<[f64; 2]>| -> Vec<[f64; 2]> {
        let kk = (l.len() as f64 / 3500.0).ceil() as usize;
        if kk > 1 { l.iter().enumerate().filter(|(i, _)| i % kk == 0).map(|(_, p)| *p).collect() } else { l.clone() }
    };
    let mut ranked: Vec<(Vec<[f64; 2]>, f64)> = loops
        .iter()
        .map(|l| {
            let d = dec(l);
            let a = t::shoelace(&d).abs();
            (d, a)
        })
        .collect();
    ranked.sort_by(|x, y| cmp_diff(y.1 - x.1));
    let fill = 0.999;
    if ranked[0].1 >= fill * (ub - ua) * (vb - va) && ranked.len() == 1 {
        return TrimRes { trim: None, note: None };
    }
    let Ok(mut trim) = t::add_loop(sf, None, &ranked[0].0, false) else {
        return TrimRes { trim: None, note: Some("trim_failed") };
    };
    let mut skipped = 0;
    for h in &ranked[1..] {
        if !t::in_poly(&ranked[0].0, h.0[0][0], h.0[0][1]) {
            skipped += 1;
            continue;
        }
        match t::add_loop(sf, Some(&trim), &h.0, true) {
            Ok(nt) => trim = nt,
            Err(_) => skipped += 1,
        }
    }
    TrimRes { trim: Some(trim), note: if skipped > 0 { Some("holes_skipped") } else { None } }
}

// ------------------------------------------------------------------------------------------------ building the faces

/// A built face: the surface, its trim and note, the vertex-to-(u, v) function, and the model's figures.
pub struct Built {
    pub surface: Surface,
    pub trim: Option<Trim>,
    pub note: Option<&'static str>,
    pub uv_of: Box<UvOf>,
    pub model: Value,
}

fn plane_patch(m: &Prepared, tris: &[usize], md: &Model, in_set: &[bool]) -> Option<Built> {
    let Model::Plane { o, n, e1, e2 } = md else { return None };
    let vs = verts_of(m, tris);
    let (mut u0, mut u1, mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    let mut xy: HashMap<usize, [f64; 2]> = HashMap::new();
    for &i in &vs {
        let d = sub(m.pt(i), *o);
        let (x, y) = (dot(d, *e1), dot(d, *e2));
        xy.insert(i, [x, y]);
        if x < u0 {
            u0 = x;
        }
        if x > u1 {
            u1 = x;
        }
        if y < v0 {
            v0 = y;
        }
        if y > v1 {
            v1 = y;
        }
    }
    if !(u1 - u0 > 1e-9) || !(v1 - v0 > 1e-9) {
        return None;
    }
    let at = |x: f64, y: f64| add(*o, add(mul(*e1, x), mul(*e2, y)));
    let sf = k::planar_patch(at(u0, v0), at(u1, v0), at(u1, v1), at(u0, v1));
    let uv_of = move |i: usize| -> [f64; 2] {
        let q = xy.get(&i).copied().unwrap_or([f64::NAN, f64::NAN]);
        [(q[0] - u0) / (u1 - u0), (q[1] - v0) / (v1 - v0)]
    };
    let tr = trim_from(m, &sf, tris, in_set, &uv_of);
    Some(Built { surface: sf, trim: tr.trim, note: tr.note, uv_of: Box::new(uv_of), model: json!({ "o": o, "n": n }) })
}

/// `angleToV(span)`: the rational circle's parameter is not uniform in angle; a table from an angle past the start to
/// the fraction of the v range.
fn angle_to_v(span: f64) -> Result<Box<dyn Fn(f64) -> f64>, Fail> {
    let arc = c::arc([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 1.0, 0.0, span).map_err(fail)?;
    let (ta, tb) = c::domain(&arc);
    let n = js::max(64.0, (span / RAD * 2.0).ceil()) as usize;
    let mut ang: Vec<f64> = Vec::new();
    let (mut prev, mut wrap) = (0.0f64, 0.0f64);
    for kk in 0..=n {
        let q = c::point(&arc, ta + (tb - ta) * kk as f64 / n as f64);
        let mut a = q[1].jatan2(q[0]) + wrap;
        if kk > 0 && a < prev - PI {
            wrap += TAU;
            a += TAU;
        }
        ang.push(if kk == n && (a - span).abs() < 1e-6 { span } else { a });
        prev = a;
    }
    Ok(Box::new(move |d: f64| {
        if d <= 0.0 {
            return 0.0;
        }
        if d >= span {
            return 1.0;
        }
        let (mut lo, mut hi) = (0usize, n);
        while hi - lo > 1 {
            let mid = (lo + hi) >> 1;
            if ang[mid] <= d {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let f = if ang[hi] > ang[lo] { (d - ang[lo]) / (ang[hi] - ang[lo]) } else { 0.0 };
        (lo as f64 + js::max(0.0, js::min(1.0, f))) / n as f64
    }))
}
fn wrap_pi(x0: f64) -> f64 {
    let x = x0 % TAU;
    if x > PI {
        x - TAU
    } else if x < -PI {
        x + TAU
    } else {
        x
    }
}
/// `seamAngle(holeAngles)`: where to cut a full turn so that no hole crosses the cut, or None.
fn seam_angle(hole_angles: &[f64]) -> Option<f64> {
    if hole_angles.is_empty() {
        return None;
    }
    let mut a = hole_angles.to_vec();
    a.sort_by(|x, y| cmp_diff(x - y));
    let mut gap = TAU - (a[a.len() - 1] - a[0]);
    let mut at = a[a.len() - 1] + gap / 2.0;
    for i in 0..a.len() - 1 {
        if a[i + 1] - a[i] > gap {
            gap = a[i + 1] - a[i];
            at = a[i] + gap / 2.0;
        }
    }
    if gap > 4.0 * RAD { Some(at) } else { None }
}
/// `fullTrim(s, holeLoops, uvOf)`: the whole domain with the holes cut out.
fn full_trim(sf: &Surface, hole_loops: &[Vec<usize>], uv_of: &UvOf) -> TrimRes {
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    let Ok(mut trim) = t::add_loop(sf, None, &[[ua, va], [ub, va], [ub, vb], [ua, vb]], false) else {
        return TrimRes { trim: None, note: Some("trim_failed") };
    };
    let mut skipped = 0;
    for l in hole_loops {
        let kk = (l.len() as f64 / 3500.0).ceil() as usize;
        let uv: Vec<[f64; 2]> = if kk > 1 {
            l.iter().enumerate().filter(|(i, _)| i % kk == 0).map(|(_, &x)| uv_of(x)).collect()
        } else {
            l.iter().map(|&x| uv_of(x)).collect()
        };
        match t::add_loop(sf, Some(&trim), &uv, true) {
            Ok(nt) => trim = nt,
            Err(_) => skipped += 1,
        }
    }
    TrimRes { trim: Some(trim), note: if skipped > 0 { Some("holes_skipped") } else { None } }
}

/// `revolvedPatch(M, tris, m, inSet, o, radiusAt, model)`: a line revolved about the axis, exact and rational.
fn revolved_patch(
    m: &Prepared,
    tris: &[usize],
    axis: P3,
    in_set: &[bool],
    o: P3,
    radius_at: &dyn Fn(f64) -> f64,
    model: Value,
) -> Result<Option<Built>, Fail> {
    let vs = verts_of(m, tris);
    let (e1, e2) = cyl_frame(axis);
    let mut th: HashMap<usize, [f64; 2]> = HashMap::new();
    let (mut z0, mut z1) = (f64::INFINITY, f64::NEG_INFINITY);
    for &i in &vs {
        let d = sub(m.pt(i), o);
        let z = dot(d, axis);
        th.insert(i, [dot(d, e2).jatan2(dot(d, e1)), z]);
        if z < z0 {
            z0 = z;
        }
        if z > z1 {
            z1 = z;
        }
    }
    if !(z1 - z0 > 1e-9) {
        return Ok(None);
    }
    let mut angs: Vec<f64> = vs.iter().map(|i| th[i][0]).collect();
    angs.sort_by(|x, y| cmp_diff(x - y));
    let mut gap = TAU - (angs[angs.len() - 1] - angs[0]);
    let mut gi: i64 = -1;
    for i in 0..angs.len() - 1 {
        if angs[i + 1] - angs[i] > gap {
            gap = angs[i + 1] - angs[i];
            gi = i as i64;
        }
    }
    let mut th0 = if gi < 0 { angs[0] } else { angs[gi as usize + 1] };
    let full = gap < 12.0 * RAD;
    let mut holes: Vec<Vec<usize>> = Vec::new();
    if full {
        let tha = |i: usize| th.get(&i).map_or(f64::NAN, |q| q[0]);
        for l in boundary_loops(m, tris, in_set) {
            let mut acc = 0.0;
            for i in 0..l.len() {
                acc += wrap_pi(tha(l[(i + 1) % l.len()]) - tha(l[i]));
            }
            if acc.abs() < PI {
                holes.push(l);
            }
        }
        if !holes.is_empty() {
            let all: Vec<f64> = holes.iter().flat_map(|l| l.iter().map(|&vi| tha(vi))).collect();
            match seam_angle(&all) {
                None => holes.clear(),
                Some(sa) => th0 = sa,
            }
        }
    }
    let span = if full { TAU } else { TAU - gap };
    if !(span > 1e-3) {
        return Ok(None);
    }
    let rad = |a: f64| add(mul(e1, a.jcos()), mul(e2, a.jsin()));
    let r0 = js::max(0.0, radius_at(z0));
    let r1 = js::max(0.0, radius_at(z1));
    let p0 = add(add(o, mul(axis, z0)), mul(rad(th0), r0));
    let p1 = add(add(o, mul(axis, z1)), mul(rad(th0), r1));
    let profile = Curve { deg: 1, knots: vec![0.0, 0.0, 1.0, 1.0], cvs: vec![p0, p1], w: None };
    let sf = k::revolve(&profile, o, axis, span).map_err(fail)?;
    let (ua, ub) = s::domain_u(&sf);
    let (va, vb) = s::domain_v(&sf);
    let v_of = angle_to_v(span)?;
    let uv_of = move |i: usize| -> [f64; 2] {
        let q = th.get(&i).copied().unwrap_or([f64::NAN, f64::NAN]);
        let mut d = (q[0] - th0) % TAU;
        if d < 0.0 {
            d += TAU;
        }
        if full && d > span - 1e-12 {
            d = span;
        }
        [ua + (ub - ua) * (q[1] - z0) / (z1 - z0), va + (vb - va) * v_of(d)]
    };
    let tr = if full {
        if !holes.is_empty() { full_trim(&sf, &holes, &uv_of) } else { TrimRes { trim: None, note: Some("seam_untrimmed") } }
    } else {
        trim_from(m, &sf, tris, in_set, &uv_of)
    };
    let mut mo = match model {
        Value::Object(mm) => mm,
        _ => serde_json::Map::new(),
    };
    mo.insert("full".into(), json!(full));
    mo.insert("spanDeg".into(), json!(span / RAD));
    mo.insert("z0".into(), json!(z0));
    mo.insert("z1".into(), json!(z1));
    Ok(Some(Built { surface: sf, trim: tr.trim, note: tr.note, uv_of: Box::new(uv_of), model: Value::Object(mo) }))
}

fn sphere_patch(m: &Prepared, tris: &[usize], md: &Model, in_set: &[bool]) -> Result<Option<Built>, Fail> {
    let Model::Sph { c: cc, r } = md else { return Ok(None) };
    let vs = verts_of(m, tris);
    let mut mean = [0.0, 0.0, 0.0];
    for &i in &vs {
        mean = add(mean, norm(sub(m.pt(i), *cc)));
    }
    let ml = len(mean) / vs.len() as f64;
    let z = if ml > 0.2 { perp(mul(mean, 1.0 / len(mean))) } else { norm([0.3719, 0.5233, 0.7673]) };
    let (e1, e2) = cyl_frame(z);
    let mut th: HashMap<usize, [f64; 2]> = HashMap::new();
    for &i in &vs {
        let d = sub(m.pt(i), *cc);
        th.insert(i, [dot(d, e2).jatan2(dot(d, e1)), js::max(-1.0, js::min(1.0, dot(d, z) / len(d))).jasin()]);
    }
    let mut angs: Vec<f64> = vs.iter().map(|i| th[i][0]).collect();
    angs.sort_by(|x, y| cmp_diff(x - y));
    let mut gap = TAU - (angs[angs.len() - 1] - angs[0]);
    let mut gi: i64 = -1;
    for i in 0..angs.len() - 1 {
        if angs[i + 1] - angs[i] > gap {
            gap = angs[i + 1] - angs[i];
            gi = i as i64;
        }
    }
    let th0 = if gi < 0 { angs[0] } else { angs[gi as usize + 1] };
    let full = gap < 12.0 * RAD;
    let span = if full { TAU } else { TAU - gap };
    if !(span > 1e-3) {
        return Ok(None);
    }
    let x = add(mul(e1, th0.jcos()), mul(e2, th0.jsin()));
    let prof = c::arc(*cc, x, z, *r, -PI / 2.0, PI / 2.0).map_err(fail)?;
    let sf = k::revolve(&prof, *cc, z, span).map_err(fail)?;
    let (ua, ub) = s::domain_u(&sf);
    let (va, vb) = s::domain_v(&sf);
    let (pa, pb) = c::domain(&prof);
    let nn = 256usize;
    let mut lat: Vec<f64> = Vec::new();
    for kk in 0..=nn {
        let q = c::point(&prof, pa + (pb - pa) * kk as f64 / nn as f64);
        lat.push(js::max(-1.0, js::min(1.0, dot(sub(q, *cc), z) / r)).jasin());
    }
    let u_of = move |phi: f64| -> f64 {
        let (mut lo, mut hi) = (0usize, nn);
        while hi - lo > 1 {
            let mid = (lo + hi) >> 1;
            if lat[mid] <= phi {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let f = if lat[hi] > lat[lo] { js::max(0.0, js::min(1.0, (phi - lat[lo]) / (lat[hi] - lat[lo]))) } else { 0.0 };
        ua + (ub - ua) * (lo as f64 + f) / nn as f64
    };
    let v_of = angle_to_v(span)?;
    let uv_of = move |i: usize| -> [f64; 2] {
        let q = th.get(&i).copied().unwrap_or([f64::NAN, f64::NAN]);
        let mut d = (q[0] - th0) % TAU;
        if d < 0.0 {
            d += TAU;
        }
        if full && d > span - 1e-12 {
            d = span;
        }
        [u_of(q[1]), va + (vb - va) * v_of(d)]
    };
    let tr = if full { TrimRes { trim: None, note: Some("seam_untrimmed") } } else { trim_from(m, &sf, tris, in_set, &uv_of) };
    Ok(Some(Built {
        surface: sf,
        trim: tr.trim,
        note: tr.note,
        uv_of: Box::new(uv_of),
        model: json!({ "c": cc, "r": r, "full": full, "spanDeg": span / RAD }),
    }))
}

fn torus_patch(m: &Prepared, tris: &[usize], md: &Model, in_set: &[bool]) -> Result<Option<Built>, Fail> {
    let Model::Tor { c: cc, a, big, r } = md else { return Ok(None) };
    let vs = verts_of(m, tris);
    let (e1, e2) = cyl_frame(*a);
    let mut q: HashMap<usize, [f64; 2]> = HashMap::new();
    for &i in &vs {
        let d = sub(m.pt(i), *cc);
        let h = dot(d, *a);
        let rho = len(sub(d, mul(*a, h)));
        q.insert(i, [dot(d, e2).jatan2(dot(d, e1)), h.jatan2(rho - big)]);
    }
    let around: Vec<f64> = vs.iter().map(|i| q[i][0]).collect();
    let tube: Vec<f64> = vs.iter().map(|i| q[i][1]).collect();
    let (ar, tu) = (angular_span(&around), angular_span(&tube));
    if !(ar.span > 1e-3) || !(tu.span > 1e-3) {
        return Ok(None);
    }
    let x = add(mul(e1, ar.start.jcos()), mul(e2, ar.start.jsin()));
    let prof = c::arc(add(*cc, mul(x, *big)), x, *a, *r, tu.start, tu.start + tu.span).map_err(fail)?;
    let sf = k::revolve(&prof, *cc, *a, ar.span).map_err(fail)?;
    let (ua, ub) = s::domain_u(&sf);
    let (va, vb) = s::domain_v(&sf);
    let u_of = angle_to_v(tu.span)?;
    let v_of = angle_to_v(ar.span)?;
    let uv_of = move |i: usize| -> [f64; 2] {
        let x = q.get(&i).copied().unwrap_or([f64::NAN, f64::NAN]);
        let mut du = offset_of(x[1], tu.start);
        let mut dv = offset_of(x[0], ar.start);
        if tu.full && du > tu.span - 1e-12 {
            du = tu.span;
        }
        if ar.full && dv > ar.span - 1e-12 {
            dv = ar.span;
        }
        [ua + (ub - ua) * u_of(du), va + (vb - va) * v_of(dv)]
    };
    let tr =
        if ar.full || tu.full { TrimRes { trim: None, note: Some("seam_untrimmed") } } else { trim_from(m, &sf, tris, in_set, &uv_of) };
    Ok(Some(Built {
        surface: sf,
        trim: tr.trim,
        note: tr.note,
        uv_of: Box::new(uv_of),
        model: json!({ "c": cc, "a": a, "R": big, "r": r, "full": ar.full, "spanDeg": ar.span / RAD, "tubeDeg": tu.span / RAD }),
    }))
}

/// What `varFilletPatch` and `freeformPatch` return besides the built face: the vertices they measured.
pub struct Fitted {
    pub built: Built,
    pub vs: Vec<usize>,
}

struct Law {
    cx: Vec<f64>,
    cy: Vec<f64>,
    cr: Vec<f64>,
    s0: f64,
    l: f64,
    d: P3,
    e1: P3,
    e2: P3,
    o: P3,
}
impl Law {
    fn tt(&self, s: f64) -> f64 {
        2.0 * (s - self.s0) / self.l - 1.0
    }
    fn ev(&self, co: &[f64], s: f64) -> f64 {
        let mut a = 0.0;
        for (j, cc) in co.iter().enumerate() {
            a += cc * self.tt(s).jpow(j as f64);
        }
        a
    }
    fn centre(&self, s: f64) -> P3 {
        add(self.o, add(mul(self.d, s), add(mul(self.e1, self.ev(&self.cx, s)), mul(self.e2, self.ev(&self.cy, s)))))
    }
    fn radius(&self, s: f64) -> f64 {
        self.ev(&self.cr, s)
    }
}

/// `varFilletPatch(M, tris, inSet, tol)`: a variable-radius fillet, lofted through exact rational arcs.
fn var_fillet_patch(m: &Prepared, tris: &[usize], in_set: &[bool], tol: f64) -> Result<Option<Fitted>, Fail> {
    let vs = verts_of(m, tris);
    let pts: Vec<P3> = vs.iter().map(|&i| m.pt(i)).collect();
    if pts.len() < 40 {
        return Ok(None);
    }
    let mut cov = zero3();
    for &t in tris {
        outer3(&mut cov, m.nv(t), m.area[t]);
    }
    let Model::Plane { o: pfo, e1: pfe1, .. } = plane_from(&pts) else { return Ok(None) };
    let evs = eigen3(&cov).1;
    let mut d = evs[0];
    for vv in &evs {
        if dot(*vv, pfe1).abs() > dot(d, pfe1).abs() {
            d = *vv;
        }
    }
    let o = pfo;
    let (e1, e2) = cyl_frame(d);
    let s_of: Vec<f64> = pts.iter().map(|p| dot(sub(*p, o), d)).collect();
    let (mut s0, mut s1) = (f64::INFINITY, f64::NEG_INFINITY);
    for &x in &s_of {
        if x < s0 {
            s0 = x;
        }
        if x > s1 {
            s1 = x;
        }
    }
    let l = s1 - s0;
    if !(l > 1e-6) {
        return Ok(None);
    }
    let k0 = js::max(6.0, js::min(40.0, (pts.len() as f64 / 14.0).floor())) as usize;
    let half = l / k0 as f64;
    let deg = js::min(3.0, k0 as f64 - 3.0) as usize;
    let mut law = Law { cx: vec![], cy: vec![], cr: vec![], s0, l, d, e1, e2, o };
    let poly_fit = |lw: &Law, st: &[(f64, P3, f64)], ys: &[f64]| -> Option<Vec<f64>> {
        let n = deg + 1;
        let mut a = vec![vec![0.0f64; n]; n];
        let mut b = vec![0.0f64; n];
        for (i, x) in st.iter().enumerate() {
            let t = lw.tt(x.0);
            let row: Vec<f64> = (0..n).map(|j| t.jpow(j as f64)).collect();
            for p in 0..n {
                b[p] += row[p] * ys[i];
                for q in 0..n {
                    a[p][q] += row[p] * row[q];
                }
            }
        }
        let sol = solve(a, b.iter().map(|x| vec![*x]).collect())?;
        Some(sol.iter().map(|r| r[0]).collect())
    };
    let mut have_law = false;
    let mut st: Vec<(f64, P3, f64)> = Vec::new();
    for _pass in 0..3 {
        st = Vec::new();
        for kk in 0..k0 {
            let sk0 = s0 + (kk as f64 + 0.5) * l / k0 as f64;
            let mut idx: Vec<usize> = Vec::new();
            let mut sm = 0.0;
            for i in 0..pts.len() {
                if (s_of[i] - sk0).abs() <= half {
                    idx.push(i);
                    sm += s_of[i];
                }
            }
            if idx.len() < 6 {
                return Ok(None);
            }
            let sk = sm / idx.len() as f64;
            let sel: Vec<P3> = idx
                .iter()
                .map(|&i| {
                    if !have_law {
                        return pts[i];
                    }
                    let w = sub(pts[i], law.centre(s_of[i]));
                    let wp = sub(w, mul(d, dot(w, d)));
                    add(law.centre(sk), mul(wp, law.radius(sk) / law.radius(s_of[i])))
                })
                .collect();
            let Some((cc, r)) = circle_fit(&sel, d, add(o, mul(d, sk))) else { return Ok(None) };
            let mut worst = 0.0;
            for p in &sel {
                let q = sub(*p, cc);
                worst = js::max(worst, (len(sub(q, mul(d, dot(q, d)))) - r).abs());
            }
            if worst > tol {
                return Ok(None);
            }
            st.push((sk, cc, r));
        }
        let xs: Vec<f64> = st.iter().map(|x| dot(sub(x.1, o), e1)).collect();
        let ys: Vec<f64> = st.iter().map(|x| dot(sub(x.1, o), e2)).collect();
        let rs: Vec<f64> = st.iter().map(|x| x.2).collect();
        let (Some(cx), Some(cy), Some(cr)) = (poly_fit(&law, &st, &xs), poly_fit(&law, &st, &ys), poly_fit(&law, &st, &rs)) else {
            return Ok(None);
        };
        law = Law { cx, cy, cr, s0, l, d, e1, e2, o };
        have_law = true;
        if !(law.radius(s0) > 0.0) || !(law.radius(s1) > 0.0) {
            return Ok(None);
        }
    }
    let (mut rmin, mut rmax) = (f64::INFINITY, f64::NEG_INFINITY);
    for kk in 0..=32 {
        let r = law.radius(s0 + l * kk as f64 / 32.0);
        if r < rmin {
            rmin = r;
        }
        if r > rmax {
            rmax = r;
        }
    }
    if !(rmin > 2.0 * tol) || rmax - rmin <= tol {
        return Ok(None);
    }
    let ang: Vec<f64> = pts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let q = sub(*p, law.centre(s_of[i]));
            dot(q, e2).jatan2(dot(q, e1))
        })
        .collect();
    let sp = angular_span(&ang);
    if sp.full || !(sp.span > 5.0 * RAD) {
        return Ok(None);
    }
    let pad = 0.02 * l;
    let ns = js::max(4.0, js::min(24.0, st.len() as f64)) as usize;
    let mut sections: Vec<Curve> = Vec::new();
    for kk in 0..=ns {
        let sv = s0 - pad + (l + 2.0 * pad) * kk as f64 / ns as f64;
        sections.push(c::arc(law.centre(sv), e1, e2, law.radius(sv), sp.start - 0.02, sp.start + sp.span + 0.02).map_err(fail)?);
    }
    let Ok(lf) = k::loft(&sections, ns.min(3), None, "chord", None, None) else { return Ok(None) };
    let surface = lf.surface;
    let mut uv_map: HashMap<usize, [f64; 2]> = HashMap::new();
    for (kk, &vi) in vs.iter().enumerate() {
        let r = s::closest_point(&surface, pts[kk], None);
        uv_map.insert(vi, [r.0, r.1]);
    }
    let uv_of = move |i: usize| -> [f64; 2] { uv_map.get(&i).copied().unwrap_or([f64::NAN, f64::NAN]) };
    let tr = trim_from(m, &surface, tris, in_set, &uv_of);
    let law_pts: Vec<Value> = [0.0, 0.25, 0.5, 0.75, 1.0]
        .iter()
        .map(|&f| {
            let sx = s0 + f * l;
            json!({ "at": add(o, mul(d, sx)), "f": f, "r": law.radius(sx) })
        })
        .collect();
    let model = json!({ "r": (rmin + rmax) / 2.0, "rFrom": law.radius(s0), "rTo": law.radius(s1), "rMin": rmin, "rMax": rmax, "length": l, "dir": d, "sections": st.len(), "law": law_pts, "lawDeg": deg });
    Ok(Some(Fitted { built: Built { surface, trim: tr.trim, note: tr.note, uv_of: Box::new(uv_of), model }, vs }))
}

/// The outcome of `freeformPatch`: folded, or a fitted face.
pub enum Freeform {
    Folded,
    Face { fitted: Box<Fitted>, fit_max: f64 },
}

/// `freeformPatch(M, tris, inSet, tol, maxCvs)`: one tensor B-spline patch through a piece that is a height field over
/// its best plane; `Folded` when it folds.
fn freeform_patch(m: &Prepared, tris: &[usize], in_set: &[bool], tol: f64, max_cvs: f64) -> Freeform {
    let vs = verts_of(m, tris);
    let pts: Vec<P3> = vs.iter().map(|&i| m.pt(i)).collect();
    let Model::Plane { o: mo, n: mn, e1, .. } = plane_from(&pts) else { return Freeform::Folded };
    let mut nsum = [0.0, 0.0, 0.0];
    for &t in tris {
        nsum = add(nsum, mul(m.nv(t), m.area[t]));
    }
    let nz = if dot(nsum, mn) < 0.0 { mul(mn, -1.0) } else { mn };
    let (mut flat, mut atot) = (0.0, 0.0);
    for &t in tris {
        atot += m.area[t];
        if dot(m.nv(t), nz) > 0.3 {
            flat += m.area[t];
        }
    }
    if flat < 0.98 * atot {
        return Freeform::Folded;
    }
    let e2 = cross(nz, e1);
    let (mut u0, mut u1, mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
    let xy: Vec<[f64; 2]> = pts
        .iter()
        .map(|p| {
            let d = sub(*p, mo);
            let (x, y) = (dot(d, e1), dot(d, e2));
            if x < u0 {
                u0 = x;
            }
            if x > u1 {
                u1 = x;
            }
            if y < v0 {
                v0 = y;
            }
            if y > v1 {
                v1 = y;
            }
            [x, y]
        })
        .collect();
    if !(u1 - u0 > 1e-9) || !(v1 - v0 > 1e-9) {
        return Freeform::Folded;
    }
    let uv: Vec<[f64; 2]> = xy.iter().map(|q| [(q[0] - u0) / (u1 - u0), (q[1] - v0) / (v1 - v0)]).collect();
    let stride = js::max(1.0, (pts.len() as f64 / 20000.0).ceil()) as usize;
    let idx: Vec<usize> = (0..pts.len()).step_by(stride).collect();
    let mut hs = 0.0;
    for p in &pts {
        hs += dot(sub(*p, mo), nz);
    }
    let hmean = hs / pts.len() as f64;
    let (mut nu, mut nvv) = (4usize, 4usize);
    let best: (Surface, f64, usize, usize);
    let maxc = max_cvs;
    loop {
        let du = (nu - 1).min(3);
        let dv = (nvv - 1).min(3);
        let ku = ba::clamped_uniform(nu, du, 0.0, 1.0);
        let kv = ba::clamped_uniform(nvv, dv, 0.0, 1.0);
        let nc = nu * nvv;
        let mut ata = vec![vec![0.0f64; nc]; nc];
        let mut atb = vec![vec![0.0f64; nc]; 3];
        for &i in &idx {
            let (u, vq) = (uv[i][0], uv[i][1]);
            let kku = ba::find_span(nu - 1, du, u, &ku);
            let kkv = ba::find_span(nvv - 1, dv, vq, &kv);
            let nbu = ba::basis_funs(kku, u, du, &ku);
            let nbv = ba::basis_funs(kkv, vq, dv, &kv);
            let mut cols: Vec<usize> = Vec::new();
            let mut w: Vec<f64> = Vec::new();
            for a in 0..=du {
                for b in 0..=dv {
                    cols.push((kku - du + a) * nvv + (kkv - dv + b));
                    w.push(nbu[a] * nbv[b]);
                }
            }
            for a in 0..cols.len() {
                for b in 0..cols.len() {
                    ata[cols[a]][cols[b]] += w[a] * w[b];
                }
                for kk in 0..3 {
                    atb[kk][cols[a]] += w[a] * pts[i][kk];
                }
            }
        }
        let gu = ba::greville(&ku, du, nu);
        let gv = ba::greville(&kv, dv, nvv);
        let mut trc = 0.0;
        for i in 0..nc {
            trc += ata[i][i];
        }
        let lam = 1e-6 * trc / nc as f64 + 1e-12;
        let mut x0: Vec<P3> = Vec::new();
        for a in 0..nu {
            for b in 0..nvv {
                x0.push(add(add(mo, mul(nz, hmean)), add(mul(e1, u0 + gu[a] * (u1 - u0)), mul(e2, v0 + gv[b] * (v1 - v0)))));
            }
        }
        for i in 0..nc {
            ata[i][i] += lam;
        }
        let bm: Vec<Vec<f64>> =
            (0..nc).map(|i| vec![atb[0][i] + lam * x0[i][0], atb[1][i] + lam * x0[i][1], atb[2][i] + lam * x0[i][2]]).collect();
        let Some(sol) = solve(ata, bm) else { return Freeform::Folded };
        let cvs: Vec<Vec<P3>> = (0..nu).map(|a| (0..nvv).map(|b| p3(&sol[a * nvv + b])).collect()).collect();
        let sf = Surface { deg_u: du, deg_v: dv, knots_u: ku, knots_v: kv, cvs, w: None };
        let mut worst = 0.0;
        for &i in &idx {
            let q = s::point(&sf, uv[i][0], uv[i][1]);
            worst = js::max(worst, dist(q, pts[i]));
        }
        let stop = worst <= tol * 0.8 || (nu as f64 >= maxc && nvv as f64 >= maxc);
        let nu2 = js::min(maxc, ((nu as f64) * 1.4).ceil() + 1.0) as usize;
        let nv2 = js::min(maxc, ((nvv as f64) * 1.4).ceil() + 1.0) as usize;
        let stop = stop || ((nu2 * nvv * 4) as f64 > idx.len() as f64 && (nv2 * nu2 * 4) as f64 > idx.len() as f64);
        if stop {
            best = (sf, worst, nu, nvv);
            break;
        }
        nu = nu2;
        nvv = nv2;
    }
    let (bs, worst, bnu, bnv) = best;
    let mut uv_map: HashMap<usize, [f64; 2]> = HashMap::new();
    for (kk, &vi) in vs.iter().enumerate() {
        uv_map.insert(vi, uv[kk]);
    }
    let uv_of = move |i: usize| -> [f64; 2] { uv_map.get(&i).copied().unwrap_or([f64::NAN, f64::NAN]) };
    let tr = trim_from(m, &bs, tris, in_set, &uv_of);
    Freeform::Face {
        fitted: Box::new(Fitted {
            built: Built {
                surface: bs,
                trim: tr.trim,
                note: tr.note,
                uv_of: Box::new(uv_of),
                model: json!({ "nu": bnu, "nv": bnv, "fitMax": worst }),
            },
            vs,
        }),
        fit_max: worst,
    }
}

// ------------------------------------------------------------------------------------------------ measuring

/// The deviation of a face from the mesh it was fitted to, measured mesh to surface.
#[derive(Clone, Debug)]
pub struct Stats {
    pub n: usize,
    pub rms: f64,
    pub max: f64,
    pub p95: f64,
    pub within: f64,
    pub tol: f64,
    /// x, y, z, distance per measured point (the deviation map's points).
    pub samples: Vec<f64>,
}

/// `measure(M, surface, vs, uvOf, tol, cap, tris)`.
fn measure(m: &Prepared, sf: &Surface, vs: &[usize], uv_of: &UvOf, tol: f64, cap: f64, tris: Option<&[usize]>) -> Stats {
    let mut items: Vec<(P3, Option<[f64; 2]>)> = vs.iter().map(|&i| (m.pt(i), Some(uv_of(i)))).collect();
    if let Some(ts) = tris {
        for &t in ts {
            let (a, b, cc) = (m.tri[t * 3], m.tri[t * 3 + 1], m.tri[t * 3 + 2]);
            let (ua, ub, uc) = (uv_of(a), uv_of(b), uv_of(cc));
            let (u0, u1) = s::domain_u(sf);
            let (v0, v1) = s::domain_v(sf);
            let near = |x: f64, y: f64, w: f64| (x - y).abs() < 0.5 * w;
            let uv =
                if near(ua[0], ub[0], u1 - u0) && near(ua[0], uc[0], u1 - u0) && near(ua[1], ub[1], v1 - v0) && near(ua[1], uc[1], v1 - v0)
                {
                    [(ua[0] + ub[0] + uc[0]) / 3.0, (ua[1] + ub[1] + uc[1]) / 3.0]
                } else {
                    ua
                };
            items.push((m.cn(t), Some(uv)));
        }
    }
    let stride = js::max(1.0, (items.len() as f64 / cap).ceil()) as usize;
    let mut d: Vec<f64> = Vec::new();
    let mut smp: Vec<f64> = Vec::new();
    let mut kk = 0;
    while kk < items.len() {
        let it = &items[kk];
        let r = s::closest_point(sf, it.0, it.1.map(|q| (q[0], q[1])));
        d.push(r.3);
        smp.extend_from_slice(&[it.0[0], it.0[1], it.0[2], r.3]);
        kk += stride;
    }
    d.sort_by(|x, y| cmp_diff(x - y));
    let n = d.len();
    let (mut ss, mut within) = (0.0, 0usize);
    for &x in &d {
        ss += x * x;
        if x <= tol {
            within += 1;
        }
    }
    Stats {
        n,
        rms: (ss / n as f64).sqrt(),
        max: d[n - 1],
        p95: d[(n - 1).min((0.95 * n as f64).floor() as usize)],
        within: within as f64 / n as f64,
        tol,
        samples: smp,
    }
}

// ------------------------------------------------------------------------------------------------ the whole fit

/// The options of [`fit`] (the JS defaults).
#[derive(Clone, Debug)]
pub struct FitOpts {
    pub tol: f64,
    pub min_share: f64,
    pub cyl_share: f64,
    pub max_patches: usize,
    pub angle: f64,
    pub seed: f64,
    pub cylinders: bool,
    pub spheres: bool,
    pub cones: bool,
    pub tori: bool,
    pub var_fillets: bool,
    pub blends: bool,
    pub blend_max: f64,
    pub blend_tol: f64,
    pub blend_share: f64,
    pub freeform: bool,
    pub max_triangles: f64,
    pub max_cvs: f64,
    pub map_points: usize,
    pub budget_ms: f64,
}

impl Default for FitOpts {
    fn default() -> FitOpts {
        FitOpts {
            tol: 0.2,
            min_share: 0.01,
            cyl_share: 0.05,
            max_patches: 48,
            angle: 12.0,
            seed: 1.0,
            cylinders: true,
            spheres: true,
            cones: true,
            tori: true,
            var_fillets: true,
            blends: true,
            blend_max: 0.0,
            blend_tol: 0.0,
            blend_share: 0.0002,
            freeform: true,
            max_triangles: 300000.0,
            max_cvs: 20.0,
            map_points: 6000,
            budget_ms: 20000.0,
        }
    }
}

/// A rim fillet's blend: radius, the faces it runs between, the tangent share, and kind-specific figures.
#[derive(Clone, Debug)]
pub struct Blend {
    pub radius: f64,
    pub between: Vec<String>,
    pub tangent: f64,
    pub major: Option<f64>,
    pub from: Option<f64>,
    pub to: Option<f64>,
}

/// One fitted face.
pub struct Patch {
    pub kind: String,
    pub name: String,
    pub surface: Surface,
    pub trim: Option<Trim>,
    pub tris: usize,
    pub area: f64,
    pub model: Value,
    pub note: Option<&'static str>,
    pub stats: Stats,
    pub blend: Option<Blend>,
    pub from_blend_pass: Option<bool>,
    tri_list: Vec<usize>,
}

/// A piece the fit could not turn into a face.
#[derive(Clone, Debug, PartialEq)]
pub struct Unfitted {
    pub tris: usize,
    pub area: f64,
    pub reason: &'static str,
}

/// An entry of `report.fillets`.
#[derive(Clone, Debug)]
pub struct Fillet {
    pub name: String,
    pub kind: String,
    pub radius: f64,
    pub between: Vec<String>,
    pub rms: f64,
    pub max: f64,
    pub major: Option<f64>,
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub r_min: Option<f64>,
    pub r_max: Option<f64>,
}

/// The fit's report: what was covered and how well.
#[derive(Clone, Debug)]
pub struct Report {
    pub tol: f64,
    pub triangles: usize,
    pub vertices: usize,
    pub area: f64,
    pub size: f64,
    pub patches: usize,
    pub covered: f64,
    pub ignored: f64,
    pub ignored_tris: usize,
    pub rms: Option<f64>,
    pub max: Option<f64>,
    pub within: Option<f64>,
    pub samples: usize,
    pub unfitted: usize,
    pub ms: f64,
    pub seed: f64,
    pub fillets: Vec<Fillet>,
    pub map: Vec<f32>,
}

/// The result of [`fit`].
pub struct FitResult {
    pub patches: Vec<Patch>,
    pub unfitted: Vec<Unfitted>,
    pub report: Report,
}

#[derive(Clone, Debug)]
struct Piece {
    kind: &'static str,
    m: Model,
    tris: Vec<usize>,
    blend: bool,
    snap: Vec<(usize, P3)>,
}

#[derive(Clone, Debug)]
struct Cand {
    kind: &'static str,
    m: Model,
    piece: Comp,
    set: Vec<bool>,
}

const KINDS: [&str; 5] = ["plane", "cylinder", "sphere", "cone", "torus"];

fn kind_ix(kind: &str) -> usize {
    KINDS.iter().position(|k| *k == kind).unwrap_or(0)
}

fn inliers(kind: &str, m: &Prepared, md: &Model, tol: f64, cos_a: f64, in_set: &[bool], out: &mut [bool]) {
    match kind {
        "plane" => plane_inliers(m, md, tol, cos_a, in_set, out),
        "cylinder" => cyl_inliers(m, md, tol, cos_a, in_set, out),
        "sphere" => sph_inliers(m, md, tol, cos_a, in_set, out),
        "cone" => cone_inliers(m, md, tol, cos_a, in_set, out),
        _ => tor_inliers(m, md, tol, cos_a, in_set, out),
    }
}

fn prim_dist(md: &Model, p: P3) -> f64 {
    match md {
        Model::Plane { o, n, .. } => dot(sub(p, *o), *n).abs(),
        Model::Cyl { .. } => cyl_dist(md, p),
        Model::Sph { .. } => sph_dist(md, p),
        Model::Tor { .. } => tor_dist(md, p),
        Model::Cone { .. } => cone_dist(md, p),
    }
}

fn model_r(md: &Model) -> f64 {
    match md {
        Model::Cyl { r, .. } | Model::Sph { r, .. } | Model::Tor { r, .. } => *r,
        _ => f64::NAN,
    }
}

/// An insertion-ordered set of triangles (a JS `Set`).
struct OrdSet {
    order: Vec<usize>,
    has: HashSet<usize>,
}
impl OrdSet {
    fn new(v0: &[usize]) -> OrdSet {
        let mut s = OrdSet { order: Vec::new(), has: HashSet::new() };
        for &x in v0 {
            s.add(x);
        }
        s
    }
    fn add(&mut self, x: usize) {
        if self.has.insert(x) {
            self.order.push(x);
        }
    }
    fn remove(&mut self, x: usize) {
        if self.has.remove(&x) {
            self.order.retain(|y| *y != x);
        }
    }
}

struct Fit<'a> {
    o: FitOpts,
    m: Prepared,
    rand: Rng,
    cos_a: f64,
    min_area: f64,
    rmax: f64,
    free: Vec<bool>,
    flags: Vec<bool>,
    patches: Vec<Patch>,
    unfitted: Vec<Unfitted>,
    pieces: Vec<Piece>,
    counters: [usize; 7],
    t0: Instant,
    _p: std::marker::PhantomData<&'a ()>,
}

impl Fit<'_> {
    fn elapsed(&self) -> f64 {
        self.t0.elapsed().as_secs_f64() * 1000.0
    }
    fn pool(&self) -> Vec<usize> {
        (0..self.m.nt).filter(|&t| self.free[t]).collect()
    }
    fn sub(&mut self, list: &[usize], kk: usize) -> Vec<usize> {
        if list.len() <= kk {
            return list.to_vec();
        }
        let mut out = Vec::new();
        for _ in 0..kk {
            let i = (self.rand.next() * list.len() as f64).floor() as usize;
            out.push(list[i.min(list.len() - 1)]);
        }
        out
    }
    fn take(&mut self, tris: &[usize]) {
        for &t in tris {
            self.free[t] = false;
        }
    }
    fn name(&mut self, kind: &str) -> String {
        let ix = match kind {
            "plane" => 0,
            "cylinder" => 1,
            "sphere" => 2,
            "cone" => 3,
            "torus" => 4,
            "varfillet" => 5,
            _ => 6,
        };
        self.counters[ix] += 1;
        let label = match kind {
            "plane" => "plane",
            "cylinder" => "cylinder",
            "sphere" => "sphere",
            "cone" => "cone",
            "torus" => "torus",
            "varfillet" => "varfillet",
            _ => "freeform",
        };
        format!("Scan {} {}", label, self.counters[ix])
    }
    fn count(&self) -> usize {
        self.patches.len() + self.pieces.len()
    }

    /// `candidates(P, kinds, rcap, tolU, axes)`: random sampling on the free triangles, the best model of each allowed
    /// kind, refined on all free triangles, its largest connected piece.
    fn candidates(&mut self, pool: &[usize], kinds: &[&str], rcap: f64, tol_u: f64, axes: &[(P3, P3)]) -> Vec<Cand> {
        let trials = 150usize;
        let test = self.sub(pool, 3000);
        let mut test_set = vec![false; self.m.nt];
        for &t in &test {
            test_set[t] = true;
        }
        let mut cum = vec![0.0f64; pool.len()];
        let mut tot = 0.0;
        for i in 0..pool.len() {
            tot += self.m.area[pool[i]];
            cum[i] = tot;
        }
        let mut best: [Option<(Model, f64)>; 5] = [None, None, None, None, None];
        let cos_a = self.cos_a;
        let rmax = self.rmax;
        // tryModel
        macro_rules! pick1 {
            () => {{
                let x = self.rand.next() * tot;
                let (mut lo, mut hi) = (0usize, pool.len() - 1);
                while lo < hi {
                    let mid = (lo + hi) >> 1;
                    if cum[mid] < x {
                        lo = mid + 1;
                    } else {
                        hi = mid;
                    }
                }
                pool[lo]
            }};
        }
        macro_rules! try_model {
            ($kind:expr, $md:expr) => {{
                if let Some(md) = $md {
                    self.flags.iter_mut().for_each(|f| *f = false);
                    inliers($kind, &self.m, &md, tol_u, cos_a, &test_set, &mut self.flags);
                    let mut sc = 0.0;
                    for &t in &test {
                        if self.flags[t] {
                            sc += self.m.area[t];
                        }
                    }
                    let ix = kind_ix($kind);
                    if best[ix].as_ref().is_none_or(|b| sc > b.1) {
                        best[ix] = Some((md, sc));
                    }
                }
            }};
        }
        if kinds.contains(&"plane") {
            for _ in 0..trials {
                let t = pick1!();
                let md = Model::Plane { o: self.m.cn(t), n: self.m.nv(t), e1: [0.0; 3], e2: [0.0; 3] };
                try_model!("plane", Some(md));
            }
        }
        if kinds.contains(&"cylinder") {
            for _ in 0..trials * 3 {
                let a = pick1!();
                let b = pick1!();
                let md = cyl_from_two(&self.m, a, b, self.m.size, tol_u);
                try_model!("cylinder", md);
            }
        }
        if kinds.contains(&"sphere") {
            for _ in 0..trials * 3 {
                let a = pick1!();
                let b = pick1!();
                let md = sph_from_two(&self.m, a, b, self.m.size, tol_u);
                try_model!("sphere", md);
            }
        }
        if kinds.contains(&"cone") {
            for _ in 0..trials * 3 {
                let a = pick1!();
                let b = pick1!();
                let cc = pick1!();
                let md = cone_from_three(&self.m, a, b, cc, self.m.size);
                try_model!("cone", md);
            }
        }
        if kinds.contains(&"torus") {
            for ax in axes {
                for _ in 0..trials * 2 {
                    let a = pick1!();
                    let b = pick1!();
                    let md = tor_from_two(&self.m, ax.0, ax.1, a, b, tol_u, if rcap != 0.0 { rcap } else { rmax });
                    try_model!("torus", md);
                }
            }
        }
        if kinds.contains(&"freetorus") {
            for i in 0..36usize {
                let seed = pick1!();
                let patch = smooth_patch(&self.m, seed, &self.free, [60usize, 200, 700][i % 3]);
                let md = tor_from_region(&self.m, &patch, tol_u);
                let md = md.filter(|mm| verts_of(&self.m, &patch).iter().all(|&vv| tor_dist(mm, self.m.pt(vv)) <= tol_u));
                try_model!("torus", md);
            }
        }
        let mut out = Vec::new();
        for kind in KINDS {
            let ix = kind_ix(kind);
            let Some((m0, sc)) = best[ix].clone() else { continue };
            if !(sc > 0.0) {
                continue;
            }
            if let Some(cd) = self.full_cand(kind, m0, kinds, rcap, tol_u) {
                out.push(cd);
            }
        }
        out
    }

    fn refine(&self, kind: &str, tris: &[usize], md: &Model) -> Option<Model> {
        match kind {
            "plane" => Some(plane_fit(&self.m, tris)),
            "cylinder" => match md {
                Model::Cyl { a, c: cc, .. } => cyl_refine(&self.m, tris, *a, *cc),
                _ => None,
            },
            "sphere" => sph_refine(&self.m, tris),
            "cone" => cone_refine(&self.m, tris),
            _ => tor_refine(&self.m, tris, md),
        }
    }

    fn full_cand(&mut self, kind: &'static str, m0: Model, kinds: &[&str], rcap: f64, tol_u: f64) -> Option<Cand> {
        let mut md = m0;
        let cos_a = self.cos_a;
        for _ in 0..3 {
            self.flags.iter_mut().for_each(|f| *f = false);
            inliers(kind, &self.m, &md, tol_u, cos_a, &self.free, &mut self.flags);
            let comps = components(&self.m, &self.flags);
            let first = comps.first()?;
            md = self.refine(kind, &first.tris, &md)?;
        }
        if rcap != 0.0 && (kind == "cylinder" || kind == "sphere" || kind == "torus") {
            let dist_fn: fn(&Model, P3) -> f64 = match kind {
                "cylinder" => cyl_dist,
                "sphere" => sph_dist,
                _ => tor_dist,
            };
            for _ in 0..2 {
                self.flags.iter_mut().for_each(|f| *f = false);
                inliers(kind, &self.m, &md, tol_u, cos_a, &self.free, &mut self.flags);
                let comps = components(&self.m, &self.flags);
                let comp = comps.first()?;
                let mut res: Vec<f64> = verts_of(&self.m, &comp.tris).iter().map(|&i| dist_fn(&md, self.m.pt(i))).collect();
                res.sort_by(|x, y| cmp_diff(x - y));
                let cut = js::max(2.5 * 1.4826 * res[res.len() / 2], 0.05 * tol_u);
                let keep: Vec<usize> = comp
                    .tris
                    .iter()
                    .copied()
                    .filter(|&t| (0..3).all(|q| !(dist_fn(&md, self.m.pt(self.m.tri[t * 3 + q])) > cut)))
                    .collect();
                if keep.len() < 8 {
                    break;
                }
                let Some(r2) = self.refine(kind, &keep, &md) else { break };
                md = r2;
            }
            if model_r(&md) > rcap {
                return None;
            }
        }
        self.flags.iter_mut().for_each(|f| *f = false);
        inliers(kind, &self.m, &md, tol_u, cos_a, &self.free, &mut self.flags);
        let comps = components(&self.m, &self.flags);
        let first = comps.into_iter().next()?;
        let mut set = vec![false; self.m.nt];
        for &t in &first.tris {
            set[t] = true;
        }
        if kind == "torus" && kinds.contains(&"freetorus") && !tor_turns(&self.m, &md, &first.tris) {
            return None;
        }
        Some(Cand { kind, m: md, piece: first, set })
    }

    fn build(&self, pick: &Cand) -> Result<Option<Built>, Fail> {
        let m = &self.m;
        let tris = &pick.piece.tris;
        match &pick.m {
            Model::Plane { .. } => Ok(plane_patch(m, tris, &pick.m, &pick.set)),
            Model::Cyl { a, c: cc, r } => {
                let r = *r;
                revolved_patch(m, tris, *a, &pick.set, *cc, &move |_| r, json!({ "c": cc, "a": a, "r": r }))
            }
            Model::Sph { .. } => sphere_patch(m, tris, &pick.m, &pick.set),
            Model::Tor { .. } => torus_patch(m, tris, &pick.m, &pick.set),
            Model::Cone { apex, a, alpha } => {
                let tn = alpha.jtan();
                revolved_patch(m, tris, *a, &pick.set, *apex, &move |z| z * tn, json!({ "apex": apex, "a": a, "halfAngle": alpha / RAD }))
            }
        }
    }

    fn add_piece(&mut self, kind: &'static str, md: Model, tris: &[usize], blend: bool) {
        self.take(tris);
        self.pieces.push(Piece { kind, m: md, tris: tris.to_vec(), blend, snap: Vec::new() });
    }

    fn finish(&mut self, pi: usize) -> Result<(), Fail> {
        let pc = self.pieces[pi].clone();
        let mut set = vec![false; self.m.nt];
        let mut area = 0.0;
        for &t in &pc.tris {
            set[t] = true;
            area += self.m.area[t];
        }
        let pick = Cand { kind: pc.kind, m: pc.m.clone(), piece: Comp { tris: pc.tris.clone(), area }, set };
        let kept: Vec<(usize, P3)> = pc.snap.iter().map(|(i, _)| (*i, self.m.pt(*i))).collect();
        let put = |m: &mut Prepared, list: &[(usize, P3)]| {
            for (i, p) in list {
                m.p[i * 3] = p[0];
                m.p[i * 3 + 1] = p[1];
                m.p[i * 3 + 2] = p[2];
            }
        };
        put(&mut self.m, &pc.snap);
        let built = self.build(&pick);
        put(&mut self.m, &kept);
        let Some(b) = built? else {
            self.unfitted.push(Unfitted { tris: pc.tris.len(), area, reason: "small" });
            return Ok(());
        };
        let vs = verts_of(&self.m, &pc.tris);
        let nm = self.name(pc.kind);
        let stats = measure(&self.m, &b.surface, &vs, &*b.uv_of, self.o.tol, 4000.0, Some(&pc.tris));
        self.patches.push(Patch {
            kind: pc.kind.to_string(),
            name: nm,
            surface: b.surface,
            trim: b.trim,
            tris: pc.tris.len(),
            area,
            model: b.model,
            note: b.note,
            stats,
            blend: None,
            from_blend_pass: Some(pc.blend),
            tri_list: pc.tris.clone(),
        });
        Ok(())
    }

    /// `grow()`: left-over triangles within the tolerance of a neighbouring primitive join it.
    fn grow(&mut self) {
        let mut own = vec![0i64; self.m.nt];
        for (i, pc) in self.pieces.iter().enumerate() {
            for &t in &pc.tris {
                own[t] = i as i64 + 1;
            }
        }
        let c35 = (35.0 * RAD).jcos();
        for _pass in 0..8 {
            let mut moved = 0;
            for t in 0..self.m.nt {
                if !self.free[t] {
                    continue;
                }
                let mut best: i64 = -1;
                let mut bd = f64::INFINITY;
                for &n in &self.m.nb[t] {
                    let ow = own[n] - 1;
                    if ow < 0 {
                        continue;
                    }
                    if dot(self.m.nv(t), self.m.nv(n)) < c35 {
                        continue;
                    }
                    let md = &self.pieces[ow as usize].m;
                    let mut d = 0.0;
                    for kk in 0..3 {
                        d = js::max(d, prim_dist(md, self.m.pt(self.m.tri[t * 3 + kk])));
                    }
                    if d <= self.o.tol && d < bd {
                        bd = d;
                        best = ow;
                    }
                }
                if best >= 0 {
                    own[t] = best + 1;
                    self.free[t] = false;
                    self.pieces[best as usize].tris.push(t);
                    moved += 1;
                }
            }
            if moved == 0 {
                break;
            }
        }
    }

    /// `winBack(strip, inSet, surface)`: triangles of found faces next to a strip whose corners lie on `surface`.
    fn win_back(&self, strip: &[usize], sf: &Surface) -> Vec<usize> {
        let mut own = vec![0i64; self.m.nt];
        for (i, pc) in self.pieces.iter().enumerate() {
            for &t in &pc.tris {
                own[t] = i as i64 + 1;
            }
        }
        let mut mine = vec![false; self.m.nt];
        for &t in strip {
            mine[t] = true;
        }
        let mut won = Vec::new();
        let mut cache: HashMap<usize, f64> = HashMap::new();
        for _pass in 0..4 {
            let mut moved = 0;
            for t in 0..self.m.nt {
                if mine[t] || own[t] == 0 {
                    continue;
                }
                if !self.m.nb[t].iter().any(|&n| mine[n]) {
                    continue;
                }
                let md = &self.pieces[own[t] as usize - 1].m;
                let (mut dp, mut df) = (0.0, 0.0);
                for kk in 0..3 {
                    let vi = self.m.tri[t * 3 + kk];
                    dp = js::max(dp, prim_dist(md, self.m.pt(vi)));
                    let ds = *cache.entry(vi).or_insert_with(|| s::closest_point(sf, self.m.pt(vi), None).3);
                    df = js::max(df, ds);
                }
                if df <= self.o.tol && df < 0.5 * dp {
                    mine[t] = true;
                    won.push(t);
                    moved += 1;
                }
            }
            if moved == 0 {
                break;
            }
        }
        won
    }

    fn tangent_to_pieces(&self, tris: &[usize]) -> bool {
        let mut own = vec![0i64; self.m.nt];
        for (i, pc) in self.pieces.iter().enumerate() {
            for &t in &pc.tris {
                own[t] = i as i64 + 1;
            }
        }
        let mut in_c = vec![false; self.m.nt];
        for &t in tris {
            in_c[t] = true;
        }
        let (mut edges, mut tangent) = (0usize, 0usize);
        let mut nbr: HashSet<i64> = HashSet::new();
        let c35 = (35.0 * RAD).jcos();
        for &t in tris {
            for &n in &self.m.nb[t] {
                if in_c[n] {
                    continue;
                }
                edges += 1;
                if own[n] > 0 && dot(self.m.nv(t), self.m.nv(n)) >= c35 {
                    tangent += 1;
                    nbr.insert(own[n]);
                }
            }
        }
        edges > 0 && tangent as f64 / edges as f64 >= 0.6 && nbr.len() >= 2
    }

    fn push_patch(&mut self, kind: &str, b: Built, tris: &[usize], area: f64, stats: Stats) {
        let nm = self.name(kind);
        self.patches.push(Patch {
            kind: kind.to_string(),
            name: nm,
            surface: b.surface,
            trim: b.trim,
            tris: tris.len(),
            area,
            model: b.model,
            note: b.note,
            stats,
            blend: None,
            from_blend_pass: None,
            tri_list: tris.to_vec(),
        });
    }
}

/// `fit(mesh, opts)`: trimmed NURBS faces for a scanned mesh, each with its fit error measured against the mesh.
pub fn fit(mesh: &Mesh, opts: &FitOpts) -> Result<FitResult, Fail> {
    let o = opts.clone();
    let t0 = Instant::now();
    let m = prepare(mesh, o.max_triangles)?;
    if !(m.total > 0.0) {
        return Err(fail("nurbs.err.scan_empty"));
    }
    let cos_a = (o.angle * RAD).jcos();
    let min_area = o.min_share * m.total;
    let rmax = if o.blend_max > 0.0 { o.blend_max } else { 0.12 * m.size };
    let nt = m.nt;
    let total = m.total;
    let size = m.size;
    let nverts = m.p.len() / 3;
    let mut f = Fit {
        rand: Rng::new(o.seed),
        o: o.clone(),
        m,
        cos_a,
        min_area,
        rmax,
        free: vec![true; nt],
        flags: vec![false; nt],
        patches: Vec::new(),
        unfitted: Vec::new(),
        pieces: Vec::new(),
        counters: [0; 7],
        t0,
        _p: std::marker::PhantomData,
    };
    let c35 = (35.0 * RAD).jcos();

    let mut round = 0usize;
    while round < o.max_patches * 3 && f.count() < o.max_patches {
        let this_round = round;
        round += 1;
        let pool = f.pool();
        if pool.is_empty() {
            break;
        }
        let _ = this_round;
        if o.tori {
            let comps = components(&f.m, &f.free);
            if let Some(comp) = comps.first() {
                if comp.area >= f.min_area && comp.tris.len() >= 8 {
                    if let Some(md) = tor_whole(&f.m, &comp.tris, o.tol, cos_a) {
                        f.add_piece("torus", md, &comp.tris, false);
                        continue;
                    }
                }
            }
        }
        if o.freeform {
            let comps = components(&f.m, &f.free);
            if let Some(comp) = comps.first() {
                if comp.area >= f.min_area && comp.tris.len() >= 8 {
                    let mut set = vec![false; nt];
                    for &t in &comp.tris {
                        set[t] = true;
                    }
                    let pf = plane_fit(&f.m, &comp.tris);
                    let Model::Plane { o: pfo, n: pfn, .. } = pf else { break };
                    let mut planar = true;
                    for i in verts_of(&f.m, &comp.tris) {
                        if dot(sub(f.m.pt(i), pfo), pfn).abs() > o.tol {
                            planar = false;
                            break;
                        }
                    }
                    if !planar && o.var_fillets && f.pieces.len() >= 2 && f.elapsed() <= o.budget_ms && f.tangent_to_pieces(&comp.tris) {
                        let mut vf = var_fillet_patch(&f.m, &comp.tris, &set, o.tol)?;
                        let mut strip = comp.tris.clone();
                        if let Some(v1) = &vf {
                            let won = f.win_back(&strip, &v1.built.surface);
                            if !won.is_empty() {
                                let mut set2 = vec![false; nt];
                                let mut s2 = strip.clone();
                                s2.extend_from_slice(&won);
                                for &t in &s2 {
                                    set2[t] = true;
                                }
                                let vf2 = var_fillet_patch(&f.m, &s2, &set2, o.tol)?;
                                if vf2.is_some() {
                                    for pc in f.pieces.iter_mut() {
                                        pc.tris.retain(|&t| !set2[t]);
                                    }
                                    vf = vf2;
                                    strip = s2;
                                    for &t in &won {
                                        set[t] = true;
                                    }
                                }
                            }
                        }
                        let st =
                            vf.as_ref().map(|v1| measure(&f.m, &v1.built.surface, &v1.vs, &*v1.built.uv_of, o.tol, 4000.0, Some(&strip)));
                        if let (Some(st), Some(v1)) = (st, vf) {
                            if st.max <= 1.5 * o.tol {
                                f.take(&strip);
                                let mut area = 0.0;
                                for &t in &strip {
                                    area += f.m.area[t];
                                }
                                f.push_patch("varfillet", v1.built, &strip, area, st);
                                continue;
                            }
                        }
                    }
                    if !planar {
                        if let Freeform::Face { fitted, fit_max } = freeform_patch(&f.m, &comp.tris, &set, o.tol, o.max_cvs) {
                            if fit_max <= o.tol {
                                f.take(&comp.tris);
                                let st =
                                    measure(&f.m, &fitted.built.surface, &fitted.vs, &*fitted.built.uv_of, o.tol, 4000.0, Some(&comp.tris));
                                f.push_patch("freeform", fitted.built, &comp.tris, comp.area, st);
                                continue;
                            }
                        }
                    }
                }
            }
        }
        let mut kinds: Vec<&str> = vec!["plane"];
        if o.cylinders {
            kinds.push("cylinder");
        }
        if o.spheres {
            kinds.push("sphere");
        }
        if o.cones {
            kinds.push("cone");
        }
        let cs = f.candidates(&pool, &kinds, 0.0, o.tol, &[]);
        let mut pick: Option<Cand> = cs.iter().find(|c| c.kind == "plane").cloned();
        for c in &cs {
            if c.kind != "plane"
                && c.piece.area >= js::max(f.min_area, o.cyl_share * total)
                && pick.as_ref().is_none_or(|p| c.piece.area > 1.05 * p.piece.area)
            {
                pick = Some(c.clone());
            }
        }
        if o.tori {
            let mut sa = 0.0;
            for &t in &pool {
                sa += f.m.area[t];
            }
            if sa >= js::max(f.min_area, o.cyl_share * total) {
                let tor = f.candidates(&pool, &["freetorus"], 0.0, o.tol, &[]).into_iter().next();
                if let Some(tor) = tor {
                    if tor.piece.area >= js::max(f.min_area, o.cyl_share * total)
                        && pick.as_ref().is_none_or(|p| tor.piece.area > 1.3 * p.piece.area)
                    {
                        pick = Some(tor);
                    }
                }
            }
        }
        let Some(pk) = pick else { break };
        if pk.piece.area < f.min_area {
            break;
        }
        f.add_piece(pk.kind, pk.m.clone(), &pk.piece.tris, false);
    }

    // blends and small round features
    if o.blends && (o.cylinders || o.spheres) {
        let b_area = js::max(o.blend_share * total, 1e-9);
        let mut round = 0;
        while round < 40 && f.count() < o.max_patches {
            round += 1;
            let pool = f.pool();
            if pool.len() < 8 || f.elapsed() > o.budget_ms {
                break;
            }
            let mut kinds: Vec<&str> = Vec::new();
            if o.cylinders {
                kinds.push("cylinder");
            }
            if o.spheres {
                kinds.push("sphere");
            }
            let axes: Vec<(P3, P3)> = if o.tori {
                f.pieces
                    .iter()
                    .filter_map(|pc| match &pc.m {
                        Model::Cyl { a, c: cc, .. } if pc.kind == "cylinder" => Some((*cc, *a)),
                        Model::Cone { apex, a, .. } if pc.kind == "cone" => Some((*apex, *a)),
                        _ => None,
                    })
                    .collect()
            } else {
                Vec::new()
            };
            if !axes.is_empty() {
                kinds.push("torus");
            }
            let tol_b = if o.blend_tol > 0.0 { o.blend_tol } else { o.tol / 2.0 };
            let cs: Vec<Cand> = f
                .candidates(&pool, &kinds, rmax, tol_b, &axes)
                .into_iter()
                .filter(|c| c.piece.tris.len() >= 8 && c.piece.area >= b_area)
                .collect();
            let mut pick: Option<Cand> = None;
            for c in cs {
                let fac = if c.kind == "cylinder" { 1.0 } else { 1.05 };
                if pick.as_ref().is_none_or(|p| c.piece.area > p.piece.area * fac) {
                    pick = Some(c);
                }
            }
            let Some(pk) = pick else { break };
            f.add_piece(pk.kind, pk.m.clone(), &pk.piece.tris, true);
        }
    }

    f.grow();
    // a straight leg runs tangent into its bend: share the triangles by the side of the bend's centre section
    for ti in 0..f.pieces.len() {
        if f.pieces[ti].kind != "torus" {
            continue;
        }
        for ci in 0..f.pieces.len() {
            if f.pieces[ci].kind != "cylinder" {
                continue;
            }
            let (Model::Tor { c: tc, a: ta, big: tbig, r: tr }, Model::Cyl { a: ca, c: cc, r: cr }) =
                (f.pieces[ti].m.clone(), f.pieces[ci].m.clone())
            else {
                continue;
            };
            if (cr - tr).abs() > o.tol || dot(ca, ta).abs() > 0.05 {
                continue;
            }
            let z_of = |p: P3| dot(sub(p, cc), ca);
            let zj = z_of(tc);
            let foot = add(cc, mul(ca, zj));
            if (dist(foot, tc) - tbig).abs() > js::max(o.tol, 0.005 * tbig) {
                continue;
            }
            let mut a = OrdSet::new(&f.pieces[ci].tris);
            let mut b = OrdSet::new(&f.pieces[ti].tris);
            if !f.pieces[ci].tris.iter().any(|&t| f.m.nb[t].iter().any(|n| b.has.contains(n))) {
                continue;
            }
            let mut mean = 0.0;
            for &t in &f.pieces[ci].tris {
                mean += f.m.area[t] * (z_of(f.m.cn(t)) - zj);
            }
            let side = if mean < 0.0 { -1.0 } else { 1.0 };
            let tm = f.pieces[ti].m.clone();
            let cm = f.pieces[ci].m.clone();
            let on = |md: &Model, t: usize| (0..3).all(|kk| prim_dist(md, f.m.pt(f.m.tri[t * 3 + kk])) <= o.tol);
            for _pass in 0..200 {
                let to_bend: Vec<usize> = a
                    .order
                    .iter()
                    .copied()
                    .filter(|&t| side * (z_of(f.m.cn(t)) - zj) < 0.0 && on(&tm, t) && f.m.nb[t].iter().any(|n| b.has.contains(n)))
                    .collect();
                for &t in &to_bend {
                    a.remove(t);
                    b.add(t);
                }
                let to_leg: Vec<usize> = b
                    .order
                    .iter()
                    .copied()
                    .filter(|&t| side * (z_of(f.m.cn(t)) - zj) > 0.0 && on(&cm, t) && f.m.nb[t].iter().any(|n| a.has.contains(n)))
                    .collect();
                for &t in &to_leg {
                    b.remove(t);
                    a.add(t);
                }
                if to_bend.is_empty() && to_leg.is_empty() {
                    break;
                }
            }
            if a.order.len() < 8 || b.order.len() < 8 {
                continue;
            }
            f.pieces[ti].tris = b.order.clone();
            f.pieces[ci].tris = a.order.clone();
            let mine: HashSet<usize> = verts_of(&f.m, &f.pieces[ti].tris).into_iter().collect();
            let mut snaps: Vec<(usize, P3)> = Vec::new();
            for i in verts_of(&f.m, &f.pieces[ci].tris) {
                if mine.contains(&i) {
                    let p = f.m.pt(i);
                    snaps.push((i, add(p, mul(ca, zj - z_of(p)))));
                }
            }
            f.pieces[ci].snap.extend(snaps.iter().cloned());
            f.pieces[ti].snap.extend(snaps);
        }
    }
    for pi in 0..f.pieces.len() {
        f.finish(pi)?;
    }

    // what is left: connected pieces as free-form patches
    let mut own0 = vec![0i64; nt];
    for (i, p) in f.patches.iter().enumerate() {
        for &t in &p.tri_list {
            own0[t] = i as i64 + 1;
        }
    }
    let tangent_into = |m: &Prepared, tris: &[usize]| -> bool {
        let mut in_c = vec![false; m.nt];
        for &t in tris {
            in_c[t] = true;
        }
        let (mut edges, mut tangent) = (0usize, 0usize);
        let mut nbr: HashSet<i64> = HashSet::new();
        for &t in tris {
            for &n in &m.nb[t] {
                if in_c[n] {
                    continue;
                }
                edges += 1;
                if own0[n] > 0 && dot(m.nv(t), m.nv(n)) >= c35 {
                    tangent += 1;
                    nbr.insert(own0[n] - 1);
                }
            }
        }
        edges > 0 && tangent as f64 / edges as f64 >= 0.7 && nbr.len() >= 2
    };
    let rest = components(&f.m, &f.free);
    let (mut ignored_area, mut ignored_tris) = (0.0, 0usize);
    for cp in &rest {
        if cp.area < min_area || cp.tris.len() < 8 {
            ignored_area += cp.area;
            ignored_tris += cp.tris.len();
            if cp.area >= min_area * 0.25 {
                f.unfitted.push(Unfitted { tris: cp.tris.len(), area: cp.area, reason: "small" });
            }
            continue;
        }
        let mut set = vec![false; nt];
        for &t in &cp.tris {
            set[t] = true;
        }
        let tm = if o.tori && f.count() < o.max_patches { tor_whole(&f.m, &cp.tris, o.tol, cos_a) } else { None };
        if let Some(tm) = tm {
            if let Some(b) = torus_patch(&f.m, &cp.tris, &tm, &set)? {
                let st = measure(&f.m, &b.surface, &verts_of(&f.m, &cp.tris), &*b.uv_of, o.tol, 4000.0, Some(&cp.tris));
                f.push_patch("torus", b, &cp.tris, cp.area, st);
                continue;
            }
        }
        if !o.freeform || f.count() >= o.max_patches {
            f.unfitted.push(Unfitted { tris: cp.tris.len(), area: cp.area, reason: "small" });
            continue;
        }
        if o.var_fillets && f.elapsed() <= o.budget_ms && tangent_into(&f.m, &cp.tris) {
            if let Some(vf) = var_fillet_patch(&f.m, &cp.tris, &set, o.tol)? {
                let st = measure(&f.m, &vf.built.surface, &vf.vs, &*vf.built.uv_of, o.tol, 4000.0, Some(&cp.tris));
                if st.max <= 1.5 * o.tol {
                    f.push_patch("varfillet", vf.built, &cp.tris, cp.area, st);
                    continue;
                }
            }
        }
        match freeform_patch(&f.m, &cp.tris, &set, o.tol, o.max_cvs) {
            Freeform::Folded => f.unfitted.push(Unfitted { tris: cp.tris.len(), area: cp.area, reason: "folded" }),
            Freeform::Face { fitted, .. } => {
                let st = measure(&f.m, &fitted.built.surface, &fitted.vs, &*fitted.built.uv_of, o.tol, 4000.0, Some(&cp.tris));
                f.push_patch("freeform", fitted.built, &cp.tris, cp.area, st);
            }
        }
    }

    // fillets
    let mut owner = vec![0i64; nt];
    for (i, p) in f.patches.iter().enumerate() {
        for &t in &p.tri_list {
            owner[t] = i as i64 + 1;
        }
    }
    let mut fillets: Vec<Fillet> = Vec::new();
    let names: Vec<String> = f.patches.iter().map(|p| p.name.clone()).collect();
    for i in 0..f.patches.len() {
        let p = &f.patches[i];
        let kd = p.kind.as_str();
        if kd != "cylinder" && kd != "sphere" && kd != "torus" && kd != "varfillet" {
            continue;
        }
        let mr = p.model["r"].as_f64().unwrap_or(f64::NAN);
        if !(mr <= rmax) {
            continue;
        }
        if kd == "torus" && p.model["tubeDeg"].as_f64().unwrap_or(0.0) > 200.0 {
            continue;
        }
        let (mut edges, mut tangent) = (0usize, 0usize);
        let mut nbr: Vec<(i64, usize)> = Vec::new();
        for &t in &p.tri_list {
            for &n in &f.m.nb[t] {
                let ow = owner[n];
                if ow == i as i64 + 1 {
                    continue;
                }
                edges += 1;
                if ow > 0 && dot(f.m.nv(t), f.m.nv(n)) >= c35 {
                    tangent += 1;
                    match nbr.iter_mut().find(|e| e.0 == ow - 1) {
                        Some(e) => e.1 += 1,
                        None => nbr.push((ow - 1, 1)),
                    }
                }
            }
        }
        if edges > 0 && tangent as f64 / edges as f64 >= 0.7 && nbr.len() >= 2 {
            let between: Vec<String> = nbr.iter().map(|e| names[e.0 as usize].clone()).collect();
            let share = tangent as f64 / edges as f64;
            let mut fl = Fillet {
                name: p.name.clone(),
                kind: p.kind.clone(),
                radius: mr,
                between: between.clone(),
                rms: p.stats.rms,
                max: p.stats.max,
                major: None,
                from: None,
                to: None,
                r_min: None,
                r_max: None,
            };
            let mut bl = Blend { radius: mr, between, tangent: share, major: None, from: None, to: None };
            if kd == "torus" {
                fl.major = p.model["R"].as_f64();
                bl.major = fl.major;
            }
            if kd == "varfillet" {
                fl.from = p.model["rFrom"].as_f64();
                fl.to = p.model["rTo"].as_f64();
                fl.r_min = p.model["rMin"].as_f64();
                fl.r_max = p.model["rMax"].as_f64();
                bl.from = fl.from;
                bl.to = fl.to;
            }
            fillets.push(fl);
            f.patches[i].blend = Some(bl);
        }
    }

    let (mut covered, mut n_all, mut ss, mut mx, mut within, mut n_smp) = (0.0, 0.0, 0.0, 0.0f64, 0.0, 0usize);
    for p in &f.patches {
        covered += p.area;
        n_all += p.stats.n as f64;
        ss += p.stats.rms * p.stats.rms * p.stats.n as f64;
        within += p.stats.within * p.stats.n as f64;
        mx = js::max(mx, p.stats.max);
        n_smp += p.stats.samples.len() / 4;
    }
    let map_len = n_smp.min(o.map_points) * 4;
    let step = if n_smp > o.map_points { n_smp as f64 / o.map_points as f64 } else { 1.0 };
    let mut map: Vec<f32> = vec![0.0; map_len];
    {
        let (mut kk, mut acc) = (0usize, 0.0f64);
        for p in &f.patches {
            let a = &p.stats.samples;
            let mut j = 0;
            while j + 3 < a.len() {
                acc += 1.0;
                if acc >= step && kk < map.len() {
                    acc -= step;
                    for q in 0..4 {
                        map[kk] = a[j + q] as f32;
                        kk += 1;
                    }
                }
                j += 4;
            }
        }
    }
    let report = Report {
        tol: o.tol,
        triangles: nt,
        vertices: nverts,
        area: total,
        size,
        patches: f.patches.len(),
        covered: covered / total,
        ignored: ignored_area / total,
        ignored_tris,
        rms: if n_all > 0.0 { Some((ss / n_all).sqrt()) } else { None },
        max: if f.patches.is_empty() { None } else { Some(mx) },
        within: if n_all > 0.0 { Some(within / n_all) } else { None },
        samples: n_all as usize,
        unfitted: f.unfitted.len(),
        ms: f.elapsed(),
        seed: o.seed,
        fillets,
        map,
    };
    for p in f.patches.iter_mut() {
        p.tri_list = Vec::new();
        p.stats.samples = Vec::new();
    }
    Ok(FitResult { patches: f.patches, unfitted: f.unfitted, report })
}

// ------------------------------------------------------------------------------------------------ points with no triangles (ORS4.41)

/// `pointNormals(P, sample, cell)`: each sampled point's normal from its nearest neighbours.
fn point_normals(pts: &[P3], sample: &[usize], cell: f64) -> Vec<P3> {
    let mut grid: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    let key = |p: P3| ((p[0] / cell).floor() as i64, (p[1] / cell).floor() as i64, (p[2] / cell).floor() as i64);
    for (i, p) in pts.iter().enumerate() {
        grid.entry(key(*p)).or_default().push(i);
    }
    let mut out = Vec::new();
    for &i in sample {
        let p = pts[i];
        let cc = key(p);
        let mut near: Vec<(f64, usize)> = Vec::new();
        for x in -1..=1 {
            for y in -1..=1 {
                for z in -1..=1 {
                    if let Some(l) = grid.get(&(cc.0 + x, cc.1 + y, cc.2 + z)) {
                        for &j in l {
                            near.push((dist(pts[j], p), j));
                        }
                    }
                }
            }
        }
        if near.len() < 6 {
            continue;
        }
        near.sort_by(|a, b| cmp_diff(a.0 - b.0));
        let sel: Vec<P3> = near.iter().take(24).map(|(_, j)| pts[*j]).collect();
        if let Model::Plane { n, .. } = plane_from(&sel) {
            out.push(n);
        }
    }
    out
}

/// `sphereFromPoints(pts)`: the algebraic sphere through the points, about the first so the numbers stay small.
fn sphere_from_points(pts: &[P3]) -> Option<Model> {
    let o = pts[0];
    let mut a = [[0.0f64; 4]; 4];
    let mut b = [0.0f64; 4];
    for p in pts {
        let q = sub(*p, o);
        let r = [2.0 * q[0], 2.0 * q[1], 2.0 * q[2], 1.0];
        let ss = dot(q, q);
        for i in 0..4 {
            b[i] += r[i] * ss;
            for j in 0..4 {
                a[i][j] += r[i] * r[j];
            }
        }
    }
    let s = solve(a.iter().map(|r| r.to_vec()).collect(), b.iter().map(|x| vec![*x]).collect())?;
    let cc = [s[0][0], s[1][0], s[2][0]];
    let r2 = s[3][0] + dot(cc, cc);
    if r2 > 0.0 { Some(Model::Sph { c: add(o, cc), r: r2.sqrt() }) } else { None }
}

/// `arcOf(angles)`: the smallest arc (from, sweep) that holds every angle.
fn arc_of(angles: &[f64]) -> (f64, f64) {
    let mut a = angles.to_vec();
    a.sort_by(|x, y| cmp_diff(x - y));
    let mut gap = a[0] + TAU - a[a.len() - 1];
    let mut from = a[0];
    for i in 1..a.len() {
        if a[i] - a[i - 1] > gap {
            gap = a[i] - a[i - 1];
            from = a[i];
        }
    }
    if gap < 0.35 { (0.0, TAU) } else { (from, TAU - gap) }
}

/// A face fitted to points: the surface and its size figures (`[length, sweep deg]`, `[width, height]` or `[polar deg]`).
fn point_surface(md: &Model, pts: &[P3]) -> Result<(Surface, Vec<f64>), Fail> {
    match md {
        Model::Plane { o, e1, e2, .. } => {
            let uv: Vec<[f64; 2]> = pts
                .iter()
                .map(|p| {
                    let d = sub(*p, *o);
                    [dot(d, *e1), dot(d, *e2)]
                })
                .collect();
            // (area, c, s, x0, x1, y0, y1)
            let mut best: Option<(f64, f64, f64, f64, f64, f64, f64)> = None;
            for kk in 0..90 {
                let a = kk as f64 * RAD;
                let (cc, ss) = (a.jcos(), a.jsin());
                let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
                for [u, vq] in &uv {
                    let x = cc * u + ss * vq;
                    let y = -ss * u + cc * vq;
                    if x < x0 {
                        x0 = x;
                    }
                    if x > x1 {
                        x1 = x;
                    }
                    if y < y0 {
                        y0 = y;
                    }
                    if y > y1 {
                        y1 = y;
                    }
                }
                let area = (x1 - x0) * (y1 - y0);
                if best.is_none_or(|b| area < b.0 - 1e-9) {
                    best = Some((area, cc, ss, x0, x1, y0, y1));
                }
            }
            let Some((_, cc, ss, x0, x1, y0, y1)) = best else { return Err(fail("nurbs.err.scan_flat")) };
            let at = |x: f64, y: f64| add(*o, add(mul(*e1, cc * x - ss * y), mul(*e2, ss * x + cc * y)));
            Ok((k::planar_patch(at(x0, y0), at(x1, y0), at(x1, y1), at(x0, y1)), vec![x1 - x0, y1 - y0]))
        }
        Model::Cyl { a, c: cc, r } => {
            let (e1, e2) = cyl_frame(*a);
            let (mut z0, mut z1) = (f64::INFINITY, f64::NEG_INFINITY);
            let mut angles = Vec::new();
            for p in pts {
                let d = sub(*p, *cc);
                let z = dot(d, *a);
                if z < z0 {
                    z0 = z;
                }
                if z > z1 {
                    z1 = z;
                }
                angles.push(dot(d, e2).jatan2(dot(d, e1)));
            }
            let (from, sweep) = arc_of(&angles);
            let out = add(mul(e1, from.jcos()), mul(e2, from.jsin()));
            let p0 = add(*cc, add(mul(*a, z0), mul(out, *r)));
            let p1 = add(*cc, add(mul(*a, z1), mul(out, *r)));
            let line = Curve { deg: 1, knots: vec![0.0, 0.0, 1.0, 1.0], cvs: vec![p0, p1], w: None };
            Ok((k::revolve(&line, *cc, *a, sweep).map_err(fail)?, vec![z1 - z0, sweep / RAD]))
        }
        Model::Sph { c: cc, r } => {
            let mut mid = [0.0, 0.0, 0.0];
            for p in pts {
                let d = norm(sub(*p, *cc));
                mid[0] += d[0];
                mid[1] += d[1];
                mid[2] += d[2];
            }
            let axis = if len(mid) > 1e-6 * pts.len() as f64 { norm(mid) } else { [0.0, 0.0, 1.0] };
            let mut polar = 0.0;
            for p in pts {
                polar = js::max(polar, js::max(-1.0, js::min(1.0, dot(norm(sub(*p, *cc)), axis))).jacos());
            }
            polar = js::min(PI, js::max(polar, 5.0 * RAD));
            let side = perp(axis);
            let profile = c::arc(*cc, axis, side, *r, 0.0, polar).map_err(fail)?;
            Ok((k::revolve(&profile, *cc, axis, TAU).map_err(fail)?, vec![polar / RAD]))
        }
        _ => Err(fail("nurbs.err.scan_flat")),
    }
}

/// The figures of a point-cloud fit.
#[derive(Clone, Debug)]
pub struct PointStats {
    pub n: usize,
    pub used: f64,
    pub rms: f64,
    pub max: f64,
    pub within: f64,
    pub tol: f64,
}

/// A face fitted to points that have no triangles.
pub struct PointFit {
    pub kind: String,
    pub surface: Surface,
    pub size: Vec<f64>,
    pub model: Model,
    pub name: String,
    pub stats: PointStats,
}

/// `fitPoints(points, kind, { tol })`: one face fitted to measured points (flat xyz); kind `plane`, `cylinder` or `sphere`.
/// Points far from the fit are left out, in rounds. Refuses with `nurbs.err.scan_flat`.
pub fn fit_points(points: &[f64], kind: &str, tol: f64) -> Result<PointFit, Fail> {
    if !matches!(kind, "plane" | "cylinder" | "sphere") {
        return Err(fail("nurbs.err.scan_flat"));
    }
    let mut all: Vec<P3> = Vec::new();
    let mut i = 0;
    while i + 2 < points.len() {
        if (points[i] + points[i + 1] + points[i + 2]).is_finite() {
            all.push([points[i], points[i + 1], points[i + 2]]);
        }
        i += 3;
    }
    if all.len() < 12 {
        return Err(fail("nurbs.err.scan_flat"));
    }
    let mut rand = Rng::new(7.0);
    let thin = |list: &[P3], kk: usize| -> Vec<P3> {
        if list.len() <= kk {
            return list.to_vec();
        }
        (0..kk).map(|i| list[(i * list.len()) / kk]).collect()
    };
    let work = thin(&all, 4000);
    let dist_fn: fn(&Model, P3) -> f64 = match kind {
        "plane" => prim_dist,
        "cylinder" => cyl_dist,
        _ => sph_dist,
    };
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &work {
        for kk in 0..3 {
            if p[kk] < lo[kk] {
                lo[kk] = p[kk];
            }
            if p[kk] > hi[kk] {
                hi[kk] = p[kk];
            }
        }
    }
    let size = js::max(1e-9, dist(lo, hi));
    let mut normals: Vec<P3> = Vec::new();
    if kind == "cylinder" {
        let mut sample = Vec::new();
        for _ in 0..600.min(work.len()) {
            sample.push(((rand.next() * work.len() as f64).floor() as usize).min(work.len() - 1));
        }
        normals = point_normals(&work, &sample, size / 20.0);
        if normals.len() < 12 {
            return Err(fail("nurbs.err.scan_flat"));
        }
    }
    let solve_fit = |pts: &[P3], prev: Option<&Model>| -> Option<Model> {
        if pts.len() < 8 {
            return None;
        }
        match kind {
            "plane" => Some(plane_from(pts)),
            "sphere" => sphere_from_points(pts),
            _ => {
                let a = match prev {
                    Some(Model::Cyl { a, .. }) => *a,
                    _ => {
                        let mut cov = zero3();
                        for n in &normals {
                            outer3(&mut cov, *n, 1.0);
                        }
                        eigen3(&cov).1[0]
                    }
                };
                let (cc, r) = circle_fit(pts, a, pts[0])?;
                Some(cyl_polish(pts, a, cc, r))
            }
        }
    };
    let mut best: Option<Model> = None;
    let mut best_n: i64 = -1;
    let need = if kind == "plane" { 8usize } else { 12 };
    let probe = thin(&work, 1200);
    for _ in 0..60 {
        let at = work[((rand.next() * work.len() as f64).floor() as usize).min(work.len() - 1)];
        let mut near: Vec<(f64, P3)> = probe.iter().map(|p| (dist(*p, at), *p)).collect();
        near.sort_by(|x, y| cmp_diff(x.0 - y.0));
        let want = js::max(need as f64, js::round(probe.len() as f64 * if kind == "plane" { 0.05 } else { 0.2 })) as usize;
        let nearby: Vec<P3> = near.iter().take(want).map(|x| x.1).collect();
        let Some(md) = solve_fit(&nearby, None) else { continue };
        let r = model_r(&md);
        if !r.is_nan() && !(r > 2.0 * tol && r < 10.0 * size) {
            continue;
        }
        let mut n = 0i64;
        for p in &probe {
            if dist_fn(&md, *p) <= tol {
                n += 1;
            }
        }
        if n > best_n {
            best_n = n;
            best = Some(md);
        }
    }
    let Some(mut md) = best else { return Err(fail("nurbs.err.scan_flat")) };
    for _ in 0..6 {
        let mut res: Vec<f64> = work.iter().map(|p| dist_fn(&md, *p)).collect();
        res.sort_by(|x, y| cmp_diff(x - y));
        let cut = js::max(tol, 2.5 * 1.4826 * res[res.len() / 4]);
        let used: Vec<P3> = work.iter().copied().filter(|p| dist_fn(&md, *p) <= cut).collect();
        let Some(next) = solve_fit(&used, Some(&md)) else { break };
        md = next;
    }
    let used: Vec<P3> = work.iter().copied().filter(|p| dist_fn(&md, *p) <= tol * 1.5).collect();
    let r = model_r(&md);
    if (used.len() as f64) < js::max(12.0, 0.2 * work.len() as f64) || (!r.is_nan() && !(r < 10.0 * size)) {
        return Err(fail("nurbs.err.scan_flat"));
    }
    let fin = solve_fit(&used, Some(&md)).unwrap_or(md);
    let (mut s2, mut max, mut within) = (0.0, 0.0f64, 0usize);
    for p in &used {
        let d = dist_fn(&fin, *p);
        s2 += d * d;
        if d > max {
            max = d;
        }
        if d <= tol {
            within += 1;
        }
    }
    let (surface, sz) = point_surface(&fin, &used)?;
    Ok(PointFit {
        kind: kind.to_string(),
        surface,
        size: sz,
        model: fin,
        name: format!("Cloud {kind}"),
        stats: PointStats {
            n: all.len(),
            used: used.len() as f64 / work.len() as f64,
            rms: (s2 / used.len() as f64).sqrt(),
            max,
            within: within as f64 / used.len() as f64,
            tol,
        },
    })
}

/// `intoDoc(D, doc, result)`: the fitted faces added to a patch set (`nurbs_doc`), each with its trim; returns the new set and the
/// ids made, in order.
pub fn into_doc(doc: &crate::nurbs_doc::Doc, result: &FitResult) -> Result<(crate::nurbs_doc::Doc, Vec<String>), Fail> {
    let mut d = doc.clone();
    let mut ids = Vec::new();
    for p in &result.patches {
        let (nd, id) = crate::nurbs_doc::add(&d, crate::nurbs_doc::Geom::Surface(p.surface.clone()), &p.name, None);
        d = nd;
        if let Some(tr) = &p.trim {
            d = crate::nurbs_doc::set_trim(&d, &id, Some(&crate::nurbs_json::trim_json(tr)))?; // cleaned again, as `setTrim` does
        }
        ids.push(id);
    }
    Ok((d, ids))
}
