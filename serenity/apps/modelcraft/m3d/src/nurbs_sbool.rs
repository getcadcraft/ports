//! nurbs/sbool.js — cc-nurbs (0.12 KRN.1 phase 3): the SURFACE BOOLEAN. A Boolean of two solids with topology where at least one
//! face is free-form (or a pair of analytic faces has no closed form): faces stay exact (each result face lies on an input face's
//! own surface); the new edges are marched intersection curves (`nurbs_ssi`), put back on their closed form where
//! `nurbs_brep::exact_edge` has one, else fitted cubic B-splines with their measured distance from both surfaces. Ported from
//! `modelcraft-v0.17.0/app/nurbs/sbool.js` (shipped unchanged by ModelCraft and PartCraft); the method is described there.
//!
//! The JS builds the whole Boolean inside one function with closures over shared state; here that state is [`Sb`] and the closures
//! are its methods, in the same order. A refusal is a [`Refuse`] with the same `why` and `vars` (as text, as in `nurbs_ssi`).
//! Where the JS would throw a TypeError (an analytic face recognised without its exact map), this refuses `degenerate` instead.

use std::cell::OnceCell;
use std::collections::HashMap;

use crate::js;
use crate::nurbs_analytic::{self as a, ACurve, ASurf, Refuse, UvMap};
use crate::nurbs_brep::{self as br, Brep, Edge, Face, Item, Rec};
use crate::nurbs_curve as c;
use crate::nurbs_freeform::{self as ff, LoopEdge};
use crate::nurbs_ssi::{self as x, Pt, Wrap};
use crate::nurbs_surface as s;

type P3 = [f64; 3];
type P2 = [f64; 2];

pub const EDGE_SIN: f64 = 1e-5;

fn sub(p: P3, q: P3) -> P3 {
    [p[0] - q[0], p[1] - q[1], p[2] - q[2]]
}
fn add(p: P3, q: P3) -> P3 {
    [p[0] + q[0], p[1] + q[1], p[2] + q[2]]
}
fn mul(p: P3, k: f64) -> P3 {
    [p[0] * k, p[1] * k, p[2] * k]
}
fn dot(p: P3, q: P3) -> f64 {
    p[0] * q[0] + p[1] * q[1] + p[2] * q[2]
}
fn len(p: P3) -> f64 {
    js::hypot3(p[0], p[1], p[2])
}
fn dist(p: P3, q: P3) -> f64 {
    len(sub(p, q))
}
fn cross(p: P3, q: P3) -> P3 {
    [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]]
}
fn norm(p: P3) -> P3 {
    let l = len(p);
    if l > 1e-300 { mul(p, 1.0 / l) } else { [0.0; 3] }
}
fn lerp(p: P3, q: P3, t: f64) -> P3 {
    [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t, p[2] + (q[2] - p[2]) * t]
}
fn cross2(p: P2, q: P2) -> f64 {
    p[0] * q[1] - p[1] * q[0]
}
fn pstr(p: P3) -> String {
    format!("{},{},{}", js::num_str(p[0]), js::num_str(p[1]), js::num_str(p[2]))
}
fn refuse<T>(why: &str, vars: Vec<(&str, String)>) -> Result<T, Refuse> {
    Err(Refuse { why: why.to_string(), vars: vars.into_iter().map(|(k, v)| (k.to_string(), v)).collect() })
}
fn clamp01(v: f64) -> f64 {
    js::max(0.0, js::min(1.0, v))
}
fn near(xv: f64, reference: f64, per: f64) -> f64 {
    if per != 0.0 { xv + per * js::round((reference - xv) / per) } else { xv }
}

/// A solid handed to the Boolean: its topology and one `{ surface, trim }` per face.
#[derive(Clone, Debug)]
pub struct Solid {
    pub brep: Brep,
    pub items: Vec<Item>,
}

/// What the Boolean counted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SbStats {
    pub pairs: usize,
    pub curves: usize,
    pub pieces: usize,
    pub fitted: usize,
    pub exact_edges: usize,
    pub dev: f64,
    pub rays: usize,
}

/// The Boolean's result.
#[derive(Clone, Debug)]
pub struct SbResult {
    pub brep: Brep,
    pub items: Vec<Item>,
    /// Per result face: the input solid (0 / 1) and face it lies on.
    pub from: Vec<(usize, usize)>,
    /// True when that result face is an input face unchanged.
    pub same: Vec<bool>,
    pub stats: SbStats,
}

#[derive(Clone, Debug)]
pub enum SbOut {
    Empty,
    Done(Box<SbResult>),
}

// ------------------------------------------------------------------------------------------------ faces and their loops in (u, v)

struct Seg {
    t1: f64,
    ce: i64,
}
struct PPt {
    uv: P2,
    t: Option<f64>,
    seg: Option<usize>,
}
struct Poly {
    pts: Vec<PPt>,
    segs: Vec<Seg>,
    bb: [f64; 4],
}
fn bb_of(pts: &[PPt]) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for q in pts {
        b[0] = js::min(b[0], q.uv[0]);
        b[1] = js::min(b[1], q.uv[1]);
        b[2] = js::max(b[2], q.uv[0]);
        b[3] = js::max(b[3], q.uv[1]);
    }
    b
}

struct Grid {
    nu: usize,
    nv: usize,
    p: Vec<Vec<P3>>,
}

struct FaceCtx {
    k: usize,
    i: usize,
    out: f64,
    fout: i32,
    w: Wrap,
    rec: Rec,
    arec: Option<ASurf>,
    map: Option<UvMap>,
    bx: [f64; 6],
    su: f64,
    sv: f64,
    tu: f64,
    tv: f64,
    polys: Vec<Poly>,
    grid: OnceCell<Grid>,
}

#[derive(Clone)]
struct PSeg {
    c: ACurve,
    t0: f64,
    t1: f64,
    ce: i64,
}

