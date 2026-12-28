//! nurbs/exact.js — cc-nurbs (0.12 KRN.1 phase 1; 0.17 s-3329 touching solids): EXACT Booleans on solids whose faces are planes,
//! cylinders, cones, spheres and tori (brep topology, analytic records). No triangles anywhere: curves are closed forms, every
//! in / out decision is made against the exact surfaces. Ported from `modelcraft-0.17.0/app/nurbs/exact.js`.
//!
//! Method (one rule for every case, the coplanar ones included): surfaces of both solids that are one surface become ONE surface; every
//! pair of faces whose boxes meet is looked at first (a pair with no closed-form intersection REFUSES the whole Boolean); curves are
//! the pairs' intersection curves cut to the parts inside both faces, curves that are one curve in space share ONE carrier whose end
//! points and crossings are vertices; the pieces between them (atoms) are classified by a sample a small clear distance off each side
//! (one ray against the other solid's exact faces); half-edges are chained into loops and the loops grouped into faces; the result is
//! checked (every edge used twice, Euler–Poincaré) and anything else refuses.
//!
//! The JS `throw RETRY` (a sentinel caught inside the module) is [`Ex::Retry`]; `analytic.Refuse` is [`Refuse`] in the `Err`.
//! The JS `Map` / `Set` iteration orders (insertion order) are kept with vectors.

use std::collections::{HashMap, HashSet};

use crate::js;
use crate::jsmath::JsMath;
use crate::nurbs_analytic::{self as a, ACurve, ASurf, CcOut, CcPoint, Refuse, SsOut, SurfKind, V3};
use crate::nurbs_brep::{self as br, Brep, Check, Edge, Face, Rec};

/// Distance tolerance as a share of the model's size (both solids' box diagonal).
pub const GEO_REL: f64 = 1e-9;
/// Vertices within SNAP x the distance tolerance are one vertex.
pub const SNAP: f64 = 4.0;
/// A feature smaller than SLIVER x the distance tolerance is refused, not guessed.
pub const SLIVER: f64 = 1e3;
const TAU: f64 = 2.0 * core::f64::consts::PI;
const PI: f64 = core::f64::consts::PI;
const FRACS: [f64; 8] = [0.5, 0.31, 0.73, 0.19, 0.61, 0.43, 0.87, 0.11];

type Bx = [f64; 6];

fn add(p: V3, q: V3) -> V3 {
    [p[0] + q[0], p[1] + q[1], p[2] + q[2]]
}
fn sub(p: V3, q: V3) -> V3 {
    [p[0] - q[0], p[1] - q[1], p[2] - q[2]]
}
fn mul(p: V3, t: f64) -> V3 {
    [p[0] * t, p[1] * t, p[2] * t]
}
fn dot(p: V3, q: V3) -> f64 {
    let mut t = 0.0;
    t += p[0] * q[0];
    t += p[1] * q[1];
    t += p[2] * q[2];
    t
}
fn len(p: V3) -> f64 {
    dot(p, p).sqrt()
}
fn dist(p: V3, q: V3) -> f64 {
    let mut t = 0.0;
    for i in 0..3 {
        let d = p[i] - q[i];
        t += d * d;
    }
    t.sqrt()
}
fn cross(p: V3, q: V3) -> V3 {
    crate::nurbs_vec::cross(p, q)
}
fn norm(p: V3) -> V3 {
    let l = len(p);
    if l > 1e-300 { mul(p, 1.0 / l) } else { [0.0; 3] }
}
fn comb(p: V3, s: f64, q: V3, t: f64) -> V3 {
    [p[0] * s + q[0] * t, p[1] * s + q[1] * t, p[2] * s + q[2] * t]
}
fn modt(x: f64) -> f64 {
    x - TAU * (x / TAU).floor()
}
fn dirs() -> [V3; 8] {
    [
        [0.5377, 0.2683, 0.7993],
        [-0.3015, 0.9045, 0.3015],
        [0.8018, -0.5345, 0.2673],
        [0.1231, 0.4924, -0.8616],
        [-0.6644, -0.2215, 0.7137],
        [0.2357, -0.9428, -0.2357],
        [-0.9113, 0.3417, -0.2296],
        [0.4472, 0.7155, 0.5367],
    ]
    .map(norm)
}

fn box_join(b0: &mut Bx, b1: &Bx) {
    for k in 0..3 {
        if b1[k] < b0[k] {
            b0[k] = b1[k];
        }
        if b1[k + 3] > b0[k + 3] {
            b0[k + 3] = b1[k + 3];
        }
    }
}
fn box_meet(p: &Bx, q: &Bx, s: f64) -> bool {
    p[0] <= q[3] + s && q[0] <= p[3] + s && p[1] <= q[4] + s && q[1] <= p[4] + s && p[2] <= q[5] + s && q[2] <= p[5] + s
}
fn box_has(b: &Bx, p: V3, s: f64) -> bool {
    p[0] >= b[0] - s && p[0] <= b[3] + s && p[1] >= b[1] - s && p[1] <= b[4] + s && p[2] >= b[2] - s && p[2] <= b[5] + s
}
/// `rayBox`: does the ray p + t d (t >= 0) meet the box grown by s.
pub fn ray_box(p: V3, d: V3, b: &Bx, s: f64) -> bool {
    let mut t0 = f64::NEG_INFINITY;
    let mut t1 = f64::INFINITY;
    for k in 0..3 {
        if d[k].abs() < 1e-300 {
            if p[k] < b[k] - s || p[k] > b[k + 3] + s {
                return false;
            }
            continue;
        }
        let mut x = (b[k] - s - p[k]) / d[k];
        let mut c = (b[k + 3] + s - p[k]) / d[k];
        if x > c {
            std::mem::swap(&mut x, &mut c);
        }
        if x > t0 {
            t0 = x;
        }
        if c < t1 {
            t1 = c;
        }
        if t0 > t1 {
            return false;
        }
    }
    t1 >= 0.0
}

/// An internal error: the JS RETRY sentinel, or a refusal.
#[derive(Debug)]
enum Ex {
    Retry,
    Ref(Refuse),
}
impl From<Refuse> for Ex {
    fn from(r: Refuse) -> Ex {
        Ex::Ref(r)
    }
}
type R<T> = Result<T, Ex>;

fn rf<T>(why: &str, at: &str) -> R<T> {
    Err(Ex::Ref(Refuse { why: why.to_string(), vars: vec![("at".to_string(), at.to_string())] }))
}

/// What `boolean` gives back.
#[derive(Clone, Debug)]
pub struct ExStats {
    pub check: Check,
    pub carriers: usize,
    pub atoms: usize,
    pub cut: usize,
    pub touches: usize,
}

#[derive(Clone, Debug)]
pub struct ExOut {
    pub brep: Brep,
    /// Per result face: (solid, face) it comes from.
    pub from: Vec<Option<(usize, usize)>>,
    /// The other input faces a merged face is made of.
    pub also: Vec<Vec<(usize, usize)>>,
    /// True when the face is an input face unchanged.
    pub same: Vec<bool>,
    pub stats: ExStats,
}

#[derive(Clone, Debug)]
pub enum ExRes {
    Empty,
    Done(Box<ExOut>),
}

#[derive(Clone, Copy)]
struct Bnd {
    cr: usize,
    lo: f64,
    hi: f64,
    dir: f64,
    lp: usize,
    bx: Bx,
}

struct Src {
    lo: f64,
    hi: f64,
    us: Vec<usize>,
}

struct Carrier {
    c: ACurve,
    src: Vec<Src>,
    ev: Vec<(usize, f64)>,
    evset: HashSet<usize>,
    bx: Option<Bx>,
    atoms: Vec<usize>,
}

struct Us {
    rec: ASurf,
    faces: Vec<usize>,
    solids: [bool; 2],
    active: bool,
}

struct Fc {
    k: usize,
    i: usize,
    u: usize,
    outc: i32,
    bnd: Vec<Bnd>,
    loops: Vec<Vec<Bnd>>,
    bx: Bx,
}

struct Atom {
    cr: usize,
    lo: f64,
    hi: f64,
    v0: usize,
    v1: usize,
    us: Vec<usize>,
    bx: Bx,
    he: Vec<usize>,
    clear: HashMap<(usize, usize), f64>,
}

#[derive(Clone, Copy)]
struct He {
    a: usize,
    dir: i32,
    on: Option<[Option<usize>; 2]>,
}

