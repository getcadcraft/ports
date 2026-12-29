//! nurbs/unroll.js — a developable surface (cylinder, cone, ruled strip) laid flat at true size. The surface is sampled as a grid
//! of narrow quads along the ruling direction, every quad is two triangles, and the triangles are laid flat one after another
//! keeping every edge length (a triangle-strip development). The largest relative change of any grid edge or diagonal is the
//! stretch; a surface that stretches more than `max_stretch` is refused. Ported from `modelcraft-v0.17.0/app/nurbs/unroll.js`:
//! `developability`, `unroll` (+ `approx` relaxation), `to_flat`, `from_flat`, `wrap_back`, `unroll_joined`, `edge_of_grid`.

use crate::js;
use crate::nurbs_basis::{KTOL, distinct_knots};
use crate::nurbs_curve::{self as c, Curve};
use crate::nurbs_fit as fit;
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{Fail, FailVar};

type P2 = [f64; 2];
type P3 = [f64; 3];

const RELAX: f64 = 1.0;
/// `EDGE_DIRS`: the edge names in the JS key order.
pub const EDGE_NAMES: [&str; 4] = ["u0", "u1", "v0", "v1"];

fn edge_dir(e: &str) -> (char, bool) {
    match e {
        "u0" => ('u', false),
        "u1" => ('u', true),
        "v0" => ('v', false),
        _ => ('v', true),
    }
}

fn uniq(sf: &Surface, dir: char) -> Vec<f64> {
    distinct_knots(if dir == 'u' { &sf.knots_u } else { &sf.knots_v }, KTOL).iter().map(|k| k.0).collect()
}