impl FaceCtx {
    fn is_nurbs(&self) -> bool {
        matches!(self.rec, Rec::Nurbs)
    }
    /// The (u, v) of a point on the face's patch, in the turn nearest the reference.
    fn inv(&self, p: P3, reference: Option<P2>) -> Result<P2, Refuse> {
        let uv = if let (Some(map), Some(ar)) = (&self.map, &self.arec) {
            let ch = a::chart(ar, p);
            a::chart_to_uv(map, ar, ch[0], ch[1])
        } else {
            let g = match reference {
                Some(r) => r,
                None => {
                    let (u, v, _, _) = s::closest_point(&self.w.s, p, None);
                    [u, v]
                }
            };
            let r = x::nearest(&self.w, p, g);
            [r.u, r.v]
        };
        Ok(match reference {
            Some(r) => [near(uv[0], r[0], self.tu), near(uv[1], r[1], self.tv)],
            None => uv,
        })
    }
    fn normal_out(&self, uv: P2) -> P3 {
        let e = x::eval_at(&self.w, uv[0], uv[1]);
        mul(norm(cross(e.su, e.sv)), self.out)
    }
    /// A run of an edge's curve as points in the face's (u, v), continuous.
    fn run_uv(&self, cv: &ACurve, t0: f64, t1: f64, ts: &[f64], reference: Option<P2>) -> Vec<(P2, f64)> {
        let at = ff::uv_on(&self.w.s, cv, js::min(t0, t1), js::max(t0, t1));
        let mut out = Vec::new();
        let mut prev = reference;
        for &t in ts {
            let q = at.at(t);
            let uv = match prev {
                Some(p) => [near(q.u, p[0], self.tu), near(q.v, p[1], self.tv)],
                None => [q.u, q.v],
            };
            out.push((uv, t));
            prev = Some(uv);
        }
        out
    }
    /// A loop of directed edge pieces as one closed polyline in (u, v): pts[i] → pts[i + 1].
    fn poly_of(&self, segs: &[PSeg], tol: f64) -> Poly {
        let mut pts: Vec<PPt> = Vec::new();
        let mut infos: Vec<Seg> = Vec::new();
        let mut reference: Option<P2> = None;
        for sg in segs {
            let lo = js::min(sg.t0, sg.t1);
            let hi = js::max(sg.t0, sg.t1);
            let mut ts = br::sample_params(&Edge { c: sg.c.clone(), t: [lo, hi], v: [0, 0] }, tol);
            if sg.t0 > sg.t1 {
                ts.reverse();
            }
            let run = self.run_uv(&sg.c, sg.t0, sg.t1, &ts, reference);
            let si = infos.len();
            infos.push(Seg { t1: sg.t1, ce: sg.ce });
            for q in run.iter().take(run.len().saturating_sub(1)) {
                pts.push(PPt { uv: q.0, t: Some(q.1), seg: Some(si) });
            }
            reference = run.last().map(|q| q.0);
        }
        if let Some(r) = reference {
            pts.push(PPt { uv: r, t: None, seg: None }); // the closing point
        }
        let bb = bb_of(&pts);
        Poly { pts, segs: infos, bb }
    }
    /// The whole turns round a closed patch by which a polyline reaches the box lo … hi.
    fn shifts_to(&self, p: &Poly, lo: P2, hi: P2) -> Vec<P2> {
        let b = p.bb;
        let ks = |t: f64, mn: f64, mx: f64, a0: f64, c0: f64| -> Vec<f64> {
            if t == 0.0 {
                return vec![0.0];
            }
            let mut out = Vec::new();
            let mut k = ((a0 - mx) / t - 1e-9).ceil();
            let end = ((c0 - mn) / t + 1e-9).floor();
            while k <= end {
                out.push(k * t);
                k += 1.0;
            }
            out
        };
        let mut out = Vec::new();
        for a0 in ks(self.tu, b[0], b[2], lo[0], hi[0]) {
            for c0 in ks(self.tv, b[1], b[3], lo[1], hi[1]) {
                out.push([a0, c0]);
            }
        }
        out
    }
    /// The nearest boundary point of the polylines to q (metric: the patch's own speeds).
    fn nearest_on(&self, polys: &[Poly], q: P2) -> Option<NearOn> {
        let mut best: Option<NearOn> = None;
        for (li, p) in polys.iter().enumerate() {
            for sh in self.shifts_to(p, [q[0] - self.tu, q[1] - self.tv], [q[0] + self.tu, q[1] + self.tv]) {
                let qu = (q[0] - sh[0]) * self.su;
                let qv = (q[1] - sh[1]) * self.sv;
                for i in 0..p.pts.len().saturating_sub(1) {
                    let (ax, ay) = (p.pts[i].uv[0] * self.su, p.pts[i].uv[1] * self.sv);
                    let (bx, by) = (p.pts[i + 1].uv[0] * self.su, p.pts[i + 1].uv[1] * self.sv);
                    let (dx, dy) = (bx - ax, by - ay);
                    let l2 = dx * dx + dy * dy;
                    let fr = if l2 > 0.0 { js::max(0.0, js::min(1.0, ((qu - ax) * dx + (qv - ay) * dy) / l2)) } else { 0.0 };
                    let d = js::hypot2(qu - ax - fr * dx, qv - ay - fr * dy);
                    if best.as_ref().is_none_or(|b| d < b.d) {
                        best = Some(NearOn { d, li, i, frac: fr, shift: sh });
                    }
                }
            }
        }
        best
    }
    /// Point in face, in the patch's (u, v): (inside, distance to the boundary). `sign`: the side of a loop the region is on.
    fn in_polys(&self, polys: &[Poly], q: P2, sign: f64) -> (bool, f64) {
        if polys.is_empty() {
            return (true, f64::INFINITY);
        }
        let Some(b) = self.nearest_on(polys, q) else { return (true, f64::INFINITY) };
        let p = &polys[b.li];
        let (aa, cc) = (p.pts[b.i].uv, p.pts[b.i + 1].uv);
        let g = [aa[0] + (cc[0] - aa[0]) * b.frac + b.shift[0], aa[1] + (cc[1] - aa[1]) * b.frac + b.shift[1]];
        let w = [(q[0] - g[0]) * self.su, (q[1] - g[1]) * self.sv];
        let ps: Vec<P2> = p.pts.iter().map(|z| [z.uv[0] * self.su, z.uv[1] * self.sv]).collect();
        (left_at(&ps, b.i, b.frac, w) == (sign > 0.0), b.d)
    }
    fn in_face(&self, uv: P2) -> (bool, f64) {
        self.in_polys(&self.polys, uv, self.out)
    }
    fn grid(&self) -> &Grid {
        self.grid.get_or_init(|| {
            let sf = &self.w.s;
            let nu = 96usize.min(6 * 1usize.max(sf.cvs.len().saturating_sub(sf.deg_u)));
            let nv = 96usize.min(6 * 1usize.max(sf.cvs[0].len().saturating_sub(sf.deg_v)));
            let mut p = Vec::new();
            for i in 0..=nu {
                let mut row = Vec::new();
                for j in 0..=nv {
                    row.push(s::point(
                        sf,
                        self.w.du.0 + (self.w.du.1 - self.w.du.0) * i as f64 / nu as f64,
                        self.w.dv.0 + (self.w.dv.1 - self.w.dv.0) * j as f64 / nv as f64,
                    ));
                }
                p.push(row);
            }
            Grid { nu, nv, p }
        })
    }
    /// Where the ray p + t·d (t > 0) meets the face's whole patch.
    fn ray_patch(&self, p: P3, d: P3, size: f64) -> Result<Vec<Hit>, Refuse> {
        let mut out: Vec<Hit> = Vec::new();
        let w = &self.w;
        let check = |out: &mut Vec<Hit>, t: f64, uv: P2| {
            let e = x::eval_at(w, uv[0], uv[1]);
            let q = add(p, mul(d, t));
            if dist(e.p, q) > 1e-7 * size {
                return;
            }
            let n = norm(cross(e.su, e.sv));
            if !out.iter().any(|o| (o.t - t).abs() <= 1e-7 * size) {
                out.push(Hit { t, uv, graze: dot(n, d).abs() < 1e-3 });
            }
        };
        if let Rec::Analytic(rr) = &self.rec {
            let (Some(ar), Some(map)) = (&self.arec, &self.map) else { return refuse("degenerate", vec![("at", "face_map".to_string())]) };
            for h in a::ray_hits(rr, p, d)? {
                if !(h.t > 1e-9 * size) {
                    continue;
                }
                let q = add(p, mul(d, h.t));
                let ch = a::chart(ar, q);
                let uv = a::chart_to_uv(map, ar, ch[0], ch[1]);
                if h.graze {
                    out.push(Hit { t: h.t, uv, graze: true });
                } else {
                    check(&mut out, h.t, uv);
                }
            }
            return Ok(out);
        }
        let g = self.grid();
        let tri = |out: &mut Vec<Hit>, pa: P3, pb: P3, pc: P3, ua: P2, ub: P2, uc: P2| {
            let e1 = sub(pb, pa);
            let e2 = sub(pc, pa);
            let h = cross(d, e2);
            let det = dot(e1, h);
            if det.abs() < 1e-300 {
                return;
            }
            let sv = sub(p, pa);
            let u = dot(sv, h) / det;
            let q = cross(sv, e1);
            let v = dot(d, q) / det;
            let t = dot(e2, q) / det;
            if u < -0.05 || v < -0.05 || u + v > 1.05 || !(t > 0.0) {
                return;
            }
            // Newton from the triangle's hit: S(u, v) = p + t·d
            let mut uv = [ua[0] + u * (ub[0] - ua[0]) + v * (uc[0] - ua[0]), ua[1] + u * (ub[1] - ua[1]) + v * (uc[1] - ua[1])];
            let mut tt = t;
            for _ in 0..12 {
                let e = x::eval_at(w, uv[0], uv[1]);
                let r = sub(e.p, add(p, mul(d, tt)));
                if len(r) <= 1e-11 * size {
                    break;
                }
                let m: Vec<Vec<f64>> = (0..3).map(|k| vec![e.su[k], e.sv[k], -d[k]]).collect();
                let Some(sol) = crate::nurbs_vec::solve(&m, &[vec![-r[0]], vec![-r[1]], vec![-r[2]]]) else { return };
                uv = [uv[0] + sol[0][0], uv[1] + sol[1][0]];
                tt += sol[2][0];
            }
            let dm = x::in_domain(w, uv[0], uv[1]);
            if (0..2).any(|k| (dm[k] - uv[k]).abs() > 1e-9) || !(tt > 1e-9 * size) {
                return;
            }
            check(out, tt, uv);
        };
        for i in 0..g.nu {
            for j in 0..g.nv {
                let (fnu, fnv) = (g.nu as f64, g.nv as f64);
                let u0 = w.du.0 + (w.du.1 - w.du.0) * i as f64 / fnu;
                let u1 = w.du.0 + (w.du.1 - w.du.0) * (i + 1) as f64 / fnu;
                let v0 = w.dv.0 + (w.dv.1 - w.dv.0) * j as f64 / fnv;
                let v1 = w.dv.0 + (w.dv.1 - w.dv.0) * (j + 1) as f64 / fnv;
                tri(&mut out, g.p[i][j], g.p[i + 1][j], g.p[i + 1][j + 1], [u0, v0], [u1, v0], [u1, v1]);
                tri(&mut out, g.p[i][j], g.p[i + 1][j + 1], g.p[i][j + 1], [u0, v0], [u1, v1], [u0, v1]);
            }
        }
        Ok(out)
    }
}

