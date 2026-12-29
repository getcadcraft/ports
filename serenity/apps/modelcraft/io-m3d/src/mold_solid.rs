//! mold-solid.js (0.14 MW.457) — Mold from a solid: the two halves of a mold round a closed solid, with keys, a pour
//! hole and vents, or an open pouring frame for silicone, through `cc_manifold` (the module `M` the JS is handed).
//! Ported from `modelcraft-v0.16.0/app/mold-solid.js`.
//!
//! Lengths are in the model's own unit (metres in ModelCraft); triangles are `[[p, p, p] …]`, counter-clockwise seen
//! from outside; all maths in 64-bit, only the booleans use 32-bit floats near a frame centred on the solid.
//!
//!   [`MOLD_DEFAULTS`]/[`MoldOpts`]           every option and its default (metres)
//!   [`SHRINK_MATERIALS`]                      `{id, percent, source: 'not-checked'}` starting points; a typed value wins
//!   [`pull_frame`]                            `pullFrame(dir, c)` → `{u, v, w, c}`: w = dir (unit), u × v = w
//!   [`undercuts`]                             `undercuts(tris, dir, s)` → the area (model unit²) of faces that point
//!                                             against the half that must release them, split at the plane dir·p = s
//!   [`section_area`]                          `sectionArea(tris, dir, s)` → area of the cut of the closed solid
//!   [`best_plane`]                            `bestPlane(tris, dir, {samples})` → s: the largest cross-section
//!   [`make_mold`]                             `makeMold(M, tris, o)` → lower/upper halves, stats, notes or a refusal
//!   [`pouring_frame`]                         `pouringFrame(M, tris, o)` → the open pouring frame, stats or a refusal
//!   [`keep_solid`]                            `keepSolid(model, tris, name, {sharpDeg})` → the new definition | None
//!
//! Refusal codes: make_mold `open` (not a closed solid) · `empty` · `bad` · `split` (a half is empty); pouring_frame
//! `bad` · `open` · `empty`.

#![allow(clippy::arithmetic_side_effects)]

use std::collections::{HashMap, HashSet};

use cc_m3d::edges::{merge_coplanar, soften_edges};
use cc_m3d::js;
use cc_m3d::model::Model;
use cc_m3d::solids::solid_info;
use cc_m3d::wrap::{SOLID_MAX_FACES, SOLID_MAX_TRIS};
use cc_manifold::{Manifold, Mesh};
use serde_json::Value;

type P3 = [f64; 3];
type Tri = [P3; 3];

/// The option defaults (`MOLD_DEFAULTS`): metres, a cone key, a top vent and a side pour hole.
#[derive(Clone, Debug, PartialEq)]
pub struct MoldOpts {
    pub dir: P3,
    pub wall: f64,
    pub shrink: f64,
    /// `'cone' | 'round' | 'none'`
    pub key: String,
    pub key_r: f64,
    pub key_h: f64,
    pub gap: f64,
    pub pour_d: f64,
    pub vent_d: f64,
    pub vent: Vent,
    /// `'u+' | 'u-' | 'v+' | 'v-' | 'top'` (u, v: the frame's horizontal axes)
    pub pour: String,
    /// `'open' | 'place'`
    pub layout: String,
    pub floor: f64,
    pub clearance: f64,
    pub segments: i32,
    /// The parting plane `s`; `None` = `bestPlane`.
    pub s: Option<f64>,
}

/// `vent`: `'top'`, `'local'`, `'none'`, or the model coordinates of the vent points.
#[derive(Clone, Debug, PartialEq)]
pub enum Vent {
    Top,
    Local,
    None,
    Points(Vec<P3>),
}

impl Default for MoldOpts {
    fn default() -> Self {
        Self {
            dir: [0.0, 0.0, 1.0],
            wall: 0.006,
            shrink: 0.0,
            key: "cone".into(),
            key_r: 0.003,
            key_h: 0.0045,
            gap: 0.0003,
            pour_d: 0.008,
            vent_d: 0.003,
            vent: Vent::Top,
            pour: "u+".into(),
            layout: "open".into(),
            floor: 0.005,
            clearance: 0.005,
            segments: 32,
            s: None,
        }
    }
}

/// `SHRINK_MATERIALS`: shrink percent per material — starting points only, none checked against a public table. A typed
/// percent always wins.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShrinkMaterial {
    pub id: &'static str,
    pub percent: f64,
    pub source: &'static str,
}

const NOT_CHECKED: &str = "not-checked";
pub const SHRINK_MATERIALS: [ShrinkMaterial; 8] = [
    ShrinkMaterial { id: "none", percent: 0.0, source: NOT_CHECKED },
    ShrinkMaterial { id: "silicone", percent: 0.2, source: NOT_CHECKED },
    ShrinkMaterial { id: "resin-pu", percent: 0.3, source: NOT_CHECKED },
    ShrinkMaterial { id: "resin-epoxy", percent: 0.2, source: NOT_CHECKED },
    ShrinkMaterial { id: "plaster", percent: 0.1, source: NOT_CHECKED },
    ShrinkMaterial { id: "wax", percent: 1.0, source: NOT_CHECKED },
    ShrinkMaterial { id: "pla-print", percent: 0.3, source: NOT_CHECKED },
    ShrinkMaterial { id: "abs-print", percent: 0.8, source: NOT_CHECKED },
];

/// The pull frame `{u, v, w, c}`: w = dir (unit), u × v = w, c the frame's origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub u: P3,
    pub v: P3,
    pub w: P3,
    pub c: P3,
}

/// One triangle piece of [`undercuts`]: `side` 1 above the plane, −1 below; `red` when it points against its half.
#[derive(Clone, Debug, PartialEq)]
pub struct UnderPiece {
    pub tri: Tri,
    pub red: bool,
    pub side: i32,
}

/// `undercuts`' result: the caught area split over the two halves, and every clipped piece.
#[derive(Clone, Debug, PartialEq)]
pub struct Undercuts {
    pub area: f64,
    pub upper: f64,
    pub lower: f64,
    pub pieces: Vec<UnderPiece>,
}

/// `bestPlane`'s options: the even-spread sample count and the cap on corner heights tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaneOpts {
    pub samples: usize,
    pub vertex_cap: usize,
}

impl Default for PlaneOpts {
    fn default() -> Self {
        Self { samples: 41, vertex_cap: 300 }
    }
}

/// The figures of a mold: block and cavity volumes, both halves' volumes, the keys, the plane and the block size.
#[derive(Clone, Debug, PartialEq)]
pub struct MoldStats {
    pub block: f64,
    pub cavity: f64,
    pub lower_volume: f64,
    pub upper_volume: f64,
    pub keys: usize,
    pub keys_wanted: usize,
    pub plane: f64,
    pub size: P3,
    pub shrink: f64,
    pub holes: f64,
    pub channels_in_block: f64,
}

/// `makeMold`'s result: the model-frame halves (`lower`, `upper`), the frame-space ones, stats, notes and the frame,
/// or the refusal code.
#[derive(Clone, Debug, PartialEq)]
#[allow(clippy::large_enum_variant)]
pub enum MoldResult {
    Ok {
        lower: Vec<Tri>,
        upper: Vec<Tri>,
        lower_frame: Vec<Tri>,
        upper_frame: Vec<Tri>,
        stats: MoldStats,
        notes: Vec<&'static str>,
        frame: Frame,
    },
    Err {
        code: &'static str,
    },
}

/// The figures of a pouring frame: the inner and outer extents, the silicone volume, the solid's volume, the inner
/// volume and the frame's own volume.
#[derive(Clone, Debug, PartialEq)]
pub struct PouringStats {
    pub inner: P3,
    pub outer: P3,
    pub volume: f64,
    pub solid: f64,
    pub inner_volume: f64,
    pub frame_volume: f64,
}

