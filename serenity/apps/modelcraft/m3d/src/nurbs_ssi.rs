//! nurbs/ssi.js — cc-nurbs (0.12 KRN.1 phase 3): FREE-FORM surface–surface intersection. Any two NURBS surfaces: start points by
//! subdividing both into cells, curves by marching with every point Newton-corrected onto BOTH surfaces, edges as cubic B-splines
//! (Hermite pieces through the corrected points) with their measured distance from both surfaces. Ported from
//! `modelcraft-v0.17.0/app/nurbs/ssi.js` (shipped unchanged by ModelCraft and PartCraft).
//!
//! The JS caches the cell tree of a surface in a `WeakMap`; here a [`Wrap`] owns its cells (an arena, children made when first
//! asked for), and [`intersect`] makes its own. A Refuse carries its JS `vars` as text (an array prints as `x,y,z`, as in JS).

use crate::js;
use crate::nurbs_analytic::Refuse;
use crate::nurbs_basis::{KTOL, distinct_knots};
use crate::nurbs_curve::Curve;
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_vec as v;

type P3 = [f64; 3];

pub const POINT_TOL: f64 = 1e-9;
pub const CHORD_REL: f64 = 1e-5;
pub const EDGE_TOL: f64 = 1e-8;
pub const TANGENT_SIN: f64 = 1e-4;
pub const MAX_TURN: f64 = 0.15;
pub const SEED_DIV: f64 = 64.0;
pub const DEEP: usize = 4;
const MAX_POINTS: usize = 200000;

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
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len(a: P3) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
fn dist(a: P3, b: P3) -> f64 {
    len(sub(a, b))
}
fn cross(a: P3, b: P3) -> P3 {
    v::cross(a, b)
}
fn lerp(a: P3, b: P3, t: f64) -> P3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn norm(a: P3) -> P3 {
    let l = len(a);
    if l > 1e-300 { mul(a, 1.0 / l) } else { [0.0; 3] }
}
fn refuse<T>(why: &str, vars: Vec<(&str, String)>) -> Result<T, Refuse> {
    Err(Refuse { why: why.to_string(), vars: vars.into_iter().map(|(a, b)| (a.to_string(), b)).collect() })
}
fn pstr(p: P3) -> String {
    format!("{},{},{}", js::num_str(p[0]), js::num_str(p[1]), js::num_str(p[2]))
}

/// A cell: a piece of a surface with the box of its own control points.
#[derive(Clone, Debug)]
pub struct Cell {
    sub: Surface,
    pub du: (f64, f64),
    pub dv: (f64, f64),
    pub bx: [f64; 6],
    pub d: f64,
    kids: Option<[usize; 2]>,
}

/// `wrap(s)`: the surface with its domain, whether it closes in u / v, its size and its cell tree.
#[derive(Clone, Debug)]
pub struct Wrap {
    pub s: Surface,
    pub du: (f64, f64),
    pub dv: (f64, f64),
    pub cu: bool,
    pub cv: bool,
    pub size: f64,
    cells: Vec<Cell>,
    root: Option<usize>,
}

pub fn wrap(sf: &Surface) -> Wrap {
    let du = s::domain_u(sf);
    let dv = s::domain_v(sf);
    let size = s::size(sf);
    let fs = [0.13, 0.5, 0.87];
    let cu = fs.iter().all(|f| {
        let vv = dv.0 + (dv.1 - dv.0) * f;
        dist(s::point(sf, du.0, vv), s::point(sf, du.1, vv)) <= 1e-9 * size
    });
    let cv = fs.iter().all(|f| {
        let u = du.0 + (du.1 - du.0) * f;
        dist(s::point(sf, u, dv.0), s::point(sf, u, dv.1)) <= 1e-9 * size
    });
    Wrap { s: sf.clone(), du, dv, cu, cv, size, cells: Vec::new(), root: None }
}

/// `modIn`.
pub fn mod_in(x: f64, a: f64, b: f64) -> f64 {
    let t = b - a;
    let y = x - t * ((x - a) / t).floor();
    if y > b { b } else { y }
}

/// The parameters brought into the domain: a closed direction wraps, an open one is clamped.
pub fn in_domain(w: &Wrap, u: f64, vv: f64) -> [f64; 2] {
    [
        if w.cu { mod_in(u, w.du.0, w.du.1) } else { js::min(w.du.1, js::max(w.du.0, u)) },
        if w.cv { mod_in(vv, w.dv.0, w.dv.1) } else { js::min(w.dv.1, js::max(w.dv.0, vv)) },
    ]
}

/// `{ P, Su, Sv }`.
#[derive(Clone, Copy, Debug)]
pub struct Ev {
    pub p: P3,
    pub su: P3,
    pub sv: P3,
}

pub fn eval_at(w: &Wrap, u: f64, vv: f64) -> Ev {
    let [x, y] = in_domain(w, u, vv);
    let d = s::derivs(&w.s, x, y, 1);
    Ev { p: d[0][0], su: d[1][0], sv: d[0][1] }
}