fn sub3(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot3(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn len3(a: P3) -> f64 {
    dot3(a, a).sqrt()
}
fn mul3(a: P3, k: f64) -> P3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dist3(a: P3, b: P3) -> f64 {
    len3(sub3(a, b))
}

/// What `developability(s)` finds.
#[derive(Clone, Debug)]
pub struct Developability {
    pub k_max: f64,
    pub dir: char,
    pub straightness: f64,
    pub straight_u: f64,
    pub straight_v: f64,
}

/// `developability(s, {samples})`: largest |K|·size² on a grid, and which parameter carries the rulings.
pub fn developability(sf: &Surface, samples: f64) -> Developability {
    let (ua, ub) = s::domain_u(sf);
    let (va, vb) = s::domain_v(sf);
    let size = s::size(sf);
    let mut k_max = 0.0;
    let mut i = 0.0;
    while i <= samples {
        let mut j = 0.0;
        while j <= samples {
            let k = s::curvature(sf, ua + (ub - ua) * i / samples, va + (vb - va) * j / samples).k;
            if k.is_finite() && k.abs() > k_max {
                k_max = k.abs();
            }
            j += 1.0;
        }
        i += 1.0;
    }
    let sag = |dir: char| -> f64 {
        let mut worst = 0.0;
        let (a, b) = if dir == 'u' { (ua, ub) } else { (va, vb) };
        let (cc, d) = if dir == 'u' { (va, vb) } else { (ua, ub) };
        let p_at = |x: f64, t: f64| if dir == 'u' { s::point(sf, x, t) } else { s::point(sf, t, x) };
        let mut i = 0.0;
        while i <= samples {
            let t = cc + (d - cc) * i / samples;
            let mut prev: Option<P3> = None;
            let mut last = p_at(a, t);
            for k in 1..=16 {
                let q = p_at(a + (b - a) * k as f64 / 16.0, t);
                let e = sub3(q, last);
                let l = len3(e);
                if l < 1e-12 {
                    continue;
                }
                let n = mul3(e, 1.0 / l);
                if let Some(pv) = prev {
                    worst = js::max(worst, js::min(1.0, js::max(-1.0, dot3(pv, n))).acos());
                }
                prev = Some(n);
                last = q;
            }
            i += 1.0;
        }
        worst
    };
    let su = sag('u');
    let sv = sag('v');
    Developability {
        k_max: k_max * size * size,
        dir: if su <= sv { 'u' } else { 'v' },
        straightness: js::min(su, sv),
        straight_u: su,
        straight_v: sv,
    }
}

/// `third(A, B, dAC, dBC, side)`: where C goes in the plane given A → B placed and the lengths to each.
fn third(a: P2, b: P2, d_ac: f64, d_bc: f64, side: f64) -> P2 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let l = js::or(js::hypot2(dx, dy), 1e-12);
    let ex = dx / l;
    let ey = dy / l;
    let x = (d_ac * d_ac - d_bc * d_bc + l * l) / (2.0 * l);
    let y = js::max(0.0, d_ac * d_ac - x * x).sqrt();
    [a[0] + x * ex - side * y * ey, a[1] + x * ey + side * y * ex]
}

/// The parameter grid of a layout: `dir` runs ALONG a ruling, `a_dir` across; `a` and `b` are the two parameter lists.
#[derive(Clone, Debug)]
pub struct Grid {
    pub dir: char,
    pub a_dir: char,
    pub a: Vec<f64>,
    pub b: Vec<f64>,
}

fn split(knots: &[f64], per: usize) -> Vec<f64> {
    let mut out = Vec::new();
    for i in 0..knots.len().saturating_sub(1) {
        for k in 0..per {
            out.push(knots[i] + (knots[i + 1] - knots[i]) * k as f64 / per as f64);
        }
    }
    if let Some(l) = knots.last() {
        out.push(*l);
    }
    out
}

fn make_grid(sf: &Surface, dir: char, across: Option<Vec<f64>>, along: Option<Vec<f64>>) -> Grid {
    let a_dir = if dir == 'u' { 'v' } else { 'u' };
    let ka = uniq(sf, a_dir);
    let kb = uniq(sf, dir);
    let per_a = (240.0 / (ka.len() as f64 - 1.0).max(1.0)).ceil().min(120.0).max(8.0) as usize;
    let a = across.unwrap_or_else(|| split(&ka, per_a));
    let b = along.unwrap_or_else(|| split(&kb, 6));
    Grid { dir, a_dir, a, b }
}

fn uv_of(g: &Grid, a: usize, b: usize) -> (f64, f64) {
    if g.dir == 'v' { (g.a[a], g.b[b]) } else { (g.b[b], g.a[a]) }
}

struct Laid {
    p3: Vec<Vec<P3>>,
    fl: Vec<Vec<P2>>,
    stretch: f64,
    first: f64,
    history: Vec<f64>,
}

fn power(m: &[[f64; 3]; 3], skip: Option<P3>) -> P3 {
    let mut x: P3 = [0.577, 0.5, 0.3];
    if let Some(sk) = skip {
        x = sub3(x, mul3(sk, dot3(x, sk)));
    }
    for _ in 0..60 {
        let mut y: P3 = [0, 1, 2].map(|i| m[i][0] * x[0] + m[i][1] * x[1] + m[i][2] * x[2]);
        if let Some(sk) = skip {
            y = sub3(y, mul3(sk, dot3(y, sk)));
        }
        let l = js::or(len3(y), 1.0);
        x = mul3(y, 1.0 / l);
    }
    x
}

fn lay(sf: &Surface, g: &Grid, relax: f64) -> Laid {
    let na = g.a.len();
    let nb = g.b.len();
    let p3: Vec<Vec<P3>> = (0..na)
        .map(|a| {
            (0..nb)
                .map(|b| {
                    let (u, v) = uv_of(g, a, b);
                    s::point(sf, u, v)
                })
                .collect()
        })
        .collect();
    let d = |p: (usize, usize), q: (usize, usize)| dist3(p3[p.0][p.1], p3[q.0][q.1]);
    let side = if g.dir == 'v' { -1.0 } else { 1.0 };
    let mut fl: Vec<Vec<P2>> = vec![vec![[0.0, 0.0]; nb]; na];
    for b in 1..nb {
        fl[0][b] = [0.0, fl[0][b - 1][1] + d((0, b - 1), (0, b))];
    }
    for a in 0..na.saturating_sub(1) {
        if nb > 1 {
            fl[a + 1][0] = third(fl[a][0], fl[a][1], d((a, 0), (a + 1, 0)), d((a, 1), (a + 1, 0)), side);
        } else {
            // JS: Fl[a][1] is undefined → NaN coordinates
            fl[a + 1][0] = [f64::NAN, f64::NAN];
        }
        for b in 0..nb.saturating_sub(1) {
            fl[a + 1][b + 1] = third(fl[a + 1][b], fl[a][b + 1], d((a + 1, b), (a + 1, b + 1)), d((a, b + 1), (a + 1, b + 1)), side);
        }
    }
    if relax > 0.0 {
        let n = (na * nb) as f64;
        let mut cen = [0.0; 3];
        for r in &p3 {
            for p in r {
                for i in 0..3 {
                    cen[i] += p[i] / n;
                }
            }
        }
        let mut cm = [[0.0; 3]; 3];
        for r in &p3 {
            for p in r {
                for i in 0..3 {
                    for j in 0..3 {
                        cm[i][j] += (p[i] - cen[i]) * (p[j] - cen[j]);
                    }
                }
            }
        }
        let e1 = power(&cm, None);
        let t = sub3(power(&cm, Some(e1)), mul3(e1, 0.0));
        let l = len3(t);
        let e2 = if l > 1e-300 { mul3(t, 1.0 / l) } else { [0.0; 3] };
        for a in 0..na {
            for b in 0..nb {
                let q = sub3(p3[a][b], cen);
                fl[a][b] = [dot3(q, e1), side * dot3(q, e2)];
            }
        }
    }
    let mut edges: Vec<[usize; 4]> = Vec::new();
    for a in 0..na {
        for b in 0..nb {
            if a + 1 < na {
                edges.push([a, b, a + 1, b]);
            }
            if b + 1 < nb {
                edges.push([a, b, a, b + 1]);
            }
            if a + 1 < na && b + 1 < nb {
                edges.push([a, b, a + 1, b + 1]);
                edges.push([a + 1, b, a, b + 1]);
            }
        }
    }
    let len: Vec<f64> = edges.iter().map(|e| d((e[0], e[1]), (e[2], e[3]))).collect();
    let stretch_of = |fl: &Vec<Vec<P2>>| -> f64 {
        let mut m = 0.0;
        for (i, e) in edges.iter().enumerate() {
            if len[i] < 1e-12 {
                continue;
            }
            let f = js::hypot2(fl[e[2]][e[3]][0] - fl[e[0]][e[1]][0], fl[e[2]][e[3]][1] - fl[e[0]][e[1]][1]);
            m = js::max(m, (f / len[i] - 1.0).abs());
        }
        m
    };
    let first = stretch_of(&fl);
    let mut history = vec![first];
    let mut best_st = if relax > 0.0 { stretch_of(&fl) } else { f64::INFINITY };
    let mut best_fl: Option<Vec<Vec<P2>>> = if relax > 0.0 { Some(fl.clone()) } else { None };
    let mut it = 0.0;
    while it < relax {
        let mut dx = vec![vec![[0.0f64; 2]; nb]; na];
        let mut cnt = vec![vec![0.0f64; nb]; na];
        for (i, e) in edges.iter().enumerate() {
            let p = fl[e[0]][e[1]];
            let q = fl[e[2]][e[3]];
            let l = js::or(js::hypot2(q[0] - p[0], q[1] - p[1]), 1e-12);
            let k = 0.5 * RELAX * (l - len[i]) / l;
            dx[e[0]][e[1]][0] += k * (q[0] - p[0]);
            dx[e[0]][e[1]][1] += k * (q[1] - p[1]);
            cnt[e[0]][e[1]] += 1.0;
            dx[e[2]][e[3]][0] -= k * (q[0] - p[0]);
            dx[e[2]][e[3]][1] -= k * (q[1] - p[1]);
            cnt[e[2]][e[3]] += 1.0;
        }
        for a in 0..na {
            for b in 0..nb {
                if cnt[a][b] != 0.0 {
                    fl[a][b][0] += dx[a][b][0] / cnt[a][b];
                    fl[a][b][1] += dx[a][b][1] / cnt[a][b];
                }
            }
        }
        if (it as i64) % 10 == 9 {
            let st = stretch_of(&fl);
            history.push(st);
            if st < best_st {
                best_st = st;
                best_fl = Some(fl.clone());
            }
        }
        it += 1.0;
    }
    if relax > 0.0
        && let Some(bf) = best_fl
        && best_st < stretch_of(&fl)
    {
        fl = bf;
    }
    let stretch = stretch_of(&fl);
    Laid { p3, fl, stretch, first, history }
}

fn shoelace(pts: &[P2]) -> f64 {
    let mut a = 0.0;
    for i in 0..pts.len() {
        let p = pts[i];
        let q = pts[(i + 1) % pts.len()];
        a += p[0] * q[1] - q[0] * p[1];
    }
    a / 2.0
}

fn border(g: &Grid, fl: &[Vec<P2>]) -> Vec<P2> {
    let na = g.a.len();
    let nb = g.b.len();
    let mut out = Vec::new();
    for b in 0..nb {
        out.push(fl[0][b]);
    }
    for a in 1..na {
        out.push(fl[a][nb - 1]);
    }
    for b in (0..nb.saturating_sub(1)).rev() {
        out.push(fl[na - 1][b]);
    }
    for a in (1..na.saturating_sub(1)).rev() {
        out.push(fl[a][0]);
    }
    out
}

/// `locate(arr, t)`: the cell of the sorted list holding t, and the share in it.
fn locate(arr: &[f64], t: f64) -> (usize, f64) {
    let mut lo = 0usize;
    let mut hi = arr.len().saturating_sub(1);
    if t <= arr[0] {
        return (0, 0.0);
    }
    if t >= arr[hi] {
        return (hi.saturating_sub(1), 1.0);
    }
    while hi - lo > 1 {
        let m = (lo + hi) >> 1;
        if arr[m] <= t {
            lo = m;
        } else {
            hi = m;
        }
    }
    (lo, (t - arr[lo]) / (arr[hi] - arr[lo]))
}

/// A flat layout: the grid, the flat point of every grid node and the box `[x0, y0, x1, y1]` of the piece.
#[derive(Clone, Debug)]
pub struct Layout {
    pub grid: Grid,
    pub flat: Vec<Vec<P2>>,
    pub bbox: [f64; 4],
}

/// `toFlat(L, u, v)`: (u, v) → flat, by the triangle of the grid that holds it (the cell is split from (a, b) to (a + 1, b + 1)).
/// `None` where the layout has fewer than two nodes each way (the JS reads undefined there).
pub fn to_flat(l: &Layout, u: f64, v: f64) -> Option<P2> {
    let g = &l.grid;
    if g.a.len() < 2 || g.b.len() < 2 {
        return None;
    }
    let pa = if g.dir == 'v' { u } else { v };
    let pb = if g.dir == 'v' { v } else { u };
    let (a, fa) = locate(&g.a, pa);
    let (b, fb) = locate(&g.b, pb);
    let f = &l.flat;
    let p00 = f[a][b];
    let p11 = f[a + 1][b + 1];
    let pa1 = f[a + 1][b];
    let pb1 = f[a][b + 1];
    Some(if fa >= fb {
        [p00[0] + (pa1[0] - p00[0]) * (fa - fb) + (p11[0] - p00[0]) * fb, p00[1] + (pa1[1] - p00[1]) * (fa - fb) + (p11[1] - p00[1]) * fb]
    } else {
        [p00[0] + (p11[0] - p00[0]) * fa + (pb1[0] - p00[0]) * (fb - fa), p00[1] + (p11[1] - p00[1]) * fa + (pb1[1] - p00[1]) * (fb - fa)]
    })
}

/// The `{u, v, d}` of `fromFlat`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UvD {
    pub u: f64,
    pub v: f64,
    pub d: f64,
}

