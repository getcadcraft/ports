//! nurbs/project.js — put a curve onto a surface and keep it as a curve: `ray_hit` (the hits of a line with a surface, nearest first),
//! `project_curve` (every sample hit along a direction), `pull_curve` (every sample put on the nearest point), the runs followed sheet by
//! sheet, ended by bisection on the border or at a silhouette, fitted in 3-D and measured, and `carried_on` (a copy of the surface carried
//! past each border for the extent `beyond`). Ported from `modelcraft-v0.17.0/app/nurbs/project.js`.

use std::cell::{Cell, RefCell};

use crate::js;
use crate::jsmath::JsMath;
use crate::nurbs_construct as k;
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_fit as f;
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{self as tr, Fail, FailVar, Trim};

type P3 = [f64; 3];

const SILHOUETTE: f64 = 0.15; // |normal · dir| under this: the hit is ill-conditioned, no piece goes through it
const STEP: f64 = 0.04; // a hit further than this share of the surface size from the last one is another sheet

/// `EXTENTS`.
pub const EXTENTS: [&str; 3] = ["edge", "whole", "beyond"];

fn sub(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: P3, b: P3) -> P3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: P3, x: f64) -> P3 {
    [a[0] * x, a[1] * x, a[2] * x]
}
fn dot(a: P3, b: P3) -> f64 {
    0.0 + a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: P3) -> f64 {
    dot(a, a).sqrt()
}
fn dist(a: P3, b: P3) -> f64 {
    let mut s0 = 0.0;
    for i in 0..3 {
        let d = a[i] - b[i];
        s0 += d * d;
    }
    s0.sqrt()
}
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: P3) -> P3 {
    let l = len(a);
    if l > 1e-300 { mul(a, 1.0 / l) } else { [0.0; 3] }
}
fn lerp(a: P3, b: P3, t: f64) -> P3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn clamp_to(x: f64, a: f64, b: f64) -> f64 {
    if x < a {
        a
    } else if x > b {
        b
    } else {
        x
    }
}
fn fail(code: &'static str) -> Fail {
    Fail::new(code)
}

/// A hit of a ray (or a foot) on the surface.
#[derive(Clone, Debug)]
pub struct Hit {
    pub u: f64,
    pub v: f64,
    pub t: f64,
    pub point: P3,
    pub normal: P3,
}

/// Newton on S(u, v) − origin − t·dir = 0 from (u, v, t); `None` when it does not settle inside the surface.
fn newton(sf: &Surface, o: P3, d: P3, mut u: f64, mut v: f64, mut t: f64, size: f64) -> Option<Hit> {
    let (du, dv) = (s::domain_u(sf), s::domain_v(sf));
    let r0 = |p: P3, tt: f64| len(sub(sub(p, o), mul(d, tt)));
    for _ in 0..50 {
        let dd = s::derivs(sf, u, v, 1);
        let (su, sv) = (dd[1][0], dd[0][1]);
        let f3 = sub(sub(dd[0][0], o), mul(d, t));
        let res = len(f3);
        if res < 1e-11 * size {
            break;
        }
        let c3 = mul(d, -1.0);
        let b = mul(f3, -1.0);
        let det = dot(su, cross(sv, c3));
        if !(det.abs() > 1e-13 * len(su) * len(sv)) {
            return None;
        }
        let x1 = dot(b, cross(sv, c3)) / det;
        let x2 = dot(su, cross(b, c3)) / det;
        let x3 = dot(su, cross(sv, b)) / det;
        let mut kk = 1.0;
        let (mut un, mut vn, mut tn) = (u, v, t);
        for h in 0..6 {
            un = clamp_to(u + x1 * kk, du.0, du.1);
            vn = clamp_to(v + x2 * kk, dv.0, dv.1);
            tn = t + x3 * kk;
            if r0(s::point(sf, un, vn), tn) <= res * (1.0 + 1e-12) || h == 5 {
                break;
            }
            kk /= 2.0;
        }
        let moved = (un - u).abs() + (vn - v).abs() + (tn - t).abs() / size;
        u = un;
        v = vn;
        t = tn;
        if moved < 1e-16 {
            break;
        }
    }
    let p = s::point(sf, u, v);
    let res = len(sub(sub(p, o), mul(d, t)));
    if !(res < 1e-8 * size) {
        return None;
    }
    Some(Hit { u, v, t, point: p, normal: s::normal(sf, u, v) })
}

/// The coarse mesh a surface's ray seeds come from.
#[derive(Clone, Debug)]
pub struct Mesh {
    pub size: f64,
    pos: Vec<P3>,
    uvs: Vec<[f64; 2]>,
    idx: Vec<u32>,
}

fn uniq(ks: &[f64]) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for x in ks {
        if !out.iter().any(|y| y == x || (y.is_nan() && x.is_nan())) {
            out.push(*x);
        }
    }
    out
}