struct NearOn {
    d: f64,
    li: usize,
    i: usize,
    frac: f64,
    shift: P2,
}
struct Hit {
    t: f64,
    uv: P2,
    graze: bool,
}

/// Is a direction w at the polyline's point i on the left of the loop there (the corner rule when i is a corner)?
fn left_at(p: &[P2], i: usize, frac: f64, w: P2) -> bool {
    let n = p.len() - 1;
    let d1 = |j: usize| [p[j + 1][0] - p[j][0], p[j + 1][1] - p[j][1]];
    if frac > 1e-9 && frac < 1.0 - 1e-9 {
        return cross2(d1(i), w) > 0.0;
    }
    let j = if frac <= 1e-9 { i } else { (i + 1) % n };
    let din = d1((j + n - 1) % n);
    let dout = d1(j % n);
    let l1 = cross2(din, w) > 0.0;
    let l2 = cross2(dout, w) > 0.0;
    if cross2(din, dout) >= 0.0 { l1 && l2 } else { l1 || l2 }
}

const DIRS_RAW: [P3; 7] = [
    [0.5281, 0.3117, 0.7899],
    [-0.6713, 0.4409, 0.5959],
    [0.2087, -0.8911, 0.4031],
    [0.7127, 0.6211, -0.3257],
    [-0.3719, -0.5477, -0.7495],
    [0.0933, 0.7391, -0.6671],
    [-0.8419, -0.1873, 0.5061],
];

fn face_of(k: usize, i: usize, brep: &Brep, items: &[Item]) -> FaceCtx {
    let f = &brep.faces[i];
    let surface = &items[i].surface;
    let w = x::wrap(surface);
    let g = a::recognise(surface);
    let (lo, hi) = s::bbox(surface);
    let mid = x::eval_at(&w, (w.du.0 + w.du.1) / 2.0, (w.dv.0 + w.dv.1) / 2.0);
    // `out` here is against the PATCH's own normal Su × Sv (the topology's is against the record's natural normal)
    let rec0 = brep.surfaces[f.s].clone();
    let sg = match &rec0 {
        Rec::Nurbs => 1.0,
        Rec::Analytic(r) => {
            if dot(cross(mid.su, mid.sv), a::normal_at(r, mid.p)) < 0.0 {
                -1.0
            } else {
                1.0
            }
        }
    };
    let map = if g.rec.is_some() && g.map.is_some() { g.map } else { None };
    FaceCtx {
        k,
        i,
        out: f64::from(f.out) * sg,
        fout: f.out,
        rec: rec0,
        arec: g.rec,
        map,
        bx: [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]],
        su: js::max(1e-12, len(mid.su)),
        sv: js::max(1e-12, len(mid.sv)),
        tu: if w.cu { w.du.1 - w.du.0 } else { 0.0 },
        tv: if w.cv { w.dv.1 - w.dv.0 } else { 0.0 },
        polys: Vec::new(),
        grid: OnceCell::new(),
        w,
    }
}

// ------------------------------------------------------------------------------------------------ the Boolean

#[derive(Clone)]
struct Cut {
    t: f64,
    v: usize,
    out: bool,
    g: usize,
    p: P3,
}
#[derive(Clone, Copy, PartialEq)]
struct CutRef {
    k: usize,
    ei: usize,
    idx: usize,
}
#[derive(Clone)]
struct NEdge {
    c: ACurve,
    t: [f64; 2],
    v: [usize; 2],
}
#[derive(Clone, Copy)]
struct Piece {
    e: usize,
    fwd: bool,
}
struct Part {
    t0: f64,
    t1: f64,
    v0: i64,
    v1: i64,
    outside: Option<bool>,
}
struct Kept {
    e: usize,
    t0: f64,
    t1: f64,
}
#[derive(Clone, Copy)]
struct DSeg {
    e: usize,
    fwd: bool,
    a: usize,
    b: usize,
}

/// One point on a marched curve, as the piece code needs it: parameters on each face and, where known, the tangent.
#[derive(Clone, Copy)]
struct MPt {
    p: P3,
    a: P2,
    b: P2,
    t: Option<P3>,
}

struct Sb<'a> {
    so: [&'a Solid; 2],
    faces: [Vec<FaceCtx>; 2],
    pieces: [Vec<Vec<Piece>>; 2],
    size: f64,
    eps: f64,
    ptol: f64,
    margin: f64,
    keep_in: [bool; 2],
    flip: [bool; 2],
    stats: SbStats,
    vp: Vec<P3>,
    en: Vec<NEdge>,
    v_old: [HashMap<usize, usize>; 2],
    cuts: [Vec<Vec<Cut>>; 2],
    dirs: Vec<P3>,
}

impl<'a> Sb<'a> {
    fn old_v(&mut self, k: usize, v: usize) -> usize {
        if let Some(&i) = self.v_old[k].get(&v) {
            return i;
        }
        let i = self.vp.len();
        self.vp.push(self.so[k].brep.vertices[v]);
        self.v_old[k].insert(v, i);
        i
    }

    fn in_solid(&mut self, k: usize, p: P3) -> Result<bool, Refuse> {
        let mut votes: Vec<bool> = Vec::new();
        for di in 0..self.dirs.len() {
            let d = self.dirs[di];
            let mut n = 0;
            let mut bad = false;
            for g in &self.faces[k] {
                for h in g.ray_patch(p, d, self.size)? {
                    if h.graze {
                        bad = true;
                        break;
                    }
                    let (inside, dd) = g.in_face(h.uv);
                    if dd < 1e-5 * self.size {
                        bad = true;
                        break;
                    }
                    if inside {
                        n += 1;
                    }
                }
                if bad {
                    break;
                }
            }
            self.stats.rays += 1;
            if !bad {
                votes.push(n % 2 == 1);
            }
            if votes.len() == 3 {
                break;
            }
        }
        if votes.len() < 3 || votes.iter().any(|v| *v != votes[0]) {
            return refuse("classify", vec![("p", pstr(p))]);
        }
        Ok(votes[0])
    }

