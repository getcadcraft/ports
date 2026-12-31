//! mesh-solid.js (0.16 MW.941): from a triangle mesh to simple features. The pure half of that module: [`mesh_facts`] (weld, triangle
//! normals and areas, signed volume, closedness), the reading of fitted faces as a box or round bar with bosses, holes and rounds
//! ([`read_features`], with `planesOf`, `frameOf`, `cylindersOf`), [`plane_ref`] and the report sentences ([`face_text`]).
//!
//! NOT here: `facesFor` (the face fit, `reverse.js` of cc-nurbs: no such fitter in the tree), `meshToSolid` (stands on that fit, on
//! the part builder `partOf` with the kernel and on STEP writing) — the caller hands [`read_features`] the patches a fit made.

use crate::js;
use crate::vec::{V3, add, cross, dot, len, mul, sub};
use serde_json::{Value, json};
use std::collections::HashMap;

/// `VOLUME_LIMIT`: the rebuilt features must hold the mesh's volume to 0.1 %.
pub const VOLUME_LIMIT: f64 = 0.001;
/// `Y_TO_Z`: row-major, as cc-nurbs transforms: (x, y, z) to (x, -z, y).
pub const Y_TO_Z: [f64; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];

/// `tidy(v, d)`: `Number(v.toFixed(d)) + 0`.
pub fn tidy(v: f64, d: usize) -> f64 {
    js::fixed_num(v, d) + 0.0
}
fn norm(a: V3) -> V3 {
    let l = len(a);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    [a[0] / l, a[1] / l, a[2] / l]
}
fn or1(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() { 1.0 } else { x }
}

/// A refusal of the reading (`Plain`): the `meshsolid.why.<why>` key without its prefix.
#[derive(Debug, Clone, PartialEq)]
pub struct Plain {
    /// The reason code.
    pub why: &'static str,
}
fn plain(why: &'static str) -> Plain {
    Plain { why }
}

/// A welded triangle (`{ v, n, area, c }`).
#[derive(Debug, Clone, PartialEq)]
pub struct Tri {
    /// Welded vertex numbers.
    pub v: [usize; 3],
    /// Unit normal.
    pub n: V3,
    /// Area.
    pub area: f64,
    /// Centroid.
    pub c: V3,
}
/// What [`mesh_facts`] answers.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    /// Welded points.
    pub p: Vec<V3>,
    /// Non-degenerate triangles.
    pub tris: Vec<Tri>,
    /// Signed volume.
    pub volume: f64,
    /// Every edge used once each way.
    pub closed: bool,
    /// Diagonal of the bounds (1 when empty).
    pub size: f64,
    /// Bounds.
    pub lo: V3,
    /// Bounds.
    pub hi: V3,
}