/// `seedMesh(s)`: at least 12 steps per knot span each way.
pub fn seed_mesh(sf: &Surface) -> Mesh {
    let size = s::size(sf);
    let grid = |ks: &[f64], a: f64, b: f64| -> Vec<f64> {
        let mut u = vec![a];
        let mut kk: Vec<f64> = uniq(ks).into_iter().filter(|x| *x > a && *x < b).collect();
        kk.push(b);
        js::sort_by(&mut kk, |x, y| x - y);
        let per = js::max(12.0, (48.0 / kk.len() as f64).ceil()) as usize;
        let mut p0 = a;
        for x in &kk {
            for i in 1..=per {
                u.push(p0 + (x - p0) * i as f64 / per as f64);
            }
            p0 = *x;
        }
        u
    };
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    let m = s::tessellate_with(sf, grid(&sf.knots_u, ua, ub), grid(&sf.knots_v, va, vb), false);
    Mesh { size, pos: m.positions, uvs: m.uvs, idx: m.indices }
}

struct Seed {
    u: f64,
    v: f64,
    t: f64,
}
fn seed_hits(mesh: &Mesh, o: P3, d: P3) -> Vec<Seed> {
    let mut out = Vec::new();
    let mut kk = 0;
    while kk + 2 < mesh.idx.len() {
        let (a, b, cc) = (mesh.idx[kk] as usize, mesh.idx[kk + 1] as usize, mesh.idx[kk + 2] as usize);
        kk += 3;
        let a0 = mesh.pos[a];
        let e1 = sub(mesh.pos[b], a0);
        let e2 = sub(mesh.pos[cc], a0);
        let pv = cross(d, e2);
        let det = dot(e1, pv);
        if det.abs() < 1e-14 * len(e1) * len(e2) {
            continue;
        }
        let tv = sub(o, a0);
        let w1 = dot(tv, pv) / det;
        if w1 < -0.06 || w1 > 1.06 {
            continue;
        }
        let qv = cross(tv, e1);
        let w2 = dot(d, qv) / det;
        if w2 < -0.06 || w1 + w2 > 1.06 {
            continue;
        }
        let t = dot(e2, qv) / det;
        let w0 = 1.0 - w1 - w2;
        out.push(Seed {
            u: w0 * mesh.uvs[a][0] + w1 * mesh.uvs[b][0] + w2 * mesh.uvs[cc][0],
            v: w0 * mesh.uvs[a][1] + w1 * mesh.uvs[b][1] + w2 * mesh.uvs[cc][1],
            t,
        });
    }
    out
}

/// `rayHit(s, origin, dir, uv0, { trim, mesh })`: the hits of the LINE origin + t·dir with the surface (t of either sign, nearest first).
/// With `uv0` Newton starts there and gives at most one hit.
pub fn ray_hit(
    sf: &Surface,
    origin: P3,
    dir: P3,
    uv0: Option<[f64; 2]>,
    trim: Option<&Trim>,
    mesh: Option<&Mesh>,
) -> Result<Vec<Hit>, Fail> {
    let d = norm(dir);
    let size = mesh.map_or_else(|| s::size(sf), |m| m.size);
    if !(len(d) > 0.5) {
        return Err(fail("nurbs.err.project_dir"));
    }
    let mut hits: Vec<Hit> = Vec::new();
    if let Some(uv) = uv0 {
        let t0 = dot(sub(s::point(sf, uv[0], uv[1]), origin), d);
        if let Some(h) = newton(sf, origin, d, uv[0], uv[1], t0, size) {
            hits.push(h);
        }
    } else {
        let own;
        let m = match mesh {
            Some(m) => m,
            None => {
                own = seed_mesh(sf);
                &own
            }
        };
        for sd in seed_hits(m, origin, d) {
            if let Some(h) = newton(sf, origin, d, sd.u, sd.v, sd.t, size) {
                if !hits.iter().any(|x| dist(x.point, h.point) < 1e-7 * size) {
                    hits.push(h);
                }
            }
        }
        js::sort_by(&mut hits, |a, b| a.t - b.t);
    }
    Ok(match trim {
        Some(_) => hits.into_iter().filter(|h| tr::contains(sf, trim, h.u, h.v)).collect(),
        None => hits,
    })
}

// ------------------------------------------------------------------------------------------------ tracing

/// The nearest point of the surface to p that is a true foot (not clamped to the border), or `None`.
fn foot(sf: &Surface, p: P3, uv0: Option<[f64; 2]>, size: f64) -> Option<Hit> {
    let (u, v, pt, _) = s::closest_point(sf, p, uv0.map(|a| (a[0], a[1])));
    let dd = s::derivs(sf, u, v, 1);
    let q = sub(p, pt);
    let l = len(q);
    if l > 1e-9 * size {
        for t in [dd[1][0], dd[0][1]] {
            let lt = len(t);
            if lt > 0.0 && dot(q, t).abs() / (lt * l) > 2e-3 {
                return None;
            }
        }
    }
    Some(Hit { u, v, t: 0.0, point: pt, normal: s::normal(sf, u, v) })
}

fn sample_params(curve: &Curve, tol: f64, size: f64) -> Vec<f64> {
    let (a, b) = c::domain(curve);
    let mut set: Vec<f64> = c::tessellate(curve, tol / 4.0, 4096).params;
    let n = 128;
    for i in 0..=n {
        set.push(a + (b - a) * f64::from(i) / f64::from(n));
    }
    let mut ts = uniq(&set);
    js::sort_by(&mut ts, |x, y| x - y);
    let mut out = vec![ts[0]];
    let mut i = 1;
    while i < ts.len() && out.len() < 6000 {
        let p = c::point(curve, ts[i - 1]);
        let q = c::point(curve, ts[i]);
        let n = js::min(40.0, js::max(1.0, (dist(p, q) / (size / 200.0)).ceil()));
        let mut kk = 1.0;
        while kk <= n {
            out.push(ts[i - 1] + (ts[i] - ts[i - 1]) * kk / n);
            kk += 1.0;
        }
        i += 1;
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Project,
    Pull,
}

struct Own<'a> {
    s: &'a Surface,
    into: &'a dyn Fn(&Hit) -> Hit,
}