/// Where (u, v) lies outside an open direction: the worst of them.
#[derive(Clone, Copy, Debug)]
pub struct Out {
    pub dir: char,
    pub side: usize,
    pub rel: f64,
}

/// How far (u, v) is outside the open directions of the domain, or None when inside.
pub fn outside(w: &Wrap, u: f64, vv: f64, slack: f64) -> Option<Out> {
    let mut worst: Option<Out> = None;
    let mut put = |dir: char, side: usize, over: f64, span: f64| {
        if over > slack * span && worst.is_none_or(|o| over / span > o.rel) {
            worst = Some(Out { dir, side, rel: over / span });
        }
    };
    if !w.cu {
        put('u', 0, w.du.0 - u, w.du.1 - w.du.0);
        put('u', 1, u - w.du.1, w.du.1 - w.du.0);
    }
    if !w.cv {
        put('v', 0, w.dv.0 - vv, w.dv.1 - w.dv.0);
        put('v', 1, vv - w.dv.1, w.dv.1 - w.dv.0);
    }
    worst
}

/// `nearest`: the foot of p near the guess.
#[derive(Clone, Copy, Debug)]
pub struct Near {
    pub u: f64,
    pub v: f64,
    pub d: f64,
    pub e: Ev,
}

/// The foot of p on the surface near the guess (Gauss–Newton on |S − p|²; the guess must be close: this is not a global search).
pub fn nearest(w: &Wrap, p: P3, uv0: [f64; 2]) -> Near {
    let [mut u, mut vv] = uv0;
    let mut e = eval_at(w, u, vv);
    let mut r = sub(e.p, p);
    for _ in 0..12 {
        let a = dot(e.su, e.su);
        let b = dot(e.su, e.sv);
        let c = dot(e.sv, e.sv);
        let g1 = -dot(r, e.su);
        let g2 = -dot(r, e.sv);
        let det = a * c - b * b;
        if !(det.abs() > 1e-300) {
            break;
        }
        let mut du = (g1 * c - g2 * b) / det;
        let mut dv = (a * g2 - b * g1) / det;
        let lim = 0.25;
        let su = (w.du.1 - w.du.0) * lim;
        let sv = (w.dv.1 - w.dv.0) * lim;
        du = js::max(-su, js::min(su, du));
        dv = js::max(-sv, js::min(sv, dv));
        u += du;
        vv += dv;
        if !w.cu {
            u = js::min(w.du.1, js::max(w.du.0, u));
        }
        if !w.cv {
            vv = js::min(w.dv.1, js::max(w.dv.0, vv));
        }
        e = eval_at(w, u, vv);
        r = sub(e.p, p);
        if du.abs() <= 1e-15 * (w.du.1 - w.du.0) && dv.abs() <= 1e-15 * (w.dv.1 - w.dv.0) {
            break;
        }
    }
    Near { u, v: vv, d: len(r), e }
}

/// The unit tangent (na × nb) / |na × nb| and the sine of the angle between the normals (T None where there is none).
fn tangent_of(ea: &Ev, eb: &Ev) -> (Option<P3>, f64) {
    let na = cross(ea.su, ea.sv);
    let nb = cross(eb.su, eb.sv);
    let (la, lb) = (len(na), len(nb));
    if !(la > 0.0 && lb > 0.0) {
        return (None, 0.0);
    }
    let t = cross(na, nb);
    let l = len(t);
    let sin = l / (la * lb);
    (if l > 0.0 { Some(mul(t, 1.0 / l)) } else { None }, sin)
}
fn tol_of(wa: &Wrap, wb: &Wrap) -> f64 {
    js::max(1e-11, 2e-14 * js::max(wa.size, wb.size))
}
fn limit(w: &Wrap, du: f64, dv: f64) -> (f64, f64) {
    let su = (w.du.1 - w.du.0) / 4.0;
    let sv = (w.dv.1 - w.dv.0) / 4.0;
    (js::max(-su, js::min(su, du)), js::max(-sv, js::min(sv, dv)))
}

/// A common point of both surfaces: parameters on each, the point, and the evaluations there.
#[derive(Clone, Copy, Debug)]
pub struct Common {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub p: P3,
    pub ea: Ev,
    pub eb: Ev,
}

