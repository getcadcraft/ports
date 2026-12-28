//! nurbs/trim.js — cc-nurbs (0.8 DC.54 S2): TRIMMED surfaces. A surface keeps its whole B-spline patch; a trim is the
//! part of the patch that is shown and counted, drawn in the patch's own (u, v) plane: one OUTER loop (none = the whole
//! patch) and any number of HOLES. A loop is a closed polygon of `[u, v]` points. Ported from
//! `modelcraft-v0.17.0/app/nurbs/trim.js` (shipped unchanged by ModelCraft and PartCraft): loop cleaning, rectangle and
//! circle loops, a closed 3-D curve projected to a loop, `add_loop`, `contains`, `uv_area`, the cut tessellation (ear
//! clipping with hole bridges), `on_surface`, `whole_patch`, `area` and `planar_fill`.
//!
//! The JS `fail(code, vars)` (a `NurbsError`) is [`Fail`] in the `Err` of a `Result`.

use std::collections::HashMap;

use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_vec as v;

pub const MAX_LOOPS: usize = 100000;
pub const MAX_LOOP_POINTS: usize = 4096;

/// A value in the variables a [`Fail`] carries.
#[derive(Clone, Debug, PartialEq)]
pub enum FailVar {
    Num(f64),
    Text(String),
}

/// The JS `NurbsError`: a `nurbs.err.*` code and the variables its message uses.
#[derive(Clone, Debug, PartialEq)]
pub struct Fail {
    pub code: &'static str,
    pub vars: Vec<(&'static str, FailVar)>,
}

impl Fail {
    pub fn new(code: &'static str) -> Fail {
        Fail { code, vars: Vec::new() }
    }
    pub fn with(code: &'static str, vars: Vec<(&'static str, FailVar)>) -> Fail {
        Fail { code, vars }
    }
}

/// A loop: a closed polygon of `[u, v]` points.
pub type Loop = Vec<[f64; 2]>;

/// `{ outer: loop | null, holes: [loop] }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Trim {
    pub outer: Option<Loop>,
    pub holes: Vec<Loop>,
}

// ------------------------------------------------------------------------------------------------ small geometry

/// Signed area of a polygon (counter-clockwise positive).
pub fn shoelace(l: &[[f64; 2]]) -> f64 {
    let mut a = 0.0;
    for i in 0..l.len() {
        let p = l[i];
        let q = l[(i + 1) % l.len()];
        a += p[0] * q[1] - q[0] * p[1];
    }
    a / 2.0
}

/// `reversed(L)`.
pub fn reversed(l: &[[f64; 2]]) -> Loop {
    let mut r = l.to_vec();
    r.reverse();
    r
}