/// `fromFlat(L, [x, y], {slack})`: flat → (u, v) by the triangle that holds the point; `None` outside the piece.
pub fn from_flat(l: &Layout, p: P2, slack: f64) -> Option<UvD> {
    let (x, y) = (p[0], p[1]);
    let g = &l.grid;
    let f = &l.flat;
    let na = g.a.len();
    let nb = g.b.len();
    if x < l.bbox[0] - slack || x > l.bbox[2] + slack || y < l.bbox[1] - slack || y > l.bbox[3] + slack {
        return None;
    }
    let tri = |p: P2, q: P2, r: P2| -> Option<[f64; 3]> {
        let d = (q[1] - r[1]) * (p[0] - r[0]) + (r[0] - q[0]) * (p[1] - r[1]);
        if d.abs() < 1e-18 {
            return None;
        }
        let l1 = ((q[1] - r[1]) * (x - r[0]) + (r[0] - q[0]) * (y - r[1])) / d;
        let l2 = ((r[1] - p[1]) * (x - r[0]) + (p[0] - r[0]) * (y - r[1])) / d;
        let l3 = 1.0 - l1 - l2;
        if l1 >= -slack && l2 >= -slack && l3 >= -slack { Some([l1, l2, l3]) } else { None }
    };
    for a in 0..na.saturating_sub(1) {
        for b in 0..nb.saturating_sub(1) {
            let c = [f[a][b], f[a + 1][b], f[a + 1][b + 1], f[a][b + 1]];
            let mut xmin = f64::INFINITY;
            let mut xmax = f64::NEG_INFINITY;
            let mut ymin = f64::INFINITY;
            let mut ymax = f64::NEG_INFINITY;
            for q in &c {
                xmin = js::min(xmin, q[0]);
                xmax = js::max(xmax, q[0]);
                ymin = js::min(ymin, q[1]);
                ymax = js::max(ymax, q[1]);
            }
            if x < xmin - slack || x > xmax + slack || y < ymin - slack || y > ymax + slack {
                continue;
            }
            let mut w = tri(c[0], c[1], c[2]);
            let mut ids = [(a, b), (a + 1, b), (a + 1, b + 1)];
            if w.is_none() {
                w = tri(c[0], c[2], c[3]);
                ids = [(a, b), (a + 1, b + 1), (a, b + 1)];
            }
            let Some(w) = w else { continue };
            let mut pa = 0.0;
            let mut pb = 0.0;
            for (k, id) in ids.iter().enumerate() {
                pa += g.a[id.0] * w[k];
                pb += g.b[id.1] * w[k];
            }
            let (u, v) = if g.dir == 'v' { (pa, pb) } else { (pb, pa) };
            return Some(UvD { u, v, d: 0.0 });
        }
    }
    None
}