/// The common point of both surfaces in the plane through Q square to T, from the guess, or None.
pub fn point_on(wa: &Wrap, wb: &Wrap, guess_a: [f64; 2], guess_b: [f64; 2], q: P3, t: P3) -> Option<Common> {
    let [mut ua, mut va] = guess_a;
    let [mut ub, mut vb] = guess_b;
    let tol = tol_of(wa, wb);
    for _ in 0..16 {
        let ea = eval_at(wa, ua, va);
        let eb = eval_at(wb, ub, vb);
        let r = sub(ea.p, eb.p);
        let g = dot(sub(ea.p, q), t);
        if len(r) <= tol && g.abs() <= tol {
            return Some(Common { a: [ua, va], b: [ub, vb], p: lerp(ea.p, eb.p, 0.5), ea, eb });
        }
        let mut m: Vec<Vec<f64>> = (0..3).map(|k| vec![ea.su[k], ea.sv[k], -eb.su[k], -eb.sv[k]]).collect();
        m.push(vec![dot(t, ea.su), dot(t, ea.sv), 0.0, 0.0]);
        let x = v::solve(&m, &[vec![-r[0]], vec![-r[1]], vec![-r[2]], vec![-g]])?;
        let (da, dva) = limit(wa, x[0][0], x[1][0]);
        let (db, dvb) = limit(wb, x[2][0], x[3][0]);
        ua += da;
        va += dva;
        ub += db;
        vb += dvb;
        if ![ua, va, ub, vb].iter().all(|x| x.is_finite()) {
            return None;
        }
    }
    let ea = eval_at(wa, ua, va);
    let eb = eval_at(wb, ub, vb);
    let gap = dist(ea.p, eb.p);
    if gap <= POINT_TOL / 10.0 && dot(sub(ea.p, q), t).abs() <= POINT_TOL {
        Some(Common { a: [ua, va], b: [ub, vb], p: lerp(ea.p, eb.p, 0.5), ea, eb })
    } else {
        None
    }
}

/// A common point with one parameter held (the curve's end on a boundary): `which` = 0…3 of (ua, va, ub, vb), at `value`.
pub fn point_at_bound(wa: &Wrap, wb: &Wrap, guess_a: [f64; 2], guess_b: [f64; 2], which: usize, value: f64) -> Option<Common> {
    let mut x = [guess_a[0], guess_a[1], guess_b[0], guess_b[1]];
    let free: Vec<usize> = (0..4).filter(|&k| k != which).collect();
    let tol = tol_of(wa, wb);
    x[which] = value;
    for _ in 0..20 {
        let ea = eval_at(wa, x[0], x[1]);
        let eb = eval_at(wb, x[2], x[3]);
        let r = sub(ea.p, eb.p);
        if len(r) <= tol {
            return Some(Common { a: [x[0], x[1]], b: [x[2], x[3]], p: lerp(ea.p, eb.p, 0.5), ea, eb });
        }
        let cols = [ea.su, ea.sv, mul(eb.su, -1.0), mul(eb.sv, -1.0)];
        let m: Vec<Vec<f64>> = (0..3).map(|k| free.iter().map(|&c| cols[c][k]).collect()).collect();
        let d = v::solve(&m, &[vec![-r[0]], vec![-r[1]], vec![-r[2]]])?;
        for (j, &c) in free.iter().enumerate() {
            let w = if c < 2 { wa } else { wb };
            let span = (if c % 2 == 1 { w.dv.1 - w.dv.0 } else { w.du.1 - w.du.0 }) / 4.0;
            x[c] += js::max(-span, js::min(span, d[j][0]));
        }
        if !x.iter().all(|q| q.is_finite()) {
            return None;
        }
    }
    None
}

/// Any common point near the guess (least-norm Newton: 3 equations, 4 unknowns), inside both domains, or None.
pub fn seed_from(wa: &Wrap, wb: &Wrap, guess_a: [f64; 2], guess_b: [f64; 2]) -> Option<Common> {
    let [mut ua, mut va] = guess_a;
    let [mut ub, mut vb] = guess_b;
    let tol = tol_of(wa, wb);
    for _ in 0..24 {
        [ua, va] = in_domain(wa, ua, va);
        [ub, vb] = in_domain(wb, ub, vb);
        let ea = eval_at(wa, ua, va);
        let eb = eval_at(wb, ub, vb);
        let r = sub(ea.p, eb.p);
        if len(r) <= tol {
            return Some(Common { a: [ua, va], b: [ub, vb], p: lerp(ea.p, eb.p, 0.5), ea, eb });
        }
        let j: Vec<[f64; 4]> = (0..3).map(|k| [ea.su[k], ea.sv[k], -eb.su[k], -eb.sv[k]]).collect();
        let jj: Vec<Vec<f64>> =
            j.iter().map(|ri| j.iter().map(|rj| ri[0] * rj[0] + ri[1] * rj[1] + ri[2] * rj[2] + ri[3] * rj[3]).collect()).collect();
        let y = v::solve(&jj, &[vec![-r[0]], vec![-r[1]], vec![-r[2]]])?;
        let d: Vec<f64> = (0..4).map(|c| j[0][c] * y[0][0] + j[1][c] * y[1][0] + j[2][c] * y[2][0]).collect();
        let (da, dva) = limit(wa, d[0], d[1]);
        let (db, dvb) = limit(wb, d[2], d[3]);
        ua += da;
        va += dva;
        ub += db;
        vb += dvb;
        if ![ua, va, ub, vb].iter().all(|x| x.is_finite()) {
            return None;
        }
    }
    None
}

// ------------------------------------------------------------------------------------------------ cells

