//! pdfimport-curves.js (0.17.0): PDFIMPORT's reading of a PDF path as drawing geometry. A PDF path is straight pieces and cubic
//! Beziers; [`path_geometry`] sorts them out: a straight cubic is a line piece; cubics that are circular arcs are arc pieces (same
//! circle joined) or a CIRCLE when they close one; a smooth run of cubics on one ellipse is an ELLIPSE (full or an elliptical arc)
//! within `tol`; any other smooth run is a SPLINE through exactly those Bezier pieces. A corner ends a run. Line and arc pieces that
//! follow each other become ONE polyline with bulges.
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing, clippy::needless_range_loop)]

use crate::splarcs::PlinePt;
use cc_cad::js;
use cc_geom::P2;

const TAU: f64 = 2.0 * std::f64::consts::PI;
const CORNER: f64 = 4.0 * std::f64::consts::PI / 180.0;
const CIRCLE_TOL: f64 = 0.002;
const MAX_SPLINE: usize = 60;

fn norm(a: f64) -> f64 {
    ((a % TAU) + TAU) % TAU
}
fn dist(a: P2, b: P2) -> f64 {
    js::hypot(a.x - b.x, a.y - b.y)
}

/// A path operator in page points: `['M', x, y]`, `['L', x, y]`, `['C', x1, y1, x2, y2, x, y]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PathOp {
    M(f64, f64),
    L(f64, f64),
    C(f64, f64, f64, f64, f64, f64),
}

/// A cubic Bezier piece: from `a` to `b` with handles `c1`, `c2`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bez {
    pub a: P2,
    pub c1: P2,
    pub c2: P2,
    pub b: P2,
}

/// The circular arc a cubic is: centre, radius and the signed sweep (CCW positive).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Circ {
    pub cx: f64,
    pub cy: f64,
    pub r: f64,
    pub sweep: f64,
}

/// `fitEllipse`'s fields.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EllipseFit {
    pub cx: f64,
    pub cy: f64,
    pub mx: f64,
    pub my: f64,
    pub ratio: f64,
    pub t0: f64,
    pub t1: f64,
}

/// What `pathGeometry` makes.
#[derive(Clone, Debug, PartialEq)]
pub enum PathEnt {
    Line {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
    },
    Arc {
        cx: f64,
        cy: f64,
        r: f64,
        a0: f64,
        a1: f64,
    },
    Circle {
        cx: f64,
        cy: f64,
        r: f64,
    },
    Poly {
        pts: Vec<PlinePt>,
        closed: bool,
    },
    Ellipse(EllipseFit),
    /// `{ type: 'spline', degree: 3, closed: false, ctrl, knots }`
    Spline {
        ctrl: Vec<P2>,
        knots: Vec<f64>,
    },
}

/// `bezier(p, t)`: the point of the cubic at t.
pub fn bezier(p: &Bez, t: f64) -> P2 {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    P2::new(a * p.a.x + b * p.c1.x + c * p.c2.x + d * p.b.x, a * p.a.y + b * p.c1.y + c * p.c2.y + d * p.b.y)
}

/// Is the cubic a straight piece (both handles on the chord, neither beyond its ends)?
fn straight(p: &Bez) -> bool {
    let (dx, dy) = (p.b.x - p.a.x, p.b.y - p.a.y);
    let l = js::hypot(dx, dy);
    if !(l > 0.0) {
        return false;
    }
    [p.c1, p.c2].iter().all(|q| {
        ((q.x - p.a.x) * dy - (q.y - p.a.y) * dx).abs() / l <= 1e-4 * l
            && (q.x - p.a.x) * dx + (q.y - p.a.y) * dy >= -1e-4 * l * l
            && (q.x - p.a.x) * dx + (q.y - p.a.y) * dy <= (1.0 + 1e-4) * l * l
    })
}