/// `pouringFrame`'s result: the frame triangles or the refusal code.
#[derive(Clone, Debug, PartialEq)]
pub enum PouringResult {
    Ok { tris: Vec<Tri>, stats: PouringStats },
    Err { code: &'static str },
}

// ---------------------------------------------------------------- small helpers

const TURN: f64 = 5.7;
const EPS_N: f64 = 1e-4;

fn grid(x: f64) -> f64 {
    js::round(x * 1e6) / 1e6
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn unit(a: P3) -> P3 {
    let l = js::hypot3(a[0], a[1], a[2]);
    if l != 0.0 && !l.is_nan() { [a[0] / l, a[1] / l, a[2] / l] } else { [0.0, 0.0, 1.0] }
}

/// `pullFrame(dir, c)`: a frame with w = dir (unit), u horizontal-ish and u × v = w.
pub fn pull_frame(dir: P3, c: P3) -> Frame {
    let w = unit(dir);
    let a = if w[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let u = unit(cross(a, w)); // horizontal-ish, perpendicular to w
    let v = cross(w, u); // u × v = w
    Frame { u, v, w, c }
}

fn to_f(f: &Frame, p: P3) -> P3 {
    let d = sub(p, f.c);
    [dot(d, f.u), dot(d, f.v), dot(d, f.w)]
}

fn from_f(f: &Frame, q: P3) -> P3 {
    [
        f.c[0] + q[0] * f.u[0] + q[1] * f.v[0] + q[2] * f.w[0],
        f.c[1] + q[0] * f.u[1] + q[1] * f.v[1] + q[2] * f.w[1],
        f.c[2] + q[0] * f.u[2] + q[1] * f.v[2] + q[2] * f.w[2],
    ]
}

struct Bounds {
    lo: P3,
    hi: P3,
}

fn bounds(tris: &[Tri]) -> Bounds {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for tri in tris {
        for p in tri {
            for k in 0..3 {
                if p[k] < lo[k] {
                    lo[k] = p[k];
                }
                if p[k] > hi[k] {
                    hi[k] = p[k];
                }
            }
        }
    }
    Bounds { lo, hi }
}

fn mid(a: P3, b: P3) -> P3 {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0]
}

// ---------------------------------------------------------------- undercuts

/// `clipAt(tri, w, s)`: the triangle clipped at dir·p = s into its pieces above (1) and below (−1).
fn clip_at(tri: Tri, w: P3, s: f64) -> Vec<(Tri, i32)> {
    // a corner within 0.1 nm is on the plane
    let d: [f64; 3] = [
        {
            let x = dot(tri[0], w) - s;
            if x.abs() < 1e-10 { 0.0 } else { x }
        },
        {
            let x = dot(tri[1], w) - s;
            if x.abs() < 1e-10 { 0.0 } else { x }
        },
        {
            let x = dot(tri[2], w) - s;
            if x.abs() < 1e-10 { 0.0 } else { x }
        },
    ];
    if d.iter().all(|&x| x >= 0.0) {
        return vec![(tri, 1)];
    }
    if d.iter().all(|&x| x <= 0.0) {
        return vec![(tri, -1)];
    }
    let mut out = Vec::new();
    let mut up: Vec<P3> = Vec::new();
    let mut dn: Vec<P3> = Vec::new();
    for i in 0..3 {
        let a = tri[i];
        let b = tri[(i + 1) % 3];
        let da = d[i];
        let db = d[(i + 1) % 3];
        if da >= 0.0 {
            up.push(a);
        } else {
            dn.push(a);
        }
        if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
            let t = da / (da - db);
            let q = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
            up.push(q);
            dn.push(q);
        }
    }
    for (poly, side) in [(up, 1), (dn, -1)] {
        for i in 1..poly.len().saturating_sub(1) {
            out.push(([poly[0], poly[i], poly[i + 1]], side));
        }
    }
    out
}

/// `undercuts(tris, dir, s)`: the area (model unit²) of faces that point against the half that must release them,
/// split at the plane dir·p = s.
pub fn undercuts(tris_in: &[Tri], dir: P3, s: f64) -> Undercuts {
    let w = unit(dir);
    let mut upper = 0.0;
    let mut lower = 0.0;
    let mut pieces = Vec::new();
    for tri in tris_in {
        for (pc, side) in clip_at(*tri, w, s) {
            let c = cross(sub(pc[1], pc[0]), sub(pc[2], pc[0]));
            let a2 = js::hypot3(c[0], c[1], c[2]);
            if a2 < 1e-24 {
                continue;
            }
            let nw = dot(c, w) / a2; // the face's normal along the pull
            // the half above leaves along +w: a face turned against it (nw < 0) is caught; below leaves along -w
            let red = if side > 0 { nw < -EPS_N } else { nw > EPS_N };
            if red {
                if side > 0 {
                    upper += a2 / 2.0;
                } else {
                    lower += a2 / 2.0;
                }
            }
            pieces.push(UnderPiece { tri: pc, red, side });
        }
    }
    Undercuts { area: upper + lower, upper, lower, pieces }
}

/// `sectionArea(tris, dir, s)`: the area of the cut of the closed solid by the plane dir·p = s.
pub fn section_area(tris_in: &[Tri], dir: P3, s: f64) -> f64 {
    let f = pull_frame(dir, [0.0, 0.0, 0.0]);
    let mut a = 0.0;
    for tri in tris_in {
        let d = [dot(tri[0], f.w) - s, dot(tri[1], f.w) - s, dot(tri[2], f.w) - s];
        let up = [d[0] >= 0.0, d[1] >= 0.0, d[2] >= 0.0];
        let n = up.iter().filter(|&&x| x).count();
        if n == 0 || n == 3 {
            continue;
        }
        let mut pts: Vec<(bool, f64, f64)> = Vec::new(); // the entry and the exit point, in walking order
        for i in 0..3 {
            let j = (i + 1) % 3;
            if up[i] != up[j] {
                let t = d[i] / (d[i] - d[j]);
                let p = tri[i];
                let q = tri[j];
                let x = p[0] + (q[0] - p[0]) * t;
                let y = p[1] + (q[1] - p[1]) * t;
                let z = p[2] + (q[2] - p[2]) * t;
                pts.push((up[j], dot([x, y, z], f.u), dot([x, y, z], f.v)));
            }
        }
        if pts.len() != 2 {
            continue;
        }
        // from the point where the outline goes up to the one where it goes down
        let (e, x) = if pts[0].0 { (pts[0], pts[1]) } else { (pts[1], pts[0]) };
        a += (e.1 * x.2 - x.1 * e.2) / 2.0;
    }
    a.abs()
}

/// `bestPlane(tris, dir, {samples, vertexCap})`: the largest cross-section along dir (nearest the middle when equal).
pub fn best_plane(tris_in: &[Tri], dir: P3, opts: PlaneOpts) -> f64 {
    let w = unit(dir);
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    // rounded height → the exact height of one corner, so a cut goes through the ring, not 1e-8 beside it
    let mut heights: HashMap<i64, f64> = HashMap::new();
    for tri in tris_in {
        for p in tri {
            let x = dot(*p, w);
            if x < lo {
                lo = x;
            }
            if x > hi {
                hi = x;
            }
            heights.insert(js::round(x * 1e7) as i64, x);
        }
    }
    if !(hi > lo) {
        return lo;
    }
    let mid_ = (lo + hi) / 2.0;
    let size = hi - lo;
    // the cut through a ring of corners is the widest of a faceted round shape: try the corner heights as well as an even spread
    let mut cands: Vec<f64> = Vec::new();
    for i in 0..opts.samples {
        cands.push(lo + size * (i as f64 + 0.5) / opts.samples as f64);
    }
    let mut inner: Vec<f64> = heights.values().copied().filter(|h| *h > lo + size * 1e-6 && *h < hi - size * 1e-6).collect();
    inner.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let stride = if opts.vertex_cap == 0 { usize::MAX } else { inner.len().div_ceil(opts.vertex_cap).max(1) };
    for (i, h) in inner.iter().enumerate() {
        if i % stride == 0 {
            cands.push(*h);
        }
    }
    let mut best: Option<(f64, f64)> = None;
    for s in cands {
        let a = section_area(tris_in, w, s);
        let take = match best {
            None => true,
            Some((bs, ba)) => a > ba * (1.0 + 1e-6) || (a >= ba * (1.0 - 1e-6) && (s - mid_).abs() < (bs - mid_).abs()),
        };
        if take {
            best = Some((s, a));
        }
    }
    match best {
        Some((s, _)) => s,
        None => lo,
    }
}

// ---------------------------------------------------------------- manifold helpers (a frame centred on the solid)

fn to_manifold(tris: &[Tri]) -> Option<Manifold> {
    let mut key: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let mut verts: Vec<f64> = Vec::new();
    let mut idx: Vec<u32> = Vec::new();
    for tri in tris {
        let mut ids = [0u32; 3];
        for (k, p) in tri.iter().enumerate() {
            let q = (js::round(p[0] * 1e7) as i64, js::round(p[1] * 1e7) as i64, js::round(p[2] * 1e7) as i64);
            let i = match key.get(&q) {
                Some(&i) => i,
                None => {
                    let i = u32::try_from(verts.len() / 3).unwrap_or(u32::MAX);
                    key.insert(q, i);
                    verts.extend_from_slice(p);
                    i
                }
            };
            ids[k] = i;
        }
        let (a, b, c) = (ids[0], ids[1], ids[2]);
        if a != b && b != c && a != c {
            idx.extend_from_slice(&[a, b, c]);
        }
    }
    let vp: Vec<f32> = verts.iter().map(|&x| x as f32).collect();
    let mut mesh = Mesh::new(3, vp, idx);
    mesh.merge();
    let man = Manifold::from_mesh(&mesh).ok()?; // manifold refuses a mesh that is not closed
    if man.status() != cc_manifold::Status::NoError || man.is_empty() {
        return None;
    }
    Some(man)
}

fn tris_of(m: &Manifold) -> Vec<Tri> {
    if m.is_empty() {
        return Vec::new();
    }
    let g = m.get_mesh();
    let np = usize::try_from(g.num_prop).unwrap_or(3);
    let vp = |i: u32, k: usize| -> f64 {
        let i = usize::try_from(i).unwrap_or(usize::MAX);
        let at = i.checked_mul(np).and_then(|x| x.checked_add(k)).unwrap_or(usize::MAX);
        f64::from(g.vert_properties.get(at).copied().unwrap_or(f32::NAN))
    };
    let pt = |i: u32| -> P3 { [vp(i, 0), vp(i, 1), vp(i, 2)] };
    let mut out = Vec::new();
    let tv = &g.tri_verts;
    let mut i = 0usize;
    while i + 2 < tv.len() {
        out.push([pt(tv[i]), pt(tv[i + 1]), pt(tv[i + 2])]);
        i += 3;
    }
    out
}

fn vol6(tris: &[Tri]) -> f64 {
    let Some(first) = tris.first() else { return 0.0 };
    let o = first[0];
    let mut v = 0.0;
    for t in tris {
        let a = sub(t[0], o);
        let b = sub(t[1], o);
        let c = sub(t[2], o);
        v += dot(a, cross(b, c));
    }
    v / 6.0
}

fn boxm(lo: P3, hi: P3) -> Manifold {
    Manifold::cube([hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]], false).translate(lo)
}