fn box_of(sf: &Surface) -> [f64; 6] {
    let (lo, hi) = s::bbox(sf);
    [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]]
}
fn diag(b: &[f64; 6]) -> f64 {
    js::hypot3(b[3] - b[0], b[4] - b[1], b[5] - b[2])
}
fn meet(a: &[f64; 6], b: &[f64; 6], sl: f64) -> bool {
    a[0] <= b[3] + sl && b[0] <= a[3] + sl && a[1] <= b[4] + sl && b[1] <= a[4] + sl && a[2] <= b[5] + sl && b[2] <= a[5] + sl
}
fn cell_of(sub: Surface) -> Cell {
    let du = s::domain_u(&sub);
    let dv = s::domain_v(&sub);
    let bx = box_of(&sub);
    Cell { sub, du, dv, bx, d: diag(&bx), kids: None }
}
impl Wrap {
    fn root(&mut self) -> usize {
        if let Some(r) = self.root {
            return r;
        }
        self.cells.push(cell_of(self.s.clone()));
        self.root = Some(self.cells.len() - 1);
        self.cells.len() - 1
    }
    /// The two halves of a cell, made when first asked for (cut at a knot when it still holds one).
    fn kids(&mut self, c: usize) -> Result<[usize; 2], Refuse> {
        if let Some(k) = self.cells[c].kids {
            return Ok(k);
        }
        let cell = &self.cells[c];
        let sf = &cell.sub;
        let nu = sf.cvs.len();
        let nv = sf.cvs[0].len();
        let (mi, mj) = (nu / 2, nv / 2);
        let (mut lu, mut lv) = (0.0, 0.0);
        for i in 1..nu {
            lu += dist(sf.cvs[i][mj], sf.cvs[i - 1][mj]);
        }
        for j in 1..nv {
            lv += dist(sf.cvs[mi][j], sf.cvs[mi][j - 1]);
        }
        let dir = if lu >= lv { 'u' } else { 'v' };
        let (a, b) = if dir == 'u' { cell.du } else { cell.dv };
        let mid = (a + b) / 2.0;
        let ks = if dir == 'u' { &sf.knots_u } else { &sf.knots_v };
        let inner: Vec<f64> =
            distinct_knots(ks, KTOL).into_iter().map(|k| k.0).filter(|&k| k > a + 1e-12 * (b - a) && k < b - 1e-12 * (b - a)).collect();
        let t = match inner.first() {
            None => mid,
            Some(&f) => inner.iter().fold(f, |best, &k| if (k - mid).abs() < (best - mid).abs() { k } else { best }),
        };
        let (l, r) = match s::split(sf, dir, t) {
            Ok(x) => x,
            Err(code) => return Err(Refuse { why: code.to_string(), vars: Vec::new() }),
        };
        let (cl, cr) = (cell_of(l), cell_of(r));
        self.cells.push(cl);
        self.cells.push(cr);
        let k = [self.cells.len() - 2, self.cells.len() - 1];
        self.cells[c].kids = Some(k);
        Ok(k)
    }
}

/// Every pair of leaf cells (both no larger than h) whose boxes meet.
pub fn leaf_pairs(
    wa: &mut Wrap,
    wb: &mut Wrap,
    a: usize,
    b: usize,
    h: f64,
    slack: f64,
    out: &mut Vec<(usize, usize)>,
    depth: usize,
) -> Result<(), Refuse> {
    if !meet(&wa.cells[a].bx, &wb.cells[b].bx, slack) {
        return Ok(());
    }
    if (wa.cells[a].d <= h && wb.cells[b].d <= h) || depth > 60 {
        out.push((a, b));
        return Ok(());
    }
    if wa.cells[a].d >= wb.cells[b].d {
        for k in wa.kids(a)? {
            leaf_pairs(wa, wb, k, b, h, slack, out, depth + 1)?;
        }
    } else {
        for k in wb.kids(b)? {
            leaf_pairs(wa, wb, a, k, h, slack, out, depth + 1)?;
        }
    }
    Ok(())
}

// ------------------------------------------------------------------------------------------------ marching

/// A corrected point of a curve: its parameters on each surface, its unit tangent (and, while marching, the step's sag and turn).
#[derive(Clone, Copy, Debug)]
pub struct Pt {
    pub p: P3,
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub t: P3,
    ea: Ev,
    eb: Ev,
    sag: f64,
    turn: f64,
}
impl Pt {
    /// A point with its parameters and unit tangent (the evaluations are not kept: `fit` does not read them).
    pub fn new(p: P3, a: [f64; 2], b: [f64; 2], t: P3) -> Pt {
        let z = Ev { p, su: [0.0; 3], sv: [0.0; 3] };
        Pt { p, a, b, t, ea: z, eb: z, sag: 0.0, turn: 0.0 }
    }
}
fn pt_of(c: &Common, t: P3) -> Pt {
    Pt { p: c.p, a: c.a, b: c.b, t, ea: c.ea, eb: c.eb, sag: 0.0, turn: 0.0 }
}

/// Where a curve ends: surface 0 or 1, direction, side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct End {
    pub surf: usize,
    pub dir: char,
    pub side: usize,
}