/// The circular arc a cubic is, or None.
fn circular(p: &Bez) -> Option<Circ> {
    let (a, m, b) = (p.a, bezier(p, 0.5), p.b);
    let d = 2.0 * (a.x * (m.y - b.y) + m.x * (b.y - a.y) + b.x * (a.y - m.y));
    let dab = dist(a, b);
    if d.abs() <= 1e-12 * (dab * dab + 1e-300) {
        return None;
    }
    let (mx, my, bx, by) = (m.x - a.x, m.y - a.y, b.x - a.x, b.y - a.y);
    let e = 2.0 * (mx * by - my * bx);
    if e == 0.0 || e.is_nan() {
        return None;
    }
    let ux = (by * (mx * mx + my * my) - my * (bx * bx + by * by)) / e;
    let uy = (mx * (bx * bx + by * by) - bx * (mx * mx + my * my)) / e;
    let (cx, cy, r) = (a.x + ux, a.y + uy, js::hypot(ux, uy));
    if !(r > 0.0) || !r.is_finite() {
        return None;
    }
    for t in [0.1, 0.25, 0.75, 0.9] {
        let q = bezier(p, t);
        if (js::hypot(q.x - cx, q.y - cy) - r).abs() > CIRCLE_TOL * r {
            return None;
        }
    }
    let a0 = (a.y - cy).atan2(a.x - cx);
    let am = (m.y - cy).atan2(m.x - cx);
    let a1 = (b.y - cy).atan2(b.x - cx);
    let ccw = norm(am - a0) < norm(a1 - a0);
    let sweep = if ccw { norm(a1 - a0) } else { -norm(a0 - a1) };
    if sweep.abs() > 1.5 * std::f64::consts::PI {
        return None;
    }
    Some(Circ { cx, cy, r, sweep })
}

/// `sameCircle(p, q)`.
pub fn same_circle(p: &Circ, q: &Circ) -> bool {
    (p.r - q.r).abs() <= 1e-3 * p.r && js::hypot(p.cx - q.cx, p.cy - q.cy) <= 1e-3 * p.r
}

fn dir_of(from: P2, list: [P2; 3]) -> f64 {
    for q in list {
        if dist(from, q) > 1e-12 {
            return (q.y - from.y).atan2(q.x - from.x);
        }
    }
    0.0
}
/// `outDir(p)`: the direction the cubic leaves its end in.
pub fn out_dir(p: &Bez) -> f64 {
    dir_of(p.b, [p.c2, p.c1, p.a]) + std::f64::consts::PI
}
/// `inDir(p)`: the direction the cubic starts in.
pub fn in_dir(p: &Bez) -> f64 {
    dir_of(p.a, [p.c1, p.c2, p.b])
}
fn smooth(p: &Bez, q: &Bez) -> bool {
    let d = norm(in_dir(q) - out_dir(p));
    js::min(d, TAU - d) <= CORNER
}

/// `smallestEigen(M)`: the eigenvector of the smallest eigenvalue of a symmetric matrix (Jacobi rotations).
pub fn smallest_eigen(m: &[Vec<f64>]) -> Vec<f64> {
    let n = m.len();
    let mut a: Vec<Vec<f64>> = m.to_vec();
    let mut v: Vec<Vec<f64>> = (0..n).map(|i| (0..n).map(|j| if i == j { 1.0 } else { 0.0 }).collect()).collect();
    for _ in 0..60 {
        let mut off = 0.0;
        for p in 0..n {
            for q in (p + 1)..n {
                off += a[p][q] * a[p][q];
            }
        }
        if off < 1e-26 {
            break;
        }
        for p in 0..n {
            for q in (p + 1)..n {
                if a[p][q].abs() < 1e-300 {
                    continue;
                }
                let th = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = js::sign(if th == 0.0 || th.is_nan() { 1.0 } else { th }) / (th.abs() + js::hypot(th, 1.0));
                let c = 1.0 / js::hypot(t, 1.0);
                let s = t * c;
                for k in 0..n {
                    let (x, y) = (a[k][p], a[k][q]);
                    a[k][p] = c * x - s * y;
                    a[k][q] = s * x + c * y;
                }
                for k in 0..n {
                    let (x, y) = (a[p][k], a[q][k]);
                    a[p][k] = c * x - s * y;
                    a[q][k] = s * x + c * y;
                }
                for row in v.iter_mut() {
                    let (x, y) = (row[p], row[q]);
                    row[p] = c * x - s * y;
                    row[q] = s * x + c * y;
                }
            }
        }
    }
    let mut best = 0;
    for i in 1..n {
        if a[i][i] < a[best][best] {
            best = i;
        }
    }
    v.iter().map(|r| r[best]).collect()
}