/// Crossing-number test: is `[x, y]` inside the polygon `l` (a boundary point may go either way).
pub fn in_poly(l: &[[f64; 2]], x: f64, y: f64) -> bool {
    let mut inside = false;
    if l.is_empty() {
        return false;
    }
    let mut j = l.len() - 1;
    for i in 0..l.len() {
        let a = l[i];
        let b = l[j];
        if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// `segCross(p, q, r, s)`: do the open segments cross properly?
pub fn seg_cross(p: [f64; 2], q: [f64; 2], r: [f64; 2], s2: [f64; 2]) -> bool {
    let d = (q[0] - p[0]) * (s2[1] - r[1]) - (q[1] - p[1]) * (s2[0] - r[0]);
    if d == 0.0 {
        return false;
    }
    let t = ((r[0] - p[0]) * (s2[1] - r[1]) - (r[1] - p[1]) * (s2[0] - r[0])) / d;
    let u = ((r[0] - p[0]) * (q[1] - p[1]) - (r[1] - p[1]) * (q[0] - p[0])) / d;
    t > 1e-12 && t < 1.0 - 1e-12 && u > 1e-12 && u < 1.0 - 1e-12
}

/// Does any loop cross itself or another? (proper crossings only.)
fn crosses(loops: &[&Loop]) -> bool {
    for a in 0..loops.len() {
        for b in a..loops.len() {
            let la = loops[a];
            let lb = loops[b];
            for i in 0..la.len() {
                let p = la[i];
                let q = la[(i + 1) % la.len()];
                let j0 = if a == b { i + 2 } else { 0 };
                for j in j0..lb.len() {
                    if a == b && (j == i || (j + 1) % lb.len() == i) {
                        continue;
                    }
                    if seg_cross(p, q, lb[j], lb[(j + 1) % lb.len()]) {
                        return true;
                    }
                }
            }
        }
    }
    false
}

// ------------------------------------------------------------------------------------------------ the trim data

fn clean_loop(x: &[[f64; 2]], sf: &Surface) -> Result<Loop, Fail> {
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    let mut l: Loop = Vec::new();
    for p in x {
        if !p[0].is_finite() || !p[1].is_finite() {
            return Err(Fail::new("nurbs.err.trim_loop"));
        }
        let q = [ub.min(ua.max(p[0])), vb.min(va.max(p[1]))];
        let dup = matches!(l.last(), Some(last) if last[0] == q[0] && last[1] == q[1]);
        if !dup {
            l.push(q);
        }
    }
    if l.len() > 1 && l[0][0] == l[l.len() - 1][0] && l[0][1] == l[l.len() - 1][1] {
        l.pop();
    }
    if l.len() > MAX_LOOP_POINTS {
        return Err(Fail::new("nurbs.err.trim_loop"));
    }
    if l.len() < 3 || shoelace(&l).abs() < 1e-14 * (ub - ua) * (vb - va) {
        return Err(Fail::new("nurbs.err.trim_loop"));
    }
    Ok(l)
}

/// `cleanTrim(x, s)`: untrusted loops cleaned, clamped to the patch, outer turned counter-clockwise and holes clockwise;
/// `None` = untrimmed. A hole that is not a loop is dropped (the JS `filter(Boolean)` after a throwing clean is
/// reproduced: a bad hole fails, as in the JS where `cleanLoop` throws).
pub fn clean_trim(outer: Option<&[[f64; 2]]>, holes: Option<&[Vec<[f64; 2]>]>, sf: &Surface) -> Result<Option<Trim>, Fail> {
    let o = match outer {
        Some(l) => Some(clean_loop(l, sf)?),
        None => None,
    };
    let mut hs: Vec<Loop> = Vec::new();
    if let Some(h) = holes {
        for l in h.iter().take(MAX_LOOPS) {
            hs.push(clean_loop(l, sf)?);
        }
    }
    if o.is_none() && hs.is_empty() {
        return Ok(None);
    }
    let o = o.map(|l| if shoelace(&l) < 0.0 { reversed(&l) } else { l });
    let hs = hs.into_iter().map(|h| if shoelace(&h) > 0.0 { reversed(&h) } else { h }).collect();
    Ok(Some(Trim { outer: o, holes: hs }))
}

/// `rectLoop(s, u0, u1, v0, v1)`: shares 0–1 of the patch's parameter range.
pub fn rect_loop(sf: &Surface, u0: f64, u1: f64, v0: f64, v1: f64) -> Loop {
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    let f = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let x0 = f(ua, ub, u0.min(u1));
    let x1 = f(ua, ub, u0.max(u1));
    let y0 = f(va, vb, v0.min(v1));
    let y1 = f(va, vb, v0.max(v1));
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// `circleLoop(s, u, v, r, n)`: round in the unit square of the patch's parameter range.
pub fn circle_loop(sf: &Surface, u: f64, vv: f64, r: f64, n: usize) -> Loop {
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let a = 2.0 * core::f64::consts::PI * i as f64 / n as f64;
        out.push([ua + (ub - ua) * (u + r * a.cos()), va + (vb - va) * (vv + r * a.sin())]);
    }
    out
}

fn r3(x: f64) -> f64 {
    crate::js::round(x * 1e3) / 1e3
}

/// The parameters a closed curve is sampled at for a loop: `samples` even steps and the curve's own sharp corners.
fn corner_params(cv: &Curve, a: f64, b: f64, samples: usize) -> Vec<f64> {
    let mut at: Vec<f64> = (0..samples).map(|i| a + (b - a) * i as f64 / samples as f64).collect();
    for i in (cv.deg + 1)..cv.cvs.len() {
        let k = cv.knots[i];
        if k > a && k < b && cv.knots.get(i + cv.deg - 1).copied() == Some(k) && !at.iter().any(|t| (t - k).abs() < 1e-9 * (b - a)) {
            at.push(k);
        }
    }
    at.sort_by(|x, y| x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal));
    at
}

/// `curveLoop(s, curve, {tol, samples})`: a closed 3-D curve lying on the surface, projected into (u, v);
/// `nurbs.err.trim_open` / `trim_off` when it is not closed or does not lie on the surface within `tol` mm.
pub fn curve_loop(sf: &Surface, curve: &Curve, tol: f64, samples: usize) -> Result<Loop, Fail> {
    let size = s::size(sf);
    let (a, b) = c::domain(curve);
    let (e0, e1) = c::ends_of(curve);
    if v::dist(&e0, &e1) > tol.max(1e-6 * size) {
        return Err(Fail::new("nurbs.err.trim_open"));
    }
    let mut l: Loop = Vec::new();
    let mut uv0: Option<(f64, f64)> = None;
    for t in corner_params(curve, a, b, samples) {
        let p = c::point(curve, t);
        let (u, vv, _q, d) = s::closest_point(sf, p, uv0);
        if d > tol {
            return Err(Fail::with("nurbs.err.trim_off", vec![("mm", FailVar::Num(r3(d)))]));
        }
        uv0 = Some((u, vv));
        l.push([u, vv]);
    }
    Ok(l)
}

fn on_loop(l: &[[f64; 2]], p: [f64; 2]) -> bool {
    l.iter().any(|q| q[0] == p[0] && q[1] == p[1])
}

/// `addLoop(s, trim, loop, {hole})`: adds the loop; `nurbs.err.trim_self` (crosses itself or another loop) or
/// `nurbs.err.trim_outside` (a hole not inside the outer loop).
pub fn add_loop(sf: &Surface, trim: Option<&Trim>, lp: &[[f64; 2]], hole: bool) -> Result<Trim, Fail> {
    let l = clean_loop(lp, sf)?;
    let cur = trim.cloned().unwrap_or(Trim { outer: None, holes: Vec::new() });
    let next = if hole {
        let mut holes = cur.holes.clone();
        holes.push(if shoelace(&l) > 0.0 { reversed(&l) } else { l });
        Trim { outer: cur.outer.clone(), holes }
    } else {
        Trim { outer: Some(if shoelace(&l) < 0.0 { reversed(&l) } else { l }), holes: cur.holes.clone() }
    };
    if next.holes.len() > MAX_LOOPS {
        return Err(Fail::new("nurbs.err.trim_loop"));
    }
    let mut all: Vec<&Loop> = Vec::new();
    if let Some(o) = &next.outer {
        all.push(o);
    }
    for h in &next.holes {
        all.push(h);
    }
    if crosses(&all) {
        return Err(Fail::new("nurbs.err.trim_self"));
    }
    if let Some(o) = &next.outer {
        for h in &next.holes {
            if !h.iter().all(|p| in_poly(o, p[0], p[1]) || on_loop(o, *p)) {
                return Err(Fail::new("nurbs.err.trim_outside"));
            }
        }
    }
    Ok(next)
}

/// `contains(s, trim, u, v)`: is the point in the shown part.
pub fn contains(sf: &Surface, trim: Option<&Trim>, u: f64, vv: f64) -> bool {
    let Some(trim) = trim else { return true };
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    if u < ua || u > ub || vv < va || vv > vb {
        return false;
    }
    if let Some(o) = &trim.outer {
        if !in_poly(o, u, vv) {
            return false;
        }
    }
    for h in &trim.holes {
        if in_poly(h, u, vv) {
            return false;
        }
    }
    true
}

/// `uvArea(trim, s)`: the shown part in (u, v); `None` for no trim.
pub fn uv_area(trim: Option<&Trim>, sf: Option<&Surface>) -> Option<f64> {
    let trim = trim?;
    let mut a = match &trim.outer {
        Some(o) => shoelace(o),
        None => match sf {
            Some(sf) => (s::domain_u(sf).1 - s::domain_u(sf).0) * (s::domain_v(sf).1 - s::domain_v(sf).0),
            None => 0.0,
        },
    };
    for h in &trim.holes {
        a += shoelace(h);
    }
    Some(a)
}

// ------------------------------------------------------------------------------------------------ ear clipping (with hole bridges)

#[derive(Clone, Copy)]
struct Pt {
    x: f64,
    y: f64,
    id: usize,
}

fn cross3(a: Pt, b: Pt, c3: Pt) -> f64 {
    (b.x - a.x) * (c3.y - a.y) - (b.y - a.y) * (c3.x - a.x)
}
fn same_xy(a: Pt, b: Pt) -> bool {
    a.x == b.x && a.y == b.y
}
fn in_tri(a: Pt, b: Pt, c3: Pt, p: Pt) -> bool {
    (c3.x - p.x) * (a.y - p.y) - (a.x - p.x) * (c3.y - p.y) >= 0.0
        && (a.x - p.x) * (b.y - p.y) - (b.x - p.x) * (a.y - p.y) >= 0.0
        && (b.x - p.x) * (c3.y - p.y) - (c3.x - p.x) * (b.y - p.y) >= 0.0
}

/// A counter-clockwise ring → triangles (id triples). Collinear vertices keep a degenerate triangle, so a vertex a
/// neighbour also uses is never dropped (no crack). Falls back to a fan when numbers leave no ear.
fn ear_clip(ring: &[Pt]) -> Vec<[usize; 3]> {
    let mut tris = Vec::new();
    let mut r = ring.to_vec();
    let mut guard: i64 = (r.len() * r.len() + 16) as i64;
    while r.len() > 3 && guard > 0 {
        guard -= 1;
        let n = r.len();
        let mut cut: Option<usize> = None;
        for i in 0..n {
            let a = r[(i + n - 1) % n];
            let b = r[i];
            let c3 = r[(i + 1) % n];
            let cr = cross3(a, b, c3);
            if cr.abs() < 1e-18 {
                cut = Some(i);
                break;
            }
            if cr < 0.0 {
                continue;
            }
            let mut clear = true;
            for p in r.iter().take(n) {
                if same_xy(*p, a) || same_xy(*p, b) || same_xy(*p, c3) {
                    continue;
                }
                if in_tri(a, b, c3, *p) {
                    clear = false;
                    break;
                }
            }
            if clear {
                cut = Some(i);
                break;
            }
        }
        let Some(cut) = cut else { break };
        let a = r[(cut + n - 1) % n];
        let b = r[cut];
        let c3 = r[(cut + 1) % n];
        tris.push([a.id, b.id, c3.id]);
        r.remove(cut);
    }
    if r.len() >= 3 {
        for i in 1..r.len() - 1 {
            tris.push([r[0].id, r[i].id, r[i + 1].id]);
        }
    }
    tris
}

/// outer (counter-clockwise) with holes (clockwise); holes bridged into the outer ring.
fn triangulate(outer: &[Pt], holes: &[Vec<Pt>]) -> Vec<[usize; 3]> {
    let mut ring: Vec<Pt> = outer.to_vec();
    let mut hs: Vec<(&Vec<Pt>, usize)> = holes
        .iter()
        .map(|h| {
            let mut bi = 0;
            for (i, p) in h.iter().enumerate() {
                if p.x > h[bi].x {
                    bi = i;
                }
            }
            (h, bi)
        })
        .collect();
    hs.sort_by(|a, b| b.0[b.1].x.partial_cmp(&a.0[a.1].x).unwrap_or(core::cmp::Ordering::Equal));
    for (h, m) in hs {
        if h.is_empty() {
            continue;
        }
        let mp = h[m];
        // the nearest outer edge hit by a ray to the right of M
        let mut best: Option<usize> = None;
        let mut bx = f64::INFINITY;
        let rl = ring.len();
        for i in 0..rl {
            let a = ring[i];
            let b = ring[(i + 1) % rl];
            if (a.y > mp.y) == (b.y > mp.y) && !(a.y == mp.y || b.y == mp.y) {
                continue;
            }
            if a.y == b.y {
                continue;
            }
            if b.y < a.y {
                continue;
            }
            let x = a.x + (mp.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if x >= mp.x && x < bx && ((a.y <= mp.y && b.y >= mp.y) || (b.y <= mp.y && a.y >= mp.y)) {
                bx = x;
                best = Some(if a.x > b.x { i } else { (i + 1) % rl });
            }
        }
        let Some(best) = best else { continue };
        let pp = ring[best];
        let ip = Pt { x: bx, y: mp.y, id: 0 };
        let wedge = |k: usize, ring: &[Pt]| -> bool {
            let n = ring.len();
            let a = ring[(k + n - 1) % n];
            let b = ring[k];
            let c3 = ring[(k + 1) % n];
            let l1 = cross3(a, b, mp);
            let l2 = cross3(b, c3, mp);
            if cross3(a, b, c3) >= 0.0 { l1 >= 0.0 && l2 >= 0.0 } else { !(l1 < 0.0 && l2 < 0.0) }
        };
        let mut cand = best;
        let mut ca = f64::INFINITY;
        for k in 0..ring.len() {
            let q = ring[k];
            if q.x >= mp.x
                && q.x <= pp.x
                && (if pp.y >= mp.y { in_tri(mp, ip, pp, q) } else { in_tri(mp, pp, ip, q) })
                && !same_xy(q, mp)
                && wedge(k, &ring)
            {
                let ang = libm::atan2(q.y - mp.y, q.x - mp.x).abs();
                if ang < ca || (ang == ca && q.x < ring[cand].x) {
                    ca = ang;
                    cand = k;
                }
            }
        }
        let mut rot: Vec<Pt> = h[m..].to_vec();
        rot.extend_from_slice(&h[..m]);
        let mut bridge = rot.clone();
        bridge.push(rot[0]);
        bridge.push(ring[cand]);
        let mut nr: Vec<Pt> = ring[..cand + 1].to_vec();
        nr.extend(bridge);
        nr.extend_from_slice(&ring[cand + 1..]);
        ring = nr;
    }
    ear_clip(&ring)
}

// ------------------------------------------------------------------------------------------------ tessellation

/// The trimmed surface mesh (the JS result object).
#[derive(Clone, Debug)]
pub struct TrimTess {
    pub positions: Vec<[f64; 3]>,
    pub normals: Vec<[f64; 3]>,
    pub uvs: Vec<[f64; 2]>,
    pub indices: Vec<u32>,
    pub nu: usize,
    pub nv: usize,
    pub u_params: Vec<f64>,
    pub v_params: Vec<f64>,
    pub trimmed: bool,
    pub open_pieces: usize,
    pub k: Option<Vec<f64>>,
    pub h: Option<Vec<f64>>,
}

/// Options of [`tessellate`] (the JS defaults: `tol` 0.01, `maxPerSpan` 64, `hair` 1e-6).
#[derive(Clone, Debug)]
pub struct TessOpts {
    pub tol: f64,
    pub max_per_span: usize,
    pub u_params: Option<Vec<f64>>,
    pub v_params: Option<Vec<f64>>,
    pub curvature: bool,
    pub hair: f64,
}

impl Default for TessOpts {
    fn default() -> TessOpts {
        TessOpts { tol: 0.01, max_per_span: 64, u_params: None, v_params: None, curvature: false, hair: 1e-6 }
    }
}

fn from_plain(t: s::Tess) -> TrimTess {
    TrimTess {
        positions: t.positions,
        normals: t.normals,
        uvs: t.uvs,
        indices: t.indices,
        nu: t.nu,
        nv: t.nv,
        u_params: t.u_params,
        v_params: t.v_params,
        trimmed: false,
        open_pieces: 0,
        k: t.k,
        h: t.h,
    }
}

fn cell_of(list: &[f64], x: f64) -> usize {
    let mut lo: usize = 0;
    let mut hi: usize = list.len().saturating_sub(2);
    while lo < hi {
        let m = (lo + hi + 1) >> 1;
        if list[m] <= x {
            lo = m;
        } else {
            hi = m - 1;
        }
    }
    lo
}

fn key(u: f64, vv: f64) -> (u64, u64) {
    ((u + 0.0).to_bits(), (vv + 0.0).to_bits())
}

struct Cut {
    t: f64,
    u: f64,
    v: f64,
    line_u: bool,
    k: usize,
}

/// `tessellate(s, trim, opts)`: as the surface's own tessellation, cut along the loops: every loop vertex and every
/// crossing with the tessellation grid is a vertex, so neighbouring cells share them (no cracks).
pub fn tessellate(sf: &Surface, trim: Option<&Trim>, o: &TessOpts) -> TrimTess {
    // an outer loop that is the whole patch is no outer loop
    let mut tr: Option<Trim> = trim.cloned();
    if let Some(t) = &tr {
        if let Some(out) = &t.outer {
            if whole_patch(sf, out) {
                tr = Some(Trim { outer: None, holes: t.holes.clone() });
            }
        }
    }
    let grid = |o: &TessOpts| -> (Vec<f64>, Vec<f64>) {
        match (&o.u_params, &o.v_params) {
            (Some(u), Some(vv)) => (u.clone(), vv.clone()),
            (Some(u), None) => (u.clone(), s::span_params(sf, 'v', o.tol, o.max_per_span)),
            (None, Some(vv)) => (s::span_params(sf, 'u', o.tol, o.max_per_span), vv.clone()),
            (None, None) => (s::span_params(sf, 'u', o.tol, o.max_per_span), s::span_params(sf, 'v', o.tol, o.max_per_span)),
        }
    };
    let tr = match tr {
        Some(t) if t.outer.is_some() || !t.holes.is_empty() => t,
        _ => {
            let (up, vp) = grid(o);
            return from_plain(s::tessellate_with(sf, up, vp, o.curvature));
        }
    };
    let (up, vp) = grid(o);
    let nu = up.len() - 1;
    let nv = vp.len() - 1;
    let du = (up[nu] - up[0]) * o.hair;
    let dv = (vp[nv] - vp[0]) * o.hair;

    // loops: off the grid lines (a vertex on a line is moved a hair), inside the patch
    let nudge = |x: f64, lines: &[f64], d: f64| -> f64 {
        for l in lines {
            if (x - l).abs() < d * 0.5 {
                return l + d;
            }
        }
        x
    };
    let mut loops: Vec<&Loop> = Vec::new();
    if let Some(out) = &tr.outer {
        loops.push(out);
    }
    for h in &tr.holes {
        loops.push(h);
    }
    let mut fixed: Vec<Loop> = loops
        .iter()
        .map(|l| {
            l.iter()
                .map(|p| {
                    [(up[nu] - du).min((up[0] + du).max(nudge(p[0], &up, du))), (vp[nv] - dv).min((vp[0] + dv).max(nudge(p[1], &vp, dv)))]
                })
                .collect()
        })
        .collect();
    // Two loops that TOUCH at a point both of them have as a vertex would share that vertex and be chained into one
    // ring through it. The later loop's vertex is moved a hair towards the middle of its own loop.
    if fixed.len() > 1 {
        let mut seen: HashMap<(u64, u64), usize> = HashMap::new();
        for li in 0..fixed.len() {
            let mut mid: Option<[f64; 2]> = None;
            for pi in 0..fixed[li].len() {
                let p = fixed[li][pi];
                let k = key(p[0], p[1]);
                match seen.get(&k) {
                    None => {
                        seen.insert(k, li);
                        continue;
                    }
                    Some(&was) if was == li => continue,
                    Some(_) => {}
                }
                let m = match mid {
                    Some(m) => m,
                    None => {
                        let l = &fixed[li];
                        let mut mm = [0.0, 0.0];
                        for q in l {
                            mm[0] += q[0] / l.len() as f64;
                            mm[1] += q[1] / l.len() as f64;
                        }
                        mid = Some(mm);
                        mm
                    }
                };
                let dx = m[0] - p[0];
                let dy = m[1] - p[1];
                let mut d = crate::js::hypot2(dx / du, dy / dv);
                if d == 0.0 || d.is_nan() {
                    d = 1.0;
                }
                let np = [p[0] + dx / d, p[1] + dy / d];
                fixed[li][pi] = np;
                seen.insert(key(np[0], np[1]), li);
            }
        }
    }

    // vertex registry
    let mut vx: Vec<f64> = Vec::new();
    let mut vy: Vec<f64> = Vec::new();
    let mut reg: HashMap<(u64, u64), usize> = HashMap::new();
    fn vid(vx: &mut Vec<f64>, vy: &mut Vec<f64>, reg: &mut HashMap<(u64, u64), usize>, u: f64, vv: f64) -> usize {
        let k = key(u, vv);
        if let Some(&i) = reg.get(&k) {
            return i;
        }
        let i = vx.len();
        vx.push(u);
        vy.push(vv);
        reg.insert(k, i);
        i
    }
    let mut u_cross: Vec<Vec<f64>> = vec![Vec::new(); nu + 1];
    let mut v_cross: Vec<Vec<f64>> = vec![Vec::new(); nv + 1];
    let mut pieces: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    for l in &fixed {
        for i in 0..l.len() {
            let p = l[i];
            let q = l[(i + 1) % l.len()];
            let mut cuts: Vec<Cut> = Vec::new();
            let i0 = cell_of(&up, p[0]);
            let i1 = cell_of(&up, q[0]);
            for k in (i0.min(i1) + 1)..=i0.max(i1) {
                let t = (up[k] - p[0]) / (q[0] - p[0]);
                cuts.push(Cut { t, u: up[k], v: p[1] + t * (q[1] - p[1]), line_u: true, k });
            }
            let j0 = cell_of(&vp, p[1]);
            let j1 = cell_of(&vp, q[1]);
            for k in (j0.min(j1) + 1)..=j0.max(j1) {
                let t = (vp[k] - p[1]) / (q[1] - p[1]);
                cuts.push(Cut { t, u: p[0] + t * (q[0] - p[0]), v: vp[k], line_u: false, k });
            }
            cuts.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(core::cmp::Ordering::Equal));
            let mut prev = vid(&mut vx, &mut vy, &mut reg, p[0], p[1]);
            let mut add_piece = |vx: &Vec<f64>, vy: &Vec<f64>, a: usize, b: usize| {
                let mu = (vx[a] + vx[b]) / 2.0;
                let mv = (vy[a] + vy[b]) / 2.0;
                let k = cell_of(&up, mu) * nv + cell_of(&vp, mv);
                pieces.entry(k).or_default().push((a, b));
            };
            for c3 in &cuts {
                let cur = vid(&mut vx, &mut vy, &mut reg, c3.u, c3.v);
                if c3.line_u {
                    u_cross[c3.k].push(c3.v);
                } else {
                    v_cross[c3.k].push(c3.u);
                }
                if cur != prev {
                    add_piece(&vx, &vy, prev, cur);
                }
                prev = cur;
            }
            let end = vid(&mut vx, &mut vy, &mut reg, q[0], q[1]);
            if end != prev {
                add_piece(&vx, &vy, prev, end);
            }
        }
    }
    for a in u_cross.iter_mut().chain(v_cross.iter_mut()) {
        a.sort_by(|x, y| x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal));
    }

    let (f_outer, f_holes): (Option<&Loop>, &[Loop]) = if tr.outer.is_some() { (fixed.first(), &fixed[1..]) } else { (None, &fixed[..]) };
    let inside = |x: f64, y: f64| -> bool {
        if let Some(fo) = f_outer {
            if !in_poly(fo, x, y) {
                return false;
            }
        }
        for h in f_holes {
            if in_poly(h, x, y) {
                return false;
            }
        }
        true
    };
    let mut tris: Vec<[usize; 3]> = Vec::new();
    let mut dropped_open = 0usize;
    for i in 0..nu {
        for j in 0..nv {
            let (u0, u1, v0, v1) = (up[i], up[i + 1], vp[j], vp[j + 1]);
            let Some(mine) = pieces.get(&(i * nv + j)) else {
                if !inside((u0 + u1) / 2.0, (v0 + v1) / 2.0) {
                    continue;
                }
                let a = vid(&mut vx, &mut vy, &mut reg, u0, v0);
                let b = vid(&mut vx, &mut vy, &mut reg, u1, v0);
                let c3 = vid(&mut vx, &mut vy, &mut reg, u1, v1);
                let d = vid(&mut vx, &mut vy, &mut reg, u0, v1);
                tris.push([a, b, c3]);
                tris.push([a, c3, d]);
                continue;
            };
            // the cell's own edges, split at the crossings on them, counter-clockwise; an edge piece stays when the
            // shown part lies on its left
            let mut segs: Vec<(usize, usize)> = mine.clone();
            let eps = ((u1 - u0).min(v1 - v0) * 1e-6).min(du * 0.25).min(dv * 0.25);
            let within = |arr: &[f64], lo: f64, hi: f64| -> Vec<f64> { arr.iter().copied().filter(|x| *x > lo && *x < hi).collect() };
            let mut bottom = vec![u0];
            bottom.extend(within(&v_cross[j], u0, u1));
            bottom.push(u1);
            let mut right = vec![v0];
            right.extend(within(&u_cross[i + 1], v0, v1));
            right.push(v1);
            let mut top = vec![u1];
            let mut tw = within(&v_cross[j + 1], u0, u1);
            tw.reverse();
            top.extend(tw);
            top.push(u0);
            let mut left = vec![v1];
            let mut lw = within(&u_cross[i], v0, v1);
            lw.reverse();
            left.extend(lw);
            left.push(v0);
            let mut edge = |pts: &[f64], fixed_coord: f64, along_u: bool, inward: [f64; 2]| {
                for k in 0..pts.len().saturating_sub(1) {
                    let (a, b) = (pts[k], pts[k + 1]);
                    if a == b {
                        // JS compares the references of two array elements (`a === b` on numbers: equal values)
                        continue;
                    }
                    let m = (a + b) / 2.0;
                    let (x, y) = if along_u { (m, fixed_coord + inward[1] * eps) } else { (fixed_coord + inward[0] * eps, m) };
                    if inside(x, y) {
                        if along_u {
                            let p = vid(&mut vx, &mut vy, &mut reg, a, fixed_coord);
                            let q = vid(&mut vx, &mut vy, &mut reg, b, fixed_coord);
                            segs.push((p, q));
                        } else {
                            let p = vid(&mut vx, &mut vy, &mut reg, fixed_coord, a);
                            let q = vid(&mut vx, &mut vy, &mut reg, fixed_coord, b);
                            segs.push((p, q));
                        }
                    }
                }
            };
            edge(&bottom, v0, true, [0.0, 1.0]);
            edge(&right, u1, false, [-1.0, 0.0]);
            edge(&top, v1, true, [0.0, -1.0]);
            edge(&left, u0, false, [1.0, 0.0]);
            // chain the directed pieces into closed loops
            let mut out: HashMap<usize, Vec<usize>> = HashMap::new();
            for (k, sg) in segs.iter().enumerate() {
                out.entry(sg.0).or_default().push(k);
            }
            let mut used = vec![false; segs.len()];
            let mut chains: Vec<Vec<usize>> = Vec::new();
            for k in 0..segs.len() {
                if used[k] {
                    continue;
                }
                let mut chain = vec![segs[k].0];
                let mut cur = k;
                let mut closed = false;
                for _ in 0..=segs.len() {
                    used[cur] = true;
                    let to = segs[cur].1;
                    if to == chain[0] {
                        closed = true;
                        break;
                    }
                    chain.push(to);
                    let nxt = out.get(&to).and_then(|l| l.iter().copied().find(|q| !used[*q]));
                    match nxt {
                        Some(n) => cur = n,
                        None => break,
                    }
                }
                if closed && chain.len() >= 3 {
                    chains.push(chain);
                } else {
                    dropped_open += 1;
                }
            }
            let pt = |id: usize| Pt { x: vx[id], y: vy[id], id };
            let mut outers: Vec<Vec<Pt>> = Vec::new();
            let mut holes: Vec<Vec<Pt>> = Vec::new();
            for ch in &chains {
                let ring: Vec<Pt> = ch.iter().map(|id| pt(*id)).collect();
                let pts2: Vec<[f64; 2]> = ring.iter().map(|p| [p.x, p.y]).collect();
                let area = shoelace(&pts2);
                if area >= 0.0 { outers.push(ring) } else { holes.push(ring) }
            }
            for ou in &outers {
                let op: Vec<[f64; 2]> = ou.iter().map(|p| [p.x, p.y]).collect();
                let mine2: Vec<Vec<Pt>> = holes.iter().filter(|h| in_poly(&op, h[0].x, h[0].y)).cloned().collect();
                tris.extend(triangulate(ou, &mine2));
            }
        }
    }

    // evaluate the surface at the vertices that are used
    let mut remap: HashMap<usize, usize> = HashMap::new();
    let mut order: Vec<usize> = Vec::new();
    let mut idx: Vec<u32> = Vec::with_capacity(tris.len() * 3);
    for t in &tris {
        for id in t {
            let m = match remap.get(id) {
                Some(&m) => m,
                None => {
                    let m = order.len();
                    order.push(*id);
                    remap.insert(*id, m);
                    m
                }
            };
            idx.push(m as u32);
        }
    }
    let n = order.len();
    let mut positions = Vec::with_capacity(n);
    let mut normals = Vec::with_capacity(n);
    let mut uvs = Vec::with_capacity(n);
    let mut kk: Option<Vec<f64>> = if o.curvature { Some(Vec::with_capacity(n)) } else { None };
    let mut hh: Option<Vec<f64>> = if o.curvature { Some(Vec::with_capacity(n)) } else { None };
    for id in &order {
        let (u, vv) = (vx[*id], vy[*id]);
        positions.push(s::point(sf, u, vv));
        normals.push(s::normal(sf, u, vv));
        uvs.push([u, vv]);
        if o.curvature {
            let cv = s::curvature(sf, u, vv);
            if let Some(k) = kk.as_mut() {
                k.push(cv.k);
            }
            if let Some(h) = hh.as_mut() {
                h.push(cv.h);
            }
        }
    }
    TrimTess {
        positions,
        normals,
        uvs,
        indices: idx,
        nu: 0,
        nv: 0,
        u_params: up,
        v_params: vp,
        trimmed: true,
        open_pieces: dropped_open,
        k: kk,
        h: hh,
    }
}