pub struct Marched {
    pub pts: Vec<Pt>,
    pub end: Option<End>,
    pub closed: bool,
}

fn tan_of(x: &Pt, sign: f64) -> Result<P3, Refuse> {
    let (t, sin) = tangent_of(&x.ea, &x.eb);
    match t {
        Some(t) if sin >= TANGENT_SIN => Ok(mul(t, sign)),
        _ => refuse("tangent", vec![("at", "ssi".into()), ("sin", js::num_str(sin)), ("p", pstr(x.p))]),
    }
}

/// Marches from `start` along the curve in the direction `sign` until a boundary, the start again (closed), or a refusal.
pub fn march(wa: &Wrap, wb: &Wrap, start: &Pt, sign: f64, chord: f64, max_step: f64, p0: Option<P3>) -> Result<Marched, Refuse> {
    let mut out: Vec<Pt> = Vec::new();
    let min_step = js::max(1e-7 * js::max(wa.size, wb.size), 100.0 * tol_of(wa, wb));
    let mut cur = *start;
    let mut l = js::min(max_step, js::max(min_step * 10.0, (8.0 * chord * max_step).sqrt() / 4.0));
    let mut end: Option<End> = None;
    let mut closed = false;
    let mut t = tan_of(&cur, sign)?;
    let mut n = 0usize;
    loop {
        if n > MAX_POINTS {
            return refuse("ssi_long", vec![]);
        }
        if let Some(p0) = p0
            && n >= 3
        {
            let d = sub(p0, cur.p);
            let along = dot(d, t);
            if along > 0.0 && along <= 1.05 * l && len(sub(d, mul(t, along))) <= 0.25 * along + min_step {
                closed = true;
                break;
            }
        }
        let mut next: Option<Pt> = None;
        let mut exit: Option<(Common, End)> = None;
        loop {
            let q = add(cur.p, mul(t, l));
            let st = |e: &Ev| {
                let a = dot(e.su, e.su);
                let b = dot(e.su, e.sv);
                let c = dot(e.sv, e.sv);
                let g1 = dot(t, e.su) * l;
                let g2 = dot(t, e.sv) * l;
                let det = a * c - b * b;
                [(g1 * c - g2 * b) / det, (a * g2 - b * g1) / det]
            };
            let sa = st(&cur.ea);
            let sb = st(&cur.eb);
            let ga = [cur.a[0] + sa[0], cur.a[1] + sa[1]];
            let gb = [cur.b[0] + sb[0], cur.b[1] + sb[1]];
            let oa = outside(wa, ga[0], ga[1], 0.0);
            let ob = outside(wb, gb[0], gb[1], 0.0);
            let mut cand = if oa.is_some() || ob.is_some() { None } else { point_on(wa, wb, ga, gb, q, t) };
            let mut xo: Option<[Option<Out>; 2]> = None;
            if let Some(c) = cand {
                let ca = outside(wa, c.a[0], c.a[1], 0.0);
                let cb = outside(wb, c.b[0], c.b[1], 0.0);
                if ca.is_some() || cb.is_some() {
                    xo = Some([ca, cb]);
                    cand = None;
                }
            } else if oa.is_some() || ob.is_some() {
                xo = Some([oa, ob]);
            }
            if let Some(xo) = xo {
                // a parameter leaves its domain: the end point ON that boundary (each surface that is left, the one further out first)
                let mut order: Vec<usize> = (0..2).filter(|&k| xo[k].is_some()).collect();
                if order.len() == 2 {
                    // JS sort((p, q) => xo[q].rel - xo[p].rel) on [0, 1]: swap when the second is further out
                    let r0 = xo[0].map_or(0.0, |o| o.rel);
                    let r1 = xo[1].map_or(0.0, |o| o.rel);
                    if r0 - r1 < 0.0 {
                        order.swap(0, 1);
                    }
                }
                for k in order {
                    let Some(o) = xo[k] else { continue };
                    let w = if k == 1 { wb } else { wa };
                    let which = k * 2 + if o.dir == 'u' { 0 } else { 1 };
                    let value = {
                        let d = if o.dir == 'u' { w.du } else { w.dv };
                        if o.side == 0 { d.0 } else { d.1 }
                    };
                    let Some(e) = point_at_bound(wa, wb, cur.a, cur.b, which, value) else { continue };
                    if outside(wa, e.a[0], e.a[1], 1e-9).is_some() || outside(wb, e.b[0], e.b[1], 1e-9).is_some() {
                        continue;
                    }
                    let d = sub(e.p, cur.p);
                    let along = dot(d, t);
                    if along < -min_step || len(d) > 2.5 * l + min_step {
                        continue;
                    }
                    exit = Some((e, End { surf: k, dir: o.dir, side: o.side }));
                    break;
                }
                if exit.is_some() {
                    break;
                }
            }
            if let Some(c) = cand {
                let (t2, sin2) = tangent_of(&c.ea, &c.eb);
                match t2 {
                    Some(t2v) if sin2 >= TANGENT_SIN => {
                        let t2 = mul(t2v, sign);
                        let cos = js::max(-1.0, js::min(1.0, dot(t, t2)));
                        let turn = cos.acos();
                        let sag = l * turn / 8.0;
                        let step = sub(c.p, cur.p);
                        if dot(step, t) > 0.0 && ((sag <= chord && turn <= MAX_TURN) || l <= min_step) {
                            if turn > 4.0 * MAX_TURN {
                                return refuse("tangent", vec![("at", "ssi_turn".into()), ("p", pstr(c.p))]);
                            }
                            let mut np = pt_of(&c, t2);
                            np.sag = sag;
                            np.turn = turn;
                            next = Some(np);
                            break;
                        }
                    }
                    _ => {
                        if l <= min_step {
                            return refuse("tangent", vec![("at", "ssi".into()), ("sin", js::num_str(sin2)), ("p", pstr(c.p))]);
                        }
                        l = js::max(min_step, l / 2.0);
                        continue;
                    }
                }
            }
            if l <= min_step {
                return refuse("ssi_step", vec![("p", pstr(cur.p))]);
            }
            l = js::max(min_step, l / 2.0);
        }
        if let Some((e, en)) = exit {
            let (tt, sin) = tangent_of(&e.ea, &e.eb);
            let tv = match tt {
                Some(tv) if sin >= TANGENT_SIN => mul(tv, sign),
                _ => t,
            };
            out.push(pt_of(&e, tv));
            end = Some(en);
            break;
        }
        let Some(nx) = next else { break };
        out.push(nx);
        let grow = if nx.sag > 0.0 { (chord / nx.sag).sqrt() * 0.8 } else { 2.0 };
        let by_turn = if nx.turn > 0.0 { 0.6 * MAX_TURN / nx.turn } else { 2.0 };
        l = js::max(min_step, js::min(max_step, l * js::max(0.5, js::min(2.0, js::min(grow, by_turn)))));
        cur = nx;
        t = nx.t;
        n += 1;
    }
    Ok(Marched { pts: out, end, closed })
}