struct TraceOpts<'a> {
    mode: Mode,
    dir: P3,
    tol: f64,
    both: bool,
    size: Option<f64>,
    on_face: Option<&'a dyn Fn(f64, f64) -> bool>,
    own: Option<Own<'a>>,
}

struct Run {
    pts: Vec<(f64, Hit)>,
    start_at: usize,
    end_at: Option<usize>,
}

struct Tr<'a> {
    curve: &'a Curve,
    sf: &'a Surface,
    trim: Option<&'a Trim>,
    mode: Mode,
    d: P3,
    both: bool,
    size: f64,
    lim: f64,
    meshes: RefCell<[Option<Mesh>; 2]>,
    silhouette: Cell<bool>,
}

impl Tr<'_> {
    fn in_trim(&self, h: &Hit) -> bool {
        self.trim.is_none() || tr::contains(self.sf, self.trim, h.u, h.v)
    }
    fn tiny(&self, h: &Hit) -> bool {
        dot(h.normal, self.d).abs() < SILHOUETTE
    }
    /// Global candidates of one sample on a surface (`which`: 0 the traced one, 1 the surface given): the hits and whether the
    /// sample reaches the surface (silhouette hits included).
    fn hits_on(&self, which: usize, srf: &Surface, p: P3, prev: Option<&Hit>) -> (Vec<Hit>, bool) {
        if self.mode == Mode::Pull {
            let h = foot(srf, p, prev.map(|h| [h.u, h.v]), self.size);
            let met = h.as_ref().is_some_and(|h| self.in_trim(h));
            return (if met { h.into_iter().collect() } else { Vec::new() }, met);
        }
        {
            let mut m = self.meshes.borrow_mut();
            if m[which].is_none() {
                m[which] = Some(seed_mesh(srf));
            }
        }
        let hits_all = {
            let m = self.meshes.borrow();
            ray_hit(srf, p, self.d, None, self.trim, m[which].as_ref()).unwrap_or_default()
        };
        let hits: Vec<Hit> = if self.both {
            hits_all
        } else {
            match hits_all.iter().find(|h| h.t >= -1e-9 * self.size) {
                Some(n) => vec![n.clone()],
                None => Vec::new(),
            }
        };
        let met = !hits.is_empty();
        let kept = hits
            .into_iter()
            .filter(|h| {
                if self.tiny(h) {
                    self.silhouette.set(true);
                    false
                } else {
                    true
                }
            })
            .collect();
        (kept, met)
    }
    fn global(&self, t: f64, prev: Option<&Hit>) -> Vec<Hit> {
        self.hits_on(0, self.sf, c::point(self.curve, t), prev).0
    }
    /// A candidate that continues the hit h at curve parameter t.
    fn warm(&self, t: f64, h: &Hit) -> Option<Hit> {
        let p = c::point(self.curve, t);
        if self.mode == Mode::Pull {
            let cc = foot(self.sf, p, Some([h.u, h.v]), self.size)?;
            return if self.in_trim(&cc) && dist(cc.point, h.point) <= self.lim { Some(cc) } else { None };
        }
        let cc = ray_hit(self.sf, p, self.d, Some([h.u, h.v]), None, None).ok()?.into_iter().next()?;
        if !self.in_trim(&cc) || self.tiny(&cc) || dist(cc.point, h.point) > self.lim || (!self.both && cc.t < -1e-9 * self.size) {
            return None;
        }
        Some(cc)
    }
    fn bisect(&self, good: &(f64, Hit), t_bad: f64) -> (f64, Hit) {
        let (mut lo, mut hl, mut hi) = (good.0, good.1.clone(), t_bad);
        for _ in 0..44 {
            let m = (lo + hi) / 2.0;
            match self.warm(m, &hl) {
                Some(cc) => {
                    lo = m;
                    hl = cc;
                }
                None => hi = m,
            }
        }
        (lo, hl)
    }
    fn rec(&self, p: &(f64, Hit), q: &(f64, Hit), depth: u32, tol: f64, out: &mut Vec<(f64, Hit)>) {
        if depth > 9 || dist(p.1.point, q.1.point) < tol / 20.0 {
            return;
        }
        let tm = (p.0 + q.0) / 2.0;
        let Some(cc) = self.warm(tm, &p.1) else { return };
        if dist(cc.point, q.1.point) > self.lim {
            return;
        }
        if dist(mul(add(p.1.point, q.1.point), 0.5), cc.point) <= tol / 4.0 {
            return;
        }
        let m = (tm, cc);
        self.rec(p, &m, depth + 1, tol, out);
        out.push(m.clone());
        self.rec(&m, q, depth + 1, tol, out);
    }
}

/// One traced piece: the fitted curve, the run in the surface's parameters, its largest distance to the surface.
#[derive(Clone, Debug)]
pub struct Piece {
    pub curve: Curve,
    pub uv: Vec<[f64; 2]>,
    pub deviation: f64,
    pub closed: bool,
    pub points: usize,
}