fn to_curve(pts: &[P2], tol: f64, closed: bool) -> Result<Curve, Fail> {
    let mut p: Vec<P3> = pts.iter().map(|q| [q[0], q[1], 0.0]).collect();
    if closed && !p.is_empty() && dist3(p[0], p[p.len() - 1]) > 1e-9 {
        p.push(p[0]);
    }
    fit::curve_from_polyline(&p, tol, std::f64::consts::PI / 6.0).map(|r| r.0).map_err(Fail::new)
}

/// A trim for `unroll`: the outer loop (none = whole patch) and the holes, as (u, v) polygons.
#[derive(Clone, Debug, Default)]
pub struct UvTrim {
    pub outer: Option<Vec<P2>>,
    pub holes: Vec<Vec<P2>>,
}

/// The options of `unroll` (the JS defaults).
#[derive(Clone, Debug)]
pub struct UnrollOpts {
    pub tol: f64,
    pub max_stretch: f64,
    pub curves: Vec<Curve>,
    pub points: Vec<P3>,
    pub spacing: f64,
    pub approx: bool,
    pub dir: Option<char>,
    pub samples: f64,
    pub relax_passes: f64,
}

impl Default for UnrollOpts {
    fn default() -> Self {
        UnrollOpts {
            tol: 0.01,
            max_stretch: 0.01,
            curves: Vec::new(),
            points: Vec::new(),
            spacing: 0.0,
            approx: false,
            dir: None,
            samples: 9.0,
            relax_passes: 300.0,
        }
    }
}

