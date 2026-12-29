//! nurbs/filletsheet.js — cc-nurbs (MW.1671): a rolling-ball fillet between two surfaces that are not faces of one solid, carried on over
//! the faces that join them smoothly, with each crossed face trimmed back (no Boolean). Ported from
//! `modelcraft-v0.17.0/app/nurbs/filletsheet.js`: `fillet_between`, `ball_sides`, `join_strips`, `shown_at`, `to_border`, `bend_radius`.
//!
//! Errors (`nurbs.err.*`): fb_radius, fb_same, fb_none {radius}, fb_tight {name, radius}.
//! Stops (`report.stops`, not errors): crease {name, other, angle}, tight {name, radius}, edge (a free edge: the plain end).

use std::collections::{HashMap, HashSet};

use crate::js;
use crate::nurbs_blend::{self as bl, CHAIN_DEGREES};
use crate::nurbs_construct as k;
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_mutual::cut_path;
use crate::nurbs_sheet::{SheetItem, SheetOpts, piece_uv, sheet_of};
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{self as tr, Fail, FailVar, Trim};
use crate::nurbs_vec as v;

type P3 = [f64; 3];
type P2 = [f64; 2];
type R<T> = Result<T, Fail>;

/// The most steps of the march.
pub const MAX_STEPS: usize = 4000;
/// The most stations of a run's sections.
pub const MAX_STATIONS: usize = 257;
const DEG: f64 = 180.0 / std::f64::consts::PI;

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
    v::len(&a)
}
fn dist(a: P3, b: P3) -> f64 {
    v::dist(&a, &b)
}
fn norm(a: P3) -> P3 {
    let l = len(a);
    if l > 1e-300 { mul(a, 1.0 / l) } else { [0.0; 3] }
}
fn lerp(a: P3, b: P3, t: f64) -> P3 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn angle(a: P3, b: P3) -> f64 {
    v::angle(&a, &b)
}
fn round_to(x: f64, k: f64) -> f64 {
    js::round(x * k) / k
}
fn name_of(it: &SheetItem) -> String {
    if !it.name.is_empty() { it.name.clone() } else { it.id.clone() }
}
fn none_err(r: f64) -> Fail {
    Fail::with("nurbs.err.fb_none", vec![("radius", FailVar::Num(round_to(r, 1e4)))])
}
fn tight_err(name: String, radius: f64) -> Fail {
    Fail::with("nurbs.err.fb_tight", vec![("name", FailVar::Text(name)), ("radius", FailVar::Num(radius))])
}
fn up(e: &'static str) -> Fail {
    Fail::new(e)
}

fn box_of(sf: &Surface) -> (P3, P3) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for row in &sf.cvs {
        for p in row {
            for q in 0..3 {
                lo[q] = js::min(lo[q], p[q]);
                hi[q] = js::max(hi[q], p[q]);
            }
        }
    }
    (lo, hi)
}

/// How two surfaces meet along edges.
#[derive(Clone, Debug)]
pub struct Join {
    /// Degrees, the worst.
    pub angle: f64,
    /// ±1 of the normals.
    pub sense: i32,
    /// 3D polylines of the shared edge.
    pub parts: Vec<Vec<P3>>,
}

/// `joinOf(a, b, tol)`: how two surfaces meet along edges; `None` when they share none.
pub fn join_of(a: &SheetItem, b: &SheetItem, tol: f64) -> Option<Join> {
    let items = [a.clone(), b.clone()];
    let sh = sheet_of(&items, &SheetOpts { tol, ..SheetOpts::default() }).ok()?;
    if sh.shared.is_empty() {
        return None;
    }
    let sense = sh.neighbours.first().and_then(|n| n.first()).map(|n| n.sense).unwrap_or(1);
    let parts = sh
        .shared
        .iter()
        .map(|e| {
            (0..33)
                .map(|q| {
                    let uv = piece_uv(&items[e.a], &e.piece, e.t0 + (e.t1 - e.t0) * q as f64 / 32.0);
                    s::point(&items[e.a].surface, uv[0], uv[1])
                })
                .collect()
        })
        .collect();
    Some(Join { angle: sh.angle, sense, parts })
}

struct Link {
    face: usize,
    parts: Vec<Vec<P3>>,
}
struct Crease {
    face: usize,
    angle: f64,
    parts: Vec<Vec<P3>>,
}

/// The faces of one side: the picked one and, when carrying on, everything joined to it smoothly. Creased neighbours are kept to say so.
pub struct Side {
    /// Face → ±1 (the way its normal turns against the picked face's), in the order they were reached.
    flip: Vec<(usize, f64)>,
    links: HashMap<usize, Vec<Link>>,
    creases: HashMap<usize, Vec<Crease>>,
}
impl Side {
    fn flip_of(&self, i: usize) -> f64 {
        self.flip.iter().find(|q| q.0 == i).map(|q| q.1).unwrap_or(f64::NAN)
    }
    fn has(&self, i: usize) -> bool {
        self.flip.iter().any(|q| q.0 == i)
    }
    fn keys(&self) -> Vec<usize> {
        self.flip.iter().map(|q| q.0).collect()
    }
}

/// A function of two face numbers giving the tolerance their join is judged by (`joinTol`).
pub type JoinTol<'a> = &'a dyn Fn(usize, usize) -> Option<f64>;

fn side_of(items: &[SheetItem], start: usize, other: usize, carry: bool, join_tol: Option<JoinTol>) -> Side {
    let mut sd = Side { flip: vec![(start, 1.0)], links: HashMap::new(), creases: HashMap::new() };
    let mut queue = vec![start];
    let boxes: Vec<(P3, P3)> = items.iter().map(|it| box_of(&it.surface)).collect();
    let touch = |i: usize, j: usize| (0..3).all(|q| boxes[i].0[q] <= boxes[j].1[q] + 0.05 && boxes[j].0[q] <= boxes[i].1[q] + 0.05);
    let mut qi = 0;
    while qi < queue.len() {
        let i = queue[qi];
        qi += 1;
        sd.links.entry(i).or_default();
        sd.creases.entry(i).or_default();
        for j in 0..items.len() {
            if j == i || j == other || !touch(i, j) {
                continue;
            }
            let jt = match join_tol.and_then(|f| f(i, j)) {
                Some(x) if x != 0.0 && !x.is_nan() => x,
                _ => 0.05,
            };
            let Some(jn) = join_of(&items[i], &items[j], jt) else { continue };
            if jn.angle > CHAIN_DEGREES {
                sd.creases.entry(i).or_default().push(Crease { face: j, angle: jn.angle, parts: jn.parts });
                continue;
            }
            sd.links.entry(i).or_default().push(Link { face: j, parts: jn.parts });
            if !sd.has(j) && carry {
                let f = sd.flip_of(i) * jn.sense as f64;
                sd.flip.push((j, f));
                queue.push(j);
            }
        }
    }
    sd
}