/// A loop as points on the surface, for a file that writes the bound in space: `(uv, p)` pairs.
#[derive(Clone, Debug, PartialEq)]
pub struct OnSurfacePoint {
    pub uv: [f64; 2],
    pub p: [f64; 3],
}

/// `onSurface(s, L, {tol, maxPerStep})`: each straight (u, v) step is followed on the surface and split until the
/// polyline stays within `tol` mm of it.
pub fn on_surface(sf: &Surface, l: &[[f64; 2]], tol: f64, max_per_step: usize) -> Vec<OnSurfacePoint> {
    let mut out: Vec<OnSurfacePoint> = Vec::new();
    let at = |q: [f64; 2]| s::point(sf, q[0], q[1]);
    let max_depth = (max_per_step as f64).log2();
    #[allow(clippy::too_many_arguments)]
    fn seg(
        at: &dyn Fn([f64; 2]) -> [f64; 3],
        out: &mut Vec<OnSurfacePoint>,
        a: [f64; 2],
        b: [f64; 2],
        pa: [f64; 3],
        pb: [f64; 3],
        depth: f64,
        tol: f64,
        max_depth: f64,
    ) {
        let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let pm = at(m);
        let q1 = [(a[0] * 3.0 + b[0]) / 4.0, (a[1] * 3.0 + b[1]) / 4.0];
        let q3 = [(a[0] + b[0] * 3.0) / 4.0, (a[1] + b[1] * 3.0) / 4.0];
        let far = v::dist(&pm, &v::lerp(&pa, &pb, 0.5)) > tol
            || v::dist(&at(q1), &v::lerp(&pa, &pb, 0.25)) > tol
            || v::dist(&at(q3), &v::lerp(&pa, &pb, 0.75)) > tol;
        if far && depth < max_depth {
            seg(at, out, a, m, pa, pm, depth + 1.0, tol, max_depth);
            out.push(OnSurfacePoint { uv: m, p: pm });
            seg(at, out, m, b, pm, pb, depth + 1.0, tol, max_depth);
        }
    }
    for i in 0..l.len() {
        let a = l[i];
        let b = l[(i + 1) % l.len()];
        let (pa, pb) = (at(a), at(b));
        out.push(OnSurfacePoint { uv: a, p: pa });
        seg(&at, &mut out, a, b, pa, pb, 0.0, tol, max_depth);
    }
    out
}