/// A curve carried onto the flat piece.
#[derive(Clone, Debug)]
pub struct FlatCurve {
    pub points: Vec<P2>,
    pub off_surface: f64,
}

/// A point carried onto the flat piece.
#[derive(Clone, Debug)]
pub struct FlatPoint {
    pub flat: Option<P2>,
    pub uv: (f64, f64),
    pub d: f64,
}

/// What `unroll` returns.
#[derive(Clone, Debug)]
pub struct Unrolled {
    pub outline: Vec<P2>,
    pub edge: Vec<P2>,
    pub holes: Vec<Vec<P2>>,
    pub rulings: Vec<[P2; 2]>,
    pub area_surface: f64,
    pub area_flat: f64,
    pub stretch: f64,
    pub stretch_strip: f64,
    pub dir: char,
    pub seam: bool,
    pub approx: bool,
    pub k_max: f64,
    pub width: f64,
    pub height: f64,
    pub curves: Vec<FlatCurve>,
    pub points: Vec<FlatPoint>,
    pub map: Layout,
    pub tol: f64,
}

impl Unrolled {
    /// `out.fit(pts, closed)`: a curve through flat points.
    pub fn fit(&self, pts: &[P2], closed: bool) -> Result<Curve, Fail> {
        to_curve(pts, self.tol, closed)
    }
}

fn fixed1(x: f64) -> String {
    js::to_fixed(x * 100.0, 1)
}