fn seg_dist(p: P3, a: P3, b: P3) -> f64 {
    let d = sub(b, a);
    let l = dot(d, d);
    let t = if l > 0.0 { js::min(1.0, js::max(0.0, dot(sub(p, a), d) / l)) } else { 0.0 };
    dist(p, add(a, mul(d, t)))
}
fn poly_dist(p: P3, l: &[P3]) -> f64 {
    let mut d = f64::INFINITY;
    for i in 0..l.len().saturating_sub(1) {
        d = js::min(d, seg_dist(p, l[i], l[i + 1]));
    }
    d
}

fn loops_of(t: &Trim) -> Vec<&Vec<P2>> {
    let mut out = Vec::new();
    if let Some(o) = &t.outer {
        out.push(o);
    }
    out.extend(t.holes.iter());
    out
}

/// Is (u, v) on the shown part of the face (the border counts)?
pub fn shown_at(it: &SheetItem, uv: P2) -> bool {
    let Some(trim) = &it.trim else { return true };
    if tr::contains(&it.surface, Some(trim), uv[0], uv[1]) {
        return true;
    }
    let p = s::point(&it.surface, uv[0], uv[1]);
    loops_of(trim).iter().any(|l| {
        let mut pts: Vec<P3> = l.iter().map(|q| s::point(&it.surface, q[0], q[1])).collect();
        if let Some(f) = l.first() {
            pts.push(s::point(&it.surface, f[0], f[1]));
        }
        poly_dist(p, &pts) < 1e-4
    })
}

/// Distance in mm from a place on a face to its border (patch edges or loops).
pub fn to_border(it: &SheetItem, p: P3) -> f64 {
    let sf = &it.surface;
    let mut loops: Vec<Vec<P3>> = Vec::new();
    if let Some(t) = &it.trim {
        for l in loops_of(t) {
            let mut pts: Vec<P3> = l.iter().map(|q| s::point(sf, q[0], q[1])).collect();
            if let Some(f) = l.first() {
                pts.push(s::point(sf, f[0], f[1]));
            }
            loops.push(pts);
        }
    }
    if it.trim.as_ref().is_none_or(|t| t.outer.is_none()) {
        for e in ["u0", "u1", "v0", "v1"] {
            let Ok(q) = s::edge_params(sf, e) else { continue };
            let mut pts = Vec::new();
            for kk in 0..=32 {
                if let Ok(uv) = s::edge_uv(sf, e, q.a + (q.b - q.a) * kk as f64 / 32.0) {
                    pts.push(s::point(sf, uv.0, uv.1));
                }
            }
            loops.push(pts);
        }
    }
    loops.iter().fold(f64::INFINITY, |d, l| js::min(d, poly_dist(p, l)))
}

/// The largest radius that fits the face's bend toward the ball side (sampled): infinity when it never bends toward it.
pub fn bend_radius(it: &SheetItem, sign: f64) -> f64 {
    let (ua, ub) = s::domain_u(&it.surface);
    let (va, vb) = s::domain_v(&it.surface);
    let mut kk = 0.0;
    for i in 0..=12 {
        for j in 0..=12 {
            let u = ua + (ub - ua) * (i as f64 + 0.5) / 13.0;
            let vv = va + (vb - va) * (j as f64 + 0.5) / 13.0;
            if !shown_at(it, [u, vv]) {
                continue;
            }
            let cu = s::curvature(&it.surface, u, vv);
            kk = js::max(kk, js::max(cu.k1 * sign, cu.k2 * sign));
        }
    }
    if kk > 1e-12 { 1.0 / kk } else { f64::INFINITY }
}

/// A strip of a fillet and the length of the centre line it follows.
pub struct Strip<'a> {
    pub s: &'a Surface,
    pub len: f64,
}

/// Strips with the same section knots, end to end along v, as one surface (a triple knot at each join); `None` when the ends differ.
pub fn join_strips(list: &[Strip], tol: f64) -> Option<Surface> {
    let f = list.first()?.s;
    let deg = f.deg_v;
    if list.iter().any(|q| q.s.deg_v != deg || q.s.deg_u != f.deg_u || q.s.cvs.len() != f.cvs.len()) {
        return None;
    }
    let total: f64 = list.iter().map(|q| q.len).sum();
    let mut cvs: Vec<Vec<P3>> = f.cvs.iter().map(|_| Vec::new()).collect();
    let mut w: Vec<Vec<f64>> = f.cvs.iter().map(|_| Vec::new()).collect();
    let mut knots_v = vec![0.0; deg + 1];
    let mut done = 0.0;
    for (kk, q) in list.iter().enumerate() {
        let sf = q.s;
        let a = sf.knots_v[deg];
        let b = sf.knots_v[sf.cvs[0].len()];
        let at = |x: f64| (done + q.len * (x - a) / (b - a)) / total;
        for i in 0..cvs.len() {
            let row = &sf.cvs[i];
            let wr: Vec<f64> = match &sf.w {
                Some(ww) => ww[i].clone(),
                None => vec![1.0; row.len()],
            };
            let mut from = 0;
            if kk > 0 {
                let last = *cvs[i].last()?;
                let lw = *w[i].last()?;
                if dist(last, row[0]) > tol || (lw - wr[0]).abs() > 1e-6 {
                    return None;
                }
                let n = cvs[i].len();
                cvs[i][n - 1] = lerp(last, row[0], 0.5);
                from = 1;
            }
            for j in from..row.len() {
                cvs[i].push(row[j]);
                w[i].push(wr[j]);
            }
        }
        for j in (deg + 1)..sf.cvs[0].len() {
            knots_v.push(at(sf.knots_v[j]));
        }
        done += q.len;
        let last = kk == list.len() - 1;
        for _ in 0..(if last { deg + 1 } else { deg }) {
            knots_v.push(if last { 1.0 } else { done / total });
        }
    }
    s::clean_surface(f.deg_u as i64, deg as i64, &f.knots_u, &knots_v, &cvs, Some(&w), c::MAX_CVS, c::MAX_DEG).ok()
}