/// What `projectCurve` / `pullCurve` give back.
#[derive(Clone, Debug)]
pub struct Traced {
    pub pieces: Vec<Piece>,
    pub silhouette: bool,
    pub samples: usize,
    /// mm of the pieces that lie off the face (`whole` and `beyond` only).
    pub off: Option<f64>,
    pub extent: Option<String>,
    /// How many borders were carried on (`beyond`); `None` for `whole` and `edge`.
    pub borders: Option<usize>,
}

fn trace(curve: &Curve, sf: &Surface, trim: Option<&Trim>, o: &TraceOpts) -> Result<Traced, Fail> {
    let tol = o.tol;
    let size = o.size.unwrap_or_else(|| s::size(sf));
    let d = if o.mode == Mode::Project { norm(o.dir) } else { [0.0; 3] };
    if o.mode == Mode::Project && !(len(d) > 0.5) {
        return Err(fail("nurbs.err.project_dir"));
    }
    let lim0 = STEP * size;
    let ts = sample_params(curve, tol, size);
    let mut lim = lim0;
    // carried on, a curve can be far longer than the surface given: its samples (their number is capped) then lie further apart
    // than STEP allows, and one step of the curve is still not another sheet
    if o.own.is_some() {
        let mut m = 0.0;
        for i in 1..ts.len() {
            m = js::max(m, dist(c::point(curve, ts[i - 1]), c::point(curve, ts[i])));
        }
        lim = js::max(lim, 2.0 * m);
    }
    let t =
        Tr { curve, sf, trim, mode: o.mode, d, both: o.both, size, lim, meshes: RefCell::new([None, None]), silhouette: Cell::new(false) };
    let (e0s, e0e) = c::ends_of(curve);
    let closed_curve = dist(e0s, e0e) <= js::max(1e-9 * size, tol / 100.0);
    let n = ts.len();
    let mut chosen: Option<Vec<Vec<Hit>>> = None;
    if let Some(own) = &o.own {
        let mut prev: Option<Hit> = None;
        let mut mine: Vec<(Vec<Hit>, bool)> = Vec::new();
        for tt in &ts {
            let (hits, met) = t.hits_on(1, own.s, c::point(curve, *tt), prev.as_ref());
            prev = hits.first().cloned(); // the next foot is sought from here, in the parameters of the surface given
            mine.push((hits.iter().map(|h| (own.into)(h)).collect(), met));
        }
        if o.both {
            chosen = Some(
                ts.iter()
                    .enumerate()
                    .map(|(i, tt)| {
                        let mut v0 = mine[i].0.clone();
                        v0.extend(
                            t.global(*tt, None).into_iter().filter(|h| !mine[i].0.iter().any(|m| dist(m.point, h.point) < 1e-7 * size)),
                        );
                        v0
                    })
                    .collect(),
            );
        } else {
            let mut best: Vec<Option<Hit>> = mine.iter().map(|x| x.0.first().cloned()).collect();
            let away = |h: &Hit, p: P3| if o.mode == Mode::Pull { dist(h.point, p) } else { h.t };
            // the piece carried on from a neighbour: where the sample misses the surface given, or passes over it on the way (nearer)
            let carry = |best: &mut Vec<Option<Hit>>, i: usize, j: usize| {
                let Some(bj) = best[j].clone() else { return };
                if best[i].is_none() && mine[i].1 {
                    return;
                }
                let cc = t.warm(ts[i], &bj);
                let p = c::point(curve, ts[i]);
                if let Some(cc) = cc {
                    if best[i].as_ref().is_none_or(|bi| away(&cc, p) < away(bi, p) - 1e-7 * size) {
                        best[i] = Some(cc);
                    }
                }
            };
            // round a closed curve the last sample and the first are one point: the passes go on past it (twice round, to reach
            // everywhere), or the two ends of one loop could be left on two sheets
            let mut round = if closed_curve { 2 } else { 1 };
            while round > 0 {
                for i in (if closed_curve { 0 } else { 1 })..n {
                    carry(&mut best, i, if i > 0 { i - 1 } else { n - 2 });
                }
                let mut i = if closed_curve { n as i64 - 1 } else { n as i64 - 2 };
                while i >= 0 {
                    let iu = i as usize;
                    carry(&mut best, iu, if iu < n - 1 { iu + 1 } else { 1 });
                    i -= 1;
                }
                round -= 1;
            }
            let mut prev: Option<Hit> = None;
            let mut ch: Vec<Vec<Hit>> = Vec::new();
            for (i, tt) in ts.iter().enumerate() {
                let h: Vec<Hit> = if let Some(b) = &best[i] {
                    vec![b.clone()]
                } else if mine[i].1 {
                    Vec::new()
                } else {
                    t.global(*tt, prev.as_ref())
                };
                prev = h.first().cloned();
                ch.push(h);
            }
            chosen = Some(ch);
        }
    }
    let mut runs: Vec<Run> = Vec::new();
    let mut active: Vec<usize> = Vec::new();
    let mut prev_hit: Option<Hit> = None;
    for (i, tt) in ts.iter().enumerate() {
        let cands: Vec<Hit> = match &chosen {
            Some(ch) => ch[i].clone(),
            None => t.global(*tt, prev_hit.as_ref()),
        };
        prev_hit = cands.first().cloned();
        let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
        for (ri, rid) in active.iter().enumerate() {
            for (ci, cc) in cands.iter().enumerate() {
                let last = &runs[*rid].pts[runs[*rid].pts.len() - 1].1;
                let dd = dist(last.point, cc.point);
                if dd <= t.lim {
                    pairs.push((dd, ri, ci));
                }
            }
        }
        js::sort_by(&mut pairs, |x, y| x.0 - y.0);
        let mut used_r = vec![false; active.len()];
        let mut used_c = vec![false; cands.len()];
        for (_, ri, ci) in &pairs {
            if !used_r[*ri] && !used_c[*ci] {
                used_r[*ri] = true;
                used_c[*ci] = true;
                runs[active[*ri]].pts.push((*tt, cands[*ci].clone()));
            }
        }
        for ri in (0..active.len()).rev() {
            if !used_r[ri] {
                runs[active[ri]].end_at = Some(i);
                active.remove(ri);
            }
        }
        for (ci, cc) in cands.iter().enumerate() {
            if !used_c[ci] {
                runs.push(Run { pts: vec![(*tt, cc.clone())], start_at: i, end_at: None });
                active.push(runs.len() - 1);
            }
        }
    }
    // ends: bisect towards the next sample (the break) from the last good one
    for r in &mut runs {
        if let Some(e_at) = r.end_at {
            let e = t.bisect(&r.pts[r.pts.len() - 1], ts[e_at]);
            if e.0 > r.pts[r.pts.len() - 1].0 {
                r.pts.push(e);
            }
        }
        if r.start_at > 0 {
            let e = t.bisect(&r.pts[0], ts[r.start_at - 1]);
            if e.0 < r.pts[0].0 {
                r.pts.insert(0, e);
            }
        }
    }
    // between two hits the curve may bow away from the chord more than tol / 4: add the hit at the middle where it does
    for r in &mut runs {
        let mut fine = vec![r.pts[0].clone()];
        for i in 1..r.pts.len() {
            let mut out: Vec<(f64, Hit)> = Vec::new();
            t.rec(&r.pts[i - 1], &r.pts[i], 0, tol, &mut out);
            fine.extend(out);
            fine.push(r.pts[i].clone());
        }
        r.pts = fine;
    }
    // a closed curve whose run is cut at the curve's own start: join the two ends; whole or carried on, only where they do meet
    let meets = |p: &(f64, Hit), q: &(f64, Hit)| o.on_face.is_none() || dist(p.1.point, q.1.point) <= js::max(tol, 1e-6 * size);
    let mut list: Vec<(Option<usize>, Vec<(f64, Hit)>, bool)> =
        runs.iter().enumerate().map(|(i, r)| (Some(i), r.pts.clone(), r.start_at == 0 && r.end_at.is_none())).collect();
    if closed_curve {
        let first = runs.iter().position(|r| r.start_at == 0);
        let last = first.and_then(|fi| runs.iter().position(|r| r.end_at.is_none() && meets(&r.pts[r.pts.len() - 1], &runs[fi].pts[0])));
        if let (Some(fi), Some(li)) = (first, last) {
            if fi != li {
                let mut merged = runs[li].pts.clone();
                merged.extend(runs[fi].pts.iter().skip(1).cloned());
                list.retain(|x| x.0 != Some(fi) && x.0 != Some(li));
                list.push((None, merged, false));
            }
        }
    }
    let mut pieces: Vec<Piece> = Vec::new();
    let mut off = 0.0;
    for (_, pts, whole) in &list {
        let mut pp: Vec<P3> = pts.iter().map(|x| x.1.point).collect();
        let mut length = 0.0;
        for i in 1..pp.len() {
            length += dist(pp[i - 1], pp[i]);
        }
        if pp.len() < 2 || length < 2.0 * tol {
            continue;
        }
        let closed = closed_curve && ((*whole && meets(&pts[pts.len() - 1], &pts[0])) || dist(pp[0], pp[pp.len() - 1]) <= tol / 100.0);
        if closed {
            let l = pp.len();
            pp[l - 1] = pp[0];
        }
        let uv: Vec<[f64; 2]> = pts.iter().map(|x| [x.1.u, x.1.v]).collect();
        let (fc, dev) = fit_run(sf, &pp, &uv, tol)?;
        pieces.push(Piece { curve: fc, uv, deviation: dev, closed, points: pp.len() });
        if let Some(on) = o.on_face {
            off += off_face(sf, pts, on);
        }
    }
    Ok(Traced { pieces, silhouette: t.silhouette.get(), samples: n, off: o.on_face.map(|_| off), extent: None, borders: None })
}