struct Rfc {
    u: usize,
    sign: i32,
    loops: Vec<Vec<usize>>,
    from: Option<(usize, usize)>,
    whole: Option<usize>,
}

struct Leg {
    c: ACurve,
    len: f64,
}

struct Xing {
    s: f64,
    b: usize,
    enter: bool,
    bad: bool,
}

struct Chain {
    c: usize,
    lo: f64,
    hi: f64,
    v0: usize,
    v1: usize,
}

struct Iv {
    lo: f64,
    hi: f64,
    rev: bool,
}

struct Cx {
    eps: f64,
    sliver: f64,
    size: f64,
    op: u8,
    sbox: [Bx; 2],
    vp: Vec<V3>,
    vgrid: HashMap<(i64, i64, i64), Vec<usize>>,
    cell: f64,
    cr: Vec<Carrier>,
    us: Vec<Us>,
    f: Vec<Fc>,
    faces_of: [Vec<usize>; 2],
    atoms: Vec<Atom>,
    hes: Vec<He>,
    cc_cache: HashMap<(usize, usize), CcOut>,
    clip_cache: HashMap<(usize, usize), Vec<(f64, f64)>>,
}

fn elsewhere(e: &Ex) -> bool {
    match e {
        Ex::Ref(r) => r.why == "degenerate" || (r.why == "sliver" && r.vars.iter().any(|(k, v)| k == "at" && v == "side")),
        Ex::Retry => false,
    }
}

fn curve_a(c: &ACurve) -> f64 {
    match c {
        ACurve::Circle { a, .. } | ACurve::Ellipse { a, .. } => *a,
        _ => 1.0,
    }
}
fn is_line(c: &ACurve) -> bool {
    matches!(c, ACurve::Line { .. })
}

impl Cx {
    fn vertex_at(&mut self, p: V3) -> usize {
        let cl = |x: f64| (x / self.cell).floor() as i64;
        let (ix, iy, iz) = (cl(p[0]), cl(p[1]), cl(p[2]));
        for dx in -1..=1i64 {
            for dy in -1..=1i64 {
                for dz in -1..=1i64 {
                    if let Some(l) = self.vgrid.get(&(ix + dx, iy + dy, iz + dz)) {
                        for &v in l {
                            if dist(self.vp[v], p) <= self.eps * SNAP {
                                return v;
                            }
                        }
                    }
                }
            }
        }
        let n = self.vp.len();
        self.vgrid.entry((ix, iy, iz)).or_default().push(n);
        self.vp.push(p);
        n
    }

    fn closed(&self, cr: usize) -> bool {
        self.cr.get(cr).is_some_and(|k| a::period(&k.c) > 0.0)
    }

    fn carrier_of(&mut self, c: &ACurve) -> usize {
        for i in 0..self.cr.len() {
            if self.cr[i].c.kind() == c.kind() && a::same_curve(&self.cr[i].c, c, self.eps) {
                return i;
            }
        }
        self.cr.push(Carrier { c: c.clone(), src: Vec::new(), ev: Vec::new(), evset: HashSet::new(), bx: None, atoms: Vec::new() });
        self.cr.len() - 1
    }

    fn on_carrier(cc: &ACurve, c: &ACurve, t0: f64, t1: f64) -> Iv {
        let sa = a::cparam(cc, a::cpoint(c, t0));
        let sb = a::cparam(cc, a::cpoint(c, t1));
        if !(a::period(cc) > 0.0) {
            return if sa < sb { Iv { lo: sa, hi: sb, rev: false } } else { Iv { lo: sb, hi: sa, rev: true } };
        }
        let sq = a::cparam(cc, a::cpoint(c, t0 + (t1 - t0) / 4.0));
        let fwd = modt(sq - sa) < PI;
        let full = t1 - t0 >= TAU - 1e-12;
        let span = if full {
            TAU
        } else if fwd {
            modt(sb - sa)
        } else {
            modt(sa - sb)
        };
        let lo = modt(if fwd { sa } else { sb });
        Iv { lo, hi: lo + span, rev: !fwd }
    }

    fn add_event(&mut self, cr: usize, t: f64, v: usize) {
        let closed = self.closed(cr);
        if let Some(k) = self.cr.get_mut(cr) {
            if k.evset.insert(v) {
                k.ev.push((v, if closed { modt(t) } else { t }));
            }
        }
    }

    fn add_src(&mut self, cr: usize, lo: f64, hi: f64, us: Vec<usize>) {
        if let Some(k) = self.cr.get_mut(cr) {
            let b = a::cbox(&k.c, lo, hi);
            k.src.push(Src { lo, hi, us });
            match &mut k.bx {
                Some(x) => box_join(x, &b),
                None => k.bx = Some(b),
            }
        }
    }

    fn covered(&self, cr: usize, t: f64) -> bool {
        let Some(k) = self.cr.get(cr) else { return false };
        let sl = self.eps / a::cscale(&k.c);
        k.src.iter().any(|s| a::in_range(&k.c, t, s.lo, s.hi, sl).is_some())
    }

    fn cross_carriers(&mut self, i: usize, j: usize) -> R<Vec<CcPoint>> {
        let key = if i < j { (i, j) } else { (j, i) };
        if !self.cc_cache.contains_key(&key) {
            let r = a::intersect_cc(&self.cr[key.0].c, &self.cr[key.1].c, self.eps)?;
            self.cc_cache.insert(key, r);
        }
        match self.cc_cache.get(&key) {
            Some(CcOut::Pts(p)) => {
                Ok(if i < j { p.clone() } else { p.iter().map(|x| CcPoint { p: x.p, t1: x.t2, t2: x.t1, tangent: x.tangent }).collect() })
            }
            _ => Ok(Vec::new()),
        }
    }

    fn line_leg(&self, p: V3, g: V3) -> Option<Leg> {
        let l = dist(p, g);
        if l > self.eps { Some(Leg { c: a::line(p, sub(g, p)), len: l }) } else { None }
    }