fn cyl_z(r0: f64, r1: f64, z0: f64, z1: f64, seg: i32) -> Manifold {
    Manifold::cylinder(z1 - z0, r0, r1, seg, false).translate([0.0, 0.0, z0])
}

fn volume_of(m: &Manifold) -> f64 {
    if m.is_empty() { 0.0 } else { m.volume() }
}

/// The distances t (along d from o) where a line crosses the closed triangles, largest first.
fn crossings(tris: &[Tri], o: P3, d: P3) -> Vec<f64> {
    let mut out = Vec::new();
    for t in tris {
        let [a, b, c] = *t;
        let e1 = sub(b, a);
        let e2 = sub(c, a);
        let h = cross(d, e2);
        let det = dot(e1, h);
        if det.abs() < 1e-18 {
            continue;
        }
        let s = sub(o, a);
        let u = dot(s, h) / det;
        if u < 0.0 || u > 1.0 {
            continue;
        }
        let q = cross(s, e1);
        let v = dot(d, q) / det;
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        out.push(dot(e2, q) / det);
    }
    out.sort_by(|x, y| y.partial_cmp(x).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// The highest point of the solid: the middle of the top when it is flat (the vertices within 1 nm of the highest).
fn highest(tris: &[Tri]) -> P3 {
    let mut z = f64::NEG_INFINITY;
    for t in tris {
        for p in t {
            if p[2] > z {
                z = p[2];
            }
        }
    }
    let mut n = 0usize;
    let mut x = 0.0;
    let mut y = 0.0;
    for t in tris {
        for p in t {
            if p[2] >= z - 1e-9 {
                n += 1;
                x += p[0];
                y += p[1];
            }
        }
    }
    if n == 0 {
        return [f64::NAN, f64::NAN, z];
    }
    [x / n as f64, y / n as f64, z]
}

/// Local high points (by the frame's z) of the vertices of a welded triangle soup, highest first, apart by `sep`.
fn high_points(tris: &[Tri], sep: f64, max: usize) -> Vec<P3> {
    let key = |p: P3| -> (i64, i64, i64) { (js::round(p[0] * 1e7) as i64, js::round(p[1] * 1e7) as i64, js::round(p[2] * 1e7) as i64) };
    let mut pts: Vec<P3> = Vec::new();
    let mut idx: HashMap<(i64, i64, i64), usize> = HashMap::new();
    let mut nb: Vec<HashSet<(i64, i64, i64)>> = Vec::new();
    for t in tris {
        for i in 0..3 {
            let k = key(t[i]);
            let id = match idx.get(&k) {
                Some(&id) => {
                    pts[id] = t[i];
                    id
                }
                None => {
                    let id = pts.len();
                    pts.push(t[i]);
                    nb.push(HashSet::new());
                    idx.insert(k, id);
                    id
                }
            };
            nb[id].insert(key(t[(i + 1) % 3]));
            nb[id].insert(key(t[(i + 2) % 3]));
        }
    }
    let mut highs: Vec<P3> = Vec::new();
    for (id, p) in pts.iter().enumerate() {
        let mut ge = true;
        let mut gt = false;
        for nk in &nb[id] {
            let Some(&nid) = idx.get(nk) else { continue };
            let z = pts[nid][2];
            if z > p[2] + 1e-9 {
                ge = false;
                break;
            }
            if z < p[2] - 1e-9 {
                gt = true;
            }
        }
        if ge && gt {
            highs.push(*p);
        }
    }
    highs.sort_by(|a, b| b[2].partial_cmp(&a[2]).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<P3> = Vec::new();
    for p in highs {
        if out.len() < max && out.iter().all(|q| js::hypot3(p[0] - q[0], p[1] - q[1], p[2] - q[2]) >= sep) {
            out.push(p);
        }
    }
    out
}

fn dims(a: P3, b: P3) -> P3 {
    [b[0] - a[0], b[1] - a[1], b[2] - a[2]]
}

// ---------------------------------------------------------------- the mold

/// `makeMold(M, tris, o)`: the two halves of a mold round a closed solid, with keys, a pour hole and vents (or the
/// refusal code). `lower`/`upper` are in the model's coordinates; `lower_frame`/`upper_frame` in the pull frame.
pub fn make_mold(tris_in: &[Tri], opts: &MoldOpts) -> MoldResult {
    let src: Vec<Tri> = tris_in.to_vec();
    if src.is_empty()
        || !(opts.wall > 0.0)
        || !(opts.gap >= 0.0)
        || !(opts.shrink > -50.0 && opts.shrink < 50.0)
        || !(opts.pour_d > 0.0)
        || !(opts.vent_d > 0.0)
    {
        return MoldResult::Err { code: "bad" };
    }
    let w = unit(opts.dir);
    let b0 = bounds(&src);
    let c0 = mid(b0.lo, b0.hi);
    let f = pull_frame(w, c0);
    let q: Vec<Tri> = src.iter().map(|t| t.map(|p| to_f(&f, p))).collect();
    let bq = bounds(&q);
    let cs = mid(bq.lo, bq.hi);
    let fac = 1.0 + opts.shrink / 100.0;
    let scaled: Vec<Tri> =
        q.iter().map(|t| t.map(|p| [cs[0] + (p[0] - cs[0]) * fac, cs[1] + (p[1] - cs[1]) * fac, cs[2] + (p[2] - cs[2]) * fac])).collect();
    let bs = bounds(&scaled);
    let s0 = match opts.s {
        Some(s) => s,
        None => best_plane(&src, w, PlaneOpts::default()),
    };
    let zq = s0 - dot(f.c, w); // the plane in the frame (z = dir·p − dir·c)
    let zp = cs[2] + (zq - cs[2]) * fac;
    let seg = opts.segments;

    let solid = match to_manifold(&scaled) {
        Some(m) => m,
        None => return MoldResult::Err { code: "open" },
    };
    let lo = [bs.lo[0] - opts.wall, bs.lo[1] - opts.wall, bs.lo[2] - opts.wall];
    let hi = [bs.hi[0] + opts.wall, bs.hi[1] + opts.wall, bs.hi[2] + opts.wall];
    if !(zp > bs.lo[2] + 1e-9 && zp < bs.hi[2] - 1e-9) {
        return MoldResult::Err { code: "split" };
    }
    let block = boxm(lo, hi);
    let mut notes: Vec<&'static str> = Vec::new();
    // ---- pour hole and funnel
    let cy = [(bs.lo[0] + bs.hi[0]) / 2.0, (bs.lo[1] + bs.hi[1]) / 2.0];
    let r = opts.pour_d / 2.0;
    let pd: P3 = match opts.pour.as_str() {
        "u+" => [1.0, 0.0, 0.0],
        "u-" => [-1.0, 0.0, 0.0],
        "v+" => [0.0, 1.0, 0.0],
        "v-" => [0.0, -1.0, 0.0],
        "top" => [0.0, 0.0, 1.0],
        _ => [1.0, 0.0, 0.0],
    };
    let is_top = opts.pour == "top";
    let origin = [cy[0], cy[1], zp];
    let mut start;
    let mut end;
    if is_top {
        let top = highest(&scaled);
        start = top[2] - r;
        end = hi[2];
    } else {
        let hits = crossings(&scaled, origin, pd);
        start = if !hits.is_empty() { hits[0] - r * 0.5 } else { 0.0 };
        if hits.is_empty() {
            notes.push("no-hole-start");
        }
        end = if pd[0].abs() != 0.0 {
            if pd[0] > 0.0 { hi[0] - origin[0] } else { origin[0] - lo[0] }
        } else if pd[1] > 0.0 {
            hi[1] - origin[1]
        } else {
            origin[1] - lo[1]
        };
    }
    let fl = js::min(opts.wall * 0.75, opts.pour_d * 1.5);
    let mouth = opts.pour_d;
    let hole_along = |z0: f64, z1: f64| -> Manifold {
        let parts = [cyl_z(r, r, z0, z1, seg), cyl_z(r, mouth, z1 - fl, z1 + 1e-4, seg)];
        Manifold::union(&parts)
    };
    let mut holes: Vec<Manifold> = Vec::new();
    let pour_m = if is_top {
        let top = highest(&scaled);
        hole_along(start, end).rotate(0.0, 0.0, TURN).translate([top[0], top[1], 0.0])
    } else {
        let m0 = hole_along(start, end);
        let rot = match opts.pour.as_str() {
            "u+" => [0.0, 90.0, 0.0],
            "u-" => [0.0, -90.0, 0.0],
            "v+" => [-90.0, 0.0, 0.0],
            "v-" => [90.0, 0.0, 0.0],
            _ => [90.0, 0.0, 0.0],
        };
        m0.rotate(rot[0], rot[1], rot[2]).translate(origin)
    };
    holes.push(pour_m);
    // ---- vents: thin channels straight up from the points
    let vent_pts: Vec<P3> = match &opts.vent {
        Vent::Points(pts) => pts
            .iter()
            .map(|p| {
                let q = to_f(&f, *p);
                [cs[0] + (q[0] - cs[0]) * fac, cs[1] + (q[1] - cs[1]) * fac, cs[2] + (q[2] - cs[2]) * fac]
            })
            .collect(),
        Vent::Top => vec![highest(&scaled)],
        Vent::Local => {
            let hp = high_points(&scaled, opts.vent_d * 3.0, 4);
            if hp.is_empty() { vec![highest(&scaled)] } else { hp }
        }
        Vent::None => Vec::new(),
    };
    let vr = opts.vent_d / 2.0;
    for p in &vent_pts {
        let z0 = js::min(p[2] - vr, hi[2] - 1e-4);
        holes.push(cyl_z(vr, vr, z0, hi[2] + 1e-4, 16).rotate(0.0, 0.0, TURN).translate([p[0], p[1], 0.0]));
    }
    // a vent that lands on the pour hole's own funnel is still just a channel: nothing to check
    let hole_all = Manifold::union(&holes);
    // ---- cavity, holes, then the cut
    let mold = block.subtract(&solid).subtract(&hole_all);
    let (above, below) = mold.split_by_plane([0.0, 0.0, 1.0], zp);
    if above.is_empty() || below.is_empty() {
        return MoldResult::Err { code: "split" };
    }
    // ---- keys on the lower half, sockets in the upper, at the corners of the parting face, clear of the cavity
    let mut lower_m = below.clone();
    let mut upper_m = above.clone();
    let mut keys = 0usize;
    let mut wanted = 0usize;
    if opts.key != "none" && opts.key_r > 0.0 {
        let inset = opts.key_r + opts.gap + js::min(0.0005, opts.wall * 0.1);
        let kh = opts.key_h;
        let gap = opts.gap;
        let kr = opts.key_r;
        let cone = |rad: f64, h: f64, z0: f64| -> Manifold {
            if opts.key == "round" { cyl_z(rad, rad, z0, z0 + h, 24) } else { cyl_z(rad, rad * 0.5 + (rad - kr) * 0.5, z0, z0 + h, 24) }
        };
        let key_shape =
            |x: f64, y: f64| -> Manifold { Manifold::union(&[cyl_z(kr, kr, zp - kr, zp, 24), cone(kr, kh, zp)]).translate([x, y, 0.0]) };
        let sock_shape = |x: f64, y: f64| -> Manifold {
            Manifold::union(&[cyl_z(kr + gap, kr + gap, zp - kr, zp, 24), cone(kr + gap, kh + gap, zp)]).translate([x, y, 0.0])
        };
        let mut key_list: Vec<Manifold> = Vec::new();
        let mut sock_list: Vec<Manifold> = Vec::new();
        for sx in [-1.0, 1.0] {
            for sy in [-1.0, 1.0] {
                wanted += 1;
                let x = if sx < 0.0 { lo[0] + inset } else { hi[0] - inset };
                let y = if sy < 0.0 { lo[1] + inset } else { hi[1] - inset };
                let sock = sock_shape(x, y);
                // clear of the cavity and the channels, and standing in material of both halves
                let bump = Manifold::intersection(&[sock.clone(), solid.clone()]);
                let hit = volume_of(&bump);
                let ch = Manifold::intersection(&[sock.clone(), hole_all.clone()]);
                let chv = volume_of(&ch);
                let mat = Manifold::intersection(&[sock.clone(), mold.clone()]);
                let mv = volume_of(&mat);
                let full = volume_of(&sock);
                if hit > 1e-12
                    || chv > 1e-12
                    || mv < full * 0.999 - 1e-12
                    || x - opts.key_r - gap < lo[0]
                    || x + opts.key_r + gap > hi[0]
                    || y - opts.key_r - gap < lo[1]
                    || y + opts.key_r + gap > hi[1]
                {
                    continue;
                }
                // the socket must leave a wall above it
                if zp + kh + gap > hi[2] - 1e-6 {
                    continue;
                }
                key_list.push(key_shape(x, y));
                sock_list.push(sock);
                keys += 1;
            }
        }
        if keys > 0 {
            let mut union_in: Vec<Manifold> = vec![below.clone()];
            union_in.extend(key_list.iter().cloned());
            lower_m = Manifold::union(&union_in);
            upper_m = above.subtract(&Manifold::union(&sock_list));
            if keys < wanted {
                notes.push("keys-fewer");
            }
        } else {
            notes.push("keys-none");
        }
    }
    let mut lower_t = tris_of(&lower_m);
    let mut upper_t = tris_of(&upper_m);
    let lower_vol = volume_of(&lower_m);
    let upper_vol = volume_of(&upper_m);
    // lay open: the upper half turned over about a line along v through the block's middle, beside the lower one
    if opts.layout == "open" {
        let bx = (lo[0] + hi[0]) / 2.0;
        let shift = hi[0] - lo[0] + js::max(opts.wall, 0.005);
        upper_t = upper_t.iter().map(|t| t.map(|p| [2.0 * bx - p[0] + shift, p[1], 2.0 * zp - p[2]])).collect();
    }
    // out to the model's frame on the 1 µm grid, then made a valid closed mesh again on that grid (rounding can fold a
    // sliver the booleans made)
    let c = [grid(f.c[0]), grid(f.c[1]), grid(f.c[2])];
    let back = |tris: &[Tri]| -> Vec<Tri> {
        let world: Vec<Tri> = tris
            .iter()
            .map(|t| {
                t.map(|p| {
                    let w = from_f(&f, p);
                    [grid(w[0]), grid(w[1]), grid(w[2])]
                })
            })
            .collect();
        let local: Vec<Tri> = world.iter().map(|t| t.map(|p| [p[0] - c[0], p[1] - c[1], p[2] - c[2]])).collect();
        let Some(man) = to_manifold(&local) else { return world };
        let out: Vec<Tri> = tris_of(&man).iter().map(|t| t.map(|p| [grid(p[0] + c[0]), grid(p[1] + c[1]), grid(p[2] + c[2])])).collect();
        if out.is_empty() { world } else { out }
    };
    let lower = back(&lower_t);
    let upper = back(&upper_t);
    let stats = MoldStats {
        block: (hi[0] - lo[0]) * (hi[1] - lo[1]) * (hi[2] - lo[2]),
        cavity: vol6(&scaled).abs(),
        lower_volume: lower_vol,
        upper_volume: upper_vol,
        keys,
        keys_wanted: if opts.key == "none" { 0 } else { wanted },
        plane: s0,
        size: dims(lo, hi),
        shrink: opts.shrink,
        holes: volume_of(&hole_all),
        channels_in_block: volume_of(&Manifold::intersection(&[block.clone(), hole_all.clone()])),
    };
    MoldResult::Ok { lower, upper, lower_frame: lower_t, upper_frame: upper_t, stats, notes, frame: f }
}

// ---------------------------------------------------------------- the pouring frame

/// `pouringFrame(M, tris, o)`: the open pouring frame for silicone around a closed solid, or the refusal code.
pub fn pouring_frame(tris_in: &[Tri], opts: &MoldOpts) -> PouringResult {
    let src: Vec<Tri> = tris_in.to_vec();
    if src.is_empty() || !(opts.wall > 0.0) || !(opts.floor > 0.0) || !(opts.clearance >= 0.0) {
        return PouringResult::Err { code: "bad" };
    }
    let w = unit(opts.dir);
    let b0 = bounds(&src);
    let c0 = mid(b0.lo, b0.hi);
    let f = pull_frame(w, c0);
    let q: Vec<Tri> = src.iter().map(|t| t.map(|p| to_f(&f, p))).collect();
    let b = bounds(&q);
    let solid_vol = vol6(&q).abs();
    if !(solid_vol > 0.0) {
        return PouringResult::Err { code: "open" };
    }
    let il = [b.lo[0] - opts.clearance, b.lo[1] - opts.clearance, b.lo[2]];
    let ih = [b.hi[0] + opts.clearance, b.hi[1] + opts.clearance, b.hi[2] + opts.clearance];
    let ol = [il[0] - opts.wall, il[1] - opts.wall, il[2] - opts.floor];
    let oh = [ih[0] + opts.wall, ih[1] + opts.wall, ih[2]];
    // the cut goes a little above the top so no face lies in the open top
    let tall = [ih[0], ih[1], ih[2] + 1e-3];
    let outer = boxm(ol, oh);
    let inner = boxm(il, tall);
    let m = outer.subtract(&inner);
    if m.is_empty() {
        return PouringResult::Err { code: "empty" };
    }
    let inner_d = dims(il, ih);
    let v_in = inner_d[0] * inner_d[1] * inner_d[2];
    let tris: Vec<Tri> = tris_of(&m)
        .iter()
        .map(|t| {
            t.map(|p| {
                let w = from_f(&f, p);
                [grid(w[0]), grid(w[1]), grid(w[2])]
            })
        })
        .collect();
    let stats = PouringStats {
        inner: inner_d,
        outer: dims(ol, oh),
        volume: v_in - solid_vol,
        solid: solid_vol,
        inner_volume: v_in,
        frame_volume: volume_of(&m),
    };
    PouringResult::Ok { tris, stats }
}

// ---------------------------------------------------------------- keepSolid

fn polys_of(tris: &[Tri]) -> Vec<Value> {
    let g = |x: f64| grid(x);
    tris.iter()
        .map(|t| {
            Value::Array(t.iter().map(|p| Value::Array(vec![Value::from(g(p[0])), Value::from(g(p[1])), Value::from(g(p[2]))])).collect())
        })
        .collect()
}

/// `solidFromTris(model, tris, name, {sharpDeg})` of print-solid.js: a new group of faces when it closes and holds the
/// same volume (the coplanar merge and the volume check), else `None`.
fn solid_from_tris(model: &mut Model, tris: &[Tri], name: &str, sharp_deg: f64) -> Option<String> {
    if tris.is_empty() || tris.len() > SOLID_MAX_TRIS {
        return None;
    }
    let polys = polys_of(tris);
    let id = cc_m3d::mesh::mesh_def(model, &polys, Some(name), "group", &[]);
    let soft: Vec<f64> = model.def(&id).map(|d| d.edges.iter().filter(|(_, e)| e.soft).map(|(k, _)| k).collect()).unwrap_or_default();
    let ok = {
        let d = model.def_mut(&id)?;
        merge_coplanar(d, &soft);
        if d.faces.len() > SOLID_MAX_FACES {
            false
        } else {
            let info = solid_info(d);
            let mut want = 0.0;
            for t in tris {
                want += dot(t[0], cross(t[1], t[2])) / 6.0;
            }
            info.closed && info.volume.is_some_and(|v| (v - want).abs() <= want.abs() * 1e-4 + 1e-15)
        }
    };
    if !ok {
        model.defs.delete(&id);
        return None;
    }
    let eids: Vec<f64> = model.def(&id).map(|d| d.edges.keys().collect()).unwrap_or_default();
    if let Some(d) = model.def_mut(&id) {
        soften_edges(d, &eids, sharp_deg);
    }
    Some(id)
}

/// `keepSolid(model, tris, name, {sharpDeg})`: the result as a closed solid in the model, or `None` (nothing left
/// behind). The usual way merges flat faces; where that folds a sliver the booleans made on a curved part, every
/// triangle stays its own face: still a closed solid, only more faces.
pub fn keep_solid(model: &mut Model, tris: &[Tri], name: &str, sharp_deg: f64) -> Option<String> {
    if let Some(id) = solid_from_tris(model, tris, name, sharp_deg) {
        return Some(id);
    }
    let polys = polys_of(tris);
    let id = cc_m3d::mesh::mesh_def(model, &polys, Some(name), "group", &[]);
    let info = model.def(&id).map(solid_info);
    let mut want = 0.0;
    for t in tris {
        want += dot(t[0], cross(t[1], t[2])) / 6.0;
    }
    let good = match info {
        Some(info) => info.closed && info.volume.is_some_and(|v| (v - want.abs()).abs() <= want.abs() * 1e-4 + 1e-15),
        None => false,
    };
    if !good {
        model.defs.delete(&id);
        return None;
    }
    let eids: Vec<f64> = model.def(&id).map(|d| d.edges.keys().collect()).unwrap_or_default();
    if let Some(d) = model.def_mut(&id) {
        soften_edges(d, &eids, sharp_deg);
    }
    Some(id)
}

// ---------------------------------------------------------------- a stamp and its die (0.16 MW.1172): the pure half
//
// The sampling step, the grid a step gives, the faces a press cannot reach, the height field, the ball rolled over it and the closed block under it;
// `stamp_and_die` (the end of this file) builds the two blocks with the manifold kernel.

/// `STAMP_DEFAULTS`: the options of a stamp and its die (metres).
#[derive(Clone, Debug, PartialEq)]
pub struct StampDefaults {
    pub dir: P3,
    pub sheet: f64,
    pub wall: f64,
    pub base: f64,
    pub step: f64,
    pub key: &'static str,
    pub key_r: f64,
    pub key_h: f64,
    pub gap: f64,
    pub grip: &'static str,
    pub layout: &'static str,
    pub max_tris: f64,
}
pub const STAMP_DEFAULTS: StampDefaults = StampDefaults {
    dir: [0.0, 0.0, 1.0],
    sheet: 0.001,
    wall: 0.01,
    base: 0.005,
    step: 0.0,
    key: "cone",
    key_r: 0.003,
    key_h: 0.0045,
    gap: 0.0003,
    grip: "none",
    layout: "open",
    max_tris: 600000.0,
};

/// `stampStep(tris)`: the sampling step when none is typed: 0.4 mm, or the longest side of the solid / 300 if that is larger.
pub fn stamp_step(tris: &[Tri]) -> f64 {
    let b = bounds(tris);
    js::max(0.0004, js::max(js::max(b.hi[0] - b.lo[0], b.hi[1] - b.lo[1]), b.hi[2] - b.lo[2]) / 300.0)
}

/// What a step gives: cells along x and y and the triangles of the two blocks (a face, four walls and a back each).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridCount {
    pub nx: f64,
    pub ny: f64,
    pub triangles: f64,
}
/// `gridCount(w, d, step)`
pub fn grid_count(w: f64, d: f64, step: f64) -> GridCount {
    let nx = js::max(1.0, (w / step - 1e-9).ceil());
    let ny = js::max(1.0, (d / step - 1e-9).ceil());
    GridCount { nx, ny, triangles: 2.0 * (2.0 * nx * ny + 6.0 * (nx + ny)) }
}

/// `stampGrid`'s result: the grid, and `fit`: None when the count is within `maxTris`, else the smallest step (in steps of 0.01 mm) that is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StampGrid {
    pub nx: f64,
    pub ny: f64,
    pub triangles: f64,
    pub fit: Option<f64>,
}
/// `stampGrid(tris, dir, wall, step, maxTris)`: the grid a step gives, without building anything.
pub fn stamp_grid(tris: &[Tri], dir: P3, wall: f64, step: f64, max_tris: f64) -> StampGrid {
    let b0 = bounds(tris);
    let f = pull_frame(dir, [0, 1, 2].map(|k| (b0.lo[k] + b0.hi[k]) / 2.0));
    let q: Vec<Tri> = tris.iter().map(|t| t.map(|p| to_f(&f, p))).collect();
    let b = bounds(&q);
    let w = b.hi[0] - b.lo[0] + 2.0 * wall;
    let d = b.hi[1] - b.lo[1] + 2.0 * wall;
    let g = grid_count(w, d, step);
    let mut fit = None;
    if g.triangles > max_tris {
        let mut s = ((4.0 * w * d / max_tris).sqrt() * 1e5).ceil() / 1e5;
        let mut guard = 0u32;
        while grid_count(w, d, s).triangles > max_tris && guard < 10_000_000 {
            s = js::round((s + 1e-5) * 1e5) / 1e5;
            guard += 1;
        }
        fit = Some(s);
    }
    StampGrid { nx: g.nx, ny: g.ny, triangles: g.triangles, fit }
}

/// `cellsOf(q, B, size)`: triangles in a frame sorted into square cells of the plane across the press, for heights and rays.
struct Cells<'a> {
    nx: usize,
    ny: usize,
    lo: P3,
    size: f64,
    cells: Vec<Vec<&'a Tri>>,
}
fn cell_index(v: f64, lo: f64, size: f64, n: usize) -> usize {
    let k = js::min((n as f64) - 1.0, js::max(0.0, ((v - lo) / size).floor()));
    if k.is_nan() { 0 } else { k as usize }
}
fn cells_of<'a>(q: &'a [Tri], b: &Bounds, size: f64) -> Cells<'a> {
    let nx = js::max(1.0, ((b.hi[0] - b.lo[0]) / size).ceil());
    let ny = js::max(1.0, ((b.hi[1] - b.lo[1]) / size).ceil());
    let (nx, ny) = (if nx.is_nan() { 1 } else { nx as usize }, if ny.is_nan() { 1 } else { ny as usize });
    let mut c = Cells { nx, ny, lo: b.lo, size, cells: vec![Vec::new(); nx.saturating_mul(ny)] };
    for t in q {
        let (i0, j0) = (
            cell_index(js::min(js::min(t[0][0], t[1][0]), t[2][0]), b.lo[0], size, nx),
            cell_index(js::min(js::min(t[0][1], t[1][1]), t[2][1]), b.lo[1], size, ny),
        );
        let (i1, j1) = (
            cell_index(js::max(js::max(t[0][0], t[1][0]), t[2][0]), b.lo[0], size, nx),
            cell_index(js::max(js::max(t[0][1], t[1][1]), t[2][1]), b.lo[1], size, ny),
        );
        for j in j0..=j1 {
            for i in i0..=i1 {
                c.cells[j * nx + i].push(t);
            }
        }
    }
    c
}
impl<'a> Cells<'a> {
    fn at(&self, x: f64, y: f64) -> &[&'a Tri] {
        let (i, j) = (cell_index(x, self.lo[0], self.size, self.nx), cell_index(y, self.lo[1], self.size, self.ny));
        self.cells.get(j * self.nx + i).map_or(&[], Vec::as_slice)
    }
}