/// `unroll(s, opts)`.
pub fn unroll(sf: &Surface, trim: Option<&UvTrim>, o: &UnrollOpts) -> Result<Unrolled, Fail> {
    let dv = developability(sf, o.samples);
    let d = match o.dir {
        Some('u') => 'u',
        Some('v') => 'v',
        _ => dv.dir,
    };
    let mut g = make_grid(sf, d, None, None);
    let first = lay(sf, &g, 0.0);
    let mut l =
        Laid { p3: first.p3.clone(), fl: first.fl.clone(), stretch: first.stretch, first: first.first, history: first.history.clone() };
    if first.stretch > o.max_stretch {
        if !o.approx {
            return Err(Fail::with(
                "nurbs.err.unroll_not_developable",
                vec![
                    ("stretch", FailVar::Num(first.stretch)),
                    ("pct", FailVar::Text(fixed1(first.stretch))),
                    ("k", FailVar::Num(dv.k_max)),
                ],
            ));
        }
        let (da, db) = if d == 'u' { (s::domain_v(sf), s::domain_u(sf)) } else { (s::domain_u(sf), s::domain_v(sf)) };
        let lin = |x: (f64, f64), n: usize| -> Vec<f64> { (0..=n).map(|i| x.0 + (x.1 - x.0) * i as f64 / n as f64).collect() };
        g = make_grid(sf, d, Some(lin(da, 32)), Some(lin(db, 12)));
        l = lay(sf, &g, o.relax_passes);
        let _ = &l.history;
        if !l.stretch.is_finite() || l.stretch > 0.5 {
            return Err(Fail::with(
                "nurbs.err.unroll_no_converge",
                vec![("stretch", FailVar::Num(l.stretch)), ("pct", FailVar::Text(fixed1(l.stretch)))],
            ));
        }
    }
    let na = g.a.len();
    let nb = g.b.len();
    let mut x0 = f64::INFINITY;
    let mut y0 = f64::INFINITY;
    let mut x1 = f64::NEG_INFINITY;
    let mut y1 = f64::NEG_INFINITY;
    for r in &l.fl {
        for p in r {
            x0 = js::min(x0, p[0]);
            y0 = js::min(y0, p[1]);
            x1 = js::max(x1, p[0]);
            y1 = js::max(y1, p[1]);
        }
    }
    let flat: Vec<Vec<P2>> = l.fl.iter().map(|r| r.iter().map(|p| [p[0] - x0, p[1] - y0]).collect()).collect();
    let lay2 = Layout { grid: g.clone(), flat, bbox: [0.0, 0.0, x1 - x0, y1 - y0] };
    let flat = &lay2.flat;
    let outline = if na == 0 || nb == 0 { Vec::new() } else { border(&g, flat) };
    let sz = js::max(1.0, s::size(sf));
    let closed_across =
        na > 0 && nb > 0 && dist3(l.p3[0][0], l.p3[na - 1][0]) < 1e-6 * sz && dist3(l.p3[0][nb - 1], l.p3[na - 1][nb - 1]) < 1e-6 * sz;
    let mut area_flat = 0.0;
    for a in 0..na.saturating_sub(1) {
        for b in 0..nb.saturating_sub(1) {
            area_flat += shoelace(&[flat[a][b], flat[a + 1][b], flat[a + 1][b + 1]]).abs()
                + shoelace(&[flat[a][b], flat[a + 1][b + 1], flat[a][b + 1]]).abs();
        }
    }
    let area_surface = s::area(sf);
    let mut rulings: Vec<[P2; 2]> = Vec::new();
    if o.spacing > 0.0 && na >= 2 && nb >= 1 {
        let mut cum = vec![0.0];
        for a in 1..na {
            let prev = cum[a - 1];
            cum.push(prev + js::hypot2(flat[a][0][0] - flat[a - 1][0][0], flat[a][0][1] - flat[a - 1][0][1]));
        }
        let last = nb - 1;
        let mix = |p: P2, q: P2, f: f64| -> P2 { [p[0] + (q[0] - p[0]) * f, p[1] + (q[1] - p[1]) * f] };
        let mut a = 0usize;
        let mut at = o.spacing;
        let end = cum[cum.len() - 1] - 1e-6;
        while at < end && rulings.len() < 2000 {
            while a + 2 < cum.len() && cum[a + 1] < at {
                a += 1;
            }
            let f = (at - cum[a]) / js::or(cum[a + 1] - cum[a], 1.0);
            rulings.push([mix(flat[a][0], flat[a + 1][0], f), mix(flat[a][last], flat[a + 1][last], f)]);
            at += o.spacing;
        }
    }
    let map_loop = |lp: &Vec<P2>| -> Vec<P2> { lp.iter().map(|uv| to_flat(&lay2, uv[0], uv[1]).unwrap_or([f64::NAN, f64::NAN])).collect() };
    let holes: Vec<Vec<P2>> = trim.map(|t| t.holes.iter().map(&map_loop).collect()).unwrap_or_default();
    let outer: Option<Vec<P2>> = trim.and_then(|t| t.outer.as_ref()).map(map_loop);
    let mut out_curves = Vec::new();
    for cv in &o.curves {
        let (a, b) = c::domain(cv);
        let n = js::max(24.0, (c::arc_length(cv, None, None) / js::max(o.tol * 20.0, 1e-3)).ceil());
        let m = js::min(n, 400.0);
        let mut pts = Vec::new();
        let mut worst = 0.0;
        let mut uv0: Option<(f64, f64)> = None;
        let mut i = 0.0;
        while i <= m {
            let p = c::point(cv, a + (b - a) * i / m);
            let r = s::closest_point(sf, p, uv0);
            uv0 = Some((r.0, r.1));
            worst = js::max(worst, r.3);
            pts.push(to_flat(&lay2, r.0, r.1).unwrap_or([f64::NAN, f64::NAN]));
            i += 1.0;
        }
        out_curves.push(FlatCurve { points: pts, off_surface: worst });
    }
    let mut out_points = Vec::new();
    for p in &o.points {
        let r = s::closest_point(sf, *p, None);
        out_points.push(FlatPoint { flat: to_flat(&lay2, r.0, r.1), uv: (r.0, r.1), d: r.3 });
    }
    let approx = first.stretch > o.max_stretch;
    Ok(Unrolled {
        outline: outer.unwrap_or_else(|| outline.clone()),
        edge: outline,
        holes,
        rulings,
        area_surface,
        area_flat,
        stretch: l.stretch,
        stretch_strip: first.stretch,
        dir: d,
        seam: closed_across,
        approx,
        k_max: dv.k_max,
        width: x1 - x0,
        height: y1 - y0,
        curves: out_curves,
        points: out_points,
        map: lay2,
        tol: o.tol,
    })
}

/// The result of `wrapBack`.
#[derive(Clone, Debug)]
pub struct Wrapped {
    pub curves: Vec<WrappedCurve>,
    pub points: Vec<Vec<P3>>,
    pub deviation: f64,
}

#[derive(Clone, Debug)]
pub struct WrappedCurve {
    pub curve: Curve,
    pub deviation: f64,
    pub arc: f64,
}