/// Fit a run of points on the surface; measure the fitted curve's distance to the surface; refit tighter until within tol.
fn fit_run(sf: &Surface, pp: &[P3], uv: &[[f64; 2]], tol: f64) -> Result<(Curve, f64), Fail> {
    let mut ft = tol / 2.0;
    let mut best: Option<(Curve, f64)> = None;
    for _ in 0..5 {
        let (fc, _) = f::curve_from_polyline(pp, ft, std::f64::consts::PI / 6.0).map_err(fail)?;
        let n = js::min(1500.0, js::max(64.0, 8.0 * fc.cvs.len() as f64)) as usize;
        let (a, b) = c::domain(&fc);
        let mut dev = 0.0;
        for i in 0..=n {
            let q = c::point(&fc, a + (b - a) * i as f64 / n as f64);
            let (mut bj, mut bd) = (0usize, f64::INFINITY);
            for (j, p) in pp.iter().enumerate() {
                let dd = dist(*p, q);
                if dd < bd {
                    bd = dd;
                    bj = j;
                }
            }
            let (_, _, _, dd) = s::closest_point(sf, q, Some((uv[bj][0], uv[bj][1])));
            if dd > dev {
                dev = dd;
            }
        }
        best = Some((fc, dev));
        if dev <= tol {
            break;
        }
        ft /= 3.0;
    }
    best.ok_or_else(|| fail("nurbs.err.cv_count"))
}