    /// The vertex where the edge ei of solid k pierces the face g of the other solid, near edge parameter t and (u, v) on g.
    fn pierce(&mut self, k: usize, ei: usize, g: usize, t0: f64, uv0: P2) -> Result<Option<CutRef>, Refuse> {
        let e = &self.so[k].brep.edges[ei];
        let mut t = t0;
        let mut uv = uv0;
        let gf = &self.faces[1 - k][g];
        let size = self.size;
        for i in 0..20 {
            let p = a::cpoint(&e.c, t);
            let ev = x::eval_at(&gf.w, uv[0], uv[1]);
            let r = sub(p, ev.p);
            if len(r) <= 2e-12 * size + 1e-13 {
                break;
            }
            let d = a::cderiv(&e.c, t);
            let m: Vec<Vec<f64>> = (0..3).map(|j| vec![d[j], -ev.su[j], -ev.sv[j]]).collect();
            let Some(sol) = crate::nurbs_vec::solve(&m, &[vec![-r[0]], vec![-r[1]], vec![-r[2]]]) else {
                return refuse("tangent", vec![("at", "edge_face".to_string())]);
            };
            t += sol[0][0];
            uv = [uv[0] + sol[1][0], uv[1] + sol[2][0]];
            if i == 19 {
                return Ok(None);
            }
        }
        let p = a::cpoint(&e.c, t);
        let d = a::cderiv(&e.c, t);
        let n = gf.normal_out(uv);
        let sin = dot(norm(d), n);
        if sin.abs() < EDGE_SIN {
            return refuse("tangent", vec![("at", "edge_face".to_string()), ("p", pstr(p))]);
        }
        let span = a::cscale(&e.c);
        if t < e.t[0] - 1e-9 || t > e.t[1] + 1e-9 {
            return Ok(None);
        }
        let m100 = 100.0 * self.margin;
        if (t - e.t[0]) * span < m100 || (e.t[1] - t) * span < m100 {
            return refuse("degenerate", vec![("at", "vertex_on_face".to_string()), ("p", pstr(p))]);
        }
        if let Some(idx) = self.cuts[k][ei].iter().position(|c| c.g == g && (c.t - t).abs() * span < m100) {
            return Ok(Some(CutRef { k, ei, idx }));
        }
        if self.cuts[k][ei].iter().any(|c| (c.t - t).abs() * span < m100) {
            return refuse("degenerate", vec![("at", "edge_on_edge".to_string()), ("p", pstr(p))]);
        }
        let cut = Cut { t, v: self.vp.len(), out: sin > 0.0, g, p };
        self.vp.push(p);
        self.cuts[k][ei].push(cut);
        Ok(Some(CutRef { k, ei, idx: self.cuts[k][ei].len() - 1 }))
    }

    fn cut(&self, r: CutRef) -> &Cut {
        &self.cuts[r.k][r.ei][r.idx]
    }

    fn add_face(&self, out: &mut OutFaces, k: usize, fi: usize, loops: Vec<Vec<i64>>, same: bool) -> usize {
        let f = &self.faces[k][fi];
        out.faces.push(Face { s: out.surfaces.len(), out: if self.flip[f.k] { -f.fout } else { f.fout }, loops });
        out.surfaces.push(f.rec.clone());
        out.from.push((f.k, f.i));
        out.same.push(same);
        out.faces.len() - 1
    }
}

struct OutFaces {
    faces: Vec<Face>,
    from: Vec<(usize, usize)>,
    same: Vec<bool>,
    surfaces: Vec<Rec>,
}

/// `boolean(sa, sb, op, { tol, edgeTol })` with `op` = "union" | "subtract" | "intersect".
pub fn boolean(sa: &Solid, sb: &Solid, op: &str, tol: f64, edge_tol: f64) -> Result<SbOut, Refuse> {
    let so = [sa, sb];
    let mut faces: [Vec<FaceCtx>; 2] = [Vec::new(), Vec::new()];
    for (k, sol) in so.iter().enumerate() {
        faces[k] = (0..sol.brep.faces.len()).map(|i| face_of(k, i, &sol.brep, &sol.items)).collect();
    }
    let mut size = 0.0;
    for f in faces[0].iter().chain(faces[1].iter()) {
        size = js::max(size, f.w.size);
    }
    let eps = 1e-9 * size;
    let ptol = 1e-4 * size;
    let margin = 1e-7 * size;
    let keep_in = [op == "intersect", op != "union"];
    let flip = [false, op == "subtract"];
    // the loops of every face as polylines in (u, v) (the JS makes them when first asked for)
    for k in 0..2 {
        for fi in 0..faces[k].len() {
            let polys: Vec<Poly> = so[k].brep.faces[fi]
                .loops
                .iter()
                .map(|lp| {
                    let segs: Vec<PSeg> = lp
                        .iter()
                        .map(|&ce| {
                            let e = &so[k].brep.edges[br::ce_edge(ce)];
                            if ce > 0 {
                                PSeg { c: e.c.clone(), t0: e.t[0], t1: e.t[1], ce }
                            } else {
                                PSeg { c: e.c.clone(), t0: e.t[1], t1: e.t[0], ce }
                            }
                        })
                        .collect();
                    faces[k][fi].poly_of(&segs, ptol)
                })
                .collect();
            faces[k][fi].polys = polys;
        }
    }
    let mut sbx = Sb {
        so,
        pieces: [vec![Vec::new(); faces[0].len()], vec![Vec::new(); faces[1].len()]],
        faces,
        size,
        eps,
        ptol,
        margin,
        keep_in,
        flip,
        stats: SbStats::default(),
        vp: Vec::new(),
        en: Vec::new(),
        v_old: [HashMap::new(), HashMap::new()],
        cuts: [so[0].brep.edges.iter().map(|_| Vec::new()).collect(), so[1].brep.edges.iter().map(|_| Vec::new()).collect()],
        dirs: DIRS_RAW.iter().map(|d| norm(*d)).collect(),
    };
    sbx.curves_and_pieces(edge_tol)?;
    let (kept, ()) = (sbx.cut_input_edges()?, ());
    sbx.faces_and_topology(&kept, tol)
}