/// `wrapBack(s, flatCurves, opts)`: curves drawn on the flat piece carried back onto the surface. `layout` is `opts.layout`
/// (none = unroll the surface with `opts`); `tol` is `opts.tol || 0.01`.
pub fn wrap_back(sf: &Surface, flat_curves: &[Curve], layout: Option<&Layout>, o: &UnrollOpts, tol: f64) -> Result<Wrapped, Fail> {
    let own;
    let l = match layout {
        Some(l) => l,
        None => {
            own = unroll(sf, None, o)?.map;
            &own
        }
    };
    let tol = js::or(tol, 0.01);
    let mut out_c = Vec::new();
    let mut pts = Vec::new();
    let mut dev = 0.0;
    for cv in flat_curves {
        let (a, b) = c::domain(cv);
        let n = js::min(600.0, js::max(48.0, (c::arc_length(cv, None, None) / js::max(tol * 10.0, 1e-3)).ceil()));
        let mut q: Vec<P3> = Vec::new();
        let mut i = 0.0;
        while i <= n {
            let p = c::point(cv, a + (b - a) * i / n);
            let Some(r) = from_flat(l, [p[0], p[1]], 1e-9) else {
                return Err(Fail::with(
                    "nurbs.err.wrap_outside",
                    vec![("at", FailVar::Text(format!("{},{}", js::num_str(p[0]), js::num_str(p[1]))))],
                ));
            };
            q.push(s::point(sf, r.u, r.v));
            i += 1.0;
        }
        let curve = fit::curve_from_polyline(&q, tol, std::f64::consts::PI / 6.0).map(|r| r.0).map_err(Fail::new)?;
        let mut w = 0.0;
        let (ca, cb) = c::domain(&curve);
        for k in 0..=64 {
            w = js::max(w, s::closest_point(sf, c::point(&curve, ca + (cb - ca) * k as f64 / 64.0), None).3);
        }
        dev = js::max(dev, w);
        let arc = c::arc_length(&curve, None, None);
        out_c.push(WrappedCurve { curve, deviation: w, arc });
        pts.push(q);
    }
    Ok(Wrapped { curves: out_c, points: pts, deviation: dev })
}

/// `edgeOfGrid(g, F, e)`: the flat points along one edge of the grid.
pub fn edge_of_grid(g: &Grid, f: &[Vec<P2>], e: &str) -> Vec<P2> {
    let na = g.a.len();
    let nb = g.b.len();
    let (d, end) = edge_dir(e);
    let across_fixed = d == g.a_dir;
    let mut out = Vec::new();
    if across_fixed {
        let a = if end { na - 1 } else { 0 };
        for b in 0..nb {
            out.push(f[a][b]);
        }
    } else {
        let b = if end { nb - 1 } else { 0 };
        for a in 0..na {
            out.push(f[a][b]);
        }
    }
    out
}

/// `rigid(p0, p1, q0, q1, mirror)`: the move that takes q0 to p0 and q1 onto the ray p0 → p1 (mirror flips about the segment first).
fn rigid(p0: P2, p1: P2, q0: P2, q1: P2, mirror: bool) -> impl Fn(P2) -> P2 {
    let ang = (p1[1] - p0[1]).atan2(p1[0] - p0[0]) - (q1[1] - q0[1]).atan2(q1[0] - q0[0]);
    move |pt: P2| {
        let mut x = pt[0] - q0[0];
        let mut y = pt[1] - q0[1];
        if mirror {
            let a = (q1[1] - q0[1]).atan2(q1[0] - q0[0]);
            let (c, s2) = ((-a).cos(), (-a).sin());
            let rx = x * c - y * s2;
            let ry = x * s2 + y * c;
            let (bx, by) = (rx, -ry);
            let (c2, s3) = (a.cos(), a.sin());
            x = bx * c2 - by * s3;
            y = bx * s3 + by * c2;
        }
        let c = ang.cos();
        let s2 = ang.sin();
        [p0[0] + x * c - y * s2, p0[1] + x * s2 + y * c]
    }
}

/// One join of `unrollJoined`.
#[derive(Clone, Debug, PartialEq)]
pub struct Join {
    pub a: usize,
    pub b: usize,
    pub edge_a: String,
    pub edge_b: String,
    pub length: f64,
}

/// One piece that stays apart (`a` is `None` for a piece that meets no other).
#[derive(Clone, Debug, PartialEq)]
pub struct Apart {
    pub a: Option<usize>,
    pub b: usize,
    pub edge_a: Option<String>,
    pub edge_b: Option<String>,
    pub length_a: Option<f64>,
    pub length_b: Option<f64>,
}

/// What `unrollJoined` returns.
#[derive(Clone, Debug)]
pub struct Joined {
    pub pieces: Vec<Unrolled>,
    pub joins: Vec<Join>,
    pub apart: Vec<Apart>,
}