/// The sides of the picked surfaces the ball goes on, with arrows for the view.
#[derive(Clone, Debug)]
pub struct Sides {
    pub sig_a: f64,
    pub sig_b: f64,
    pub p3a: P3,
    pub p3b: P3,
    pub arrows: [Arrow; 2],
}
/// An arrow for the view.
#[derive(Clone, Copy, Debug)]
pub struct Arrow {
    pub from: P3,
    pub dir: P3,
    pub length: f64,
}

/// The options of [`ball_sides`].
#[derive(Clone, Copy, Debug, Default)]
pub struct SideOpts {
    pub pick_a: Option<P2>,
    pub pick_b: Option<P2>,
    pub flip_a: bool,
    pub flip_b: bool,
    pub size: f64,
}

/// Which side of each picked surface the ball goes on: the side on which the other one was clicked; Flip turns it.
pub fn ball_sides(it_a: &SheetItem, it_b: &SheetItem, o: &SideOpts) -> Sides {
    let centre = |sf: &Surface| {
        let (ua, ub) = s::domain_u(sf);
        let (va, vb) = s::domain_v(sf);
        [(ua + ub) / 2.0, (va + vb) / 2.0]
    };
    let uv_a = o.pick_a.unwrap_or_else(|| centre(&it_a.surface));
    let uv_b = o.pick_b.unwrap_or_else(|| centre(&it_b.surface));
    let p3a = s::point(&it_a.surface, uv_a[0], uv_a[1]);
    let p3b = s::point(&it_b.surface, uv_b[0], uv_b[1]);
    let scale = if o.size != 0.0 && !o.size.is_nan() { o.size } else { js::max(s::size(&it_a.surface), s::size(&it_b.surface)) };
    let sign = |it: &SheetItem, p: P3| -> f64 {
        let sf = &it.surface;
        let f = s::closest_point(sf, p, None);
        if dot(sub(p, f.2), s::normal(sf, f.0, f.1)) < -1e-6 * scale { -1.0 } else { 1.0 }
    };
    let sig_a = sign(it_a, p3b) * if o.flip_a { -1.0 } else { 1.0 };
    let sig_b = sign(it_b, p3a) * if o.flip_b { -1.0 } else { 1.0 };
    let arrow = |it: &SheetItem, uv: P2, p: P3, sig: f64| Arrow {
        from: p,
        dir: mul(norm(s::normal(&it.surface, uv[0], uv[1])), sig),
        length: scale * 0.12,
    };
    Sides { sig_a, sig_b, p3a, p3b, arrows: [arrow(it_a, uv_a, p3a, sig_a), arrow(it_b, uv_b, p3b, sig_b)] }
}

/// The options of [`fillet_between`].
#[derive(Clone, Copy)]
pub struct Opts<'a> {
    pub radius: f64,
    pub pick_a: Option<P2>,
    pub pick_b: Option<P2>,
    pub flip_a: bool,
    pub flip_b: bool,
    pub carry: bool,
    /// `both`, `a`, `b` or `none`.
    pub trim: &'a str,
    pub one: bool,
    pub tol: f64,
    pub join_tol: Option<JoinTol<'a>>,
}
impl Default for Opts<'_> {
    fn default() -> Self {
        Opts {
            radius: 5.0,
            pick_a: None,
            pick_b: None,
            flip_a: false,
            flip_b: false,
            carry: true,
            trim: "both",
            one: false,
            tol: 0.01,
            join_tol: None,
        }
    }
}

/// Where a march stopped, or what it noted.
#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    /// `crease`, `tight` or `edge`.
    pub why: String,
    pub name: Option<String>,
    pub other: Option<String>,
    pub angle: Option<f64>,
    pub radius: Option<f64>,
}
/// A note on a face that was cut.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// `carried` or `whole`.
    pub note: &'static str,
    pub name: String,
}

/// The report of a fillet between two surfaces.
#[derive(Clone, Debug)]
pub struct Report {
    pub radius: f64,
    pub side_a: f64,
    pub side_b: f64,
    pub strips: usize,
    pub pairs: usize,
    pub length: f64,
    pub closed: bool,
    pub faces_a: usize,
    pub faces_b: usize,
    pub gap_a: f64,
    pub gap_b: f64,
    pub angle: f64,
    pub radius_error: f64,
    pub dev: f64,
    pub tol: f64,
    pub one: Option<bool>,
    pub stops: Vec<Stop>,
    pub notes: Vec<Note>,
}

/// The result of [`fillet_between`].
#[derive(Clone, Debug)]
pub struct Out {
    pub strips: Vec<Surface>,
    /// Face index → its new trim.
    pub cuts: Vec<(usize, Option<Trim>)>,
    pub drop: Vec<usize>,
    pub report: Report,
}

/// One ball of the march.
#[derive(Clone, Debug)]
struct Ball {
    c: P3,
    p_a: P3,
    p_b: P3,
    uv_a: P2,
    uv_b: P2,
    n_a: P3,
    n_b: P3,
    a: usize,
    b: usize,
    ok: bool,
}

struct Run {
    a: usize,
    b: usize,
    list: Vec<Ball>,
    at: Vec<f64>,
    len: f64,
    balls: Vec<Ball>,
    surface: Option<Surface>,
    dev: f64,
}

struct March {
    list: Vec<Ball>,
    closed: bool,
}

struct Cx<'a> {
    items: &'a [SheetItem],
    side_a: &'a Side,
    side_b: &'a Side,
    sig_a: f64,
    sig_b: f64,
    r: f64,
    size: f64,
    p3a: P3,
    p3b: P3,
}