/// One piece of `stampUndercuts`: a triangle (model coordinates) and whether the press cannot reach it.
#[derive(Clone, Debug, PartialEq)]
pub struct StampPiece {
    pub tri: Tri,
    pub red: bool,
}
/// `stampUndercuts`' result.
#[derive(Clone, Debug, PartialEq)]
pub struct StampUndercuts {
    pub area: f64,
    pub total: f64,
    pub share: f64,
    pub pieces: Vec<StampPiece>,
}

/// `stampUndercuts(tris, dir)`: the faces a press from +dir cannot reach: those turned away from it, and those with more of the solid above them. The
/// flat faces at the lowest level are the base: they stand on the die and are not counted.
pub fn stamp_undercuts(tris: &[Tri], dir: P3) -> StampUndercuts {
    let b0 = bounds(tris);
    let f = pull_frame(dir, [0, 1, 2].map(|k| (b0.lo[k] + b0.hi[k]) / 2.0));
    let q: Vec<Tri> = tris.iter().map(|t| t.map(|p| to_f(&f, p))).collect();
    let b = bounds(&q);
    let l0 = js::max(js::max(b.hi[0] - b.lo[0], b.hi[1] - b.lo[1]), b.hi[2] - b.lo[2]);
    let long = if l0 != 0.0 && !l0.is_nan() { l0 } else { 1.0 };
    let near = cells_of(&q, &b, long / 60.0);
    let covered = |x: f64, y: f64, z: f64| -> bool {
        near.at(x, y).iter().any(|t| {
            let [a, b, c] = **t;
            let det = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
            if det.abs() < 1e-18 {
                return false;
            }
            let l1 = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / det;
            let l2 = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / det;
            let l3 = 1.0 - l1 - l2;
            l1 >= -1e-9 && l2 >= -1e-9 && l3 >= -1e-9 && l1 * a[2] + l2 * b[2] + l3 * c[2] > z + long * 1e-6
        })
    };
    // long triangles are halved until a side is at most 1/30 of the solid, so a partly shaded face is shown in part
    let mut pieces: Vec<StampPiece> = Vec::new();
    let max_edge = long / 30.0;
    let mut budget = 8000i64 - q.len() as i64;
    let (mut area, mut total) = (0.0, 0.0);
    let mut stack: Vec<Tri> = q.iter().rev().copied().collect();
    while let Some(t) = stack.pop() {
        let l = [0usize, 1, 2].map(|i| {
            let d = sub(t[(i + 1) % 3], t[i]);
            js::hypot3(d[0], d[1], d[2])
        });
        let top = js::max(js::max(l[0], l[1]), l[2]);
        let i = l.iter().position(|v| *v == top);
        if let Some(i) = i
            && l[i] > max_edge
            && budget > 0
        {
            budget -= 1;
            let (a, b, c) = (t[i], t[(i + 1) % 3], t[(i + 2) % 3]);
            let m = mid(a, b);
            stack.push([m, b, c]);
            stack.push([a, m, c]);
            continue;
        }
        let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let a2 = js::hypot3(n[0], n[1], n[2]);
        if a2 < 1e-24 {
            continue;
        }
        let nw = n[2] / a2;
        let base = nw < -0.999 && t.iter().all(|p| p[2] <= b.lo[2] + long * 1e-6);
        let mut red = false;
        if !base {
            red = nw < -EPS_N;
            if !red {
                // stand just off the face, outside the solid, and look back at the press
                let e = long * 2e-6;
                red = covered(
                    (t[0][0] + t[1][0] + t[2][0]) / 3.0 + n[0] / a2 * e,
                    (t[0][1] + t[1][1] + t[2][1]) / 3.0 + n[1] / a2 * e,
                    (t[0][2] + t[1][2] + t[2][2]) / 3.0 + n[2] / a2 * e,
                );
            }
            total += a2 / 2.0;
            if red {
                area += a2 / 2.0;
            }
        }
        pieces.push(StampPiece { tri: t.map(|p| from_f(&f, p)), red });
    }
    StampUndercuts { area, total, share: if total > 0.0 { area / total } else { 0.0 }, pieces }
}