impl<'a> Sb<'a> {
    // ---- 1–3: curves, vertices, pieces
    fn curves_and_pieces(&mut self, edge_tol: f64) -> Result<(), Refuse> {
        let eps = self.eps;
        let margin = self.margin;
        for ia in 0..self.faces[0].len() {
            for ib in 0..self.faces[1].len() {
                let (ba, bb) = (self.faces[0][ia].bx, self.faces[1][ib].bx);
                if !(ba[0] <= bb[3] + eps
                    && bb[0] <= ba[3] + eps
                    && ba[1] <= bb[4] + eps
                    && bb[1] <= ba[4] + eps
                    && ba[2] <= bb[5] + eps
                    && bb[2] <= ba[5] + eps)
                {
                    continue;
                }
                self.stats.pairs += 1;
                let ss = x::intersect(&self.faces[0][ia].w.s, &self.faces[1][ib].w.s, None, None)?;
                for cv in &ss.curves {
                    self.stats.curves += 1;
                    let pts = &cv.pts;
                    let n = pts.len();
                    let seg_n = if cv.closed { n } else { n - 1 };
                    let at = |i: usize| &pts[i % n];
                    // crossings of the curve with the boundary of either face: (s, cut)
                    let mut xs: Vec<(f64, CutRef)> = Vec::new();
                    for (fk, fi, gi) in [(0usize, ia, ib), (1usize, ib, ia)] {
                        let key_a = fk == 0;
                        let uvk = |q: &Pt, first: bool| -> P2 { if first == key_a { q.a } else { q.b } };
                        // `key` = the face F's own parameters; `gkey` = G's
                        let mut cand: Vec<Cand> = Vec::new();
                        let mut cb = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
                        for q in pts {
                            let k2 = uvk(q, true);
                            cb[0] = js::min(cb[0], k2[0]);
                            cb[1] = js::min(cb[1], k2[1]);
                            cb[2] = js::max(cb[2], k2[0]);
                            cb[3] = js::max(cb[3], k2[1]);
                        }
                        {
                            let f = &self.faces[fk][fi];
                            let pad = [0.05 * (f.w.du.1 - f.w.du.0) + f.tu, 0.05 * (f.w.dv.1 - f.w.dv.0) + f.tv];
                            for pl in &f.polys {
                                for sh in f.shifts_to(pl, [cb[0] - pad[0], cb[1] - pad[1]], [cb[2] + pad[0], cb[3] + pad[1]]) {
                                    for j in 0..seg_n {
                                        let aa = uvk(at(j), true);
                                        let bq0 = uvk(at(j + 1), true);
                                        let bq = if cv.closed && j + 1 == n {
                                            [near(bq0[0], aa[0], f.tu), near(bq0[1], aa[1], f.tv)]
                                        } else {
                                            bq0
                                        };
                                        let (ax, ay) = (aa[0] - sh[0], aa[1] - sh[1]);
                                        let (dx, dy) = (bq[0] - aa[0], bq[1] - aa[1]);
                                        for i in 0..pl.pts.len().saturating_sub(1) {
                                            let (cc, e) = (pl.pts[i].uv, pl.pts[i + 1].uv);
                                            let (ex, ey) = (e[0] - cc[0], e[1] - cc[1]);
                                            let den = dx * ey - dy * ex;
                                            if den.abs() < 1e-300 {
                                                continue;
                                            }
                                            let sv = ((cc[0] - ax) * ey - (cc[1] - ay) * ex) / den;
                                            let r = ((cc[0] - ax) * dy - (cc[1] - ay) * dx) / den;
                                            // the curve's first and last step also count a little beyond their end
                                            let lo = if !cv.closed && j == 0 { -0.02 } else { 0.0 };
                                            let hi = if !cv.closed && j + 1 == seg_n { 1.02 } else { 1.0 };
                                            if sv < lo || sv > hi || r < -1e-9 || r > 1.0 + 1e-9 {
                                                continue;
                                            }
                                            let Some(si) = pl.pts[i].seg else { continue };
                                            let sg = &pl.segs[si];
                                            let tn = match (pl.pts[i + 1].t, pl.pts[i + 1].seg) {
                                                (Some(t1), Some(s1)) if s1 == si => t1,
                                                _ => sg.t1,
                                            };
                                            let ti = pl.pts[i].t.unwrap_or(f64::NAN);
                                            cand.push(Cand { s: j as f64 + sv, ce: sg.ce, t: ti + (tn - ti) * r, j });
                                        }
                                    }
                                }
                            }
                        }
                        for q in &cand {
                            let g = &self.faces[1 - fk][gi];
                            let a0 = uvk(at(q.j), false);
                            let b0 = uvk(at(q.j + 1), false);
                            let fr = clamp01(q.s - q.j as f64);
                            let guess = [a0[0] + (near(b0[0], a0[0], g.tu) - a0[0]) * fr, a0[1] + (near(b0[1], a0[1], g.tv) - a0[1]) * fr];
                            let Some(cr) = self.pierce(fk, (q.ce.unsigned_abs() as usize).wrapping_sub(1), gi, q.t, guess)? else {
                                continue;
                            };
                            // where on the curve: the foot of the vertex on the curve's polyline near the candidate
                            let cp = self.cut(cr).p;
                            let mut best: Option<(f64, f64)> = None;
                            let j_lo = q.j.saturating_sub(2);
                            let j_hi = (seg_n - 1).min(q.j + 2);
                            for j in j_lo..=j_hi {
                                let (pa, pb) = (at(j).p, at(j + 1).p);
                                let ab = sub(pb, pa);
                                let l2 = dot(ab, ab);
                                let f = if l2 > 0.0 { clamp01(dot(sub(cp, pa), ab) / l2) } else { 0.0 };
                                let d = dist(cp, add(pa, mul(ab, f)));
                                if best.is_none_or(|b| d < b.0) {
                                    best = Some((d, j as f64 + f));
                                }
                            }
                            if !xs.iter().any(|z| z.1 == cr) {
                                xs.push((best.map_or(0.0, |b| b.1), cr));
                            }
                        }
                    }
                    xs.sort_by(|p, q| p.0.partial_cmp(&q.0).unwrap_or(std::cmp::Ordering::Equal));
                    for i in 1..xs.len() {
                        if dist(self.cut(xs[i].1).p, self.cut(xs[i - 1].1).p) < 100.0 * margin {
                            return refuse("degenerate", vec![("at", "vertices".to_string()), ("p", pstr(self.cut(xs[i].1).p))]);
                        }
                    }
                    // the pieces between crossings
                    let mut spans: Vec<Span> = Vec::new();
                    let seg_nf = seg_n as f64;
                    if xs.is_empty() {
                        spans.push(Span { s0: 0.0, s1: seg_nf, v0: None, v1: None, whole: true });
                    } else {
                        if !cv.closed {
                            if xs[0].0 > 1e-6 {
                                spans.push(Span { s0: 0.0, s1: xs[0].0, v0: None, v1: Some(xs[0].1), whole: false });
                            }
                            let l = xs.len() - 1;
                            if xs[l].0 < seg_nf - 1e-6 {
                                spans.push(Span { s0: xs[l].0, s1: seg_nf, v0: Some(xs[l].1), v1: None, whole: false });
                            }
                        } else {
                            let l = xs.len() - 1;
                            spans.push(Span { s0: xs[l].0, s1: xs[0].0 + n as f64, v0: Some(xs[l].1), v1: Some(xs[0].1), whole: false });
                        }
                        for i in 0..xs.len() - 1 {
                            spans.push(Span { s0: xs[i].0, s1: xs[i + 1].0, v0: Some(xs[i].1), v1: Some(xs[i + 1].1), whole: false });
                        }
                    }
                    for sp in &spans {
                        if !(sp.s1 - sp.s0 > 1e-9) {
                            continue;
                        }
                        let m = self.exact_at(ia, ib, pts, n, (sp.s0 + sp.s1) / 2.0)?;
                        let (insa, da) = self.faces[0][ia].in_face(m.a);
                        let (insb, db) = self.faces[1][ib].in_face(m.b);
                        if js::min(da, db) < 10.0 * margin {
                            return refuse("sliver", vec![("p", pstr(m.p))]);
                        }
                        if !insa || !insb {
                            continue;
                        }
                        if !sp.whole && (sp.v0.is_none() || sp.v1.is_none()) {
                            return refuse("open_piece", vec![("p", pstr(m.p))]);
                        }
                        if sp.whole && !cv.closed {
                            return refuse("open_piece", vec![("p", pstr(m.p))]);
                        }
                        // the piece's points: its vertices and the marched points between them
                        let mut inner: Vec<MPt> = Vec::new();
                        let mut j = (sp.s0 + 1e-9).ceil() as i64;
                        let jend = (sp.s1 - 1e-9).floor() as i64;
                        while j <= jend {
                            let q = at(j as usize);
                            inner.push(MPt { p: q.p, a: q.a, b: q.b, t: Some(q.t) });
                            j += 1;
                        }
                        let pl: Vec<MPt>;
                        let (v0c, v1c) = (sp.v0.map(|r| self.cut(r).clone()), sp.v1.map(|r| self.cut(r).clone()));
                        if sp.whole {
                            pl = pts.iter().map(|q| MPt { p: q.p, a: q.a, b: q.b, t: Some(q.t) }).collect();
                        } else {
                            let (Some(c0), Some(c1)) = (&v0c, &v1c) else { return refuse("open_piece", vec![("p", pstr(m.p))]) };
                            let mut ln = dist(c0.p, c1.p);
                            for (i, q) in inner.iter().enumerate() {
                                if i > 0 {
                                    ln += dist(q.p, inner[i - 1].p);
                                }
                            }
                            let keep: Vec<MPt> =
                                inner.iter().filter(|q| dist(q.p, c0.p) > 1e-3 * ln && dist(q.p, c1.p) > 1e-3 * ln).copied().collect();
                            let r0 = keep.first().copied().unwrap_or(MPt { p: m.p, a: m.a, b: m.b, t: m.t });
                            let r1 = keep.last().copied().unwrap_or(MPt { p: m.p, a: m.a, b: m.b, t: m.t });
                            if dist(c0.p, c1.p) < 1000.0 * margin && keep.is_empty() {
                                return refuse("degenerate", vec![("at", "short_piece".to_string()), ("p", pstr(m.p))]);
                            }
                            let dv = sub(c1.p, c0.p);
                            let first = self.mk_pt(ia, ib, c0.p, &r0, r0.t.unwrap_or(dv));
                            let mid_pts: Vec<MPt> = if keep.is_empty() {
                                let t = self.mk_pt(ia, ib, m.p, &MPt { p: m.p, a: m.a, b: m.b, t: None }, dv).t;
                                vec![MPt { p: m.p, a: m.a, b: m.b, t }]
                            } else {
                                keep
                            };
                            let last = self.mk_pt(ia, ib, c1.p, &r1, r1.t.unwrap_or(dv));
                            let mut all = vec![first];
                            all.extend(mid_pts);
                            all.push(last);
                            pl = all;
                        }
                        // the edge: its closed form when both faces are analytic and analytic.js has the pair's curve through
                        // these points, else fitted
                        let closed = sp.whole;
                        let mut edge: Option<NEdge> = None;
                        if let (Rec::Analytic(ra), Rec::Analytic(rb)) = (&self.faces[0][ia].rec, &self.faces[1][ib].rec) {
                            let mut ps: Vec<P3> = pl.iter().map(|q| q.p).collect();
                            if closed {
                                ps.push(pl[0].p);
                            }
                            if let Some(ex) = br::exact_edge(ra, rb, &ps, eps, 1e-8 * self.size) {
                                let v = if closed {
                                    let v0 = self.vp.len();
                                    self.vp.push(a::cpoint(&ex.c, ex.t[0]));
                                    [v0, v0]
                                } else {
                                    let (c0, c1) = (v0c.as_ref().map_or(0, |z| z.v), v1c.as_ref().map_or(0, |z| z.v));
                                    if ex.rev { [c1, c0] } else { [c0, c1] }
                                };
                                edge = Some(NEdge { c: ex.c, t: ex.t, v });
                                self.stats.exact_edges += 1;
                            }
                        }
                        let edge = match edge {
                            Some(e) => e,
                            None => {
                                let fpts: Vec<Pt> = pl
                                    .iter()
                                    .map(|q| {
                                        // the points handed to the fit carry their tangent (the JS `mk` makes one for each)
                                        Pt::new(q.p, q.a, q.b, q.t.unwrap_or([0.0; 3]))
                                    })
                                    .collect();
                                let f = x::fit(&self.faces[0][ia].w, &self.faces[1][ib].w, &fpts, edge_tol, closed, 2000);
                                let (t0, t1) = c::domain(&f.curve);
                                let v = if closed {
                                    let v0 = self.vp.len();
                                    self.vp.push(pl[0].p);
                                    [v0, v0]
                                } else {
                                    [v0c.as_ref().map_or(0, |z| z.v), v1c.as_ref().map_or(0, |z| z.v)]
                                };
                                let e = NEdge { c: a::bspline_curve(f.curve, f.dev), t: [t0, t1], v };
                                self.stats.fitted += 1;
                                self.stats.dev = js::max(self.stats.dev, f.dev);
                                e
                            }
                        };
                        let ei = self.en.len();
                        let (et0, et1) = (edge.t[0], edge.t[1]);
                        let ec = edge.c.clone();
                        self.en.push(edge);
                        self.stats.pieces += 1;
                        // which way the piece runs on each face: the kept region on its left, seen from outside the result
                        let tm = (et0 + et1) / 2.0;
                        let pm = a::cpoint(&ec, tm);
                        let dd = a::cderiv(&ec, tm);
                        let ua = self.faces[0][ia].inv(pm, Some(m.a))?;
                        let ub = self.faces[1][ib].inv(pm, Some(m.b))?;
                        let na = self.faces[0][ia].normal_out(ua);
                        let nb = self.faces[1][ib].normal_out(ub);
                        let into_b = dot(cross(na, dd), nb) < 0.0;
                        let into_a = dot(cross(nb, dd), na) < 0.0;
                        let fa = (into_b == self.keep_in[0]) != self.flip[0];
                        let fb = (into_a == self.keep_in[1]) != self.flip[1];
                        self.pieces[0][ia].push(Piece { e: ei, fwd: fa });
                        self.pieces[1][ib].push(Piece { e: ei, fwd: fb });
                    }
                }
            }
        }
        Ok(())
    }