impl Cx<'_> {
    fn sgn_a(&self, i: usize) -> f64 {
        self.sig_a * self.side_a.flip_of(i)
    }
    fn sgn_b(&self, i: usize) -> f64 {
        self.sig_b * self.side_b.flip_of(i)
    }
    fn foot(&self, i: usize, p: P3) -> P2 {
        let f = s::closest_point(&self.items[i].surface, p, None);
        [f.0, f.1]
    }
    /// One ball on a pair of faces.
    fn ball(&self, a: usize, b: usize, e: P3, t: P3, g_a: Option<P2>, g_b: Option<P2>) -> Option<Ball> {
        let sa = &self.items[a].surface;
        let sb = &self.items[b].surface;
        let o = bl::BallOpts {
            uv_a: Some(g_a.unwrap_or_else(|| self.foot(a, e))),
            uv_b: Some(g_b.unwrap_or_else(|| self.foot(b, e))),
            s_a: self.sgn_a(a),
            s_b: self.sgn_b(b),
            size: js::max(self.size, 1.0),
        };
        let got = bl::rolling_ball(sa, sb, e, t, self.r, 1.0, &o)?;
        let n_a = mul(s::normal(sa, got.uv_a[0], got.uv_a[1]), self.sgn_a(a));
        let n_b = mul(s::normal(sb, got.uv_b[0], got.uv_b[1]), self.sgn_b(b));
        let ok = got.ok_a && got.ok_b && shown_at(&self.items[a], got.uv_a) && shown_at(&self.items[b], got.uv_b);
        Some(Ball { c: got.c, p_a: got.p_a, p_b: got.p_b, uv_a: got.uv_a, uv_b: got.uv_b, n_a, n_b, a, b, ok })
    }
    fn tangent_at(&self, b: &Ball, reference: Option<P3>) -> Option<P3> {
        let mut d = v::cross(b.n_a, b.n_b);
        if len(d) < 1e-9 {
            return None;
        }
        d = norm(d);
        Some(match reference {
            Some(r) if dot(d, r) < 0.0 => mul(d, -1.0),
            _ => d,
        })
    }

    /// The first ball: samples on a face of each side whose offsets nearly meet, then solved.
    fn seed(&self, ia: usize, ib: usize) -> Option<Ball> {
        let mut tries: Vec<Ball> = Vec::new();
        let mut a_list = vec![ia];
        a_list.extend(self.side_a.keys().into_iter().filter(|i| *i != ia));
        let mut b_list = vec![ib];
        b_list.extend(self.side_b.keys().into_iter().filter(|i| *i != ib));
        for (as_, bs) in [(vec![ia], vec![ib]), (a_list, b_list)] {
            for &a in &as_ {
                for &b in &bs {
                    let sa = &self.items[a].surface;
                    let (ua, ub) = s::domain_u(sa);
                    let (va, vb) = s::domain_v(sa);
                    let nn = 16;
                    #[derive(Clone)]
                    struct Near {
                        a: usize,
                        b: usize,
                        uv: P2,
                        uv_b: P2,
                        c: P3,
                        n: P3,
                        nb: P3,
                        score: f64,
                    }
                    let mut near: Vec<Near> = Vec::new();
                    for i in 0..=nn {
                        for j in 0..=nn {
                            let uv = [
                                ua + (ub - ua) * (i as f64 + 0.5) / (nn as f64 + 1.0),
                                va + (vb - va) * (j as f64 + 0.5) / (nn as f64 + 1.0),
                            ];
                            if !shown_at(&self.items[a], uv) {
                                continue;
                            }
                            let p = s::point(sa, uv[0], uv[1]);
                            let n = mul(s::normal(sa, uv[0], uv[1]), self.sgn_a(a));
                            let cc = add(p, mul(n, self.r));
                            let fb = s::closest_point(&self.items[b].surface, cc, None);
                            let nb = mul(s::normal(&self.items[b].surface, fb.0, fb.1), self.sgn_b(b));
                            let g = dot(sub(cc, fb.2), nb) - self.r;
                            near.push(Near {
                                a,
                                b,
                                uv,
                                uv_b: [fb.0, fb.1],
                                c: cc,
                                n,
                                nb,
                                score: g.abs() + 0.02 * (dist(p, self.p3a) + dist(cc, self.p3b)),
                            });
                        }
                    }
                    js::sort_by(&mut near, |x, y| x.score - y.score);
                    for q in near.iter().take(12) {
                        let t = v::cross(q.n, q.nb);
                        if len(t) < 1e-9 {
                            continue;
                        }
                        if let Some(got) = self.ball(q.a, q.b, q.c, norm(t), Some(q.uv), Some(q.uv_b)) {
                            if got.ok {
                                tries.push(got);
                            }
                        }
                    }
                }
            }
            if !tries.is_empty() {
                break;
            }
        }
        let near = |x: &Ball| dist(x.p_a, self.p3a) + dist(x.p_b, self.p3b);
        let mut it = tries.into_iter();
        let mut best = it.next()?;
        for y in it {
            if near(&y) < near(&best) {
                best = y;
            }
        }
        Some(best)
    }

    /// The face of a ball that bends toward it more than the radius allows.
    fn bent(&self, a: usize, b: usize) -> Option<(String, f64)> {
        for (i, side, sig) in [(a, self.side_a, self.sig_a), (b, self.side_b, self.sig_b)] {
            let m = bend_radius(&self.items[i], sig * side.flip_of(i));
            if m <= self.r * (1.0 + 1e-9) {
                return Some((name_of(&self.items[i]), round_to(m * 0.999, 1000.0)));
            }
        }
        None
    }

    fn step(&self, cur: &Ball, t: P3, h: f64, a: usize, b: usize) -> Option<Ball> {
        let e = add(cur.c, mul(t, h));
        let got = self.ball(a, b, e, t, if a == cur.a { Some(cur.uv_a) } else { None }, if b == cur.b { Some(cur.uv_b) } else { None })?;
        if !got.ok || dist(got.c, cur.c) > 4.0 * h + 1e-9 {
            return None;
        }
        Some(got)
    }

    fn linked(side: &Side, i: usize) -> Vec<usize> {
        side.links.get(&i).map(|l| l.iter().map(|q| q.face).filter(|j| side.has(*j)).collect()).unwrap_or_default()
    }
    fn pairs_after(&self, cur: &Ball) -> Vec<(usize, usize)> {
        let la = Self::linked(self.side_a, cur.a);
        let lb = Self::linked(self.side_b, cur.b);
        let mut out: Vec<(usize, usize)> = la.iter().map(|a| (*a, cur.b)).collect();
        out.extend(lb.iter().map(|b| (cur.a, *b)));
        for a in &la {
            for b in &lb {
                out.push((*a, *b));
            }
        }
        out
    }

    /// Where a march ended: is it at a crease, or at a plain free edge?
    fn why(&self, cur: &Ball, h: f64) -> Stop {
        for (side, i, p) in [(self.side_a, cur.a, cur.p_a), (self.side_b, cur.b, cur.p_b)] {
            let reach = js::max(1e-3 * self.size, 0.05) + 0.5 * h;
            if let Some(cs) = side.creases.get(&i) {
                for cr in cs {
                    if cr.parts.iter().any(|l| poly_dist(p, l) < reach) {
                        return Stop {
                            why: "crease".into(),
                            name: Some(name_of(&self.items[i])),
                            other: Some(name_of(&self.items[cr.face])),
                            angle: Some(round_to(cr.angle, 100.0)),
                            radius: None,
                        };
                    }
                }
            }
        }
        Stop { why: "edge".into(), name: None, other: None, angle: None, radius: None }
    }

    fn tight_stop(t: (String, f64)) -> Stop {
        Stop { why: "tight".into(), name: Some(t.0), other: None, angle: None, radius: Some(t.1) }
    }

    fn march(&self, start: &Ball, t0: P3, h_max: f64, stops: &mut Vec<Stop>) -> March {
        let mut list = vec![start.clone()];
        let mut cur = start.clone();
        let mut t = t0;
        let mut h = h_max;
        let mut travel = 0.0;
        for _ in 0..MAX_STEPS {
            if let Some(got) = self.step(&cur, t, h, cur.a, cur.b) {
                let tn = self.tangent_at(&got, Some(t));
                if let Some(tn) = tn {
                    if angle(t, tn) > 0.15 && h > h_max / 64.0 {
                        h /= 2.0;
                        continue;
                    }
                }
                // round to the start again?
                travel += dist(cur.c, got.c);
                if travel > 4.0 * h_max
                    && got.a == start.a
                    && got.b == start.b
                    && dot(sub(got.c, start.c), t0) >= -1e-9
                    && dot(sub(cur.c, start.c), t0) < 0.0
                    && dist(got.c, start.c) < 2.0 * h_max
                {
                    list.push(start.clone());
                    return March { list, closed: true };
                }
                list.push(got.clone());
                cur = got;
                if let Some(tn) = tn {
                    t = tn;
                }
                h = js::min(h_max, h * 1.5);
                continue;
            }
            // where does the pair we are on end?
            let (mut lo, mut hi, mut last) = (0.0, h, cur.clone());
            for _ in 0..36 {
                let m = (lo + hi) / 2.0;
                match self.step(&cur, t, m, cur.a, cur.b) {
                    Some(q) => {
                        lo = m;
                        last = q;
                    }
                    None => hi = m,
                }
            }
            if lo > 1e-9 * self.size {
                list.push(last.clone());
                travel += dist(cur.c, last.c);
            }
            let tl = self.tangent_at(&last, Some(t)).unwrap_or(t);
            // is there a smooth neighbour to go on with?
            let mut on: Option<Ball> = None;
            'find: for step2 in [1e-4, 1e-2, 0.25, 1.0] {
                for (a, b) in self.pairs_after(&last) {
                    if let Some(q) = self.step(&last, tl, h_max * step2, a, b) {
                        on = Some(q);
                        break 'find;
                    }
                }
            }
            let Some(on) = on else {
                // a tight bend next door?
                for (a, b) in self.pairs_after(&last) {
                    if let Some(tight) = self.bent(a, b) {
                        let near_link = |side: &Side, i: usize, j: usize, p: P3| {
                            i != j
                                && side
                                    .links
                                    .get(&i)
                                    .is_some_and(|ls| ls.iter().any(|l| l.face == j && l.parts.iter().any(|pl| poly_dist(p, pl) < h_max)))
                        };
                        if near_link(self.side_a, last.a, a, last.p_a) || near_link(self.side_b, last.b, b, last.p_b) {
                            stops.push(Self::tight_stop(tight));
                            return March { list, closed: false };
                        }
                    }
                }
                stops.push(self.why(&last, h_max));
                return March { list, closed: false };
            };
            if let Some(tight) = self.bent(on.a, on.b) {
                stops.push(Self::tight_stop(tight));
                return March { list, closed: false };
            }
            // the shared place on the new faces: the same ball, its feet taken on them
            let mut jn = last.clone();
            jn.a = on.a;
            jn.b = on.b;
            jn.uv_a = if on.a == last.a { last.uv_a } else { self.foot(on.a, last.p_a) };
            jn.uv_b = if on.b == last.b { last.uv_b } else { self.foot(on.b, last.p_b) };
            jn.p_a = s::point(&self.items[jn.a].surface, jn.uv_a[0], jn.uv_a[1]);
            jn.p_b = s::point(&self.items[jn.b].surface, jn.uv_b[0], jn.uv_b[1]);
            jn.n_a = mul(s::normal(&self.items[jn.a].surface, jn.uv_a[0], jn.uv_a[1]), self.sgn_a(jn.a));
            jn.n_b = mul(s::normal(&self.items[jn.b].surface, jn.uv_b[0], jn.uv_b[1]), self.sgn_b(jn.b));
            list.push(jn.clone());
            cur = jn.clone();
            t = self.tangent_at(&jn, Some(tl)).unwrap_or(tl);
            h = h_max / 4.0;
            if travel > 4.0 * h_max
                && jn.a == start.a
                && jn.b == start.b
                && dist(jn.c, start.c) < 2.0 * h_max
                && dot(sub(start.c, jn.c), t) >= 0.0
            {
                list.push(start.clone());
                return March { list, closed: true };
            }
        }
        March { list, closed: false }
    }

    fn solve_at(&self, run: &Run, sv: f64) -> Ball {
        let l = &run.list;
        let at = &run.at;
        if sv <= 0.0 {
            return l[0].clone();
        }
        if sv >= run.len {
            return l[l.len() - 1].clone();
        }
        let mut i = 0;
        while i + 2 < l.len() && at[i + 1] < sv {
            i += 1;
        }
        let f = (sv - at[i]) / js::max(1e-300, at[i + 1] - at[i]);
        if f < 1e-9 {
            return l[i].clone();
        }
        let e = lerp(l[i].c, l[i + 1].c, f);
        let t = norm(sub(l[i + 1].c, l[i].c));
        self.ball(run.a, run.b, e, t, Some(l[i].uv_a), Some(l[i].uv_b)).unwrap_or_else(|| l[i].clone())
    }
}