/// `fitEllipse(curves, tol, closed)`: is this run of Bezier pieces one ellipse (or a part of one)?
pub fn fit_ellipse(curves: &[Bez], tol: f64, closed: bool) -> Option<EllipseFit> {
    if curves.is_empty() {
        return None;
    }
    const STEPS: usize = 12;
    let mut pts: Vec<P2> = Vec::new();
    for (i, p) in curves.iter().enumerate() {
        for k in (if i > 0 { 1 } else { 0 })..=STEPS {
            pts.push(bezier(p, k as f64 / STEPS as f64));
        }
    }
    let n = pts.len() as f64;
    let mx0 = pts.iter().fold(0.0, |s, p| s + p.x) / n;
    let my0 = pts.iter().fold(0.0, |s, p| s + p.y) / n;
    let scale = (pts.iter().fold(0.0, |s, p| s + (p.x - mx0) * (p.x - mx0) + (p.y - my0) * (p.y - my0)) / n).sqrt();
    if !(scale > 0.0) {
        return None;
    }
    let mut mm = vec![vec![0.0f64; 6]; 6];
    for p in &pts {
        let (x, y) = ((p.x - mx0) / scale, (p.y - my0) / scale);
        let v = [x * x, x * y, y * y, x, y, 1.0];
        for i in 0..6 {
            for j in 0..6 {
                mm[i][j] += v[i] * v[j];
            }
        }
    }
    let e6 = smallest_eigen(&mm);
    let (a_, b_, c_, d_, e_, f_) = (e6[0], e6[1], e6[2], e6[3], e6[4], e6[5]);
    let den = 4.0 * a_ * c_ - b_ * b_;
    if !(den > 1e-12) {
        return None;
    }
    let x0 = (b_ * e_ - 2.0 * c_ * d_) / den;
    let y0 = (b_ * d_ - 2.0 * a_ * e_) / den;
    let f0 = f_ + (d_ * x0 + e_ * y0) / 2.0;
    let tr = a_ + c_;
    let disc = js::hypot(a_ - c_, b_);
    let (l1, l2) = ((tr - disc) / 2.0, (tr + disc) / 2.0);
    let (s1, s2) = (-f0 / l1, -f0 / l2);
    if !(s1 > 0.0) || !(s2 > 0.0) {
        return None;
    }
    let lam = if l1.abs() <= l2.abs() { l1 } else { l2 };
    let a = js::max(s1, s2).sqrt() * scale;
    let b = js::min(s1, s2).sqrt() * scale;
    let mut rot = if disc <= 1e-9 * tr.abs() {
        0.0
    } else if b_.abs() > 1e-12 * tr.abs() {
        (lam - a_).atan2(b_ / 2.0)
    } else if (a_ - lam).abs() < (c_ - lam).abs() {
        0.0
    } else {
        std::f64::consts::PI / 2.0
    };
    rot = norm(rot);
    let (cx, cy) = (mx0 + x0 * scale, my0 + y0 * scale);
    let diag = js::hypot(
        js::max_of(pts.iter().map(|p| p.x)) - js::min_of(pts.iter().map(|p| p.x)),
        js::max_of(pts.iter().map(|p| p.y)) - js::min_of(pts.iter().map(|p| p.y)),
    );
    if !(a < 10.0 * diag) || !(b > 0.01 * a) {
        return None;
    }
    let (c, s) = (rot.cos(), rot.sin());
    let limit = js::max(tol, (if curves.len() > 1 { 1e-3 } else { 6e-4 }) * a);
    let mut dense: Vec<P2> = Vec::new();
    for (i, p) in curves.iter().enumerate() {
        for k in (if i > 0 { 1 } else { 0 })..=(2 * STEPS) {
            dense.push(bezier(p, k as f64 / (2 * STEPS) as f64));
        }
    }
    let (mut prev, mut first, mut total, mut up, mut down) = (None::<f64>, 0.0f64, 0.0f64, 0u32, 0u32);
    for p in &dense {
        let u = (p.x - cx) * c + (p.y - cy) * s;
        let v = -(p.x - cx) * s + (p.y - cy) * c;
        let mut t = (v / b).atan2(u / a);
        for _ in 0..6 {
            let (ct, st) = (t.cos(), t.sin());
            let (ex, ey) = (a * ct - u, b * st - v);
            let g = -ex * a * st + ey * b * ct;
            let h = a * a * st * st + b * b * ct * ct - ex * a * ct - ey * b * st;
            if !(h > 0.0) {
                break;
            }
            t -= g / h;
        }
        if js::hypot(a * t.cos() - u, b * t.sin() - v) > limit {
            return None;
        }
        match prev {
            None => first = t,
            Some(pv) => {
                let mut d = norm(t - pv);
                if d > std::f64::consts::PI {
                    d -= TAU;
                }
                total += d;
                if d > 1e-6 {
                    up += 1;
                } else if d < -1e-6 {
                    down += 1;
                }
            }
        }
        prev = Some(t);
    }
    if (up > 0 && down > 0) || total.abs() > TAU + 0.02 {
        return None;
    }
    if total.abs() < (if curves.len() > 1 { std::f64::consts::PI / 4.0 } else { std::f64::consts::PI / 3.0 }) {
        return None;
    }
    let full = closed && (total.abs() - TAU).abs() < 0.02;
    let (mut t0, mut t1) = (0.0, TAU);
    if !full {
        t0 = norm(if total > 0.0 { first } else { first + total });
        if TAU - t0 < 2e-3 {
            t0 = 0.0;
        }
        t1 = t0 + total.abs();
    }
    Some(EllipseFit { cx, cy, mx: a * c, my: a * s, ratio: js::min(1.0, b / a), t0, t1 })
}