/// `meshFacts(mesh)`: weld (to 1e-7 of the size), triangle normals and areas, signed volume, whether every edge is used once each way.
/// A triangle index outside the positions is an `Err` (the JS throws a TypeError on it).
pub fn mesh_facts(positions: &[f64], indices: &[u32]) -> Result<Facts, &'static str> {
    let pts: Vec<V3> = positions.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in &pts {
        for k in 0..3 {
            lo[k] = js::min(lo[k], p[k]);
            hi[k] = js::max(hi[k], p[k]);
        }
    }
    let size = or1(len(sub(hi, lo)));
    let q = size * 1e-7;
    let mut map: HashMap<[u64; 3], usize> = HashMap::new();
    let mut ps: Vec<V3> = Vec::new();
    let mut remap: Vec<usize> = Vec::with_capacity(pts.len());
    let key1 = |x: f64| {
        let r = js::round(x) + 0.0;
        if r.is_nan() { u64::MAX } else { r.to_bits() }
    };
    for p in &pts {
        let key = [key1((p[0] - lo[0]) / q), key1((p[1] - lo[1]) / q), key1((p[2] - lo[2]) / q)];
        let id = *map.entry(key).or_insert_with(|| {
            ps.push(*p);
            ps.len() - 1
        });
        remap.push(id);
    }
    let mut tris = Vec::new();
    let mut edges: HashMap<(usize, usize), [u32; 2]> = HashMap::new();
    let mut volume = 0.0;
    let mid = mul(add(lo, hi), 0.5);
    for t in indices.chunks_exact(3) {
        let mut v = [0usize; 3];
        for (k, i) in t.iter().enumerate() {
            v[k] = *remap.get(usize::try_from(*i).map_err(|_| "index")?).ok_or("index")?;
        }
        if v[0] == v[1] || v[1] == v[2] || v[0] == v[2] {
            continue;
        }
        let (a, b, c) = (ps[v[0]], ps[v[1]], ps[v[2]]);
        let n = cross(sub(b, a), sub(c, a));
        let l = len(n);
        volume += dot(sub(a, mid), cross(sub(b, mid), sub(c, mid))) / 6.0;
        for k in 0..3 {
            let (x, y) = (v[k], v[(k + 1) % 3]);
            let e = edges.entry(if x < y { (x, y) } else { (y, x) }).or_insert([0, 0]);
            e[usize::from(x >= y)] += 1;
        }
        if l > 0.0 {
            tris.push(Tri { v, n: mul(n, 1.0 / l), area: l / 2.0, c: mul(add(add(a, b), c), 1.0 / 3.0) });
        }
    }
    let closed = tris.len() > 3 && edges.values().all(|e| e[0] == 1 && e[1] == 1);
    Ok(Facts { p: ps, tris, volume, closed, size, lo, hi })
}

/// The shape of a fitted face as `reverse.fit` hands it over (`patch.kind` and `patch.model`).
#[derive(Debug, Clone, PartialEq)]
pub enum PatchKind {
    /// A plane `{ n, o }`.
    Plane { n: V3, o: V3 },
    /// A cylinder `{ a, c, z0, z1, r, spanDeg }`.
    Cylinder { a: V3, c: V3, z0: f64, z1: f64, r: f64, span_deg: f64 },
    /// A sphere (only its radius is read).
    Sphere { r: f64 },
    /// Any other kind.
    Other,
}
/// A fitted face: its surface and its area.
#[derive(Debug, Clone, PartialEq)]
pub struct Patch {
    /// The surface.
    pub kind: PatchKind,
    /// Area of the face.
    pub area: f64,
}

struct Plane {
    n: V3,
    tris: Vec<usize>,
    area: f64,
}

/// `planesOf`: planes with their outward normals, from the triangles that lie on them.
fn planes_of(f: &Facts, patches: &[Patch], tol: f64) -> Vec<Plane> {
    let mut out = Vec::new();
    for p in patches {
        let PatchKind::Plane { n, o } = &p.kind else { continue };
        let n0 = norm(*n);
        let mut side: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
        for (ti, t) in f.tris.iter().enumerate() {
            let d = dot(t.n, n0);
            if d.abs() < 0.995 || t.v.iter().any(|k| dot(sub(f.p[*k], *o), n0).abs() > tol) {
                continue;
            }
            side[usize::from(d <= 0.0)].push(ti);
        }
        let area: Vec<f64> = side.iter().map(|l| l.iter().fold(0.0, |a, t| a + f.tris[*t].area)).collect();
        let s = usize::from(!(area[0] >= area[1]));
        if side[s].is_empty() {
            continue;
        }
        let mut nn = [0.0; 3];
        for t in &side[s] {
            nn = add(nn, mul(f.tris[*t].n, f.tris[*t].area));
        }
        out.push(Plane { n: norm(nn), tris: side[s].clone(), area: area[s] });
    }
    out
}