/// `heightField(q, nx, ny, x0, y0, dx, dy, rim)`: heights at the grid nodes: the highest point of the solid above each node, `rim` where it is missed.
pub fn height_field(q: &[Tri], nx: usize, ny: usize, x0: f64, y0: f64, dx: f64, dy: f64, rim: f64) -> Vec<f64> {
    let w = nx + 1;
    let mut h = vec![f64::NEG_INFINITY; w * (ny + 1)];
    let eps = 1e-9;
    for [a, b, c] in q {
        let det = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
        if det.abs() < 1e-18 {
            continue; // standing on edge: its top edge belongs to a neighbor
        }
        let lo_i = js::max(0.0, ((js::min(js::min(a[0], b[0]), c[0]) - x0) / dx - 1e-6).ceil());
        let hi_i = js::min(nx as f64, ((js::max(js::max(a[0], b[0]), c[0]) - x0) / dx + 1e-6).floor());
        let lo_j = js::max(0.0, ((js::min(js::min(a[1], b[1]), c[1]) - y0) / dy - 1e-6).ceil());
        let hi_j = js::min(ny as f64, ((js::max(js::max(a[1], b[1]), c[1]) - y0) / dy + 1e-6).floor());
        if lo_i.is_nan() || hi_i.is_nan() || lo_j.is_nan() || hi_j.is_nan() {
            continue;
        }
        let (i0, i1, j0, j1) =
            (lo_i as usize, if hi_i < 0.0 { 0 } else { hi_i as usize }, lo_j as usize, if hi_j < 0.0 { 0 } else { hi_j as usize });
        if hi_i < lo_i || hi_j < lo_j {
            continue;
        }
        for j in j0..=j1 {
            for i in i0..=i1 {
                let (x, y) = (x0 + i as f64 * dx, y0 + j as f64 * dy);
                let l1 = ((b[1] - c[1]) * (x - c[0]) + (c[0] - b[0]) * (y - c[1])) / det;
                let l2 = ((c[1] - a[1]) * (x - c[0]) + (a[0] - c[0]) * (y - c[1])) / det;
                let l3 = 1.0 - l1 - l2;
                if l1 < -eps || l2 < -eps || l3 < -eps {
                    continue;
                }
                let z = l1 * a[2] + l2 * b[2] + l3 * c[2];
                if z > h[j * w + i] {
                    h[j * w + i] = z;
                }
            }
        }
    }
    for v in h.iter_mut() {
        if *v == f64::NEG_INFINITY || *v < rim {
            *v = rim;
        }
    }
    h
}