fn path_len(p: &[P2]) -> f64 {
    let mut s = 0.0;
    for k in 1..p.len() {
        s += js::hypot2(p[k][0] - p[k - 1][0], p[k][1] - p[k - 1][1]);
    }
    s
}

fn centroid(pc: &Unrolled) -> P2 {
    let o = &pc.edge;
    let n = o.len() as f64;
    [o.iter().map(|p| p[0]).sum::<f64>() / n, o.iter().map(|p| p[1]).sum::<f64>() / n]
}

fn move_piece(pc: &mut Unrolled, f: &dyn Fn(P2) -> P2) {
    pc.outline = pc.outline.iter().map(|p| f(*p)).collect();
    pc.edge = pc.edge.iter().map(|p| f(*p)).collect();
    pc.holes = pc.holes.iter().map(|h| h.iter().map(|p| f(*p)).collect()).collect();
    pc.rulings = pc.rulings.iter().map(|r| [f(r[0]), f(r[1])]).collect();
    pc.map.flat = pc.map.flat.iter().map(|r| r.iter().map(|p| f(*p)).collect()).collect();
}

/// `unrollJoined(items, opts)`: several surfaces that meet along edges, each unrolled and then attached along a shared edge;
/// edges whose lengths disagree stay apart. `opts_tol` is `opts.tol` (`None`/0 = 0.01 for the joining).
pub fn unroll_joined(items: &[(Surface, Option<UvTrim>)], o: &UnrollOpts, opts_tol: Option<f64>) -> Result<Joined, Fail> {
    let tol = js::or(opts_tol.unwrap_or(f64::NAN), 0.01);
    let mut pieces = Vec::new();
    for it in items {
        pieces.push(unroll(&it.0, it.1.as_ref(), o)?);
    }
    let mut placed: Vec<usize> = vec![0];
    let mut joins = Vec::new();
    let mut apart: Vec<Apart> = Vec::new();
    let mut progress = true;
    while progress && placed.len() < pieces.len() {
        progress = false;
        for j in 0..pieces.len() {
            if placed.contains(&j) {
                continue;
            }
            let mut done = false;
            for i in placed.clone() {
                for ea in EDGE_NAMES {
                    for eb in EDGE_NAMES {
                        if done {
                            continue;
                        }
                        let (Ok(ca), Ok(cb)) = (s::edge_curve(&items[i].0, ea), s::edge_curve(&items[j].0, eb)) else { continue };
                        let same = c::same_curve(&ca, &cb, tol * 5.0, 32);
                        let rev = !same && c::same_curve(&ca, &c::reverse(&cb), tol * 5.0, 32);
                        if !same && !rev {
                            continue;
                        }
                        let pa = edge_of_grid(&pieces[i].map.grid, &pieces[i].map.flat, ea);
                        let pb = edge_of_grid(&pieces[j].map.grid, &pieces[j].map.flat, eb);
                        let la = path_len(&pa);
                        let lb = path_len(&pb);
                        done = true;
                        if (la - lb).abs() > tol * 5.0 + 1e-3 * la {
                            apart.push(Apart {
                                a: Some(i),
                                b: j,
                                edge_a: Some(ea.into()),
                                edge_b: Some(eb.into()),
                                length_a: Some(la),
                                length_b: Some(lb),
                            });
                            continue;
                        }
                        let (pa0, pan) = (pa[0], pa[pa.len() - 1]);
                        let b0 = if rev { pb[pb.len() - 1] } else { pb[0] };
                        let b1 = if rev { pb[0] } else { pb[pb.len() - 1] };
                        let ca_ = centroid(&pieces[i]);
                        let nrm = [-(pan[1] - pa0[1]), pan[0] - pa0[0]];
                        let side_a = js::sign((ca_[0] - pa0[0]) * nrm[0] + (ca_[1] - pa0[1]) * nrm[1]);
                        let cb_ = rigid(pa0, pan, b0, b1, false)(centroid(&pieces[j]));
                        let mirror = js::sign((cb_[0] - pa0[0]) * nrm[0] + (cb_[1] - pa0[1]) * nrm[1]) == side_a;
                        let fnr = rigid(pa0, pan, b0, b1, mirror);
                        move_piece(&mut pieces[j], &fnr);
                        joins.push(Join { a: i, b: j, edge_a: ea.into(), edge_b: eb.into(), length: la });
                        placed.push(j);
                        progress = true;
                    }
                }
                if done {
                    break;
                }
            }
        }
    }
    for j in 0..items.len() {
        if !placed.contains(&j) && !apart.iter().any(|x| x.b == j) {
            apart.push(Apart { a: None, b: j, edge_a: None, edge_b: None, length_a: None, length_b: None });
        }
    }
    Ok(Joined { pieces, joins, apart })
}