fn cmp_desc(a: f64, b: f64) -> std::cmp::Ordering {
    // `(a, b) => b - a`: a NaN difference is 0
    let d = b - a;
    if d < 0.0 {
        std::cmp::Ordering::Less
    } else if d > 0.0 {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}

/// `frameOf`: the three square directions of the part, snapped to the world axes when they sit on them.
fn frame_of(planes: &[Plane]) -> Result<[V3; 3], Plain> {
    if planes.is_empty() {
        return Err(plain("no_faces"));
    }
    let mut big: Vec<&Plane> = planes.iter().collect();
    big.sort_by(|a, b| cmp_desc(a.area, b.area));
    let e1 = big[0].n;
    let second = big.iter().find(|p| dot(p.n, e1).abs() < 0.02).ok_or_else(|| plain("not_square"))?;
    let seed = [e1, norm(sub(second.n, mul(e1, dot(second.n, e1))))];
    let mut sum = [[0.0; 3]; 2];
    for p in &big {
        for k in 0..2 {
            let d = dot(p.n, seed[k]);
            if d.abs() > 0.999 {
                sum[k] = add(sum[k], mul(p.n, js::sign(d) * p.area));
            }
        }
    }
    let a = norm(sum[0]);
    let b = norm(sub(sum[1], mul(a, dot(sum[1], a))));
    let axes = [a, b, cross(a, b)];
    let mut order = [0usize, 1, 2];
    order.sort_by(|i, j| cmp_desc(axes[*i][1].abs(), axes[*j][1].abs()));
    let up = order[0];
    let mut rest: Vec<usize> = (0..3).filter(|i| *i != up).collect();
    rest.sort_by(|i, j| cmp_desc(axes[*i][0].abs(), axes[*j][0].abs()));
    let mut u = mul(axes[up], js::sign(or1(axes[up][1])));
    let mut x = mul(axes[rest[0]], js::sign(or1(axes[rest[0]][0])));
    let lim = js::cos(0.15 * std::f64::consts::PI / 180.0);
    let snap = |v: V3| -> V3 {
        match v.iter().position(|c| c.abs() > lim) {
            None => v,
            Some(k) => {
                let mut o = [0.0; 3];
                o[k] = js::sign(v[k]);
                o
            }
        }
    };
    u = snap(u);
    x = snap(x);
    x = norm(sub(x, mul(u, dot(x, u))));
    Ok([x, u, cross(x, u)])
}

/// `axisOf(B, v)`: which of the three directions `v` runs along (1 degree), else -1.
fn axis_of(b: &[V3; 3], v: V3) -> Option<usize> {
    let lim = js::cos(std::f64::consts::PI / 180.0);
    b.iter().position(|e| dot(*e, v).abs() > lim)
}
fn in_frame(b: &[V3; 3], v: V3) -> V3 {
    [dot(v, b[0]), dot(v, b[1]), dot(v, b[2])]
}
fn others(k: usize) -> [usize; 2] {
    match k {
        0 => [1, 2],
        1 => [0, 2],
        _ => [0, 1],
    }
}
fn radial(q: V3, c: V3, k: usize) -> f64 {
    let [i, j] = others(k);
    js::hypot2(q[i] - c[i], q[j] - c[j])
}

/// A round surface of the part: the axis number, the centre line (frame coordinates), the span along it, how far round, boss or hole.
#[derive(Debug, Clone, PartialEq)]
pub struct Cyl {
    /// Axis number in the frame.
    pub k: usize,
    /// Centre (frame coordinates).
    pub c: V3,
    /// Radius.
    pub r: f64,
    /// Span along the axis.
    pub lo: f64,
    /// Span along the axis.
    pub hi: f64,
    /// Degrees round.
    pub deg: f64,
    /// Outer (boss) rather than a hole.
    pub convex: bool,
    /// Area.
    pub area: f64,
}

/// `cylindersOf(F, B, patches, tol)`.
pub fn cylinders_of(f: &Facts, b: &[V3; 3], patches: &[Patch], tol: f64) -> Result<Vec<Cyl>, Plain> {
    let mut out: Vec<Cyl> = Vec::new();
    for p in patches {
        let PatchKind::Cylinder { a, c: cc, z0, z1, r, span_deg } = &p.kind else { continue };
        let a = norm(*a);
        let k = axis_of(b, a).ok_or_else(|| plain("tilted"))?;
        let c = in_frame(b, *cc);
        let sign = js::sign(dot(b[k], a));
        let mut ends = [c[k] + sign * z0, c[k] + sign * z1];
        ends.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        let mut turn = 0.0;
        let r = *r;
        for t in &f.tris {
            let q = in_frame(b, t.c);
            let mut d = [q[0] - c[0], q[1] - c[1], q[2] - c[2]];
            d[k] = 0.0;
            let l = len(d);
            if q[k] < ends[0] - tol || q[k] > ends[1] + tol || (l - r).abs() > js::max(tol, 0.02 * r) + r * 0.02 {
                continue;
            }
            let n = in_frame(b, t.n);
            let m = dot(n, d) / or1_l(l);
            if n[k].abs() < 0.3 && m.abs() > 0.9 {
                turn += js::sign(m) * t.area;
            }
        }
        if turn == 0.0 || turn.is_nan() {
            return Err(plain("unread"));
        }
        let cyl = Cyl { k, c, r, lo: ends[0], hi: ends[1], deg: *span_deg, convex: turn > 0.0, area: p.area };
        let same = out.iter_mut().find(|x| {
            x.k == k
                && x.convex == cyl.convex
                && (x.r - r).abs() <= js::max(tol, 0.02 * r)
                && {
                    let [i, j] = others(k);
                    js::hypot2(x.c[i] - c[i], x.c[j] - c[j]) <= js::max(tol, 0.02 * r)
                }
                && x.lo <= cyl.hi + tol
                && cyl.lo <= x.hi + tol
        });
        match same {
            Some(s) => {
                let w = s.area + p.area;
                s.r = (s.r * s.area + r * p.area) / w;
                s.c = [(s.c[0] * s.area + c[0] * p.area) / w, (s.c[1] * s.area + c[1] * p.area) / w, (s.c[2] * s.area + c[2] * p.area) / w];
                s.area = w;
                s.deg = js::min(360.0, s.deg + cyl.deg);
                s.lo = js::min(s.lo, cyl.lo);
                s.hi = js::max(s.hi, cyl.hi);
            }
            None => out.push(cyl),
        }
    }
    Ok(out)
}
/// `l || 1`.
fn or1_l(l: f64) -> f64 {
    or1(l)
}

/// The base of the features.
#[derive(Debug, Clone, PartialEq)]
pub enum Base {
    /// A box (frame coordinates).
    Box { lo: V3, hi: V3 },
    /// A round bar.
    Cylinder { k: usize, c: V3, r: f64, lo: f64, hi: f64 },
}
/// A round boss on a face.
#[derive(Debug, Clone, PartialEq)]
pub struct Boss {
    /// Axis number.
    pub k: usize,
    /// Direction (+1 / -1).
    pub s: f64,
    /// Centre.
    pub c: V3,
    /// Radius.
    pub r: f64,
    /// Where it starts.
    pub from: f64,
    /// Its height.
    pub height: f64,
}
/// A round hole.
#[derive(Debug, Clone, PartialEq)]
pub struct Hole {
    /// Axis number.
    pub k: usize,
    /// Direction (+1 / -1).
    pub s: f64,
    /// Centre.
    pub c: V3,
    /// Radius.
    pub r: f64,
    /// Where it starts.
    pub from: f64,
    /// Its depth.
    pub depth: f64,
    /// Goes all the way through.
    pub through: bool,
}
/// A round along a box edge: the axis and the two sides it sits in, with its radius and area.
#[derive(Debug, Clone, PartialEq)]
pub struct Round {
    /// Axis number of the edge.
    pub k: usize,
    /// `(axis, side)` of the two faces it lies between.
    pub sides: [(usize, f64); 2],
    /// Radius.
    pub r: f64,
    /// Area.
    pub area: f64,
}
/// What [`read_features`] answers.
#[derive(Debug, Clone, PartialEq)]
pub struct Features {
    /// The frame (X, up, Z).
    pub b: [V3; 3],
    /// The base.
    pub base: Base,
    /// Bosses.
    pub bosses: Vec<Boss>,
    /// Holes.
    pub holes: Vec<Hole>,
    /// Rounds.
    pub rounds: Vec<Round>,
}

struct Flat {
    k: usize,
    s: f64,
    d: f64,
    pts: Vec<V3>,
    area: f64,
}

/// `readFeatures(F, patches, tol)`: the faces, read as a base shape with bosses, holes and rounds, all numbers in the frame `B`.
pub fn read_features(f: &Facts, patches: &[Patch], tol: f64) -> Result<Features, Plain> {
    let planes = planes_of(f, patches, tol);
    let b = frame_of(&planes)?;
    let cyls = cylinders_of(f, &b, patches, tol)?;
    let near = |a: f64, c: f64, t: f64| (a - c).abs() <= t;
    let mut flat: Vec<Flat> = Vec::new();
    for p in &planes {
        let k = axis_of(&b, p.n).ok_or_else(|| plain("tilted"))?;
        let (mut d, mut w) = (0.0, 0.0);
        for t in &p.tris {
            let t = &f.tris[*t];
            d += dot(t.c, b[k]) * t.area;
            w += t.area;
        }
        let pts = p.tris.iter().flat_map(|t| f.tris[*t].v.iter().map(|i| in_frame(&b, f.p[*i])).collect::<Vec<_>>()).collect();
        flat.push(Flat { k, s: js::sign(dot(p.n, b[k])), d: d / w, pts, area: p.area });
    }
    let full: Vec<&Cyl> = cyls.iter().filter(|c| c.deg >= 340.0).collect();
    let part: Vec<&Cyl> = cyls.iter().filter(|c| c.deg < 340.0).collect();
    let cap_of = |pl: &Flat| {
        full.iter().any(|c| {
            c.k == pl.k
                && (near(pl.d, c.lo, 3.0 * tol) || near(pl.d, c.hi, 3.0 * tol))
                && pl.pts.iter().all(|q| radial(*q, c.c, c.k) <= c.r + 2.0 * tol)
        })
    };
    let walls: Vec<&Flat> = flat.iter().filter(|p| !cap_of(p)).collect();
    // is there a flat disk of `c` at height z, and which way does it look (+1 / -1, else 0)?
    let disk = |c: &Cyl, z: f64| -> f64 {
        let (mut area, mut way) = (0.0, 0.0);
        for t in &f.tris {
            let n = dot(t.n, b[c.k]);
            if n.abs() < 0.99 || (dot(t.c, b[c.k]) - z).abs() > 3.0 * tol {
                continue;
            }
            if t.v.iter().any(|i| {
                let [a0, a1] = others(c.k);
                js::hypot2(dot(f.p[*i], b[a0]) - c.c[a0], dot(f.p[*i], b[a1]) - c.c[a1]) > c.r + 3.0 * tol
            }) {
                continue;
            }
            area += t.area;
            way += js::sign(n) * t.area;
        }
        if area >= 0.8 * std::f64::consts::PI * c.r * c.r { js::sign(way) } else { 0.0 }
    };
    // 'k+' / 'k-' to (k, s, d, area), in the order first seen
    let mut faces: Vec<(usize, bool, f64, f64)> = Vec::new();
    for pl in &walls {
        let plus = pl.s > 0.0;
        match faces.iter_mut().find(|x| x.0 == pl.k && x.1 == plus) {
            Some(was) => {
                if !near(was.2, pl.d, 3.0 * tol) {
                    return Err(plain("steps"));
                }
                let w = was.3 + pl.area;
                was.2 = (was.2 * was.3 + pl.d * pl.area) / w;
                was.3 = w;
            }
            None => faces.push((pl.k, plus, pl.d, 0.0 + pl.area)),
        }
    }
    let f2 = |k: usize, s: f64| faces.iter().find(|x| x.0 == k && x.1 == (s > 0.0)).map(|x| x.2);
    let mut bosses: Vec<Boss> = Vec::new();
    let mut holes: Vec<Hole> = Vec::new();
    let mut used: Vec<*const Cyl> = Vec::new();
    let base = if faces.len() == 6 {
        let mut lo = [0.0; 3];
        let mut hi = [0.0; 3];
        for k in 0..3 {
            lo[k] = f2(k, -1.0).unwrap_or(f64::NAN);
            hi[k] = f2(k, 1.0).unwrap_or(f64::NAN);
        }
        if (0..3).any(|k| !(hi[k] - lo[k] > 4.0 * tol)) {
            return Err(plain("unread"));
        }
        Base::Box { lo, hi }
    } else {
        // a round bar: one full outer cylinder whose two ends are flat, and nothing else flat round it
        let mut cand: Vec<&&Cyl> = full.iter().filter(|c| c.convex).collect();
        cand.sort_by(|a, b2| cmp_desc(a.r, b2.r));
        let bar = cand.first().map(|c| **c);
        let Some(bar) = bar else { return Err(plain("no_box")) };
        if !walls.is_empty() || disk(bar, bar.lo) != -1.0 || disk(bar, bar.hi) != 1.0 {
            return Err(plain("no_box"));
        }
        used.push(std::ptr::from_ref(bar));
        Base::Cylinder { k: bar.k, c: bar.c, r: bar.r, lo: bar.lo, hi: bar.hi }
    };
    for c in full.iter().filter(|x| x.convex && !used.contains(&std::ptr::from_ref::<Cyl>(*x))) {
        let Base::Box { lo, hi } = &base else { return Err(plain("unread")) };
        let s = if near(c.lo, hi[c.k], 3.0 * tol) {
            1.0
        } else if near(c.hi, lo[c.k], 3.0 * tol) {
            -1.0
        } else {
            0.0
        };
        let end = if s > 0.0 { c.hi } else { c.lo };
        if s == 0.0 || disk(c, end) != s {
            return Err(plain("boss"));
        }
        let from = if s > 0.0 { hi[c.k] } else { lo[c.k] };
        bosses.push(Boss { k: c.k, s, c: c.c, r: c.r, from, height: (end - from).abs() });
    }
    let openings = |k: usize, s: f64| -> Vec<f64> {
        let mut v: Vec<f64> = Vec::new();
        match &base {
            Base::Box { .. } => v.extend(f2(k, s)),
            Base::Cylinder { k: bk, lo, hi, .. } if *bk == k => v.push(if s > 0.0 { *hi } else { *lo }),
            Base::Cylinder { .. } => {}
        }
        v.extend(bosses.iter().filter(|b2| b2.k == k && b2.s == s).map(|b2| b2.from + s * b2.height));
        v
    };
    for c in full.iter().filter(|x| !x.convex) {
        let top = openings(c.k, 1.0).into_iter().find(|v| near(*v, c.hi, 3.0 * tol));
        let bot = openings(c.k, -1.0).into_iter().find(|v| near(*v, c.lo, 3.0 * tol));
        if let (Some(t), Some(bo)) = (top, bot) {
            holes.push(Hole { k: c.k, s: 1.0, c: c.c, r: c.r, from: t, depth: t - bo, through: true });
            continue;
        }
        let (s, from) = match (top, bot) {
            (Some(t), _) => (1.0, t),
            (None, Some(bo)) => (-1.0, bo),
            _ => (0.0, f64::NAN),
        };
        let floor = if s > 0.0 { c.lo } else { c.hi };
        if s == 0.0 || disk(c, floor) != s {
            return Err(plain("hole"));
        }
        holes.push(Hole { k: c.k, s, c: c.c, r: c.r, from, depth: (from - floor).abs(), through: false });
    }
    // rounds: an outer quarter cylinder along an edge of the box, its axis one radius in from both faces
    let mut rounds: Vec<Round> = Vec::new();
    for c in &part {
        let Base::Box { lo, hi } = &base else { return Err(plain("round")) };
        if !c.convex || c.deg < 55.0 || c.deg > 125.0 {
            return Err(plain("round"));
        }
        let mut sides: Vec<(usize, f64)> = Vec::new();
        for i in others(c.k) {
            let s = [-1.0, 1.0]
                .into_iter()
                .find(|x| (c.c[i] - ((if *x > 0.0 { hi[i] } else { lo[i] }) - x * c.r)).abs() <= js::max(3.0 * tol, 0.05 * c.r));
            let Some(s) = s else { return Err(plain("round")) };
            sides.push((i, s));
        }
        let sides = [sides[0], sides[1]];
        if !rounds.iter().any(|r| r.k == c.k && r.sides == sides) {
            rounds.push(Round { k: c.k, sides, r: c.r, area: c.area });
        }
    }
    if !rounds.is_empty() {
        let rs: Vec<f64> = rounds.iter().map(|r| r.r).collect();
        let mean = rounds.iter().fold(0.0, |a, r| a + r.r * r.area) / rounds.iter().fold(0.0, |a, r| a + r.area);
        if js::max_of(rs.iter().copied()) - js::min_of(rs.iter().copied()) > js::max(2.0 * tol, 0.05 * mean) {
            return Err(plain("radii"));
        }
        for r in &mut rounds {
            r.r = mean;
        }
    }
    // whatever else was fitted must be the small ball corners of those rounds; a face left unexplained keeps the body whole
    let total = f.tris.iter().fold(0.0, |a, t| a + t.area);
    for p in patches {
        let corner = match (&p.kind, rounds.first()) {
            (PatchKind::Plane { .. } | PatchKind::Cylinder { .. }, _) => continue,
            (PatchKind::Sphere { r }, Some(r0)) => p.area < 0.02 * total && (r - r0.r).abs() <= js::max(3.0 * tol, 0.1 * r0.r),
            (_, Some(_)) => p.area < 0.02 * total && p.area < 0.003 * total,
            (_, None) => false,
        };
        if !corner {
            return Err(plain("free_face"));
        }
    }
    Ok(Features { b, base, bosses, holes, rounds })
}

/// `planeRef(n, p)`: the sketch plane of a feature, the part's top plane or a fixed one.
pub fn plane_ref(n: V3, p: V3) -> Value {
    if (n[1] - 1.0).abs() < 1e-12 && dot(p, n).abs() < 1e-4 {
        return json!({"kind": "base", "name": "top"});
    }
    let d = tidy(dot(p, n), 4);
    let o: Vec<Value> = mul(n, d).iter().map(|v| crate::jv::num(tidy(*v, 6))).collect();
    let nn: Vec<Value> = n.iter().map(|v| crate::jv::num(tidy(*v, 9))).collect();
    json!({"kind": "fixed", "o": o, "n": nn})
}

/// One fitted face as `faceText` reads it (`res.fit.list[i]`).
#[derive(Debug, Clone, PartialEq)]
pub struct FitFace {
    /// The face's name.
    pub name: String,
    /// `plane`, `cylinder`, ...
    pub kind: String,
    /// The radius of a round face.
    pub radius: Option<f64>,
    /// The largest distance from the mesh.
    pub max: f64,
}

/// `faceText(res, t, num)`: one sentence per fitted face. `t(key, vars)` writes a catalog word, `num(v, d)` a number.
pub fn face_text(list: &[FitFace], t: &dyn Fn(&str, &[(&str, String)]) -> String, num: &dyn Fn(f64, usize) -> String) -> Vec<String> {
    list.iter()
        .map(|f| {
            let kind = t(&format!("meshsolid.one.{}", f.kind), &[]);
            let r = f.radius.map_or(String::new(), |r| num(r, 3));
            let key = if f.radius.is_none() { "meshsolid.face" } else { "meshsolid.face_round" };
            t(key, &[("name", f.name.clone()), ("kind", kind), ("r", r), ("max", num(f.max, 4))])
        })
        .collect()
}

/// The default of `faceText`'s `num`: `String(Number(v.toFixed(d)))`.
pub fn default_num(v: f64, d: usize) -> String {
    js::fmt_fixed(v, d)
}