/// `rollBall(h, nx, ny, dx, dy, g)`: the field moved off by `g` square to itself (a ball of radius g rolled over it): at each node the highest
/// h + √(g² − r²).
pub fn roll_ball(h: &[f64], nx: usize, ny: usize, dx: f64, dy: f64, g: f64) -> Vec<f64> {
    if !(g > 0.0) {
        return h.to_vec();
    }
    let w = nx + 1;
    let ri = (g / dx + 1e-9).floor();
    let rj = (g / dy + 1e-9).floor();
    let (ri, rj) = (if ri.is_finite() && ri >= 0.0 { ri as i64 } else { 0 }, if rj.is_finite() && rj >= 0.0 { rj as i64 } else { 0 });
    let mut off: Vec<(i64, i64, f64)> = Vec::new();
    for j in -rj..=rj {
        for i in -ri..=ri {
            let r2 = (i as f64 * dx).powi(2) + (j as f64 * dy).powi(2);
            if r2 <= g * g * (1.0 + 1e-9) {
                off.push((i, j, js::max(0.0, g * g - r2).sqrt()));
            }
        }
    }
    js::sort_by(&mut off, |a, b| b.2 - a.2);
    let mut top = f64::NEG_INFINITY;
    for v in h {
        if *v > top {
            top = *v;
        }
    }
    let mut s = vec![0.0; h.len()];
    for j in 0..=ny {
        for i in 0..=nx {
            let mut best = f64::NEG_INFINITY;
            for &(di, dj, lift) in &off {
                if top + lift <= best {
                    break; // nothing further out can be higher
                }
                let (a, b) = (i as i64 + di, j as i64 + dj);
                if a < 0 || b < 0 || a > nx as i64 || b > ny as i64 {
                    continue;
                }
                let v = h[b as usize * w + a as usize] + lift;
                if v > best {
                    best = v;
                }
            }
            s[j * w + i] = best;
        }
    }
    s
}