/// `wholePatch(s, L)`: does the loop run round the whole patch (its (u, v) area is the patch's, every point on the
/// patch boundary)?
pub fn whole_patch(sf: &Surface, l: &[[f64; 2]]) -> bool {
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    let a = (ub - ua) * (vb - va);
    let e = 1e-9;
    let on_edge = |p: &[f64; 2]| {
        (p[0] - ua).abs() <= e * (ub - ua)
            || (p[0] - ub).abs() <= e * (ub - ua)
            || (p[1] - va).abs() <= e * (vb - va)
            || (p[1] - vb).abs() <= e * (vb - va)
    };
    (shoelace(l).abs() - a).abs() <= 1e-9 * a && l.iter().all(on_edge)
}

/// `area(s, trim, opts)`: mm² of the shown part, from the cut mesh.
pub fn area(sf: &Surface, trim: Option<&Trim>, o: &TessOpts) -> f64 {
    let t = tessellate(sf, trim, o);
    let mut a = 0.0;
    for tri in t.indices.chunks(3) {
        if tri.len() < 3 {
            continue;
        }
        let p: Vec<[f64; 3]> = tri.iter().map(|i| t.positions[*i as usize]).collect();
        a += v::len(&v::cross(sub3(p[1], p[0]), sub3(p[2], p[0]))) / 2.0;
    }
    a
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

// ------------------------------------------------------------------------------------------------ planarFill

/// Jacobi rotations on a symmetric 3×3: (values, vectors as columns).
pub fn eigen_sym3(m: [[f64; 3]; 3]) -> ([f64; 3], [[f64; 3]; 3]) {
    let mut a = m;
    let mut vv = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..60 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off < 1e-300 {
            break;
        }
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-300 {
                continue;
            }
            let th = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let sgn = if th == 0.0 || th.is_nan() { 1.0 } else { th.signum() };
            let t = sgn / (th.abs() + (th * th + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let sn = t * c;
            for k in 0..3 {
                let (x, y) = (a[k][p], a[k][q]);
                a[k][p] = c * x - sn * y;
                a[k][q] = sn * x + c * y;
            }
            for k in 0..3 {
                let (x, y) = (a[p][k], a[q][k]);
                a[p][k] = c * x - sn * y;
                a[q][k] = sn * x + c * y;
            }
            for k in 0..3 {
                let (x, y) = (vv[k][p], vv[k][q]);
                vv[k][p] = c * x - sn * y;
                vv[k][q] = sn * x + c * y;
            }
        }
    }
    ([a[0][0], a[1][1], a[2][2]], vv)
}

/// One face of [`planar_fill`].
#[derive(Clone, Debug)]
pub struct PlanarFace {
    pub surface: Surface,
    pub trim: Trim,
    pub outer: usize,
    pub holes: Vec<usize>,
    pub normal: [f64; 3],
}

/// The `report` of [`planar_fill`].
#[derive(Clone, Debug)]
pub struct PlanarReport {
    pub origin: [f64; 3],
    pub normal: [f64; 3],
    pub flatness: f64,
    pub faces: usize,
    pub curves: usize,
}

fn vnorm3(a: [f64; 3]) -> [f64; 3] {
    let n = v::norm(&a);
    [n[0], n[1], n[2]]
}
fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    v::dot(&a, &b)
}
fn mul3(a: [f64; 3], t: f64) -> [f64; 3] {
    [a[0] * t, a[1] * t, a[2] * t]
}
fn add3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// `planarFill(curves, {tol, names, samples})`: a flat face from closed flat curves. One plane is fitted to all picked
/// curves; every curve must be closed and within `tol` of the plane, and no curve may cross itself or another. Errors:
/// `nurbs.err.planar_open` / `planar_off` / `planar_cross` / `planar_degenerate`, `nurbs.err.need`.
pub fn planar_fill(curves: &[Curve], tol: f64, names: &[String], samples: usize) -> Result<(Vec<PlanarFace>, PlanarReport), Fail> {
    if curves.is_empty() {
        return Err(Fail::with("nurbs.err.need", vec![("kind", FailVar::Text("curve".into())), ("n", FailVar::Num(1.0))]));
    }
    let nm = |i: usize| -> String { names.get(i).filter(|s| !s.is_empty()).cloned().unwrap_or_else(|| (i + 1).to_string()) };
    let mut pts: Vec<Vec<[f64; 3]>> = Vec::new();
    for (i, cv) in curves.iter().enumerate() {
        let (a, b) = c::domain(cv);
        let (e0, e1) = c::ends_of(cv);
        let mut size = 1.0_f64;
        for x in e0 {
            size = size.max(x.abs());
        }
        if v::dist(&e0, &e1) > tol.max(1e-9 * size) {
            return Err(Fail::with(
                "nurbs.err.planar_open",
                vec![("name", FailVar::Text(nm(i))), ("gap", FailVar::Num(r3(v::dist(&e0, &e1))))],
            ));
        }
        pts.push(corner_params(cv, a, b, samples).into_iter().map(|t| c::point(cv, t)).collect());
    }
    // least-squares plane
    let all: Vec<[f64; 3]> = pts.iter().flatten().copied().collect();
    let n0 = all.len() as f64;
    let mut cen = [0.0; 3];
    for k in 0..3 {
        let mut sum = 0.0;
        for p in &all {
            sum += p[k];
        }
        cen[k] = sum / n0;
    }
    let mut m = [[0.0; 3]; 3];
    for p in &all {
        for r in 0..3 {
            for q in 0..3 {
                m[r][q] += (p[r] - cen[r]) * (p[q] - cen[q]);
            }
        }
    }
    let (values, vectors) = eigen_sym3(m);
    let mut lo = 0;
    for k in 1..3 {
        if values[k] < values[lo] {
            lo = k;
        }
    }
    let nf = vnorm3([vectors[0][lo], vectors[1][lo], vectors[2][lo]]);
    if !(v::len(&nf) > 0.5) {
        return Err(Fail::new("nurbs.err.planar_degenerate"));
    }
    let mut worst = 0.0_f64;
    let mut worst_curve = 0usize;
    for (i, pp) in pts.iter().enumerate() {
        for p in pp {
            let d = dot3(sub3(*p, cen), nf).abs();
            if d > worst {
                worst = d;
                worst_curve = i;
            }
        }
    }
    if worst > tol {
        return Err(Fail::with(
            "nurbs.err.planar_off",
            vec![("name", FailVar::Text(nm(worst_curve))), ("mm", FailVar::Num(r3(worst))), ("tol", FailVar::Num(tol))],
        ));
    }
    // in-plane frame (right-handed with nF); polygons in plane coordinates
    let ax = if nf[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let e1 = vnorm3(sub3(ax, mul3(nf, dot3(ax, nf))));
    let e2 = v::cross(nf, e1);
    let poly: Vec<Loop> = pts
        .iter()
        .map(|pp| {
            pp.iter()
                .map(|p| {
                    let d = sub3(*p, cen);
                    [dot3(d, e1), dot3(d, e2)]
                })
                .collect()
        })
        .collect();
    let mut span = 0.0_f64;
    for l in &poly {
        for p in l {
            span = span.max(p[0].abs()).max(p[1].abs());
        }
    }
    if !(span > 0.0) {
        return Err(Fail::new("nurbs.err.planar_degenerate"));
    }
    let area0: Vec<f64> = poly.iter().map(|l| shoelace(l).abs()).collect();
    // crossings, by name
    for a in 0..poly.len() {
        for b in a..poly.len() {
            let (la, lb) = (&poly[a], &poly[b]);
            let mut hit = false;
            'o: for i in 0..la.len() {
                for j in 0..lb.len() {
                    if a == b {
                        let dd = i.abs_diff(j);
                        if dd <= 1 || dd == la.len() - 1 {
                            continue;
                        }
                    }
                    if seg_cross(la[i], la[(i + 1) % la.len()], lb[j], lb[(j + 1) % lb.len()]) {
                        hit = true;
                        break 'o;
                    }
                }
            }
            if hit {
                return Err(Fail::with("nurbs.err.planar_cross", vec![("name", FailVar::Text(nm(a))), ("other", FailVar::Text(nm(b)))]));
            }
        }
    }
    if area0.iter().any(|a| *a < 1e-12 * span * span) {
        return Err(Fail::new("nurbs.err.planar_degenerate"));
    }
    // containment: depth = how many other curves hold its first point; parent = the smallest of those
    let holders: Vec<Vec<usize>> = poly
        .iter()
        .enumerate()
        .map(|(i, l)| (0..poly.len()).filter(|j| *j != i && in_poly(&poly[*j], l[0][0], l[0][1])).collect())
        .collect();
    let depth: Vec<usize> = holders.iter().map(|h| h.len()).collect();
    let parent: Vec<i64> = holders
        .iter()
        .enumerate()
        .map(|(i, h)| {
            if depth[i] % 2 == 1 {
                let mut best: i64 = -1;
                for &j in h {
                    if depth[j] + 1 == depth[i] && (best < 0 || area0[j] < area0[best as usize]) {
                        best = j as i64;
                    }
                }
                best
            } else {
                -1
            }
        })
        .collect();
    let mut faces: Vec<PlanarFace> = Vec::new();
    for (i, l) in poly.iter().enumerate() {
        if depth[i] % 2 != 0 {
            continue;
        }
        let holes: Vec<usize> = (0..poly.len()).filter(|j| parent[*j] == i as i64).collect();
        let flip = shoelace(l) < 0.0;
        let ns = if flip { mul3(nf, -1.0) } else { nf };
        let u = e1;
        let vdir = if flip { mul3(e2, -1.0) } else { e2 };
        let uv = |p: [f64; 3]| -> [f64; 2] { [dot3(p, e1), if flip { -dot3(p, e2) } else { dot3(p, e2) }] };
        let (mut u0, mut u1, mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for p in l {
            let q = [p[0], if flip { -p[1] } else { p[1] }];
            u0 = u0.min(q[0]);
            u1 = u1.max(q[0]);
            v0 = v0.min(q[1]);
            v1 = v1.max(q[1]);
        }
        let mg = 0.05 * (u1 - u0).max(v1 - v0);
        let w = u1 - u0 + 2.0 * mg;
        let hh = v1 - v0 + 2.0 * mg;
        let at = |a: f64, b: f64| -> [f64; 3] { add3(cen, add3(mul3(u, u0 - mg + a * w), mul3(vdir, v0 - mg + b * hh))) };
        let mut grid: Vec<Vec<[f64; 4]>> = Vec::new();
        for ri in 0..2 {
            let mut row = Vec::new();
            for cj in 0..2 {
                let q = at(ri as f64, cj as f64);
                row.push([q[0], q[1], q[2], 1.0]);
            }
            grid.push(row);
        }
        let surface = s::from_h_grid(1, 1, &[0.0, 0.0, 1.0, 1.0], &[0.0, 0.0, 1.0, 1.0], &grid);
        let to_uv = |pp: &[[f64; 3]]| -> Loop {
            pp.iter()
                .map(|p| {
                    let q = uv(sub3(*p, cen));
                    [(q[0] - (u0 - mg)) / w, (q[1] - (v0 - mg)) / hh]
                })
                .collect()
        };
        let mut trim = add_loop(&surface, None, &to_uv(&pts[i]), false)?;
        for h in &holes {
            trim = add_loop(&surface, Some(&trim), &to_uv(&pts[*h]), true)?;
        }
        faces.push(PlanarFace { surface, trim, outer: i, holes, normal: ns });
    }
    let n = faces.len();
    Ok((faces, PlanarReport { origin: cen, normal: nf, flatness: worst, faces: n, curves: curves.len() }))
}