fn spline_of(curves: &[Bez]) -> PathEnt {
    let mut ctrl = vec![P2::new(curves[0].a.x, curves[0].a.y)];
    for p in curves {
        for q in [p.c1, p.c2, p.b] {
            ctrl.push(P2::new(q.x, q.y));
        }
    }
    let mut knots = vec![0.0, 0.0, 0.0, 0.0];
    for i in 1..curves.len() {
        let f = i as f64;
        knots.extend([f, f, f]);
    }
    let n = curves.len() as f64;
    knots.extend([n, n, n, n]);
    PathEnt::Spline { ctrl, knots }
}

/// A piece of the path: a line (`bez` None) or a cubic.
#[derive(Clone, Copy, Debug)]
struct Piece {
    a: P2,
    b: P2,
    bez: Option<Bez>,
    arc: Option<Circ>,
}

#[derive(Clone, Copy, Debug)]
struct Seg {
    a: P2,
    b: P2,
    arc: Option<Circ>,
}
enum Part {
    Seg(Seg),
    Ent(PathEnt),
}

/// Arc pieces on one circle, one after the other, as one bulge segment each (never a whole turn).
fn arc_segments(run: &[Piece]) -> Vec<Part> {
    let mut out: Vec<Seg> = Vec::new();
    for p in run {
        let Some(k) = p.arc else { continue };
        if let Some(last) = out.last_mut()
            && let Some(la) = last.arc.as_mut()
            && same_circle(la, &k)
            && js::sign(la.sweep) == js::sign(k.sweep)
            && (la.sweep + k.sweep).abs() <= 1.5 * std::f64::consts::PI + 1e-3
        {
            la.sweep += k.sweep;
            last.b = p.b;
        } else {
            out.push(Seg { a: p.a, b: p.b, arc: Some(k) });
        }
    }
    out.into_iter().map(Part::Seg).collect()
}