/// `fieldBlock(f, nx, ny, x0, y0, dx, dy, back, diag, over)`: a closed block between a height field and a flat back below it: two triangles a cell
/// (split along `diag`), four walls and a fan for the back. `over`: the block lies above the field instead (the back at the top), in the same cells.
pub fn field_block(f: &[f64], nx: usize, ny: usize, x0: f64, y0: f64, dx: f64, dy: f64, back: f64, diag: &[bool], over: bool) -> Vec<Tri> {
    let w = nx + 1;
    let mut out: Vec<Tri> = Vec::new();
    let p = |i: usize, j: usize| -> P3 { [x0 + i as f64 * dx, y0 + j as f64 * dy, f[j * w + i]] };
    let bk = |i: usize, j: usize| -> P3 { [x0 + i as f64 * dx, y0 + j as f64 * dy, back] };
    let mut add = |a: P3, b: P3, c: P3| out.push(if over { [a, c, b] } else { [a, b, c] });
    for j in 0..ny {
        for i in 0..nx {
            let (a, b, c, d) = (p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1));
            if diag.get(j * nx + i).copied().unwrap_or(false) {
                add(a, b, c);
                add(a, c, d);
            } else {
                add(a, b, d);
                add(b, c, d);
            }
        }
    }
    let mid = [x0 + nx as f64 * dx / 2.0, y0 + ny as f64 * dy / 2.0, back];
    let mut rim: Vec<(usize, usize)> = Vec::new(); // the outline, counter-clockwise seen from +z
    for i in 0..nx {
        rim.push((i, 0));
    }
    for j in 0..ny {
        rim.push((nx, j));
    }
    for i in (1..=nx).rev() {
        rim.push((i, ny));
    }
    for j in (1..=ny).rev() {
        rim.push((0, j));
    }
    for k in 0..rim.len() {
        let (pi, qi) = (rim[k], rim[(k + 1) % rim.len()]);
        add(bk(pi.0, pi.1), bk(qi.0, qi.1), p(qi.0, qi.1));
        add(bk(pi.0, pi.1), p(qi.0, qi.1), p(pi.0, pi.1));
        add(mid, bk(qi.0, qi.1), bk(pi.0, pi.1));
    }
    out
}

/// The options of [`stamp_and_die`]: `STAMP_DEFAULTS` with what the caller typed over it.
#[derive(Clone, Debug, PartialEq)]
pub struct StampOpts {
    pub dir: P3,
    pub sheet: f64,
    pub wall: f64,
    pub base: f64,
    pub step: f64,
    pub key: String,
    pub key_r: f64,
    pub key_h: f64,
    pub gap: f64,
    pub grip: String,
    pub layout: String,
    pub max_tris: f64,
}
impl Default for StampOpts {
    fn default() -> Self {
        let d = STAMP_DEFAULTS;
        StampOpts {
            dir: d.dir,
            sheet: d.sheet,
            wall: d.wall,
            base: d.base,
            step: d.step,
            key: d.key.into(),
            key_r: d.key_r,
            key_h: d.key_h,
            gap: d.gap,
            grip: d.grip.into(),
            layout: d.layout.into(),
            max_tris: d.max_tris,
        }
    }
}