/// mm of a run that lie off the face. Where a step crosses the face's border the crossing is bisected along the step, each trial
/// point put back on the surface from the end that is on the face.
fn off_face(srf: &Surface, pts: &[(f64, Hit)], on_face: &dyn Fn(f64, f64) -> bool) -> f64 {
    let mut off = 0.0;
    for i in 1..pts.len() {
        let (a, b) = (&pts[i - 1].1, &pts[i].1);
        let (in_a, in_b) = (on_face(a.u, a.v), on_face(b.u, b.v));
        if in_a && in_b {
            continue;
        }
        let mut share = 1.0;
        if in_a != in_b {
            let (p, q) = if in_a { (a, b) } else { (b, a) }; // p is the end on the face
            let (mut lo, mut hi) = (0.0, 1.0);
            for _ in 0..20 {
                let m = (lo + hi) / 2.0;
                let (ru, rv, _, _) = s::closest_point(srf, lerp(p.point, q.point, m), Some((p.u, p.v)));
                if on_face(ru, rv) {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            share = 1.0 - lo;
        }
        off += share * dist(a.point, b.point);
    }
    off
}

/// Is there anything past this edge? Not when it meets the opposite one (closed that way) or is drawn together to a point (a pole).
fn is_border(sf: &Surface, edge: &str, size: f64) -> Result<bool, Fail> {
    let e = s::edge_params(sf, edge).map_err(fail)?;
    let other = format!("{}{}", &edge[..1], if &edge[1..] == "0" { "1" } else { "0" });
    let at = |name: &str, kk: f64| -> Result<P3, Fail> {
        let q = s::edge_params(sf, name).map_err(fail)?;
        let (u, v) = s::edge_uv(sf, name, q.a + (q.b - q.a) * kk / 8.0).map_err(fail)?;
        Ok(s::point(sf, u, v))
    };
    let (fu, fv) = s::edge_uv(sf, edge, e.a).map_err(fail)?;
    let first = s::point(sf, fu, fv);
    let (mut closed, mut pole) = (true, true);
    for kk in 0..=8 {
        let p = at(edge, f64::from(kk))?;
        if dist(p, at(&other, f64::from(kk))?) > 1e-7 * size {
            closed = false;
        }
        if dist(p, first) > 1e-7 * size {
            pole = false;
        }
    }
    Ok(!closed && !pole)
}

/// The net with the span past the last joint in standard form (equal weights at its two ends): the same shape with another parameter.
fn standard_end(sf: &Surface, edge: &str) -> Surface {
    if sf.w.is_none() {
        return sf.clone();
    }
    let u = edge.starts_with('u');
    let mut h = s::hgrid(sf);
    let n = if u { h.len() } else { h[0].len() };
    let p = if u { sf.deg_u } else { sf.deg_v };
    let at = |kk: usize| if edge.ends_with('1') { n - 1 - p + kk } else { p - kk };
    let weight = |h: &Vec<Vec<[f64; 4]>>, kk: usize| if u { h[at(kk)][0][3] } else { h[0][at(kk)][3] };
    let cc = (weight(&h, 0) / weight(&h, p)).jpow(1.0 / p as f64);
    for kk in 1..=p {
        let m = if u { h[0].len() } else { h.len() };
        for i in 0..m {
            let (a, b) = if u { (at(kk), i) } else { (i, at(kk)) };
            let f = cc.jpow(kk as f64);
            h[a][b] = h[a][b].map(|x| x * f);
        }
    }
    s::from_h_grid(sf.deg_u, sf.deg_v, &sf.knots_u, &sf.knots_v, &h)
}

/// Does the added part [lo, hi] double back on itself? Looked for along lines across the whole strip.
fn folds_back(sf: &Surface, edge: &str, lo: f64, hi: f64, at: f64, size: f64) -> bool {
    let u = edge.starts_with('u');
    let mut ks = vec![lo];
    ks.extend(uniq(if u { &sf.knots_u } else { &sf.knots_v }).into_iter().filter(|x| *x > lo && *x < hi));
    ks.push(hi);
    let across = uniq(if u { &sf.knots_v } else { &sf.knots_u });
    let mut lines: Vec<f64> = vec![at];
    for i in 0..across.len().saturating_sub(1) {
        for kk in 0..9 {
            lines.push(across[i] + (across[i + 1] - across[i]) * f64::from(kk) / 8.0);
        }
    }
    let lines = uniq(&lines);
    lines.iter().any(|other| {
        let (mut from, mut last): (Option<P3>, Option<P3>) = (None, None);
        for i in 1..ks.len() {
            for kk in 0..=16 {
                let x = ks[i - 1] + (ks[i] - ks[i - 1]) * f64::from(kk) / 16.0;
                let p = if u { s::point(sf, x, *other) } else { s::point(sf, *other, x) };
                let Some(fr) = from else {
                    from = Some(p);
                    continue;
                };
                let step = sub(p, fr);
                if !(len(step) > 1e-7 * size) {
                    continue; // a side drawn to a point moves nowhere
                }
                if last.is_some_and(|l| dot(l, step) < 0.0) {
                    return true;
                }
                last = Some(step);
                from = Some(p);
            }
        }
        false
    })
}

/// Still a surface to work with? Every extension squeezes the older spans together, until after many long ones their knots run out of
/// digits; and a conic carried past the point where it goes off to infinity gets weights of zero or less.
fn sound(sf: &Surface) -> bool {
    sf.w.as_ref().is_none_or(|w| w.iter().all(|row| row.iter().all(|x| *x > 0.0)))
        && [&sf.knots_u, &sf.knots_v].iter().all(|kn| {
            let span = kn[kn.len() - 1] - kn[0];
            kn.iter().enumerate().all(|(i, x)| i == 0 || *x == kn[i - 1] || x - kn[i - 1] > 1e-9 * span)
        })
}

/// One border carried on by reach mm with `extend`, measured at share `at` of the other direction, in equal steps where one go cannot
/// get there. `None` when the surface cannot be carried on that far without falling short, breaking or doubling back.
fn carry_edge(sf: &Surface, edge: &str, reach: f64, at: f64, size: f64) -> Option<(Surface, Vec<f64>)> {
    for n in [1usize, 2, 3, 4, 6, 8, 12, 16] {
        let step = reach / n as f64;
        let mut joints: Vec<f64> = Vec::new();
        let mut w = sf.clone();
        while joints.len() < n {
            let src = if joints.is_empty() { w.clone() } else { standard_end(&w, edge) };
            let Ok((out, length, joint)) = k::extend_at(&src, edge, step, at) else { break };
            if !((length - step).abs() <= 1e-6 * step) || !sound(&out) {
                break;
            }
            w = out;
            joints.push(joint);
        }
        if joints.len() == n {
            let zero = edge.ends_with('0');
            let kept = joints.iter().fold(if zero { 0.0 } else { 1.0 }, |x, j| if zero { j + x * (1.0 - j) } else { x * j });
            return if folds_back(&w, edge, if zero { 0.0 } else { kept }, if zero { kept } else { 1.0 }, at, size) {
                None
            } else {
                Some((w, joints))
            };
        }
    }
    None
}

/// What `carriedOn` gives: the copy, where the surface given lies in the copy's parameters, how many borders were carried on.
#[derive(Clone, Debug)]
pub struct Carried {
    pub surface: Surface,
    pub box_: [[f64; 2]; 2],
    pub borders: usize,
}

/// `carriedOn(s, reach)`: a copy of the surface carried on past each of its borders by reach mm.
pub fn carried_on(sf: &Surface, reach: f64) -> Result<Carried, Fail> {
    if !(reach > 0.0 && reach.is_finite()) {
        return Err(fail("nurbs.err.length"));
    }
    let reach_fail = || Fail::with("nurbs.err.project_reach", vec![("reach", FailVar::Num(reach))]);
    let size = s::size(sf);
    let mut bx = [[0.0, 1.0], [0.0, 1.0]];
    let mut w = s::reparam(sf, (0.0, 1.0), (0.0, 1.0));
    let mut borders = 0;
    for edge in crate::nurbs_continuity::EDGES {
        if !is_border(sf, edge, size)? {
            continue;
        }
        let u = edge.starts_with('u');
        let cross = bx[if u { 1 } else { 0 }];
        let end = bx[if u { 0 } else { 1 }][usize::from(!edge.ends_with('0'))];
        // measured along the middle of the surface given, the other way, or a quarter in from one side where the middle of this
        // border is a single point (a waist drawn to a point)
        let mids: Vec<f64> = [0.5, 0.25, 0.75].iter().map(|f| cross[0] + f * (cross[1] - cross[0])).collect();
        let at = mids
            .iter()
            .copied()
            .find(|x| {
                let dd = s::derivs(&w, if u { end } else { *x }, if u { *x } else { end }, 1);
                len(if u { dd[1][0] } else { dd[0][1] }) > 1e-9 * size
            })
            .unwrap_or(mids[0]);
        let (nw, joints) = carry_edge(&w, edge, reach, at, size).ok_or_else(reach_fail)?;
        w = nw;
        borders += 1;
        // the extension takes the domain [0, 1] again: move the box of the surface given along with each joint
        let b = &mut bx[if u { 0 } else { 1 }];
        for j in &joints {
            for kk in 0..2 {
                b[kk] = if edge.ends_with('0') { j + b[kk] * (1.0 - j) } else { b[kk] * j };
            }
        }
    }
    // the copy must still be the surface given where the two overlap: a long reach that lost digits on the way is refused
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    for i in 0..=8 {
        for j in 0..=8 {
            let (fi, fj) = (f64::from(i), f64::from(j));
            let a = s::point(sf, ua + (ub - ua) * fi / 8.0, va + (vb - va) * fj / 8.0);
            let b = s::point(&w, bx[0][0] + (bx[0][1] - bx[0][0]) * fi / 8.0, bx[1][0] + (bx[1][1] - bx[1][0]) * fj / 8.0);
            if !(dist(a, b) <= 1e-6 * size) {
                return Err(reach_fail());
            }
        }
    }
    Ok(Carried { surface: w, box_: bx, borders })
}

/// The options of [`project_curve`] and [`pull_curve`].
#[derive(Clone, Debug)]
pub struct ProjectOpts {
    pub dir: P3,
    pub tol: f64,
    pub both: bool,
    pub extent: String,
    pub reach: f64,
}
impl Default for ProjectOpts {
    fn default() -> Self {
        ProjectOpts { dir: [0.0, 0.0, -1.0], tol: 0.01, both: false, extent: "edge".to_string(), reach: 10.0 }
    }
}

/// Trace over what `extent` asks for, and measure how much of the result lies off the face.
fn trace_to(curve: &Curve, sf: &Surface, trim: Option<&Trim>, mode: Mode, o: &ProjectOpts) -> Result<Traced, Fail> {
    fn topts<'a>(
        mode: Mode,
        o: &ProjectOpts,
        on_face: Option<&'a dyn Fn(f64, f64) -> bool>,
        own: Option<Own<'a>>,
        size: Option<f64>,
    ) -> TraceOpts<'a> {
        TraceOpts { mode, dir: o.dir, tol: o.tol, both: o.both, size, on_face, own }
    }
    if o.extent == "edge" {
        return trace(curve, sf, trim, &topts(mode, o, None, None, None));
    }
    if !EXTENTS.contains(&o.extent.as_str()) {
        return Err(fail("nurbs.err.project_extent"));
    }
    let far = if o.extent == "beyond" { Some(carried_on(sf, o.reach)?) } else { None };
    let (du, dv) = (s::domain_u(sf), s::domain_v(sf));
    // a parameter of the traced surface as one of the surface given (a hair outside its domain is its border)
    let back = |x: f64, ab: (f64, f64), bx: Option<[f64; 2]>| -> f64 {
        let y = match bx {
            Some(b) => ab.0 + (ab.1 - ab.0) * (x - b[0]) / (b[1] - b[0]),
            None => x,
        };
        let hair = 1e-9 * (ab.1 - ab.0);
        if y < ab.0 && y > ab.0 - hair {
            ab.0
        } else if y > ab.1 && y < ab.1 + hair {
            ab.1
        } else {
            y
        }
    };
    // an outer loop round the whole patch is no outer loop (as in trim.tessellate), and a point on a loop is on the face
    let face: Option<Trim> = match trim {
        Some(t) if t.outer.as_ref().is_some_and(|l| tr::whole_patch(sf, l)) => Some(Trim { outer: None, holes: t.holes.clone() }),
        Some(t) => Some(t.clone()),
        None => None,
    };
    let (hair_u, hair_v) = (1e-7 * (du.1 - du.0), 1e-7 * (dv.1 - dv.0));
    let bu = far.as_ref().map(|f| f.box_[0]);
    let bv = far.as_ref().map(|f| f.box_[1]);
    let on_face = move |u: f64, v: f64| -> bool {
        let x = back(u, du, bu);
        let y = back(v, dv, bv);
        if !(x >= du.0 && x <= du.1 && y >= dv.0 && y <= dv.1) {
            return false;
        }
        tr::contains(sf, face.as_ref(), x, y)
            || [[-1.0, -1.0], [-1.0, 1.0], [1.0, -1.0], [1.0, 1.0]]
                .iter()
                .any(|[i, j]| tr::contains(sf, face.as_ref(), x + i * hair_u, y + j * hair_v))
    };
    // a hit on the surface given, in the parameters of the copy carried on from it
    let into = |h: &Hit| -> Hit {
        let b = far.as_ref().map(|f| f.box_).unwrap_or([[0.0, 1.0], [0.0, 1.0]]);
        Hit {
            u: b[0][0] + (b[0][1] - b[0][0]) * (h.u - du.0) / (du.1 - du.0),
            v: b[1][0] + (b[1][1] - b[1][0]) * (h.v - dv.0) / (dv.1 - dv.0),
            ..h.clone()
        }
    };
    // runs are matched and sampled by the size of the surface given, so a long reach does not coarsen them
    let own = far.as_ref().map(|_| Own { s: sf, into: &into });
    let traced_on = far.as_ref().map_or(sf, |f| &f.surface);
    let mut r = trace(curve, traced_on, None, &topts(mode, o, Some(&on_face), own, Some(s::size(sf))))?;
    r.extent = Some(o.extent.clone());
    r.borders = far.as_ref().map(|f| f.borders);
    Ok(r)
}

/// `projectCurve(curve, s, trim, { dir, tol, both, extent, reach })`.
pub fn project_curve(curve: &Curve, sf: &Surface, trim: Option<&Trim>, o: &ProjectOpts) -> Result<Traced, Fail> {
    trace_to(curve, sf, trim, Mode::Project, o)
}

/// `pullCurve(curve, s, trim, { tol, extent, reach })`.
pub fn pull_curve(curve: &Curve, sf: &Surface, trim: Option<&Trim>, o: &ProjectOpts) -> Result<Traced, Fail> {
    trace_to(curve, sf, trim, Mode::Pull, o)
}