/// `filletBetween(items, ia, ib, opts)`: a rolling-ball fillet between two surfaces that are not faces of one solid, carried on over the
/// faces that join them smoothly, with each crossed face trimmed back.
pub fn fillet_between(items: &[SheetItem], ia: usize, ib: usize, o: &Opts) -> R<Out> {
    let r = o.radius;
    if !(r > 1e-4 && r < 1e5) {
        return Err(Fail::new("nurbs.err.fb_radius"));
    }
    if ia == ib || ia >= items.len() || ib >= items.len() {
        return Err(Fail::new("nurbs.err.fb_same"));
    }
    let t = if o.tol > 0.0 { o.tol } else { 0.01 };
    let side_a = side_of(items, ia, ib, o.carry, o.join_tol);
    let side_b = side_of(items, ib, ia, o.carry, o.join_tol);
    for i in side_b.keys() {
        if side_a.has(i) {
            return Err(Fail::new("nurbs.err.fb_same"));
        }
    }
    let boxes: Vec<(P3, P3)> = side_a.keys().into_iter().chain(side_b.keys()).map(|i| box_of(&items[i].surface)).collect();
    let mut lo = [0.0; 3];
    let mut hi = [0.0; 3];
    for q in 0..3 {
        lo[q] = boxes.iter().fold(f64::INFINITY, |m, b| js::min(m, b.0[q]));
        hi[q] = boxes.iter().fold(f64::NEG_INFINITY, |m, b| js::max(m, b.1[q]));
    }
    let size = dist(lo, hi);

    let sd = ball_sides(&items[ia], &items[ib], &SideOpts { pick_a: o.pick_a, pick_b: o.pick_b, flip_a: o.flip_a, flip_b: o.flip_b, size });
    let cx = Cx { items, side_a: &side_a, side_b: &side_b, sig_a: sd.sig_a, sig_b: sd.sig_b, r, size, p3a: sd.p3a, p3b: sd.p3b };

    let Some(first) = cx.seed(ia, ib) else {
        for (side, sig) in [(&side_a, sd.sig_a), (&side_b, sd.sig_b)] {
            for i in side.keys() {
                let m = bend_radius(&items[i], sig * side.flip_of(i));
                if m <= r {
                    return Err(tight_err(name_of(&items[i]), round_to(m * 0.999, 1000.0)));
                }
            }
        }
        return Err(none_err(r));
    };
    if let Some((name, radius)) = cx.bent(first.a, first.b) {
        return Err(tight_err(name, radius));
    }

    // ---- the march
    let h_max = js::min(r * 0.4, js::max(size * 0.015, r * 0.02));
    let mut stops: Vec<Stop> = Vec::new();
    let t0 = cx.tangent_at(&first, None).ok_or_else(|| none_err(r))?;
    let fwd = cx.march(&first, t0, h_max, &mut stops);
    let mut path = fwd.list.clone();
    let mut closed = fwd.closed;
    if !closed {
        let back = cx.march(&first, mul(t0, -1.0), h_max, &mut stops);
        path = back.list.iter().skip(1).rev().cloned().chain(fwd.list.iter().cloned()).collect();
        closed = back.closed;
        if closed {
            path = back.list.iter().rev().cloned().chain(fwd.list.iter().skip(1).cloned()).collect();
        }
    }

    // a closed run starts where two faces change, so no pair of faces is cut into two strips
    if closed {
        let lp: Vec<Ball> = path[..path.len().saturating_sub(1)].to_vec();
        let i = (0..lp.len()).find(|&kk| kk > 0 && (lp[kk].a != lp[kk - 1].a || lp[kk].b != lp[kk - 1].b));
        if let Some(i) = i {
            path = lp[i..].iter().chain(lp[..i].iter()).cloned().collect();
            if path[0].a == path[path.len() - 1].a && path[0].b == path[path.len() - 1].b {
                let f = path[0].clone();
                path.push(f);
            }
        }
    }

    // ---- runs of one pair of faces
    let mut runs: Vec<Run> = Vec::new();
    for q in &path {
        match runs.last_mut() {
            Some(run) if run.a == q.a && run.b == q.b => run.list.push(q.clone()),
            _ => runs.push(Run {
                a: q.a,
                b: q.b,
                list: vec![q.clone()],
                at: Vec::new(),
                len: 0.0,
                balls: Vec::new(),
                surface: None,
                dev: 0.0,
            }),
        }
    }
    runs.retain(|r| r.list.len() > 1);
    if runs.is_empty() {
        return Err(none_err(r));
    }
    for run in runs.iter_mut() {
        let mut l = 0.0;
        run.at = (0..run.list.len())
            .map(|i| {
                if i > 0 {
                    l += dist(run.list[i].c, run.list[i - 1].c);
                    l
                } else {
                    0.0
                }
            })
            .collect();
        run.len = l;
    }

    // ---- the sections of one run, doubled until the lofted surface is within tol / 4 of the exact arcs half-way between them
    let angle_of = |b: &Ball| angle(sub(b.p_a, b.c), sub(b.p_b, b.c));
    let max_ang = runs.iter().flat_map(|q| q.list.iter().map(angle_of)).fold(f64::NEG_INFINITY, js::max);
    let pieces = if max_ang < 0.6 * std::f64::consts::PI {
        1
    } else if max_ang < 1.2 * std::f64::consts::PI {
        2
    } else {
        3
    };
    let section = |b: &Ball| -> R<Curve> {
        let x = sub(b.p_a, b.c);
        let y0 = sub(b.p_b, b.c);
        let yv = sub(y0, mul(norm(x), dot(y0, norm(x))));
        let ang = angle(x, y0);
        if !(ang > 1e-6) {
            return Err(none_err(r));
        }
        Ok(bl::arc_in(b.c, x, yv, r, ang, pieces))
    };
    let n_runs = runs.len();
    for ri in 0..n_runs {
        let mut n = js::max(3.0, js::min(64.0, (runs[ri].len / js::max(t * 40.0, r * 0.6)).ceil())) as usize;
        loop {
            let balls: Vec<Ball> = (0..=n).map(|i| cx.solve_at(&runs[ri], runs[ri].len * i as f64 / n as f64)).collect();
            let mut secs: Vec<Curve> = Vec::new();
            for b in &balls {
                secs.push(section(b)?);
            }
            let ts: Vec<f64> = (0..balls.len()).map(|i| i as f64 / n as f64).collect();
            let closed_run = closed && n_runs == 1;
            let (d0, d1): (Vec<[f64; 4]>, Vec<[f64; 4]>);
            if closed_run {
                let cs = k::compatible(&secs).map_err(up)?;
                let hc: Vec<Vec<[f64; 4]>> = cs.iter().map(c::hcvs).collect();
                let dt = 2.0 / n as f64;
                d0 = (0..hc[0].len())
                    .map(|j| {
                        let a = hc[1][j];
                        let b = hc[n - 1][j];
                        [(a[0] - b[0]) / dt, (a[1] - b[1]) / dt, (a[2] - b[2]) / dt, 0.0]
                    })
                    .collect();
                d1 = d0.clone();
                secs = cs;
            } else {
                // the ends' own slopes, from two balls just inside: no flattening at a join of two faces
                let h = 1e-4;
                let at = |x: f64| -> R<Vec<[f64; 4]>> { Ok(c::hcvs(&section(&cx.solve_at(&runs[ri], runs[ri].len * x))?)) };
                let slope = |x: f64, sg: f64| -> R<Vec<[f64; 4]>> {
                    let p0 = at(x)?;
                    let p1 = at(x + sg * h)?;
                    let p2 = at(x + 2.0 * sg * h)?;
                    Ok(p0
                        .iter()
                        .enumerate()
                        .map(|(j, q)| {
                            let mut o = [0.0; 4];
                            for kk in 0..4 {
                                o[kk] = sg * (-3.0 * q[kk] + 4.0 * p1[j][kk] - p2[j][kk]) / (2.0 * h);
                            }
                            o
                        })
                        .collect())
                };
                d0 = slope(0.0, 1.0)?;
                d1 = slope(1.0, -1.0)?;
            }
            let lofted = k::loft(&secs, 3, Some(&ts), "chord", Some(&d0), Some(&d1)).map_err(up)?;
            let surface = lofted.surface;
            let (mut dev, mut off) = (0.0, 0.0);
            let (ua, ub) = s::domain_u(&surface);
            for i in 0..n {
                let vm = (i as f64 + 0.5) / n as f64;
                let b = cx.solve_at(&runs[ri], runs[ri].len * (i as f64 + 0.5) / n as f64);
                let arc = section(&b)?;
                for (u, nb) in [(ua, b.n_a), (ub, b.n_b)] {
                    let nf = s::normal(&surface, u, vm);
                    if len(nf) > 0.5 {
                        off = js::max(off, js::min(angle(nf, nb), angle(nf, mul(nb, -1.0))) * DEG);
                    }
                }
                for j in 0..=6 {
                    let cp = c::point(&arc, j as f64 / 6.0);
                    let f = s::closest_point(&surface, cp, Some((ua + (ub - ua) * j as f64 / 6.0, vm)));
                    dev = js::max(dev, f.3);
                }
            }
            runs[ri].dev = dev;
            runs[ri].balls = balls;
            runs[ri].surface = Some(surface);
            if (dev <= t / 4.0 && off <= 0.05) || 2 * n + 1 > MAX_STATIONS {
                break;
            }
            n *= 2;
        }
    }

    // ---- one surface over all runs, when asked: the strips joined knot to knot (exact), if their shared sections agree within tol
    let surfaces: Vec<Surface> = runs.iter().filter_map(|q| q.surface.clone()).collect();
    let mut strips = surfaces.clone();
    let mut single = strips.len() == 1;
    let mut one_tried = false;
    if o.one && runs.len() > 1 {
        one_tried = true;
        let list: Vec<Strip> = surfaces.iter().zip(runs.iter()).map(|(sf, q)| Strip { s: sf, len: q.len }).collect();
        if let Some(whole) = join_strips(&list, t) {
            strips = vec![whole];
            single = true;
        }
    }

    // ---- what was built, measured: the touch lines against both faces, the radius
    let (mut gap_a, mut gap_b, mut ang_max, mut radius_err, mut length) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for run in &runs {
        length += run.len;
        let Some(f) = &run.surface else { continue };
        let (u0, u1) = s::domain_u(f);
        let n = run.balls.len() - 1;
        for i in 0..=2 * n {
            let b = if i % 2 == 0 { run.balls[i / 2].clone() } else { cx.solve_at(run, run.len * i as f64 / (2 * n) as f64) };
            let vv = i as f64 / (2 * n) as f64;
            for (u, idx, nb) in [(u0, run.a, b.n_a), (u1, run.b, b.n_b)] {
                let p = s::point(f, u, vv);
                let uv0 = if idx == run.a { b.uv_a } else { b.uv_b };
                let fp = s::closest_point(&items[idx].surface, p, Some((uv0[0], uv0[1])));
                if idx == run.a {
                    gap_a = js::max(gap_a, fp.3);
                } else {
                    gap_b = js::max(gap_b, fp.3);
                }
                let nf = s::normal(f, u, vv);
                if len(nf) > 0.5 {
                    ang_max = js::max(ang_max, js::min(angle(nf, nb), angle(nf, mul(nb, -1.0))) * DEG);
                }
            }
            let q = s::point(f, (u0 + u1) / 2.0, vv);
            radius_err = js::max(radius_err, (dist(q, b.c) - r).abs());
        }
    }

    // ---- the faces cut back along their piece of the touch line
    let mut notes: Vec<Note> = Vec::new();
    let mut cuts: Vec<(usize, Option<Trim>)> = Vec::new();
    let mut drop: Vec<usize> = Vec::new();
    let mut touched: HashSet<usize> = HashSet::new();
    for (side_key, side, side_i) in [("A", &side_a, 0usize), ("B", &side_b, 1usize)] {
        let wanted = o.trim == "both" || o.trim.to_uppercase() == side_key;
        struct Group {
            face: usize,
            list: Vec<Ball>,
        }
        let mut groups: Vec<Group> = Vec::new();
        for run in &runs {
            let n = run.balls.len() - 1;
            let m = js::max((n * 4) as f64, js::min(1024.0, (run.len / js::max(r * 0.15, size * 0.004)).ceil())) as usize;
            let fine: Vec<Ball> = (0..=m).map(|i| cx.solve_at(run, run.len * i as f64 / m as f64)).collect();
            let face = if side_i == 1 { run.b } else { run.a };
            match groups.last_mut() {
                Some(g) if g.face == face => g.list.extend(fine.into_iter().skip(1)),
                _ => groups.push(Group { face, list: fine }),
            }
        }
        if closed && groups.len() > 1 && groups[0].face == groups[groups.len() - 1].face {
            if let Some(tail) = groups.pop() {
                let head: Vec<Ball> = groups[0].list.iter().skip(1).cloned().collect();
                groups[0].list = tail.list.into_iter().chain(head).collect();
            }
        }
        for g in &groups {
            touched.insert(g.face);
        }
        if !wanted {
            continue;
        }
        let mut current: Vec<(usize, Option<Trim>)> = Vec::new();
        for g in &groups {
            let it = &items[g.face];
            let sf = &it.surface;
            let uvk = |q: &Ball| if side_i == 1 { q.uv_b } else { q.uv_a };
            let mut uv: Vec<P2> = g.list.iter().map(uvk).collect();
            let closed_path = closed && groups.len() == 1;
            if closed_path {
                uv.pop();
            }
            let mut carried = false;
            if !closed_path {
                // an end inside the face (the fillet stopped there) is carried straight on to the face's edge
                for e in [0, 1] {
                    let at = if e == 1 { uv[uv.len() - 1] } else { uv[0] };
                    let p = s::point(sf, at[0], at[1]);
                    if to_border(it, p) <= js::max(0.02, t * 4.0) {
                        continue;
                    }
                    let back = if e == 1 { uv[uv.len() - uv.len().min(6)] } else { uv[uv.len().min(6) - 1] };
                    let dir = [at[0] - back[0], at[1] - back[1]];
                    let (ua, ub) = s::domain_u(sf);
                    let (va, vb) = s::domain_v(sf);
                    let mut kk = f64::INFINITY;
                    if dir[0] > 1e-12 {
                        kk = js::min(kk, (ub - at[0]) / dir[0]);
                    }
                    if dir[0] < -1e-12 {
                        kk = js::min(kk, (ua - at[0]) / dir[0]);
                    }
                    if dir[1] > 1e-12 {
                        kk = js::min(kk, (vb - at[1]) / dir[1]);
                    }
                    if dir[1] < -1e-12 {
                        kk = js::min(kk, (va - at[1]) / dir[1]);
                    }
                    if !kk.is_finite() {
                        continue;
                    }
                    let to = [js::min(ub, js::max(ua, at[0] + dir[0] * kk)), js::min(vb, js::max(va, at[1] + dir[1] * kk))];
                    if e == 1 {
                        uv.push(to);
                    } else {
                        uv.insert(0, to);
                    }
                    carried = true;
                }
            }
            // the kept side: from the touch line away from the corner (toward the side the ball is on of the other surface)
            let mid = &g.list[g.list.len() / 2];
            let (own, oth) = if side_i == 1 { (mid.n_b, mid.n_a) } else { (mid.n_a, mid.n_b) };
            let d = norm(sub(oth, mul(own, dot(oth, own))));
            let muv = uvk(mid);
            let dd = s::derivs(sf, muv[0], muv[1], 1);
            let (su, sv) = (dd[1][0], dd[0][1]);
            let eps = js::max(js::max(0.02, js::min(r * 0.05, size * 0.002)), t * 6.0);
            let (ee, ff, gg) = (dot(su, su), dot(su, sv), dot(sv, sv));
            let (du, dv) = (dot(d, su), dot(d, sv));
            let det = ee * gg - ff * ff;
            let keep = [muv[0] + eps * (gg * du - ff * dv) / det, muv[1] + eps * (ee * dv - ff * du) / det];
            let have: Option<Trim> = match current.iter().find(|q| q.0 == g.face) {
                Some(q) => q.1.clone(),
                None => it.trim.clone(),
            };
            match cut_path(sf, have.as_ref(), &uv, closed_path, keep, js::max(t * 0.05, 1e-4)) {
                Ok(tr) => {
                    match current.iter_mut().find(|q| q.0 == g.face) {
                        Some(q) => q.1 = tr,
                        None => current.push((g.face, tr)),
                    }
                    if carried {
                        notes.push(Note { note: "carried", name: name_of(it) });
                    }
                }
                Err(_) => notes.push(Note { note: "whole", name: name_of(it) }),
            }
        }
        for (i, trm) in &current {
            cuts.push((*i, trm.clone()));
        }
        // a smoothly joined face on the cut-away side that the fillet covers entirely is used up
        for (i, trm) in &current {
            let Some(ls) = side.links.get(i) else { continue };
            for l in ls {
                let j = l.face;
                if touched.contains(&j) || drop.contains(&j) || !side.has(j) {
                    continue;
                }
                let mid_edge = l.parts[0][16];
                let f = s::closest_point(&items[*i].surface, mid_edge, None);
                if tr::contains(&items[*i].surface, trm.as_ref(), f.0, f.1) {
                    continue;
                }
                let sj = &items[j].surface;
                let (ua, ub) = s::domain_u(sj);
                let (va, vb) = s::domain_v(sj);
                let mut all = true;
                'grid: for a in 0..=4 {
                    for b in 0..=4 {
                        let p = s::point(sj, ua + (ub - ua) * a as f64 / 4.0, va + (vb - va) * b as f64 / 4.0);
                        all = path.iter().any(|q| dist(p, q.c) <= 1.5 * r);
                        if !all {
                            break 'grid;
                        }
                    }
                }
                if all {
                    drop.push(j);
                }
            }
        }
    }
    let stop_list: Vec<Stop> = stops.into_iter().filter(|q| q.why != "edge").collect();
    let set_a: HashSet<usize> = runs.iter().map(|q| q.a).collect();
    let set_b: HashSet<usize> = runs.iter().map(|q| q.b).collect();
    let dev = runs.iter().fold(f64::NEG_INFINITY, |m, q| js::max(m, q.dev));
    let n_strips = strips.len();
    Ok(Out {
        strips,
        cuts,
        drop,
        report: Report {
            radius: r,
            side_a: sd.sig_a,
            side_b: sd.sig_b,
            strips: n_strips,
            pairs: runs.len(),
            length,
            closed,
            faces_a: set_a.len(),
            faces_b: set_b.len(),
            gap_a,
            gap_b,
            angle: ang_max,
            radius_error: radius_err,
            dev,
            tol: t,
            one: if one_tried { Some(single) } else { None },
            stops: stop_list,
            notes,
        },
    })
}