    /// Legs (lines and circle arcs lying on the surface, each from parameter 0 to len) from p to g.
    fn path_legs(&self, rec: &ASurf, p: V3, g: V3, start_line: bool, target_line: bool, turn: usize, variant: usize) -> R<Vec<Leg>> {
        let eps = self.eps;
        if rec.kind == SurfKind::Plane {
            return match self.line_leg(p, g) {
                Some(l) if !(l.len < self.sliver) => Ok(vec![l]),
                _ => Err(Ex::Retry),
            };
        }
        if rec.kind == SurfKind::Sphere {
            let x = norm(sub(p, rec.o));
            let q = sub(g, rec.o);
            let w = sub(q, mul(x, dot(q, x)));
            let lw = len(w);
            if lw < 1e-6 * rec.r {
                return Err(Ex::Retry);
            }
            return Ok(vec![Leg { c: a::circle(rec.o, x, mul(w, 1.0 / lw), rec.r), len: lw.jatan2(dot(q, x)) }]);
        }
        let [tp, wp] = a::chart(rec, p);
        let [tg, wg] = a::chart(rec, g);
        let dth0 = tg - tp - TAU * js::round((tg - tp) / TAU);
        let cone = rec.kind == SurfKind::Cone;
        let fr = FRACS[(turn + 2) % FRACS.len()];
        let sgn = |d: f64| if d > 0.0 { 1.0 } else { -1.0 };
        if rec.kind == SurfKind::Torus {
            let long = |d: f64| d - if d >= 0.0 { TAU } else { -TAU };
            let w0 = wg - wp - TAU * js::round((wg - wp) / TAU);
            let dph = if variant & 1 != 0 { long(w0) } else { w0 };
            let e = |t: f64| comb(rec.x, t.jcos(), rec.y, t.jsin());
            let dth = if variant & 2 != 0 { long(dth0) } else { dth0 };
            let th_arc = |ph: f64, t0: f64, d: f64| -> Option<Leg> {
                let r = rec.big_r + rec.r * ph.jcos();
                if d.abs() * r < eps {
                    return None;
                }
                let x = e(t0);
                Some(Leg { c: a::circle(add(rec.o, mul(rec.z, rec.r * ph.jsin())), x, mul(cross(rec.z, x), sgn(d)), r), len: d.abs() })
            };
            let ph_arc = |th: f64, p0: f64, d: f64| -> Option<Leg> {
                if d.abs() * rec.r < eps {
                    return None;
                }
                let x = comb(e(th), p0.jcos(), rec.z, p0.jsin());
                let y = comb(e(th), -p0.jsin(), rec.z, p0.jcos());
                Some(Leg { c: a::circle(add(rec.o, mul(e(th), rec.big_r)), x, mul(y, sgn(d)), rec.r), len: d.abs() })
            };
            let tl: Vec<Option<Leg>> = if turn % 2 == 0 {
                let pm = if dph.abs() > 0.2 { wp + dph * fr } else { wp + 0.3 + fr };
                vec![ph_arc(tp, wp, pm - wp), th_arc(pm, tp, dth), ph_arc(tp + dth, pm, wp + dph - pm)]
            } else {
                let tm = if dth.abs() > 0.2 { tp + dth * fr } else { tp + 0.3 + fr };
                vec![th_arc(wp, tp, tm - tp), ph_arc(tm, wp, dph), th_arc(wp + dph, tm, tp + dth - tm)]
            };
            let tl: Vec<Leg> = tl.into_iter().flatten().collect();
            if tl.is_empty() {
                return Err(Ex::Retry);
            }
            return Ok(tl);
        }
        let dth = dth0;
        let arc = |w: f64, t0: f64, d: f64| -> Option<Leg> {
            let r = if cone { w * rec.a.jsin() } else { rec.r };
            if d.abs() * r < eps {
                return None;
            }
            let x = comb(rec.x, t0.jcos(), rec.y, t0.jsin());
            let y = mul(cross(rec.z, x), sgn(d));
            let c = add(rec.o, mul(rec.z, if cone { w * rec.a.jcos() } else { w }));
            Some(Leg { c: a::circle(c, x, y, r), len: d.abs() })
        };
        let rul = |t: f64, w0: f64, w1: f64| self.line_leg(a::at(rec, t, w0), a::at(rec, t, w1));
        let legs: Vec<Option<Leg>> = if target_line && start_line {
            let tm = if dth.abs() > 0.2 { tp + dth * fr } else { tp + 0.2 + fr };
            vec![arc(wp, tp, tm - tp), rul(tm, wp, wg), arc(wg, tm, tp + dth - tm)]
        } else if target_line {
            vec![rul(tp, wp, wg), arc(wg, tp, dth)]
        } else if start_line {
            vec![arc(wp, tp, dth), rul(tp + dth, wp, wg)]
        } else {
            let sc = if cone { js::max(wp, wg) } else { rec.r };
            let wm = if (wp - wg).abs() > 0.05 * sc {
                wp + (wg - wp) * fr
            } else if cone {
                js::max(wp, wg) * (0.5 + fr / 2.0)
            } else {
                wp + (0.2 + fr) * sc
            };
            vec![rul(tp, wp, wm), arc(wm, tp, dth), rul(tp + dth, wm, wg)]
        };
        let legs: Vec<Leg> = legs.into_iter().flatten().collect();
        if legs.is_empty() {
            return Err(Ex::Retry);
        }
        Ok(legs)
    }

    /// Every crossing of the path with the boundary pieces, in path order.
    fn crossings(&self, rec: &ASurf, outc: i32, legs: &[Leg], bnd: &[Bnd]) -> R<Vec<Xing>> {
        let eps = self.eps;
        let mut out: Vec<Xing> = Vec::new();
        let mut off = 0.0;
        for leg in legs {
            let lc = &leg.c;
            let ls = if is_line(lc) { 1.0 } else { curve_a(lc) };
            let lbox = a::cbox(lc, 0.0, leg.len);
            let slack = eps / ls;
            for (bi, b) in bnd.iter().enumerate() {
                if !box_meet(&lbox, &b.bx, eps * 10.0) {
                    continue;
                }
                let cc = &self.cr[b.cr].c;
                let pts = match a::intersect_cc(lc, cc, eps)? {
                    CcOut::Same => return Err(Ex::Retry),
                    CcOut::Pts(p) => p,
                };
                let es = a::cscale(cc);
                for x in pts {
                    let mut tl = x.t1;
                    if !is_line(lc) {
                        tl = modt(tl);
                        if tl > leg.len + slack {
                            tl -= TAU;
                        }
                    }
                    if tl < -slack || tl > leg.len + slack {
                        continue;
                    }
                    let Some(te) = a::in_range(cc, x.t2, b.lo, b.hi, eps / es) else { continue };
                    let d = norm(a::cderiv(lc, tl));
                    let tc = mul(norm(a::cderiv(cc, te)), b.dir);
                    let left = cross(mul(a::normal_at(rec, x.p), outc as f64), tc);
                    let dt = dot(d, left);
                    let near_end = (te - b.lo) * es < self.sliver / 10.0 || (b.hi - te) * es < self.sliver / 10.0;
                    out.push(Xing { s: off + tl * ls, b: bi, enter: dt > 0.0, bad: x.tangent || near_end || dt.abs() < 1e-6 });
                }
            }
            off += leg.len * ls;
        }
        out.sort_by(|p, q| p.s.partial_cmp(&q.s).unwrap_or(std::cmp::Ordering::Equal));
        Ok(out)
    }

    fn edge_dist(&self, bnd: &[Bnd], p: V3) -> f64 {
        let mut d = f64::INFINITY;
        for b in bnd {
            if !box_has(&b.bx, p, d) {
                continue;
            }
            d = js::min(d, a::seg_dist(&self.cr[b.cr].c, b.lo, b.hi, p));
        }
        d
    }

    fn point_in_face(&self, fid: usize, p: V3) -> R<bool> {
        let f = &self.f[fid];
        if f.bnd.is_empty() {
            return Ok(true);
        }
        let rec = &self.us[f.u].rec;
        for k in 0..24usize {
            let b = &f.bnd[(k * 5) % f.bnd.len()];
            let cc = &self.cr[b.cr].c;
            let g = a::cpoint(cc, b.lo + (b.hi - b.lo) * FRACS[k % FRACS.len()]);
            let xs = match self.path_legs(rec, p, g, false, is_line(cc), k, 0).and_then(|l| self.crossings(rec, f.outc, &l, &f.bnd)) {
                Ok(x) => x,
                Err(Ex::Retry) => continue,
                Err(e) => return Err(e),
            };
            if xs.is_empty() || xs[0].bad || xs[0].s < self.sliver / 10.0 || (xs.len() > 1 && xs[1].s - xs[0].s < self.sliver / 10.0) {
                continue;
            }
            return Ok(!xs[0].enter);
        }
        rf("degenerate", "face")
    }