fn bez_of(p: &Piece) -> Bez {
    p.bez.unwrap_or(Bez { a: p.a, c1: p.a, c2: p.b, b: p.b })
}

/// One smooth run of curves -> parts: line/arc segments or a finished object.
fn curve_run(run: &[Piece], tol: f64, whole_closed: bool) -> Vec<Part> {
    let all_arc = run.iter().all(|p| p.arc.is_some());
    if all_arc
        && let Some(k) = run[0].arc
        && run.iter().all(|p| p.arc.is_some_and(|c| same_circle(&k, &c)))
    {
        let sweep = run.iter().fold(0.0, |s, p| s + p.arc.map_or(0.0, |c| c.sweep));
        if (sweep.abs() - TAU).abs() < 1e-2 && dist(run[0].a, run[run.len() - 1].b) <= 1e-3 * k.r {
            return vec![Part::Ent(PathEnt::Circle { cx: k.cx, cy: k.cy, r: k.r })];
        }
        return arc_segments(run);
    }
    let bz: Vec<Bez> = run.iter().map(bez_of).collect();
    if let Some(e) = fit_ellipse(&bz, tol, whole_closed)
        && e.ratio < 0.999
    {
        return vec![Part::Ent(PathEnt::Ellipse(e))];
    }
    if all_arc {
        return arc_segments(run);
    }
    bz.chunks(MAX_SPLINE).map(|c| Part::Ent(spline_of(c))).collect()
}

fn bulge(s: &Seg) -> f64 {
    s.arc.map_or(0.0, |k| (k.sweep / 4.0).tan())
}
fn chain_of(segs: &[Seg], ringed: bool) -> PathEnt {
    if segs.len() == 1 && !ringed {
        let s = &segs[0];
        match s.arc {
            None => return PathEnt::Line { x1: s.a.x, y1: s.a.y, x2: s.b.x, y2: s.b.y },
            Some(k) => {
                let from = if k.sweep > 0.0 { s.a } else { s.b };
                let a0 = norm((from.y - k.cy).atan2(from.x - k.cx));
                return PathEnt::Arc { cx: k.cx, cy: k.cy, r: k.r, a0, a1: norm(a0 + k.sweep.abs()) };
            }
        }
    }
    let mut pts: Vec<PlinePt> = segs.iter().map(|s| PlinePt { x: s.a.x, y: s.a.y, b: bulge(s) }).collect();
    if !ringed && let Some(l) = segs.last() {
        pts.push(PlinePt { x: l.b.x, y: l.b.y, b: 0.0 });
    }
    PathEnt::Poly { pts, closed: ringed }
}