    /// The curve's own point at parameter s (between two marched points: corrected onto both surfaces).
    fn exact_at(&self, ia: usize, ib: usize, pts: &[Pt], n: usize, sv: f64) -> Result<MPt, Refuse> {
        let j = sv.floor();
        let f = sv - j;
        let jn = j as usize;
        let (p, q) = (&pts[jn % n], &pts[(jn + 1) % n]);
        if f < 1e-9 {
            return Ok(MPt { p: p.p, a: p.a, b: p.b, t: Some(p.t) });
        }
        let (fa, fb) = (&self.faces[0][ia], &self.faces[1][ib]);
        let qa = [near(q.a[0], p.a[0], fa.tu), near(q.a[1], p.a[1], fa.tv)];
        let qb = [near(q.b[0], p.b[0], fb.tu), near(q.b[1], p.b[1], fb.tv)];
        let ga = [p.a[0] + (qa[0] - p.a[0]) * f, p.a[1] + (qa[1] - p.a[1]) * f];
        let gb = [p.b[0] + (qb[0] - p.b[0]) * f, p.b[1] + (qb[1] - p.b[1]) * f];
        match x::point_on(&fa.w, &fb.w, ga, gb, lerp(p.p, q.p, f), norm(sub(q.p, p.p))) {
            Some(r) => Ok(MPt { p: r.p, a: r.a, b: r.b, t: None }),
            None => refuse("ssi_step", vec![("at", "piece".to_string())]),
        }
    }

    /// `mk`: the point p on both faces near `reference`, with the tangent of the two surfaces' intersection there (turned to run
    /// the way `t0` does).
    fn mk_pt(&self, ia: usize, ib: usize, p: P3, reference: &MPt, t0: P3) -> MPt {
        let (fa, fb) = (&self.faces[0][ia], &self.faces[1][ib]);
        let na = x::nearest(&fa.w, p, reference.a);
        let nb = x::nearest(&fb.w, p, reference.b);
        let n1 = cross(na.e.su, na.e.sv);
        let n2 = cross(nb.e.su, nb.e.sv);
        let t = norm(cross(n1, n2));
        MPt { p, a: [na.u, na.v], b: [nb.u, nb.v], t: Some(if dot(t, t0) < 0.0 { mul(t, -1.0) } else { t }) }
    }

    // ---- 4: the input edges, cut at their vertices; inside / outside along them
    fn cut_input_edges(&mut self) -> Result<[Vec<Vec<Kept>>; 2], Refuse> {
        let mut kept: [Vec<Vec<Kept>>; 2] = [Vec::new(), Vec::new()];
        let mut vstat: [HashMap<usize, bool>; 2] = [HashMap::new(), HashMap::new()];
        fn set_v(vstat: &mut [HashMap<usize, bool>; 2], k: usize, v: usize, outside: bool) -> Result<(), Refuse> {
            if let Some(&o) = vstat[k].get(&v)
                && o != outside
            {
                return refuse("edge_parity", vec![("at", "vertex".to_string())]);
            }
            vstat[k].insert(v, outside);
            Ok(())
        }
        let mut parts: [Vec<Option<Vec<Part>>>; 2] = [Vec::new(), Vec::new()];
        for k in 0..2 {
            for ei in 0..self.so[k].brep.edges.len() {
                let e = &self.so[k].brep.edges[ei];
                self.cuts[k][ei].sort_by(|p, q| p.t.partial_cmp(&q.t).unwrap_or(std::cmp::Ordering::Equal));
                let cs = &self.cuts[k][ei];
                if cs.is_empty() {
                    parts[k].push(None);
                    continue;
                }
                for i in 1..cs.len() {
                    if cs[i].out == cs[i - 1].out {
                        return refuse("edge_parity", vec![("at", "edge".to_string()), ("p", pstr(cs[i].p))]);
                    }
                }
                let mut list = Vec::new();
                for j in 0..=cs.len() {
                    list.push(Part {
                        t0: if j > 0 { cs[j - 1].t } else { e.t[0] },
                        t1: if j < cs.len() { cs[j].t } else { e.t[1] },
                        v0: if j > 0 { cs[j - 1].v as i64 } else { -1 - e.v[0] as i64 },
                        v1: if j < cs.len() { cs[j].v as i64 } else { -1 - e.v[1] as i64 },
                        outside: Some(if j > 0 { cs[j - 1].out } else { !cs[0].out }),
                    });
                }
                set_v(&mut vstat, k, e.v[0], list[0].outside.unwrap_or(false))?;
                set_v(&mut vstat, k, e.v[1], list[list.len() - 1].outside.unwrap_or(false))?;
                parts[k].push(Some(list));
            }
        }
        for k in 0..2 {
            let ne = self.so[k].brep.edges.len();
            let todo: Vec<usize> = (0..ne).filter(|&i| parts[k][i].is_none()).collect();
            let mut moved = true;
            while moved {
                moved = false;
                for &i in &todo {
                    let e = &self.so[k].brep.edges[i];
                    let (av, bv) = (vstat[k].get(&e.v[0]).copied(), vstat[k].get(&e.v[1]).copied());
                    match (av, bv) {
                        (Some(a0), None) => {
                            set_v(&mut vstat, k, e.v[1], a0)?;
                            moved = true;
                        }
                        (None, Some(b0)) => {
                            set_v(&mut vstat, k, e.v[0], b0)?;
                            moved = true;
                        }
                        (Some(a0), Some(b0)) if a0 != b0 => return refuse("edge_parity", vec![("at", "uncut_edge".to_string())]),
                        _ => {}
                    }
                }
                if !moved {
                    let found = todo.iter().copied().find(|&xi| !vstat[k].contains_key(&self.so[k].brep.edges[xi].v[0]));
                    if let Some(i) = found {
                        let e = self.so[k].brep.edges[i].clone();
                        let inside = self.in_solid(1 - k, a::cpoint(&e.c, (e.t[0] + e.t[1]) / 2.0))?;
                        set_v(&mut vstat, k, e.v[0], !inside)?;
                        moved = true;
                    }
                }
            }
            for i in 0..ne {
                let e = self.so[k].brep.edges[i].clone();
                let list: Vec<Part> = match parts[k][i].take() {
                    Some(l) => l,
                    None => vec![Part {
                        t0: e.t[0],
                        t1: e.t[1],
                        v0: -1 - e.v[0] as i64,
                        v1: -1 - e.v[1] as i64,
                        outside: vstat[k].get(&e.v[0]).copied(),
                    }],
                };
                let mut row = Vec::new();
                let keep_k = self.keep_in[k];
                for xp in list.iter().filter(|xp| xp.outside != Some(keep_k)) {
                    let v0 = if xp.v0 < 0 { self.old_v(k, (-1 - xp.v0) as usize) } else { xp.v0 as usize };
                    let v1 = if xp.v1 < 0 { self.old_v(k, (-1 - xp.v1) as usize) } else { xp.v1 as usize };
                    self.en.push(NEdge { c: e.c.clone(), t: [xp.t0, xp.t1], v: [v0, v1] });
                    row.push(Kept { e: self.en.len() - 1, t0: xp.t0, t1: xp.t1 });
                }
                kept[k].push(row);
            }
        }
        Ok(kept)
    }