/// A marched curve.
#[derive(Clone, Debug)]
pub struct SCurve {
    pub pts: Vec<Pt>,
    pub closed: bool,
    pub ends: [Option<End>; 2],
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub h: f64,
    pub leaf_pairs: usize,
    pub seeds: usize,
    pub marched: usize,
    pub deepened: usize,
}

pub struct Isect {
    pub curves: Vec<SCurve>,
    pub stats: Stats,
    pub wa: Wrap,
    pub wb: Wrap,
}

struct Ctx {
    wa: Wrap,
    wb: Wrap,
    curves: Vec<SCurve>,
    dense: Vec<P3>,
    stats: Stats,
    h: f64,
    ch: f64,
    max_step: f64,
    slack: f64,
}

impl Ctx {
    fn near(&self, p: P3, r: f64) -> bool {
        for q in &self.dense {
            let dx = q[0] - p[0];
            if dx > r || dx < -r {
                continue;
            }
            if js::hypot3(dx, q[1] - p[1], q[2] - p[2]) <= r {
                return true;
            }
        }
        false
    }
    fn add_dense(&mut self, pts: &[Pt], closed: bool) {
        let n = pts.len();
        for i in 0..n {
            self.dense.push(pts[i].p);
            let q = if i + 1 < n {
                Some(&pts[i + 1])
            } else if closed {
                Some(&pts[0])
            } else {
                None
            };
            let Some(q) = q else { continue };
            let d = dist(pts[i].p, q.p);
            let k = (d / (self.h / 4.0)).ceil();
            let mut j = 1.0;
            while j < k {
                self.dense.push(lerp(pts[i].p, q.p, j / k));
                j += 1.0;
            }
        }
    }
    fn run(&mut self, s0: &Common) -> Result<(), Refuse> {
        let (t, sin) = tangent_of(&s0.ea, &s0.eb);
        let t = match t {
            Some(t) if sin >= TANGENT_SIN => t,
            _ => return refuse("tangent", vec![("at", "seed".into()), ("sin", js::num_str(sin)), ("p", pstr(s0.p))]),
        };
        let st = pt_of(s0, t);
        let f = march(&self.wa, &self.wb, &st, 1.0, self.ch, self.max_step, Some(st.p))?;
        let (pts, ends, closed);
        if f.closed {
            let mut p = vec![st];
            p.extend(f.pts.iter().copied());
            pts = p;
            ends = [None, None];
            closed = true;
        } else {
            let b = march(&self.wa, &self.wb, &st, -1.0, self.ch, self.max_step, None)?;
            let mut p: Vec<Pt> = b
                .pts
                .iter()
                .rev()
                .map(|q| {
                    let mut q = *q;
                    q.t = mul(q.t, -1.0);
                    q
                })
                .collect();
            p.push(st);
            p.extend(f.pts.iter().copied());
            pts = p;
            ends = [b.end, f.end];
            closed = false;
        }
        if !closed && (ends[0].is_none() || ends[1].is_none()) {
            return refuse("ssi_step", vec![("p", pstr(st.p))]);
        }
        self.add_dense(&pts, closed);
        self.curves.push(SCurve { pts, closed, ends });
        self.stats.marched += 1;
        Ok(())
    }
    fn centre(&self, a: usize, b: usize) -> P3 {
        let (ba, bb) = (&self.wa.cells[a].bx, &self.wb.cells[b].bx);
        let mut c = [0.0; 3];
        for k in 0..3 {
            c[k] = (js::max(ba[k], bb[k]) + js::min(ba[k + 3], bb[k + 3])) / 2.0;
        }
        c
    }
    /// Look in one pair: true when it is explained (a curve passes, a new one was marched from it, or its boxes are apart).
    fn look(&mut self, a: usize, b: usize, depth: usize) -> Result<bool, Refuse> {
        if !meet(&self.wa.cells[a].bx, &self.wb.cells[b].bx, self.slack) {
            return Ok(true);
        }
        let reach = js::max(self.wa.cells[a].d, self.wb.cells[b].d) / 2.0 + self.h / 4.0;
        if self.near(self.centre(a, b), reach) {
            return Ok(true);
        }
        let mid = |c: &Cell| [(c.du.0 + c.du.1) / 2.0, (c.dv.0 + c.dv.1) / 2.0];
        let (ca, cb) = (&self.wa.cells[a], &self.wb.cells[b]);
        let starts = [
            (mid(ca), mid(cb)),
            ([ca.du.0, ca.dv.0], mid(cb)),
            ([ca.du.1, ca.dv.1], mid(cb)),
            (mid(ca), [cb.du.0, cb.dv.0]),
            (mid(ca), [cb.du.1, cb.dv.1]),
        ];
        for (ga, gb) in starts {
            let Some(s0) = seed_from(&self.wa, &self.wb, ga, gb) else { continue };
            self.stats.seeds += 1;
            if self.near(s0.p, self.h / 4.0) {
                continue;
            }
            self.run(&s0)?;
            if self.near(self.centre(a, b), reach) {
                return Ok(true);
            }
        }
        if depth >= DEEP {
            return Ok(false);
        }
        self.stats.deepened += 1;
        // deeper: every sub-pair must be explained
        if self.wa.cells[a].d >= self.wb.cells[b].d {
            for k in self.wa.kids(a)? {
                if !self.look(k, b, depth + 1)? {
                    return Ok(false);
                }
            }
        } else {
            for k in self.wb.kids(b)? {
                if !self.look(a, k, depth + 1)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }
}

/// `intersect(sa, sb, { chord, seed })`: every intersection curve of two surfaces, marched; or a Refuse (`tangent`, `ssi_step`,
/// `ssi_unresolved`, `ssi_long`).
pub fn intersect(sa: &Surface, sb: &Surface, chord: Option<f64>, seed: Option<f64>) -> Result<Isect, Refuse> {
    let mut wa = wrap(sa);
    let mut wb = wrap(sb);
    let size = js::max(wa.size, wb.size);
    let small = js::min(wa.size, wb.size);
    let h = seed.filter(|x| *x != 0.0).unwrap_or(small / SEED_DIV);
    let ch = chord.filter(|x| *x != 0.0).unwrap_or(CHORD_REL * size);
    let slack = 1e-9 * size;
    let max_step = js::max(h / 2.0, small / 40.0);
    let (ra, rb) = (wa.root(), wb.root());
    let mut pairs = Vec::new();
    leaf_pairs(&mut wa, &mut wb, ra, rb, h, slack, &mut pairs, 0)?;
    let stats = Stats { h, leaf_pairs: pairs.len(), seeds: 0, marched: 0, deepened: 0 };
    let mut cx = Ctx { wa, wb, curves: Vec::new(), dense: Vec::new(), stats, h, ch, max_step, slack };
    for (a, b) in pairs {
        if !cx.look(a, b, 0)? {
            let c = cx.centre(a, b);
            return refuse("ssi_unresolved", vec![("p", pstr(c)), ("h", js::num_str(h))]);
        }
    }
    Ok(Isect { curves: cx.curves, stats: cx.stats, wa: cx.wa, wb: cx.wb })
}

// ------------------------------------------------------------------------------------------------ the fitted edge

/// The C1 cubic through points with unit tangents (Hermite pieces, chord-length speeds) as one B-spline with double knots, and the
/// parameter of each point.
pub fn hermite(pts: &[(P3, P3)]) -> (Curve, Vec<f64>) {
    let n = pts.len() - 1;
    let mut t = vec![0.0];
    let mut cvs = vec![pts[0].0];
    for i in 0..n {
        let c = dist(pts[i].0, pts[i + 1].0);
        t.push(t[i] + c);
        cvs.push(add(pts[i].0, mul(pts[i].1, c / 3.0)));
        cvs.push(sub(pts[i + 1].0, mul(pts[i + 1].1, c / 3.0)));
    }
    cvs.push(pts[n].0);
    let mut knots = vec![0.0; 4];
    for ti in t.iter().take(n).skip(1) {
        knots.push(*ti);
        knots.push(*ti);
    }
    knots.extend([t[n]; 4]);
    (Curve { deg: 3, knots, cvs, w: None }, t)
}

fn bez(p0: P3, p1: P3, p2: P3, p3: P3, x: f64) -> P3 {
    let y = 1.0 - x;
    let (a, b, c, d) = (y * y * y, 3.0 * y * y * x, 3.0 * y * x * x, x * x * x);
    [0, 1, 2].map(|k| a * p0[k] + b * p1[k] + c * p2[k] + d * p3[k])
}
/// The derivative of a cubic Bézier piece.
pub fn bez_d(p0: P3, p1: P3, p2: P3, p3: P3, x: f64) -> P3 {
    let y = 1.0 - x;
    [0, 1, 2].map(|k| 3.0 * (y * y * (p1[k] - p0[k]) + 2.0 * y * x * (p2[k] - p1[k]) + x * x * (p3[k] - p2[k])))
}

/// A fitted edge: the curve, its measured distance from both surfaces, the points it goes through and their parameters.
pub struct Fitted {
    pub curve: Curve,
    pub dev: f64,
    pub points: Vec<Pt>,
    pub t: Vec<f64>,
}

/// A marched curve as a fitted edge: the Hermite cubic through its corrected points, refined with further corrected points until
/// its measured distance from both surfaces is within `tol` (or the point cap is reached: the measured number is returned either way).
pub fn fit(wa: &Wrap, wb: &Wrap, pts0: &[Pt], tol: f64, closed: bool, max_points: usize) -> Fitted {
    // the parameters continuous along the curve (a closed direction of a patch is not wrapped back between two points)
    let turn = |w: &Wrap, r: [f64; 2], uv: [f64; 2]| -> [f64; 2] {
        [
            if w.cu { uv[0] + (w.du.1 - w.du.0) * js::round((r[0] - uv[0]) / (w.du.1 - w.du.0)) } else { uv[0] },
            if w.cv { uv[1] + (w.dv.1 - w.dv.0) * js::round((r[1] - uv[1]) / (w.dv.1 - w.dv.0)) } else { uv[1] },
        ]
    };
    let mut pts: Vec<Pt> = pts0.to_vec();
    if closed && !pts.is_empty() {
        pts.push(pts[0]);
    }
    for i in 1..pts.len() {
        let (pa, pb) = (pts[i - 1].a, pts[i - 1].b);
        pts[i].a = turn(wa, pa, pts[i].a);
        pts[i].b = turn(wb, pb, pts[i].b);
    }
    let mut dev = f64::INFINITY;
    for _round in 0..12 {
        let mut adds: Vec<(usize, Pt)> = Vec::new();
        dev = 0.0;
        for i in 0..pts.len().saturating_sub(1) {
            let (a, b) = (&pts[i], &pts[i + 1]);
            let c = dist(a.p, b.p);
            let p1 = add(a.p, mul(a.t, c / 3.0));
            let p2 = sub(b.p, mul(b.t, c / 3.0));
            let mut worst = 0.0;
            for x in [0.25, 0.5, 0.75] {
                let q = bez(a.p, p1, p2, b.p, x);
                let ga = [a.a[0] + (b.a[0] - a.a[0]) * x, a.a[1] + (b.a[1] - a.a[1]) * x];
                let gb = [a.b[0] + (b.b[0] - a.b[0]) * x, a.b[1] + (b.b[1] - a.b[1]) * x];
                worst = js::max(worst, js::max(nearest(wa, q, ga).d, nearest(wb, q, gb).d));
            }
            if worst > dev {
                dev = worst;
            }
            if worst > tol && c > 1e-9 {
                let q = bez(a.p, p1, p2, b.p, 0.5);
                let d = norm(bez_d(a.p, p1, p2, b.p, 0.5));
                let ga = [(a.a[0] + b.a[0]) / 2.0, (a.a[1] + b.a[1]) / 2.0];
                let gb = [(a.b[0] + b.b[0]) / 2.0, (a.b[1] + b.b[1]) / 2.0];
                if let Some(m) = point_on(wa, wb, ga, gb, q, d) {
                    let (t, _) = tangent_of(&m.ea, &m.eb);
                    if let Some(t) = t {
                        adds.push((i, pt_of(&m, if dot(t, d) < 0.0 { mul(t, -1.0) } else { t })));
                    }
                }
            }
        }
        if adds.is_empty() || pts.len() + adds.len() > max_points {
            break;
        }
        let mut next = Vec::new();
        let mut k = 0;
        for (i, p) in pts.iter().enumerate() {
            next.push(*p);
            if k < adds.len() && adds[k].0 == i {
                next.push(adds[k].1);
                k += 1;
            }
        }
        pts = next;
    }
    let hp: Vec<(P3, P3)> = pts.iter().map(|q| (q.p, q.t)).collect();
    let (curve, t) = hermite(&hp);
    Fitted { curve, dev, points: pts, t }
}