/// `pathGeometry(ops, closed, P, tol)`: `p` maps page points to the drawing; `tol` is how far (drawing units) a curve may lie from
/// the ellipse that replaces it (the JS default is 0.01).
pub fn path_geometry(ops: &[PathOp], closed: bool, p: &dyn Fn(f64, f64) -> P2, tol: f64) -> Vec<PathEnt> {
    let mut pieces: Vec<Piece> = Vec::new();
    let (mut at, mut start): (Option<P2>, Option<P2>) = (None, None);
    for o in ops {
        match *o {
            PathOp::M(x, y) => {
                let q = p(x, y);
                at = Some(q);
                start = Some(q);
            }
            PathOp::L(x, y) => {
                let Some(a) = at else { continue };
                let b = p(x, y);
                if dist(a, b) > 1e-12 {
                    pieces.push(Piece { a, b, bez: None, arc: None });
                }
                at = Some(b);
            }
            PathOp::C(x1, y1, x2, y2, x, y) => {
                let Some(a) = at else { continue };
                let bz = Bez { a, c1: p(x1, y1), c2: p(x2, y2), b: p(x, y) };
                at = Some(bz.b);
                if straight(&bz) {
                    pieces.push(Piece { a: bz.a, b: bz.b, bez: None, arc: None });
                    continue;
                }
                if dist(bz.a, bz.b) + dist(bz.a, bz.c1) + dist(bz.a, bz.c2) <= 1e-12 {
                    continue;
                }
                pieces.push(Piece { a: bz.a, b: bz.b, bez: Some(bz), arc: circular(&bz) });
            }
        }
    }
    if pieces.is_empty() {
        return Vec::new();
    }
    let size = pieces.iter().fold(0.0, |s, q| s + dist(q.a, q.b));
    if let (true, Some(at), Some(start)) = (closed, at, start)
        && dist(at, start) > 1e-9 * (1.0 + size)
    {
        pieces.push(Piece { a: at, b: start, bez: None, arc: None });
    }
    let joins = |a: &Piece, b: &Piece| match (a.bez, b.bez) {
        (Some(x), Some(y)) => smooth(&x, &y),
        _ => false,
    };
    let mut ring = false;
    if closed && pieces.len() > 1 {
        let n = pieces.len();
        let k = (0..n).find(|&i| !joins(&pieces[(i + n - 1) % n], &pieces[i]));
        match k {
            None => ring = true,
            Some(k) if k > 0 => pieces.rotate_left(k),
            _ => {}
        }
    }
    let mut parts: Vec<Part> = Vec::new();
    let mut i = 0;
    while i < pieces.len() {
        let q = pieces[i];
        if q.bez.is_none() {
            parts.push(Part::Seg(Seg { a: q.a, b: q.b, arc: None }));
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < pieces.len() && joins(&pieces[j - 1], &pieces[j]) {
            j += 1;
        }
        let run = &pieces[i..j];
        let whole = ring || (run.len() == pieces.len() && dist(run[0].a, run[run.len() - 1].b) <= 1e-9 * (1.0 + size));
        parts.extend(curve_run(run, tol, whole));
        i = j;
    }
    if parts.iter().all(|q| matches!(q, Part::Seg(_))) {
        let segs: Vec<Seg> = parts.iter().filter_map(|q| if let Part::Seg(s) = q { Some(*s) } else { None }).collect();
        if closed && segs.len() >= 2 {
            return vec![chain_of(&segs, true)];
        }
        return vec![chain_of(&segs, false)];
    }
    if closed && let Some(k) = parts.iter().position(|q| matches!(q, Part::Ent(_))) {
        parts.rotate_left(k);
    }
    let mut out: Vec<PathEnt> = Vec::new();
    let mut chain: Vec<Seg> = Vec::new();
    for q in parts {
        match q {
            Part::Seg(s) => chain.push(s),
            Part::Ent(e) => {
                if !chain.is_empty() {
                    out.push(chain_of(&chain, false));
                    chain.clear();
                }
                out.push(e);
            }
        }
    }
    if !chain.is_empty() {
        out.push(chain_of(&chain, false));
    }
    out
}

/// `flattenPoly(pts, closed)`: a polyline's outline as points (arc segments followed closely).
pub fn flatten_poly(pts: &[PlinePt], closed: bool) -> Vec<P2> {
    let mut out = Vec::new();
    let n = pts.len();
    for i in 0..n {
        let (p, q) = (pts[i], pts[(i + 1) % n]);
        out.push(P2::new(p.x, p.y));
        if p.b == 0.0 || p.b.is_nan() || (i == n - 1 && !closed) {
            continue;
        }
        let theta = 4.0 * p.b.atan();
        let c = js::hypot(p.x - q.x, p.y - q.y);
        if !(c > 0.0) {
            continue;
        }
        let h = c / (2.0 * (theta / 2.0).tan());
        let cx = (p.x + q.x) / 2.0 - (q.y - p.y) / c * h;
        let cy = (p.y + q.y) / 2.0 + (q.x - p.x) / c * h;
        let r = js::hypot(p.x - cx, p.y - cy);
        let a0 = (p.y - cy).atan2(p.x - cx);
        let steps = js::max(2.0, (theta.abs() / (std::f64::consts::PI / 24.0)).ceil());
        let mut k = 1.0;
        while k < steps {
            out.push(P2::new(cx + r * (a0 + theta * k / steps).cos(), cy + r * (a0 + theta * k / steps).sin()));
            k += 1.0;
        }
    }
    out
}