    /// Inside the solid? One ray against its exact faces (another ray when one grazes a surface or passes near an edge).
    fn point_in_solid(&self, k: usize, q: V3) -> R<bool> {
        if !box_has(&self.sbox[k], q, self.eps) {
            return Ok(false);
        }
        let (eps, sliver) = (self.eps, self.sliver);
        for d in dirs() {
            let mut n = 0usize;
            let mut ok = true;
            'faces: for &fid in &self.faces_of[k] {
                let f = &self.f[fid];
                if !ray_box(q, d, &f.bx, eps * 10.0) {
                    continue;
                }
                for h in a::ray_hits(&self.us[f.u].rec, q, d)? {
                    if h.t < -sliver / 10.0 {
                        continue;
                    }
                    let hp = add(q, mul(d, h.t));
                    if !box_has(&f.bx, hp, eps * 10.0) {
                        continue;
                    }
                    if !f.bnd.is_empty() && self.edge_dist(&f.bnd, hp) < sliver / 10.0 {
                        ok = false;
                        break 'faces;
                    }
                    if !self.point_in_face(fid, hp)? {
                        continue;
                    }
                    if h.graze {
                        ok = false;
                        break 'faces;
                    }
                    if h.t < sliver / 10.0 {
                        return rf("degenerate", "boundary");
                    }
                    n += 1;
                }
            }
            if ok {
                return Ok(n % 2 == 1);
            }
        }
        rf("degenerate", "ray")
    }

    /// The parts of a carrier inside a face (parts lying ON the face's boundary are left out).
    fn clip(&mut self, cr: usize, fid: usize) -> R<Vec<(f64, f64)>> {
        if let Some(v) = self.clip_cache.get(&(cr, fid)) {
            return Ok(v.clone());
        }
        let eps = self.eps;
        let sliver = self.sliver;
        let c = self.cr[cr].c.clone();
        let closed = a::period(&c) > 0.0;
        let sc = a::cscale(&c);
        let (fu, fbnd, fbx, foutc) = (self.f[fid].u, self.f[fid].bnd.clone(), self.f[fid].bx, self.f[fid].outc);
        let _ = foutc;
        let frec = self.us[fu].rec;
        let mut evs: Vec<(f64, bool)> = Vec::new();
        let mut own: Vec<Bnd> = Vec::new();
        let mut out: Vec<(f64, f64)> = Vec::new();
        if frec.kind == SurfKind::Cone && is_line(&c) && a::cdist(&c, frec.o) <= eps {
            evs.push((a::cparam(&c, frec.o), false));
        }
        for b in &fbnd {
            if b.cr == cr {
                own.push(*b);
                evs.push((b.lo, false));
                evs.push((b.hi, false));
                continue;
            }
            let bs = a::cscale(&self.cr[b.cr].c);
            for x in self.cross_carriers(cr, b.cr)? {
                if let Some(te) = a::in_range(&self.cr[b.cr].c, x.t2, b.lo, b.hi, eps / bs) {
                    evs.push((x.t1, !x.tangent && (te - b.lo) * bs >= sliver / 10.0 && (b.hi - te) * bs >= sliver / 10.0));
                }
            }
        }
        if closed {
            for e in evs.iter_mut() {
                e.0 = modt(e.0);
            }
        }
        evs.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut ts: Vec<f64> = Vec::new();
        let mut plain: Vec<bool> = Vec::new();
        for (i, e) in evs.iter().enumerate() {
            if i == 0 || (e.0 - evs[i - 1].0) * sc > eps {
                ts.push(e.0);
                plain.push(e.1);
            } else if let Some(l) = plain.last_mut() {
                *l = false;
            }
        }
        if closed && ts.len() > 1 && (ts[0] + TAU - ts[ts.len() - 1]) * sc <= eps {
            ts.pop();
            plain.pop();
            plain[0] = false;
        }
        // Is the piece lo..hi inside the face: Some(true | false), or None where that is not asked
        let mut test = |this: &Cx, lo: f64, hi: f64| -> R<Option<bool>> {
            if (hi - lo) * sc < sliver {
                return rf("sliver", "cut");
            }
            let m = (lo + hi) / 2.0;
            if own.iter().any(|b| a::in_range(&c, m, b.lo, b.hi, 0.0).is_some()) {
                return Ok(None);
            }
            let p = a::cpoint(&c, m);
            if a::sdist(&frec, p) > 100.0 * eps {
                return Ok(None);
            }
            if !fbnd.is_empty() && this.edge_dist(&fbnd, p) < sliver / 10.0 {
                return rf("sliver", "cut");
            }
            if box_has(&fbx, p, eps * 10.0) && this.point_in_face(fid, p)? {
                out.push((lo, hi));
                return Ok(Some(true));
            }
            Ok(Some(false))
        };
        if ts.is_empty() {
            if closed {
                test(self, 0.0, TAU)?;
            }
        } else {
            let mut inside: Vec<Option<bool>> = Vec::new();
            for i in 0..ts.len() - 1 {
                inside.push(test(self, ts[i], ts[i + 1])?);
            }
            if closed {
                inside.push(test(self, ts[ts.len() - 1], ts[0] + TAU)?);
            }
            let m = inside.len();
            for i in 0..ts.len() {
                if !plain[i] {
                    continue;
                }
                let before = if closed {
                    inside[(i + m - 1) % m]
                } else if i > 0 {
                    inside[i - 1]
                } else {
                    Some(false)
                };
                let after = if closed {
                    inside[i % m]
                } else if i < m {
                    inside[i]
                } else {
                    Some(false)
                };
                if let (Some(b0), Some(a0)) = (before, after) {
                    if b0 == a0 {
                        return rf("zero_parity", "clip");
                    }
                }
            }
        }
        self.clip_cache.insert((cr, fid), out.clone());
        Ok(out)
    }

    fn atoms_of(&self, b: &Bnd) -> Vec<usize> {
        let k = &self.cr[b.cr];
        let mut list: Vec<(usize, f64)> = Vec::new();
        for &ai in &k.atoms {
            let at = &self.atoms[ai];
            let m = (at.lo + at.hi) / 2.0;
            if let Some(x) = a::in_range(&k.c, m, b.lo, b.hi, 0.0) {
                list.push((ai, x));
            }
        }
        list.sort_by(|x, y| ((x.1 - y.1) * b.dir).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        list.into_iter().map(|x| x.0).collect()
    }

    /// A point on surface u a clear distance to the left (side 1) or right (-1) of the atom's `k`th place; left = normal x direction.
    fn side_sample(&mut self, u: usize, atom: usize, side: f64, among: &[usize], k: usize) -> R<V3> {
        let rec = self.us[u].rec;
        let (acr, alo, ahi) = (self.atoms[atom].cr, self.atoms[atom].lo, self.atoms[atom].hi);
        let c = self.cr[acr].c.clone();
        let t = alo + (ahi - alo) * FRACS[k];
        let m = a::cpoint(&c, t);
        let ck = (u, if k > 0 { k } else { usize::MAX });
        let d0 = self.atoms[atom].clear.get(&ck).copied();
        let d = match d0 {
            Some(d) => d,
            None => {
                let mut d = f64::INFINITY;
                for &o in among {
                    if o == atom || !box_has(&self.atoms[o].bx, m, d) {
                        continue;
                    }
                    let oa = &self.atoms[o];
                    d = js::min(d, a::seg_dist(&self.cr[oa.cr].c, oa.lo, oa.hi, m));
                }
                self.atoms[atom].clear.insert(ck, d);
                d
            }
        };
        let mut delta = js::min(0.01 * self.size, d / 4.0);
        if let ACurve::Circle { a: ca, b: cb, .. } | ACurve::Ellipse { a: ca, b: cb, .. } = &c {
            delta = js::min(delta, js::min(*ca, *cb).powi(2) / js::max(*ca, *cb) / 4.0);
        }
        if matches!(c, ACurve::Ssi(_)) {
            let h = 1e-4;
            let d1 = a::cderiv(&c, t);
            let d2 = mul(sub(a::cderiv(&c, t + h), a::cderiv(&c, t - h)), 1.0 / (2.0 * h));
            let kk = len(cross(d1, d2));
            if kk > 1e-300 {
                delta = js::min(delta, len(d1).powi(3) / kk / 4.0);
            }
        }
        if matches!(rec.kind, SurfKind::Cylinder | SurfKind::Sphere | SurfKind::Torus) {
            delta = js::min(delta, rec.r / 4.0);
        }
        if rec.kind == SurfKind::Cone {
            delta = js::min(delta, a::chart(&rec, m)[1] * rec.a.jsin() / 4.0);
        }
        if !(delta > self.sliver) {
            return rf("sliver", "side");
        }
        let w = norm(cross(a::normal_at(&rec, m), a::cderiv(&c, t)));
        Ok(a::project(&rec, add(m, mul(w, delta * side))))
    }

    /// Ask `f(k)` at each place along the atom in turn while it says it cannot be judged there; the first refusal stands.
    fn try_sides<T>(&mut self, mut f: impl FnMut(&mut Cx, usize) -> R<T>) -> R<T> {
        let mut first: Option<Ex> = None;
        for k in 0..FRACS.len() {
            match f(self, k) {
                Ok(v) => return Ok(v),
                Err(e) => {
                    if !elsewhere(&e) {
                        return Err(e);
                    }
                    if first.is_none() {
                        first = Some(e);
                    }
                }
            }
        }
        Err(first.unwrap_or(Ex::Retry))
    }

    fn rop(&self, x: bool, y: bool) -> bool {
        match self.op {
            0 => x || y,
            1 => x && y,
            _ => x && !y,
        }
    }

    /// Has the result a face at q on surface u, and facing which way: 1 (the surface's normal), -1, or 0 (none).
    fn status(&self, u: usize, q: V3, seen: &mut [Option<usize>; 2]) -> R<i32> {
        let mut above = [false; 2];
        let mut below = [false; 2];
        for k in 0..2usize {
            let mut on: Option<usize> = None;
            for &fid in &self.us[u].faces {
                let f = &self.f[fid];
                if f.k == k && box_has(&f.bx, q, self.eps * 10.0) && self.point_in_face(fid, q)? {
                    on = Some(fid);
                    break;
                }
            }
            if let Some(fid) = on {
                above[k] = self.f[fid].outc < 0;
                below[k] = self.f[fid].outc > 0;
            } else {
                let b = self.point_in_solid(k, q)?;
                above[k] = b;
                below[k] = b;
            }
            seen[k] = on;
        }
        let ra = self.rop(above[0], above[1]);
        let rb = self.rop(below[0], below[1]);
        Ok(if rb && !ra {
            1
        } else if ra && !rb {
            -1
        } else {
            0
        })
    }

    fn sources_of(&self, f: &Rfc) -> Vec<(usize, usize)> {
        let mut out: [Vec<(usize, usize)>; 2] = [Vec::new(), Vec::new()];
        let mut has: HashSet<usize> = HashSet::new();
        for l in &f.loops {
            for &h in l {
                let Some(on) = self.hes[h].on else { continue };
                for k in 0..2usize {
                    let Some(g) = on[k] else { continue };
                    if has.contains(&g) {
                        continue;
                    }
                    let gf = &self.f[g];
                    let flip = if k == 1 && self.op == 2 { -1 } else { 1 };
                    if gf.outc * flip != f.sign {
                        continue;
                    }
                    has.insert(g);
                    out[k].push((gf.k, gf.i));
                }
            }
        }
        let [o0, o1] = out;
        o0.into_iter().chain(o1).collect()
    }

    fn he(&mut self, atom: usize, dir: i32, on: Option<[Option<usize>; 2]>) -> usize {
        let id = self.hes.len();
        self.hes.push(He { a: atom, dir, on });
        self.atoms[atom].he.push(id);
        id
    }

    fn start_of(&self, h: usize) -> usize {
        let he = &self.hes[h];
        if he.dir > 0 { self.atoms[he.a].v0 } else { self.atoms[he.a].v1 }
    }
    fn end_of(&self, h: usize) -> usize {
        let he = &self.hes[h];
        if he.dir > 0 { self.atoms[he.a].v1 } else { self.atoms[he.a].v0 }
    }
    fn tan_at(&self, h: usize, at_end: bool) -> V3 {
        let he = &self.hes[h];
        let at = &self.atoms[he.a];
        let c = &self.cr[at.cr].c;
        let t = if (he.dir > 0) == at_end { at.hi } else { at.lo };
        mul(norm(a::cderiv(c, t)), he.dir as f64)
    }

    fn trace(&self, u: usize, sign: i32, list: &[usize]) -> R<Vec<Vec<usize>>> {
        let rec = &self.us[u].rec;
        let mut from: HashMap<usize, Vec<usize>> = HashMap::new();
        for &h in list {
            from.entry(self.start_of(h)).or_default().push(h);
        }
        let mut used: HashSet<usize> = HashSet::new();
        let mut loops: Vec<Vec<usize>> = Vec::new();
        for &h0 in list {
            if used.contains(&h0) {
                continue;
            }
            let mut lp = vec![h0];
            used.insert(h0);
            let mut cur = h0;
            for _guard in 0..=list.len() {
                let v = self.end_of(cur);
                let cands: Vec<usize> =
                    from.get(&v).map(|l| l.iter().copied().filter(|&h| h == h0 || !used.contains(&h)).collect()).unwrap_or_default();
                if cands.is_empty() {
                    return rf("topology", "open");
                }
                let mut next = cands[0];
                if cands.len() > 1 {
                    let vpv = self.vp[v];
                    if rec.kind == SurfKind::Cone && dist(vpv, rec.o) <= self.eps * SNAP {
                        return rf("apex", "vertex");
                    }
                    let n = mul(a::normal_at(rec, vpv), sign as f64);
                    let back = mul(self.tan_at(cur, true), -1.0);
                    let ang: Vec<f64> = cands
                        .iter()
                        .map(|&h| {
                            let d = self.tan_at(h, false);
                            modt(dot(cross(d, back), n).jatan2(dot(d, back)) - 1e-9) + 1e-9
                        })
                        .collect();
                    let mut order: Vec<usize> = (0..cands.len()).collect();
                    order.sort_by(|&x, &y| (ang[x] - ang[y]).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
                    if ang[order[1]] - ang[order[0]] < 1e-6 {
                        return rf("tangent", "vertex");
                    }
                    next = cands[order[0]];
                }
                if next == h0 {
                    break;
                }
                used.insert(next);
                lp.push(next);
                cur = next;
            }
            loops.push(lp);
        }
        Ok(loops)
    }

    /// Loops of one surface and one facing -> faces.
    fn group(&self, u: usize, sign: i32, loops: Vec<Vec<usize>>) -> R<Vec<Vec<Vec<usize>>>> {
        if loops.len() < 2 {
            return Ok(if loops.is_empty() { Vec::new() } else { vec![loops] });
        }
        let rec = &self.us[u].rec;
        let mut par: Vec<usize> = (0..loops.len()).collect();
        fn find(par: &mut [usize], mut x: usize) -> usize {
            while par[x] != x {
                par[x] = par[par[x]];
                x = par[x];
            }
            x
        }
        let mut bnd: Vec<Bnd> = Vec::new();
        for (li, l) in loops.iter().enumerate() {
            for &h in l {
                let he = &self.hes[h];
                let at = &self.atoms[he.a];
                bnd.push(Bnd { cr: at.cr, lo: at.lo, hi: at.hi, dir: he.dir as f64, lp: li, bx: at.bx });
            }
        }
        let mine: Vec<Vec<usize>> = (0..loops.len()).map(|li| (0..bnd.len()).filter(|&i| bnd[i].lp == li).collect()).collect();
        let (sliver, _eps) = (self.sliver, self.eps);
        let variants: &[usize] = if rec.kind == SurfKind::Torus { &[0, 1, 2, 3] } else { &[0] };
        for li in 1..loops.len() {
            for &variant in variants {
                let mut done = false;
                let mut k = 0usize;
                while k < 48 && !done {
                    let bsi = mine[li][(k * 3) % mine[li].len()];
                    let bti = mine[0][(k * 5) % mine[0].len()];
                    let (bs, bt) = (&bnd[bsi], &bnd[bti]);
                    let (cs, ct) = (&self.cr[bs.cr].c, &self.cr[bt.cr].c);
                    let p = a::cpoint(cs, bs.lo + (bs.hi - bs.lo) * FRACS[k % FRACS.len()]);
                    let g = a::cpoint(ct, bt.lo + (bt.hi - bt.lo) * FRACS[(k * 3 + 1) % FRACS.len()]);
                    let xs = match self
                        .path_legs(rec, p, g, is_line(cs), is_line(ct), k, variant)
                        .and_then(|l| self.crossings(rec, sign, &l, &bnd))
                    {
                        Ok(x) => x,
                        Err(Ex::Retry) => {
                            k += 1;
                            continue;
                        }
                        Err(e) => return Err(e),
                    };
                    k += 1;
                    if xs.len() < 2 || xs[0].s > sliver / 10.0 || xs[0].b != bsi || xs[xs.len() - 1].b != bti {
                        continue;
                    }
                    let mut ok_walk = true;
                    for i in 0..xs.len() {
                        if xs[i].bad || (i > 0 && xs[i].s - xs[i - 1].s < sliver / 10.0) {
                            ok_walk = false;
                            break;
                        }
                    }
                    if !ok_walk {
                        continue;
                    }
                    let mut joins: Vec<(usize, usize)> = Vec::new();
                    let mut inside = false;
                    let mut cur = 0usize;
                    for (i, x) in xs.iter().enumerate() {
                        if x.enter {
                            if inside {
                                ok_walk = false;
                                break;
                            }
                            inside = true;
                            cur = bnd[x.b].lp;
                        } else if inside {
                            joins.push((cur, bnd[x.b].lp));
                            inside = false;
                        } else if i > 0 {
                            ok_walk = false;
                            break;
                        }
                    }
                    if !ok_walk {
                        continue;
                    }
                    for (x, y) in joins {
                        let (rx, ry) = (find(&mut par, x), find(&mut par, y));
                        par[rx] = ry;
                    }
                    done = true;
                }
                if !done && variant == 0 {
                    return rf("degenerate", "group");
                }
            }
        }
        let mut by: Vec<(usize, Vec<Vec<usize>>)> = Vec::new();
        for (li, l) in loops.into_iter().enumerate() {
            let r = find(&mut par, li);
            match by.iter_mut().find(|e| e.0 == r) {
                Some(e) => e.1.push(l),
                None => by.push((r, vec![l])),
            }
        }
        Ok(by.into_iter().map(|e| e.1).collect())
    }
}

/// `boolean(brA, brB, op)`: the exact Boolean of two solids (`union`, `subtract` or `intersect`); `Err(Refuse)` when the case cannot
/// be done exactly (the caller takes another path and says why).
pub fn boolean(br_a: &Brep, br_b: &Brep, op: &str) -> Result<ExRes, Refuse> {
    match boolean_in(br_a, br_b, op) {
        Ok(r) => Ok(r),
        Err(Ex::Ref(r)) => Err(r),
        Err(Ex::Retry) => Err(Refuse { why: "degenerate".to_string(), vars: vec![("at".to_string(), "retry".to_string())] }),
    }
}

fn boolean_in(br_a: &Brep, br_b: &Brep, op_s: &str) -> R<ExRes> {
    let op: u8 = match op_s {
        "union" => 0,
        "intersect" => 1,
        _ => 2,
    };
    let solids = [br_a, br_b];
    let bbs = [br::bbox_of(br_a), br::bbox_of(br_b)];
    let lo: V3 = [0, 1, 2].map(|k| js::min(bbs[0].0[k], bbs[1].0[k]));
    let hi: V3 = [0, 1, 2].map(|k| js::max(bbs[0].1[k], bbs[1].1[k]));
    let size = js::max(1e-9, dist(lo, hi));
    let eps = GEO_REL * size;
    let sliver = SLIVER * eps;
    let sbox: [Bx; 2] = [0, 1].map(|k| [bbs[k].0[0], bbs[k].0[1], bbs[k].0[2], bbs[k].1[0], bbs[k].1[1], bbs[k].1[2]]);
    let mut x = Cx {
        eps,
        sliver,
        size,
        op,
        sbox,
        vp: Vec::new(),
        vgrid: HashMap::new(),
        cell: eps * SNAP * 2.0,
        cr: Vec::new(),
        us: Vec::new(),
        f: Vec::new(),
        faces_of: [Vec::new(), Vec::new()],
        atoms: Vec::new(),
        hes: Vec::new(),
        cc_cache: HashMap::new(),
        clip_cache: HashMap::new(),
    };

    // ---- the two solids: surfaces made one, faces, edges on carriers
    struct Eg {
        cr: usize,
        lo: f64,
        hi: f64,
        rev: bool,
        us: Vec<usize>,
        bx: Bx,
    }
    for (k, brs) in solids.iter().enumerate() {
        let mut eg: Vec<Eg> = Vec::new();
        for e in &brs.edges {
            let cr = x.carrier_of(&e.c);
            let iv = Cx::on_carrier(&x.cr[cr].c, &e.c, e.t[0], e.t[1]);
            let pa = a::cpoint(&x.cr[cr].c, iv.lo);
            let pb = a::cpoint(&x.cr[cr].c, iv.hi);
            let va = x.vertex_at(pa);
            let vb = x.vertex_at(pb);
            x.add_event(cr, iv.lo, va);
            x.add_event(cr, iv.hi, vb);
            eg.push(Eg { cr, lo: iv.lo, hi: iv.hi, rev: iv.rev, us: Vec::new(), bx: a::cbox(&x.cr[cr].c, iv.lo, iv.hi) });
        }
        for (i, f) in brs.faces.iter().enumerate() {
            let Some(Rec::Analytic(rec)) = brs.surfaces.get(f.s) else { return rf("surface_other", "face") };
            let rec = *rec;
            let mut u: Option<usize> = None;
            let mut sg = 1;
            for j in 0..x.us.len() {
                if u.is_some() {
                    break;
                }
                let s = a::same_surface(&x.us[j].rec, &rec, eps);
                if s != 0 {
                    u = Some(j);
                    sg = s;
                }
            }
            let u = match u {
                Some(u) => u,
                None => {
                    x.us.push(Us { rec, faces: Vec::new(), solids: [false; 2], active: false });
                    x.us.len() - 1
                }
            };
            let mut bnd: Vec<Bnd> = Vec::new();
            let mut loops: Vec<Vec<Bnd>> = Vec::new();
            for (li, lp) in f.loops.iter().enumerate() {
                let mut l: Vec<Bnd> = Vec::new();
                for &ce in lp {
                    let Some(e) = eg.get_mut(br::ce_edge(ce)) else { return rf("topology", "edge_ref") };
                    e.us.push(u);
                    let dir = (if br::ce_fwd(ce) { 1.0 } else { -1.0 }) * (if e.rev { -1.0 } else { 1.0 });
                    l.push(Bnd { cr: e.cr, lo: e.lo, hi: e.hi, dir, lp: li, bx: e.bx });
                }
                bnd.extend(l.iter().copied());
                loops.push(l);
            }
            let mut bx: Bx;
            if rec.kind == SurfKind::Sphere || rec.kind == SurfKind::Torus {
                let rr = if rec.kind == SurfKind::Torus { rec.big_r + rec.r } else { rec.r };
                bx = [rec.o[0] - rr, rec.o[1] - rr, rec.o[2] - rr, rec.o[0] + rr, rec.o[1] + rr, rec.o[2] + rr];
            } else {
                bx = if rec.kind == SurfKind::Cone {
                    [rec.o[0], rec.o[1], rec.o[2], rec.o[0], rec.o[1], rec.o[2]]
                } else {
                    [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY]
                };
                for b in &bnd {
                    box_join(&mut bx, &b.bx);
                }
            }
            let id = x.f.len();
            x.f.push(Fc { k, i, u, outc: f.out * sg, bnd, loops, bx });
            x.us[u].faces.push(id);
            x.us[u].solids[k] = true;
            x.faces_of[k].push(id);
        }
        for e in eg {
            let mut us: Vec<usize> = Vec::new();
            for u in e.us {
                if !us.contains(&u) {
                    us.push(u);
                }
            }
            x.add_src(e.cr, e.lo, e.hi, us);
        }
    }

    // ---- 1. every pair that meets, looked at before any work
    let mut ss_cache: HashMap<(usize, usize), SsOut> = HashMap::new();
    let mut pairs: Vec<(usize, usize, Vec<ACurve>)> = Vec::new();
    let mut touches = 0usize;
    for ia in 0..x.faces_of[0].len() {
        for ib in 0..x.faces_of[1].len() {
            let (fa, fb) = (x.faces_of[0][ia], x.faces_of[1][ib]);
            if !box_meet(&x.f[fa].bx, &x.f[fb].bx, eps * 10.0) {
                continue;
            }
            let (ua, ub) = (x.f[fa].u, x.f[fb].u);
            if ua == ub {
                continue;
            }
            let key = (ua, ub);
            if !ss_cache.contains_key(&key) {
                let r = a::intersect_ss(&x.us[ua].rec, &x.us[ub].rec, eps)?;
                ss_cache.insert(key, r);
            }
            match ss_cache.get(&key) {
                Some(SsOut::Curves(c)) if !c.is_empty() => pairs.push((fa, fb, c.clone())),
                Some(SsOut::Touch) => touches += 1,
                _ => {}
            }
        }
    }
    for s in x.us.iter_mut() {
        if s.solids[0] && s.solids[1] {
            s.active = true;
        }
    }

    // ---- 2. intersection curves, cut to the parts inside both faces
    let npairs = pairs.len();
    for (fa, fb, curves) in pairs {
        for c in curves {
            let cr = x.carrier_of(&c);
            let cc = x.cr[cr].c.clone();
            let closed = a::period(&cc) > 0.0;
            let sc = a::cscale(&cc);
            let ia = x.clip(cr, fa)?;
            if ia.is_empty() {
                continue;
            }
            let ib = x.clip(cr, fb)?;
            for xa in &ia {
                for y0 in &ib {
                    let shifts: &[f64] = if closed { &[-TAU, 0.0, TAU] } else { &[0.0] };
                    for &sh in shifts {
                        let lo = js::max(xa.0, y0.0 + sh);
                        let hi = js::min(xa.1, y0.1 + sh);
                        if (hi - lo) * sc <= eps {
                            continue;
                        }
                        if (hi - lo) * sc < sliver {
                            return rf("sliver", "cut");
                        }
                        let l0 = if closed { modt(lo) } else { lo };
                        let h0 = l0 + (hi - lo);
                        let (ua, ub) = (x.f[fa].u, x.f[fb].u);
                        x.add_src(cr, l0, h0, vec![ua, ub]);
                        let v0 = x.vertex_at(a::cpoint(&cc, l0));
                        x.add_event(cr, l0, v0);
                        if !(closed && hi - lo >= TAU - 1e-12) {
                            let v1 = x.vertex_at(a::cpoint(&cc, h0));
                            x.add_event(cr, h0, v1);
                        }
                        x.us[ua].active = true;
                        x.us[ub].active = true;
                    }
                }
            }
        }
    }
    // on every surface that is cut or shared: crossings between its carriers are vertices on both
    let mut on_surf: Vec<Vec<usize>> = vec![Vec::new(); x.us.len()];
    for i in 0..x.cr.len() {
        for s in &x.cr[i].src {
            for &u in &s.us {
                if x.us[u].active && !on_surf[u].contains(&i) {
                    on_surf[u].push(i);
                }
            }
        }
    }
    let mut done_pair: HashSet<(usize, usize)> = HashSet::new();
    for list in &on_surf {
        for p in 0..list.len() {
            for q in p + 1..list.len() {
                let (i, j) = (list[p], list[q]);
                if done_pair.contains(&(i, j)) {
                    continue;
                }
                let (bi, bj) = (x.cr[i].bx, x.cr[j].bx);
                let meet = match (bi, bj) {
                    (Some(b0), Some(b1)) => box_meet(&b0, &b1, eps * 10.0),
                    _ => false,
                };
                if !meet {
                    continue;
                }
                done_pair.insert((i, j));
                for c in x.cross_carriers(i, j)? {
                    if !x.covered(i, c.t1) || !x.covered(j, c.t2) {
                        continue;
                    }
                    // a curve that only TOUCHES another is no vertex (an ssi curve's `tangent` may be a crossing: it stays one)
                    if c.tangent && !matches!(x.cr[i].c, ACurve::Ssi(_)) && !matches!(x.cr[j].c, ACurve::Ssi(_)) {
                        continue;
                    }
                    let v = x.vertex_at(c.p);
                    x.add_event(i, c.t1, v);
                    x.add_event(j, c.t2, v);
                }
            }
        }
    }

    // ---- atoms: the pieces of each carrier between vertices
    for cr in 0..x.cr.len() {
        let closed = a::period(&x.cr[cr].c) > 0.0;
        let sc = a::cscale(&x.cr[cr].c);
        let mut evs: Vec<(usize, f64)> = x.cr[cr].ev.clone();
        evs.sort_by(|p, q| p.1.partial_cmp(&q.1).unwrap_or(std::cmp::Ordering::Equal));
        let put = |x: &mut Cx, a0: (usize, f64), b0: (usize, f64), hi: f64| -> R<()> {
            let m = (a0.1 + hi) / 2.0;
            let mut us: Vec<usize> = Vec::new();
            for s in &x.cr[cr].src {
                if a::in_range(&x.cr[cr].c, m, s.lo, s.hi, 0.0).is_some() {
                    for &u in &s.us {
                        if !us.contains(&u) {
                            us.push(u);
                        }
                    }
                }
            }
            if us.is_empty() {
                return Ok(());
            }
            if (hi - a0.1) * sc < sliver {
                return rf("sliver", "edge");
            }
            let id = x.atoms.len();
            let bx = a::cbox(&x.cr[cr].c, a0.1, hi);
            x.atoms.push(Atom { cr, lo: a0.1, hi, v0: a0.0, v1: b0.0, us, bx, he: Vec::new(), clear: HashMap::new() });
            x.cr[cr].atoms.push(id);
            Ok(())
        };
        for i in 0..evs.len().saturating_sub(1) {
            put(&mut x, evs[i], evs[i + 1], evs[i + 1].1)?;
        }
        if closed && !evs.is_empty() {
            let (l, f0) = (evs[evs.len() - 1], evs[0]);
            put(&mut x, l, f0, f0.1 + TAU)?;
        }
    }
    let mut atoms_on: Vec<Vec<usize>> = vec![Vec::new(); x.us.len()];
    for (ai, at) in x.atoms.iter().enumerate() {
        for &u in &at.us {
            atoms_on[u].push(ai);
        }
    }

    // ---- 3. classify
    let mut rfs: Vec<Rfc> = Vec::new();
    for u in 0..x.us.len() {
        if !x.us[u].active {
            // faces the other solid never touches: kept or dropped whole
            let faces = x.us[u].faces.clone();
            for fid in faces {
                let (fk, fi, foutc, fbx) = (x.f[fid].k, x.f[fid].i, x.f[fid].outc, x.f[fid].bx);
                let near = box_meet(&fbx, &x.sbox[1 - fk], eps * 10.0);
                let in_other: bool;
                if x.f[fid].bnd.is_empty() {
                    let q = a::at(&x.us[u].rec, 0.3, 0.2);
                    in_other = near && x.point_in_solid(1 - fk, q)?;
                } else {
                    let bnd = x.f[fid].bnd.clone();
                    let mut mine: Vec<usize> = Vec::new();
                    for b in &bnd {
                        mine.extend(x.atoms_of(b));
                    }
                    let nb = bnd.len().min(4);
                    let mut first: Option<Ex> = None;
                    let mut got: Option<bool> = None;
                    for b in bnd.iter().take(nb) {
                        if got.is_some() {
                            break;
                        }
                        let Some(&at) = x.atoms_of(b).first() else { return rf("topology", "atom") };
                        let r = x.try_sides(|s, k| {
                            let q = s.side_sample(u, at, b.dir * foutc as f64, &mine, k)?;
                            if near { s.point_in_solid(1 - fk, q) } else { Ok(false) }
                        });
                        match r {
                            Ok(v) => got = Some(v),
                            Err(e) => {
                                if !elsewhere(&e) {
                                    return Err(e);
                                }
                                if first.is_none() {
                                    first = Some(e);
                                }
                            }
                        }
                    }
                    match got {
                        Some(v) => in_other = v,
                        None => return Err(first.unwrap_or(Ex::Retry)),
                    }
                }
                let keep = if fk == 0 {
                    if op == 1 { in_other } else { !in_other }
                } else if op == 0 {
                    !in_other
                } else {
                    in_other
                };
                let flip = fk == 1 && op == 2;
                if !keep {
                    continue;
                }
                let sign = if flip { -foutc } else { foutc };
                let mut loops: Vec<Vec<usize>> = Vec::new();
                let floops = x.f[fid].loops.clone();
                for l in &floops {
                    let mut hs: Vec<(usize, i32)> = Vec::new();
                    for b in l {
                        for ai in x.atoms_of(b) {
                            hs.push((ai, b.dir as i32));
                        }
                    }
                    if flip {
                        hs.reverse();
                        hs = hs.into_iter().map(|h| (h.0, -h.1)).collect();
                    }
                    loops.push(hs.into_iter().map(|h| x.he(h.0, h.1, None)).collect());
                }
                rfs.push(Rfc { u, sign, loops, from: Some((fk, fi)), whole: Some(fid) });
            }
            continue;
        }
        let among = atoms_on[u].clone();
        let mut hes_by: [Vec<usize>; 2] = [Vec::new(), Vec::new()];
        for &atom in &among {
            let (sl, sr, on_l, on_r) = x.try_sides(|s, k| {
                let mut on_l = [None; 2];
                let mut on_r = [None; 2];
                let ql = s.side_sample(u, atom, 1.0, &among, k)?;
                let sl = s.status(u, ql, &mut on_l)?;
                let qr = s.side_sample(u, atom, -1.0, &among, k)?;
                let sr = s.status(u, qr, &mut on_r)?;
                Ok((sl, sr, on_l, on_r))
            })?;
            if sl == sr {
                continue;
            }
            if sl != 0 {
                let h = x.he(atom, if sl > 0 { 1 } else { -1 }, Some(on_l));
                hes_by[if sl > 0 { 0 } else { 1 }].push(h);
            }
            if sr != 0 {
                let h = x.he(atom, if sr > 0 { -1 } else { 1 }, Some(on_r));
                hes_by[if sr > 0 { 0 } else { 1 }].push(h);
            }
        }
        for (si, sign) in [1, -1].into_iter().enumerate() {
            if hes_by[si].is_empty() {
                continue;
            }
            let loops = x.trace(u, sign, &hes_by[si])?;
            for lp in x.group(u, sign, loops)? {
                rfs.push(Rfc { u, sign, loops: lp, from: None, whole: None });
            }
        }
    }

    // ---- 5. the result: edges merged, checked
    if rfs.is_empty() {
        return Ok(ExRes::Empty);
    }
    let used_atoms: Vec<usize> = (0..x.atoms.len()).filter(|&i| !x.atoms[i].he.is_empty()).collect();
    let mut deg: HashMap<usize, usize> = HashMap::new();
    for &ai in &used_atoms {
        let at = &x.atoms[ai];
        if at.he.len() != 2 || x.hes[at.he[0]].dir + x.hes[at.he[1]].dir != 0 {
            return Err(Ex::Ref(Refuse {
                why: "topology".to_string(),
                vars: vec![("at".to_string(), "edge_use".to_string()), ("n".to_string(), at.he.len().to_string())],
            }));
        }
        *deg.entry(at.v0).or_insert(0) += 1;
        *deg.entry(at.v1).or_insert(0) += 1;
    }
    // pieces of one carrier meeting at a vertex nothing else uses: one edge
    let mut chain_of: HashMap<usize, usize> = HashMap::new();
    let mut chains: Vec<Chain> = Vec::new();
    for ci in 0..x.cr.len() {
        let list: Vec<usize> = x.cr[ci].atoms.iter().copied().filter(|&ai| !x.atoms[ai].he.is_empty()).collect();
        if list.is_empty() {
            continue;
        }
        let closed = a::period(&x.cr[ci].c) > 0.0;
        let n = list.len();
        let sc = a::cscale(&x.cr[ci].c);
        let linked = |p: usize, q: usize| -> bool {
            let (ap, aq) = (&x.atoms[p], &x.atoms[q]);
            let d = if closed { modt(aq.lo - ap.hi + PI) - PI } else { aq.lo - ap.hi };
            ap.v1 == aq.v0 && deg.get(&ap.v1) == Some(&2) && d.abs() * sc <= eps * SNAP * 2.0
        };
        let mut start: Option<usize> = Some(0);
        if closed && n > 1 {
            start = None;
            for i in 0..n {
                if start.is_none() && !linked(list[(i + n - 1) % n], list[i]) {
                    start = Some(i);
                }
            }
        }
        let Some(start) = start else {
            // a whole closed curve cut only at vertices nothing else uses: one closed edge
            let a0 = &x.atoms[list[0]];
            let id = chains.len();
            chains.push(Chain { c: ci, lo: a0.lo, hi: a0.lo + TAU, v0: a0.v0, v1: a0.v0 });
            for &ai in &list {
                chain_of.insert(ai, id);
            }
            continue;
        };
        let mut cur: Option<usize> = None;
        let mut prev = 0usize;
        for j in 0..n {
            let ai = list[(start + j) % n];
            let at = &x.atoms[ai];
            match cur {
                Some(c0) if j > 0 && linked(prev, ai) => {
                    chains[c0].hi += at.hi - at.lo;
                    chains[c0].v1 = at.v1;
                }
                _ => {
                    chains.push(Chain { c: ci, lo: at.lo, hi: at.hi, v0: at.v0, v1: at.v1 });
                    cur = Some(chains.len() - 1);
                }
            }
            if let Some(c0) = cur {
                chain_of.insert(ai, c0);
            }
            prev = ai;
        }
    }
    let mut smap: HashMap<usize, usize> = HashMap::new();
    let mut surfaces: Vec<Rec> = Vec::new();
    let mut faces: Vec<Face> = Vec::new();
    for f in &rfs {
        let s = *smap.entry(f.u).or_insert_with(|| {
            surfaces.push(Rec::Analytic(x.us[f.u].rec));
            surfaces.len() - 1
        });
        let mut loops: Vec<Vec<i64>> = Vec::new();
        for l in &f.loops {
            let mut out: Vec<i64> = Vec::new();
            for &h in l {
                let he = &x.hes[h];
                let Some(&ch) = chain_of.get(&he.a) else { return rf("topology", "chain") };
                let ce = (ch as i64 + 1) * he.dir as i64;
                if out.last() != Some(&ce) {
                    out.push(ce);
                }
            }
            if out.len() > 1 && out.first() == out.last() {
                out.pop();
            }
            loops.push(out);
        }
        faces.push(Face { s, out: f.sign, loops });
    }
    // Vertices: the ends of edges that follow one another round a face's loop are one vertex
    let mut end_par: Vec<usize> = (0..chains.len() * 2).collect();
    fn end_find(p: &mut [usize], mut a0: usize) -> usize {
        while p[a0] != a0 {
            p[a0] = p[p[a0]];
            a0 = p[a0];
        }
        a0
    }
    for f in &faces {
        for l in &f.loops {
            for (k, &ce) in l.iter().enumerate() {
                let nx = l[(k + 1) % l.len()];
                let arrive = 2 * br::ce_edge(ce) + usize::from(ce > 0);
                let leave = 2 * br::ce_edge(nx) + usize::from(nx <= 0);
                let (ra, rb) = (end_find(&mut end_par, arrive), end_find(&mut end_par, leave));
                end_par[ra] = rb;
            }
        }
    }
    let mut vmap: HashMap<usize, usize> = HashMap::new();
    let mut vertices: Vec<V3> = Vec::new();
    let mut vnew = |end: usize, v: usize, end_par: &mut Vec<usize>| -> usize {
        let r = end_find(end_par, end);
        *vmap.entry(r).or_insert_with(|| {
            vertices.push(x.vp[v]);
            vertices.len() - 1
        })
    };
    let mut edges: Vec<Edge> = Vec::new();
    for (i, ch) in chains.iter().enumerate() {
        let v0 = vnew(2 * i, ch.v0, &mut end_par);
        let v1 = vnew(2 * i + 1, ch.v1, &mut end_par);
        edges.push(Edge { c: x.cr[ch.c].c.clone(), t: [ch.lo, ch.hi], v: [v0, v1] });
    }
    let brep = Brep { surfaces, vertices, edges, faces, sig: None, tol: None };
    let chk = br::check(&brep);
    if !chk.ok {
        return Err(Ex::Ref(Refuse {
            why: "topology".to_string(),
            vars: vec![
                ("at".to_string(), "check".to_string()),
                ("badEdges".to_string(), chk.bad_edges.to_string()),
                ("openLoops".to_string(), chk.open_loops.to_string()),
                ("genus".to_string(), js::num_str(chk.genus)),
            ],
        }));
    }
    // a face kept whole whose every edge is still the edge it was: its patch and polygon trim can be kept as they are
    let mut same: Vec<bool> = Vec::new();
    for (k, f) in rfs.iter().enumerate() {
        let Some(wid) = f.whole else {
            same.push(false);
            continue;
        };
        let w = &x.f[wid];
        let ok = f.loops.len() == w.loops.len()
            && f.loops.iter().enumerate().all(|(li, _)| {
                let b0 = &w.loops[li];
                let cs = &brep.faces[k].loops[li];
                cs.len() == b0.len()
                    && b0.iter().all(|b| {
                        let kc = &x.cr[b.cr];
                        let found = kc.atoms.iter().copied().find(|&ai| {
                            let at = &x.atoms[ai];
                            !at.he.is_empty() && a::in_range(&kc.c, (at.lo + at.hi) / 2.0, b.lo, b.hi, 0.0).is_some()
                        });
                        match found.and_then(|ai| chain_of.get(&ai)) {
                            Some(&ch) => ((chains[ch].hi - chains[ch].lo) - (b.hi - b.lo)).abs() * a::cscale(&x.cr[chains[ch].c].c) <= eps,
                            None => false,
                        }
                    })
            });
        same.push(ok);
    }
    // where each result face came from: a face kept whole is itself; a face rebuilt on a shared surface, the input faces it is made of
    let srcs: Vec<Vec<(usize, usize)>> = rfs.iter().map(|f| if let Some(fr) = f.from { vec![fr] } else { x.sources_of(f) }).collect();
    let from: Vec<Option<(usize, usize)>> = rfs
        .iter()
        .enumerate()
        .map(|(k, f)| {
            if let Some(s) = srcs[k].first() {
                return Some(*s);
            }
            let fl = &x.us[f.u].faces;
            let src = fl.iter().copied().find(|&i| x.f[i].k == 0).or_else(|| fl.first().copied());
            src.map(|i| (x.f[i].k, x.f[i].i))
        })
        .collect();
    let also: Vec<Vec<(usize, usize)>> = srcs.iter().map(|l| l.iter().skip(1).copied().collect()).collect();
    Ok(ExRes::Done(Box::new(ExOut {
        brep,
        from,
        also,
        same,
        stats: ExStats { check: chk, carriers: x.cr.len(), atoms: x.atoms.len(), cut: npairs, touches },
    })))
}