    // ---- 5, 6: loops and faces, the topology checked, the faces laid out
    fn faces_and_topology(&mut self, kept: &[Vec<Vec<Kept>>; 2], tol: f64) -> Result<SbOut, Refuse> {
        let mut out = OutFaces { faces: Vec::new(), from: Vec::new(), same: Vec::new(), surfaces: Vec::new() };
        let mut nurbs_trim: Vec<(usize, usize, usize, Vec<Vec<DSeg>>)> = Vec::new(); // (result face, solid, face, loops)
        let flip = self.flip;
        let keep_in = self.keep_in;
        let ptol = self.ptol;
        for k in 0..2 {
            for fi in 0..self.faces[k].len() {
                let fout_dbl = self.faces[k][fi].out;
                let mut segs: Vec<DSeg> = Vec::new();
                let mut whole = self.pieces[k][fi].is_empty();
                let loops_in = self.so[k].brep.faces[fi].loops.clone();
                for lp in &loops_in {
                    for &ce in lp {
                        let ei = br::ce_edge(ce);
                        let list = &kept[k][ei];
                        let e = &self.so[k].brep.edges[ei];
                        if list.len() != 1 || list[0].t0 != e.t[0] || list[0].t1 != e.t[1] {
                            whole = false;
                        }
                        for xk in list {
                            segs.push(DSeg { e: xk.e, fwd: (ce > 0) != flip[k], a: 0, b: 0 });
                        }
                    }
                }
                for p in &self.pieces[k][fi] {
                    segs.push(DSeg { e: p.e, fwd: p.fwd, a: 0, b: 0 });
                }
                if loops_in.is_empty() && self.pieces[k][fi].is_empty() {
                    let w = &self.faces[k][fi].w;
                    let mp = x::eval_at(w, (w.du.0 + w.du.1) / 2.0, (w.dv.0 + w.dv.1) / 2.0).p;
                    if (!self.in_solid(1 - k, mp)?) != keep_in[k] {
                        self.add_face(&mut out, k, fi, Vec::new(), true);
                    }
                    continue;
                }
                if segs.is_empty() {
                    continue;
                }
                for sg in segs.iter_mut() {
                    let e = &self.en[sg.e];
                    sg.a = if sg.fwd { e.v[0] } else { e.v[1] };
                    sg.b = if sg.fwd { e.v[1] } else { e.v[0] };
                }
                if whole {
                    // the face as it was: its loops in its own order
                    let mut m: HashMap<i64, usize> = HashMap::new();
                    for lp in &loops_in {
                        for &ce in lp {
                            m.insert(ce, kept[k][br::ce_edge(ce)][0].e);
                        }
                    }
                    let loops: Vec<Vec<i64>> = loops_in
                        .iter()
                        .map(|lp| {
                            let l: Vec<i64> = lp.iter().map(|&ce| (if ce > 0 { 1 } else { -1 }) * (m[&ce] as i64 + 1)).collect();
                            if flip[k] { l.into_iter().rev().map(|z| -z).collect() } else { l }
                        })
                        .collect();
                    self.add_face(&mut out, k, fi, loops, true);
                    continue;
                }
                let mut from: HashMap<usize, usize> = HashMap::new();
                for (si, sg) in segs.iter().enumerate() {
                    if from.contains_key(&sg.a) {
                        return refuse(
                            "topology",
                            vec![("at", "vertex_fan".to_string()), ("face", fi.to_string()), ("solid", k.to_string())],
                        );
                    }
                    from.insert(sg.a, si);
                }
                let mut loops: Vec<Vec<usize>> = Vec::new();
                let mut done = vec![false; segs.len()];
                for s0 in 0..segs.len() {
                    if done[s0] {
                        continue;
                    }
                    let mut l: Vec<usize> = Vec::new();
                    let mut cur = Some(s0);
                    let mut guard = 0;
                    loop {
                        let Some(sc) = cur else {
                            return refuse(
                                "topology",
                                vec![("at", "open_loop".to_string()), ("face", fi.to_string()), ("solid", k.to_string())],
                            );
                        };
                        if done[sc] || guard > segs.len() {
                            return refuse(
                                "topology",
                                vec![("at", "open_loop".to_string()), ("face", fi.to_string()), ("solid", k.to_string())],
                            );
                        }
                        done[sc] = true;
                        l.push(sc);
                        if segs[sc].b == segs[s0].a {
                            break;
                        }
                        cur = from.get(&segs[sc].b).copied();
                        guard += 1;
                    }
                    loops.push(l);
                }
                // group the loops into faces, in the patch's (u, v)
                let f = &self.faces[k][fi];
                let sign = if flip[k] { -fout_dbl } else { fout_dbl };
                let pl: Vec<Poly> = loops
                    .iter()
                    .map(|l| {
                        let ps: Vec<PSeg> = l
                            .iter()
                            .map(|&si| {
                                let sg = &segs[si];
                                let e = &self.en[sg.e];
                                if sg.fwd {
                                    PSeg { c: e.c.clone(), t0: e.t[0], t1: e.t[1], ce: 0 }
                                } else {
                                    PSeg { c: e.c.clone(), t0: e.t[1], t1: e.t[0], ce: 0 }
                                }
                            })
                            .collect();
                        f.poly_of(&ps, ptol)
                    })
                    .collect();
                let mut parent: Vec<usize> = (0..loops.len()).collect();
                fn find(parent: &mut [usize], mut a0: usize) -> usize {
                    while parent[a0] != a0 {
                        parent[a0] = parent[parent[a0]];
                        a0 = parent[a0];
                    }
                    a0
                }
                let sc = |uv: P2| -> P2 { [uv[0] * f.su, uv[1] * f.sv] };
                for i in 0..loops.len() {
                    for j in i + 1..loops.len() {
                        // the nearest pair of points of the two loops (the second in any of its turns round a closed patch)
                        let mut best: Option<(f64, usize, usize, P2, P2, P2)> = None;
                        let bi = pl[i].bb;
                        for sh in f.shifts_to(&pl[j], [bi[0] - f.tu, bi[1] - f.tv], [bi[2] + f.tu, bi[3] + f.tv]) {
                            for a0 in 0..pl[i].pts.len().saturating_sub(1) {
                                let p = sc(pl[i].pts[a0].uv);
                                for b0 in 0..pl[j].pts.len().saturating_sub(1) {
                                    let q = sc([pl[j].pts[b0].uv[0] + sh[0], pl[j].pts[b0].uv[1] + sh[1]]);
                                    let d = js::hypot2(p[0] - q[0], p[1] - q[1]);
                                    if best.as_ref().is_none_or(|b| d < b.0) {
                                        best = Some((d, a0, b0, sh, p, q));
                                    }
                                }
                            }
                        }
                        let Some((_, ba, bb_, bsh, bp, bq)) = best else {
                            return refuse("topology", vec![("at", "loop_pair".to_string())]);
                        };
                        let w = [bq[0] - bp[0], bq[1] - bp[1]];
                        // what the segment between them crosses first from either end (any loop, any turn)
                        let mut first: Option<(f64, usize)> = None;
                        let mut last: Option<(f64, usize)> = None;
                        let pu = pl[i].pts[ba].uv;
                        let qu = [pl[j].pts[bb_].uv[0] + bsh[0], pl[j].pts[bb_].uv[1] + bsh[1]];
                        let slo = [js::min(pu[0], qu[0]), js::min(pu[1], qu[1])];
                        let shi = [js::max(pu[0], qu[0]), js::max(pu[1], qu[1])];
                        for (l, poly) in pl.iter().enumerate() {
                            for sh in f.shifts_to(poly, slo, shi) {
                                for c0 in 0..poly.pts.len().saturating_sub(1) {
                                    let skip_i = l == i
                                        && sh[0] == 0.0
                                        && sh[1] == 0.0
                                        && (c0 == ba || c0 + 1 == ba || (ba == 0 && c0 + 2 == poly.pts.len()));
                                    let skip_j = l == j
                                        && sh[0] == bsh[0]
                                        && sh[1] == bsh[1]
                                        && (c0 == bb_ || c0 + 1 == bb_ || (bb_ == 0 && c0 + 2 == poly.pts.len()));
                                    if skip_i || skip_j {
                                        continue;
                                    }
                                    let u0 = sc([poly.pts[c0].uv[0] + sh[0], poly.pts[c0].uv[1] + sh[1]]);
                                    let u1 = sc([poly.pts[c0 + 1].uv[0] + sh[0], poly.pts[c0 + 1].uv[1] + sh[1]]);
                                    let (ex, ey) = (u1[0] - u0[0], u1[1] - u0[1]);
                                    let den = w[0] * ey - w[1] * ex;
                                    if den.abs() < 1e-300 {
                                        continue;
                                    }
                                    let s_ = ((u0[0] - bp[0]) * ey - (u0[1] - bp[1]) * ex) / den;
                                    let r = ((u0[0] - bp[0]) * w[1] - (u0[1] - bp[1]) * w[0]) / den;
                                    if s_ <= 1e-9 || s_ >= 1.0 - 1e-9 || !(0.0..=1.0).contains(&r) {
                                        continue;
                                    }
                                    if first.is_none_or(|fq| s_ < fq.0) {
                                        first = Some((s_, l));
                                    }
                                    if last.is_none_or(|lq| s_ > lq.0) {
                                        last = Some((s_, l));
                                    }
                                }
                            }
                        }
                        let ps = |l: usize| -> Vec<P2> { pl[l].pts.iter().map(|q| sc(q.uv)).collect() };
                        if left_at(&ps(i), ba, 0.0, w) == (sign > 0.0) {
                            let t = first.map_or(j, |fq| fq.1);
                            let ri = find(&mut parent, i);
                            let rt = find(&mut parent, t);
                            parent[ri] = rt;
                        }
                        if left_at(&ps(j), bb_, 0.0, [-w[0], -w[1]]) == (sign > 0.0) {
                            let t = last.map_or(i, |lq| lq.1);
                            let rj = find(&mut parent, j);
                            let rt = find(&mut parent, t);
                            parent[rj] = rt;
                        }
                    }
                }
                let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
                for i in 0..loops.len() {
                    let g = find(&mut parent, i);
                    match groups.iter_mut().find(|q| q.0 == g) {
                        Some(q) => q.1.push(i),
                        None => groups.push((g, vec![i])),
                    }
                }
                let is_nurbs = self.faces[k][fi].is_nurbs();
                for (_, g) in &groups {
                    let loops_out: Vec<Vec<i64>> = g
                        .iter()
                        .map(|&i| loops[i].iter().map(|&si| (if segs[si].fwd { 1 } else { -1 }) * (segs[si].e as i64 + 1)).collect())
                        .collect();
                    let rf = self.add_face(&mut out, k, fi, loops_out, false);
                    if is_nurbs {
                        nurbs_trim.push((rf, k, fi, g.iter().map(|&i| loops[i].iter().map(|&si| segs[si]).collect()).collect()));
                    }
                }
            }
        }
        if out.faces.is_empty() {
            return Ok(SbOut::Empty);
        }
        // ---- 6: the topology, checked; then the faces laid out
        let mut used: HashMap<usize, usize> = HashMap::new();
        let mut vertices: Vec<P3> = Vec::new();
        let mut e_used: HashMap<usize, usize> = HashMap::new();
        let mut edges: Vec<Edge> = Vec::new();
        let en = &self.en;
        let vp = &self.vp;
        let mut vi = |v: usize, vertices: &mut Vec<P3>| -> usize {
            *used.entry(v).or_insert_with(|| {
                vertices.push(vp[v]);
                vertices.len() - 1
            })
        };
        for f in out.faces.iter_mut() {
            for l in f.loops.iter_mut() {
                for ce in l.iter_mut() {
                    let e = br::ce_edge(*ce);
                    let i = match e_used.get(&e) {
                        Some(&i) => i,
                        None => {
                            let xe = &en[e];
                            let i = edges.len();
                            let (v0, v1) = (vi(xe.v[0], &mut vertices), vi(xe.v[1], &mut vertices));
                            edges.push(Edge { c: xe.c.clone(), t: [xe.t[0], xe.t[1]], v: [v0, v1] });
                            e_used.insert(e, i);
                            i
                        }
                    };
                    *ce = (if *ce > 0 { 1 } else { -1 }) * (i as i64 + 1);
                }
            }
        }
        let brep = Brep { surfaces: out.surfaces.clone(), vertices, edges, faces: out.faces.clone(), sig: None, tol: None };
        let chk = br::check(&brep);
        if !chk.ok {
            return refuse(
                "topology",
                vec![
                    ("at", "check".to_string()),
                    ("badEdges", chk.bad_edges.to_string()),
                    ("openLoops", chk.open_loops.to_string()),
                    ("euler", chk.euler.to_string()),
                ],
            );
        }
        let mut reuse: HashMap<usize, Item> = HashMap::new();
        for (i, yes) in out.same.iter().enumerate() {
            if *yes {
                let (sk, sf) = out.from[i];
                let it = &self.so[sk].items[sf];
                reuse.insert(i, Item { surface: it.surface.clone(), trim: it.trim.clone() });
            }
        }
        for (fi, k, face, ls) in &nurbs_trim {
            let f = &self.faces[*k][*face];
            let sign = if flip[*k] { -f.out } else { f.out };
            let loops: Vec<Vec<LoopEdge>> = ls
                .iter()
                .map(|l| l.iter().map(|sg| LoopEdge { c: self.en[sg.e].c.clone(), t: self.en[sg.e].t, fwd: sg.fwd }).collect())
                .collect();
            let (surface, trim) = ff::trim_for(&f.w.s, &loops, sign, tol)?;
            reuse.insert(*fi, Item { surface, trim });
        }
        let laid = br::to_faces(&brep, tol, Some(&reuse))?;
        Ok(SbOut::Done(Box::new(SbResult { brep: laid.brep, items: laid.items, from: out.from, same: out.same, stats: self.stats })))
    }
}

struct Cand {
    s: f64,
    ce: i64,
    t: f64,
    j: usize,
}
struct Span {
    s0: f64,
    s1: f64,
    v0: Option<CutRef>,
    v1: Option<CutRef>,
    whole: bool,
}