/// `stampAndDie`'s numbers (`stats`).
#[derive(Clone, Debug, PartialEq)]
pub struct StampStats {
    pub step: f64,
    pub nx: usize,
    pub ny: usize,
    pub triangles: usize,
    pub undercut_share: f64,
    pub gap: f64,
    pub keys: usize,
    pub keys_wanted: usize,
    pub die_back: f64,
    pub stamp_back: f64,
    pub size: [f64; 2],
}
/// The height fields (`field`).
#[derive(Clone, Debug, PartialEq)]
pub struct StampField {
    pub h: Vec<f64>,
    pub s: Vec<f64>,
    pub nx: usize,
    pub ny: usize,
    pub x0: f64,
    pub y0: f64,
    pub dx: f64,
    pub dy: f64,
}
/// A stamp and its die.
#[derive(Clone, Debug, PartialEq)]
pub struct StampMade {
    pub die: Vec<Tri>,
    pub stamp: Vec<Tri>,
    pub die_frame: Vec<Tri>,
    pub stamp_frame: Vec<Tri>,
    pub notes: Vec<&'static str>,
    pub frame: Frame,
    pub stats: StampStats,
    pub field: StampField,
}
/// `stampAndDie`'s result: the two blocks, or `{ok: false, code, step?, triangles?}` (`bad`, `detail`, `open`, `pegs`, `failed`).
#[derive(Clone, Debug, PartialEq)]
pub enum StampResult {
    Ok(Box<StampMade>),
    Err { code: &'static str, step: Option<f64>, triangles: Option<f64> },
}
fn stamp_err(code: &'static str) -> StampResult {
    StampResult::Err { code, step: None, triangles: None }
}

/// The 1 µm weld of the mold's last step: through the kernel once more, back to the model's frame.
fn tidy_tris(m: &Manifold) -> Vec<Tri> {
    tris_of(&m.simplify(1.5e-6))
}

/// `stampAndDie(M, tris, o)`: a stamp and its die: two blocks that press a sheet `sheet` thick into the top of the solid, seen from +dir.
/// Pegs on the die's rim and sockets in the stamp at the corners where both faces are the flat rim; `grip: 'bar'` adds a bar across the stamp's back.
pub fn stamp_and_die(tris_in: &[Tri], o: &StampOpts) -> StampResult {
    let src: &[Tri] = tris_in;
    if src.is_empty()
        || !(o.sheet >= 0.0)
        || !(o.wall > 0.0)
        || !(o.base > 0.0)
        || !(o.step >= 0.0)
        || !(o.gap >= 0.0)
        || (o.key != "none" && !(o.key_r > 0.0 && o.key_h > 0.0))
    {
        return stamp_err("bad");
    }
    let w = unit(o.dir);
    let b0 = bounds(src);
    let c0 = mid(b0.lo, b0.hi);
    let f = pull_frame(w, c0);
    let q: Vec<Tri> = src.iter().map(|t| t.map(|p| to_f(&f, p))).collect();
    let b = bounds(&q);
    let step = if o.step != 0.0 { o.step } else { stamp_step(src) };
    let count = stamp_grid(src, w, o.wall, step, o.max_tris);
    if let Some(fit) = count.fit {
        return StampResult::Err { code: "detail", step: Some(fit), triangles: Some(count.triangles) };
    }
    if to_manifold(&q).is_none() {
        return stamp_err("open");
    }
    let (nx, ny) = (count.nx as usize, count.ny as usize);
    let wd = nx + 1;
    let (x0, y0, x1, y1) = (b.lo[0] - o.wall, b.lo[1] - o.wall, b.hi[0] + o.wall, b.hi[1] + o.wall);
    let (dx, dy) = ((x1 - x0) / nx as f64, (y1 - y0) / ny as f64);
    let rim = b.lo[2];
    let die_back = rim - o.base;
    let h = height_field(&q, nx, ny, x0, y0, dx, dy, rim);
    let s = roll_ball(&h, nx, ny, dx, dy, o.sheet);
    let mut s_top = f64::NEG_INFINITY;
    for v in &s {
        if *v > s_top {
            s_top = *v;
        }
    }
    let stamp_back = s_top + o.base;
    let at = |a: &[f64], i: usize, j: usize| a.get(j * wd + i).copied().unwrap_or(f64::NAN);
    // each cell split along the diagonal that climbs less, the same in both blocks, so the faces never cross
    let mut diag = vec![false; nx * ny];
    for j in 0..ny {
        for i in 0..nx {
            if let Some(d) = diag.get_mut(j * nx + i) {
                *d = (at(&h, i, j) - at(&h, i + 1, j + 1)).abs() <= (at(&h, i + 1, j) - at(&h, i, j + 1)).abs();
            }
        }
    }
    let mut die = field_block(&h, nx, ny, x0, y0, dx, dy, die_back, &diag, false);
    let mut stamp = field_block(&s, nx, ny, x0, y0, dx, dy, stamp_back, &diag, true);
    let mut notes: Vec<&'static str> = Vec::new();
    let (mut keys, mut wanted) = (0usize, 0usize);
    let (mut die_m, mut stamp_m): (Option<Manifold>, Option<Manifold>) = (None, None);
    // ---- pegs on the die's rim, sockets in the stamp, at the corners where both faces are the flat rim
    if o.key != "none" {
        let (kr, gap, kh, z1) = (o.key_r, o.gap, o.key_h, rim + o.sheet);
        let reach = kr + gap;
        let inset = reach + js::min(0.0005, o.wall * 0.1);
        let flat = |x: f64, y: f64| -> bool {
            if x - reach < x0 || x + reach > x1 || y - reach < y0 || y + reach > y1 || z1 + kh + gap > stamp_back - 1e-4 {
                return false;
            }
            let far = reach + (dx).hypot(dy);
            let j0 = js::max(0.0, ((y - far - y0) / dy).floor()) as usize;
            let j1 = js::min(ny as f64, ((y + far - y0) / dy).ceil());
            let i0 = js::max(0.0, ((x - far - x0) / dx).floor()) as usize;
            let i1 = js::min(nx as f64, ((x + far - x0) / dx).ceil());
            let mut j = j0;
            while (j as f64) <= j1 {
                let mut i = i0;
                while (i as f64) <= i1 {
                    if (x0 + i as f64 * dx - x).hypot(y0 + j as f64 * dy - y) <= far
                        && (at(&h, i, j) > rim + 1e-9 || at(&s, i, j) > z1 + 1e-9)
                    {
                        return false;
                    }
                    i += 1;
                }
                j += 1;
            }
            true
        };
        let taper = |r: f64, hh: f64| {
            if o.key == "round" { cyl_z(r, r, z1, z1 + hh, 24) } else { cyl_z(r, r * 0.5 + (r - kr) * 0.5, z1, z1 + hh, 24) }
        };
        let root = js::min(kr, o.base * 0.8); // a peg's root stays inside the die's base
        let peg = |r: f64, hh: f64, x: f64, y: f64| {
            Manifold::union(&[cyl_z(r, r, rim - root, z1 + 1e-6, 24), taper(r, hh)]).translate([x, y, 0.0])
        };
        let (mut pegs, mut socks) = (Vec::new(), Vec::new());
        for sx in [-1.0, 1.0] {
            for sy in [-1.0, 1.0] {
                wanted += 1;
                let x = if sx < 0.0 { x0 + inset } else { x1 - inset };
                let y = if sy < 0.0 { y0 + inset } else { y1 - inset };
                if !flat(x, y) {
                    continue;
                }
                // evaluated here, as the JS wrapper's pegs are when the die is unioned: a peg still deferred is folded into the union differently
                let (pg, sk) = (peg(kr, kh, x, y), peg(reach, kh + gap, x, y));
                let _ = (pg.num_tri(), sk.num_tri());
                pegs.push(pg);
                socks.push(sk);
                keys += 1;
            }
        }
        if keys < 2 {
            return stamp_err("pegs");
        }
        if keys < wanted {
            notes.push("keys-fewer");
        }
        let Some(dm) = to_manifold(&die) else { return stamp_err("failed") };
        let Some(sm) = to_manifold(&stamp) else { return stamp_err("failed") };
        let mut all = vec![dm];
        all.extend(pegs);
        die_m = Some(Manifold::union(&all));
        stamp_m = Some(sm.subtract(&Manifold::union(&socks)));
    }
    // ---- a bar across the stamp's back, out past two sides, flush with the back so it still lies flat on the bed
    let mut bar = 0.0;
    if o.grip == "bar" {
        bar = 0.012;
        let t = js::min(o.base, 0.008);
        let half = js::min(0.02, (y1 - y0) * 0.4) / 2.0;
        let cy = (y0 + y1) / 2.0;
        let base = match stamp_m.take() {
            Some(m) => m,
            None => match to_manifold(&stamp) {
                Some(m) => m,
                None => return stamp_err("failed"),
            },
        };
        stamp_m = Some(Manifold::union(&[base, boxm([x0 - bar, cy - half, stamp_back - t], [x1 + bar, cy + half, stamp_back])]));
    }
    // the booleans can leave slivers thinner than the 1 µm grid, which rounding would fold: collapse them first
    if let Some(m) = &die_m {
        die = tidy_tris(m);
    }
    if let Some(m) = &stamp_m {
        stamp = tidy_tris(m);
    }
    // lay open: the stamp turned over about a line along v, beside the die, its back at the level of the die's
    if o.layout == "open" {
        let shift = x1 - x0 + 2.0 * bar + 0.005;
        let (mx, mz) = (x0 + x1, die_back + stamp_back);
        stamp = stamp.iter().map(|t| t.map(|p| [mx - p[0] + shift, p[1], mz - p[2]])).collect();
    }
    let c = f.c.map(grid);
    let back = |tris: &[Tri]| -> Vec<Tri> { tris.iter().map(|t| t.map(|p| from_f(&f, p).map(grid))).collect() };
    // the booleans' result is welded once more on the 1 µm grid, as the mold does it
    let clean = |tris: &[Tri], boolean: bool| -> Vec<Tri> {
        let world = back(tris);
        if !boolean {
            return world;
        }
        let local: Vec<Tri> = world.iter().map(|t| t.map(|p| [p[0] - c[0], p[1] - c[1], p[2] - c[2]])).collect();
        let Some(man) = to_manifold(&local) else { return world };
        let out: Vec<Tri> = tris_of(&man).iter().map(|t| t.map(|p| [grid(p[0] + c[0]), grid(p[1] + c[1]), grid(p[2] + c[2])])).collect();
        if out.is_empty() { world } else { out }
    };
    let uc = stamp_undercuts(src, w);
    let made = StampMade {
        die: clean(&die, die_m.is_some()),
        stamp: clean(&stamp, stamp_m.is_some()),
        die_frame: die.clone(),
        stamp_frame: stamp.clone(),
        notes,
        frame: f,
        stats: StampStats {
            step,
            nx,
            ny,
            triangles: die.len() + stamp.len(),
            undercut_share: uc.share,
            gap: o.sheet,
            keys,
            keys_wanted: if o.key == "none" { 0 } else { wanted },
            die_back,
            stamp_back,
            size: [x1 - x0, y1 - y0],
        },
        field: StampField { h, s, nx, ny, x0, y0, dx, dy },
    };
    StampResult::Ok(Box::new(made))
}
