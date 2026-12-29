//! walls/curve-fit.js — a circle, an ellipse or a smooth curve through points as a chain of wall arcs (0.14 MW.264). Pure: plan
//! millimetres in, a [`Path`] out (`smooth: true`).
//!
//! circle_arcs, ellipse_arcs, curve_arcs, offset_smooth, tightest, check_radius, loop_area (+ the helpers arc, seg, tangent_at, seg_dist,
//! radius_of, biarc, fit, turn, tidy, path_of, segs_in). Errors: `walls.err.small`, `walls.err.curvepoints`, `walls.err.curvetight`
//! (`r` = the radius), `walls.err.curveback`, `walls.err.curvemany`.

use crate::draw::m::{self, V2};
use crate::draw::walls_cut::WallsErr;
use crate::draw::walls_draw::{Path, Seg};

pub const MAX_PIECES: usize = 500;
const MIN: f64 = 10.0;
const TAU: f64 = 2.0 * std::f64::consts::PI;
const SAMPLES: usize = 64;
const DEPTH: usize = 14;

fn unit(v: V2) -> V2 {
    let l = m::len(v);
    if l > 0.0 { [v[0] / l, v[1] / l] } else { [1.0, 0.0] }
}
fn fail<T>(key: &str) -> Result<T, WallsErr> {
    Err(WallsErr::key(key))
}
fn tight<T>(r: f64) -> Result<T, WallsErr> {
    Err(WallsErr { key: "walls.err.curvetight".into(), hold: None, r: Some(r) })
}
fn falsy(x: f64) -> bool {
    x == 0.0 || x.is_nan()
}
/// `x || 0`
fn or0(x: f64) -> f64 {
    if falsy(x) { 0.0 } else { x }
}

/// The arc a → b with this bulge (`arc`): centre, radius, included angle, start angle (None: straight).
#[derive(Clone, Copy, Debug)]
pub struct ArcK {
    pub c: V2,
    pub r: f64,
    pub theta: f64,
    pub a0: f64,
}
pub fn arc(a: V2, b: V2, bulge: f64) -> Option<ArcK> {
    let c = m::dist(a, b);
    if falsy(bulge) || c < 1e-9 {
        return None;
    }
    let theta = 4.0 * m::atan(bulge);
    let k = (1.0 - bulge * bulge) / (4.0 * bulge);
    let cc = [(a[0] + b[0]) / 2.0 - (b[1] - a[1]) * k, (a[1] + b[1]) / 2.0 + (b[0] - a[0]) * k];
    Some(ArcK { c: cc, r: c * (1.0 + bulge * bulge) / (4.0 * bulge.abs()), theta, a0: m::atan2(a[1] - cc[1], a[0] - cc[0]) })
}
/// A segment; one that is all but straight (under 0.01 mm off its chord and hardly turning) is straight.
pub fn seg(a: V2, b: V2, bulge: f64) -> Seg {
    let straight = bulge.abs() < 1e-4 && bulge.abs() * m::dist(a, b) / 2.0 < 0.01;
    Seg { a, b, bulge: if straight { 0.0 } else { bulge } }
}
/// The unit tangent of segment s at its start (`end` false) or its end.
pub fn tangent_at(s: &Seg, end: bool) -> V2 {
    let u = unit(m::sub(s.b, s.a));
    let h = (if end { 2.0 } else { -2.0 }) * m::atan(or0(s.bulge));
    let (c, n) = (m::cos(h), m::sin(h));
    [u[0] * c - u[1] * n, u[0] * n + u[1] * c]
}
pub fn seg_dist(p: V2, s: &Seg) -> f64 {
    match arc(s.a, s.b, s.bulge) {
        None => {
            let ab = m::sub(s.b, s.a);
            let l2 = m::dot(ab, ab);
            let t = if l2 > 0.0 { m::max(0.0, m::min(1.0, m::dot(m::sub(p, s.a), ab) / l2)) } else { 0.0 };
            m::dist(p, m::add(s.a, m::mul(ab, t)))
        }
        Some(k) => {
            let f = m::atan2(p[1] - k.c[1], p[0] - k.c[0]);
            let d = (((f - k.a0) * m::sign(k.theta)) % TAU + TAU) % TAU;
            if d <= k.theta.abs() { (m::dist(p, k.c) - k.r).abs() } else { m::min(m::dist(p, s.a), m::dist(p, s.b)) }
        }
    }
}
pub fn radius_of(s: &Seg) -> f64 {
    arc(s.a, s.b, s.bulge).map_or(f64::INFINITY, |k| k.r)
}

/// The two arcs from p0 (tangent t0) to p1 (tangent t1) that meet tangentially (equal tangent lengths); None when there are none.
pub fn biarc(p0: V2, t0: V2, p1: V2, t1: V2) -> Option<[Seg; 2]> {
    let v = m::sub(p1, p0);
    let vv = m::dot(v, v);
    let t = m::add(t0, t1);
    let k = 2.0 * (1.0 - m::dot(t0, t1));
    let vt = m::dot(v, t);
    let d;
    if k < 1e-10 {
        let q = m::dot(v, t1);
        if q <= 1e-9 {
            return None;
        }
        d = vv / (4.0 * q);
    } else {
        d = (-vt + (vt * vt + k * vv).sqrt()) / k;
    }
    if !(d > 0.0) || !d.is_finite() {
        return None;
    }
    let j = m::mul(m::add(m::add(p0, p1), m::mul(m::sub(t0, t1), d)), 0.5);
    let c0 = m::sub(j, p0);
    let c1 = m::sub(p1, j);
    Some([
        seg(p0, j, m::tan(m::atan2(m::cross(t0, c0), m::dot(t0, c0)) / 2.0)),
        seg(j, p1, m::tan(m::atan2(m::cross(c1, t1), m::dot(c1, t1)) / 2.0)),
    ])
}

/// A curve point and its derivative.
#[derive(Clone, Copy, Debug)]
pub struct Pd {
    pub p: V2,
    pub d: V2,
}

/// `fit(f, tol, out, u0, u1, depth)`: f(u) over [0, 1] as arcs within tol: one biarc where it is close enough, else the two halves.
pub fn fit(f: &dyn Fn(f64) -> Pd, tol: f64, out: &mut Vec<Seg>, u0: f64, u1: f64, depth: usize) -> Result<(), WallsErr> {
    let a = f(u0);
    let b = f(u1);
    let pair = biarc(a.p, unit(a.d), b.p, unit(b.d));
    let mut ok = false;
    if let Some(pr) = &pair
        && pr.iter().all(|s| (4.0 * m::atan(s.bulge)).abs() <= 2.0 * std::f64::consts::PI / 3.0)
    {
        let pts: Vec<V2> = (0..=SAMPLES).map(|i| f(u0 + (u1 - u0) * (i as f64) / (SAMPLES as f64)).p).collect();
        let near = tol * 0.98;
        ok = pts.iter().all(|p| m::min(seg_dist(*p, &pr[0]), seg_dist(*p, &pr[1])) <= near);
        // and the other way: no part of the arcs strays from the curve
        if ok {
            for s in pr {
                let k = arc(s.a, s.b, s.bulge);
                let mut i = 1;
                while ok && i < 8 {
                    let q = match &k {
                        Some(k) => {
                            let f = k.a0 + k.theta * (i as f64) / 8.0;
                            [k.c[0] + k.r * m::cos(f), k.c[1] + k.r * m::sin(f)]
                        }
                        None => m::add(s.a, m::mul(m::sub(s.b, s.a), (i as f64) / 8.0)),
                    };
                    let mut best = f64::INFINITY;
                    for j in 1..pts.len() {
                        best = m::min(best, seg_dist(q, &Seg { a: pts[j - 1], b: pts[j], bulge: 0.0 }));
                    }
                    ok = best <= near;
                    i += 1;
                }
            }
        }
    }
    if ok || depth >= DEPTH {
        // a curve that turns back on itself never fits: it is tighter than any wall
        if !ok {
            let mut r = m::dist(a.p, b.p) / 2.0;
            if let Some(pr) = &pair {
                r = m::min(m::min(radius_of(&pr[0]), radius_of(&pr[1])), r);
            }
            return tight(r);
        }
        if let Some(pr) = pair {
            out.extend(pr);
        }
        if out.len() > MAX_PIECES {
            return fail("walls.err.curvemany");
        }
        return Ok(());
    }
    let um = (u0 + u1) / 2.0;
    fit(f, tol, out, u0, um, depth + 1)?;
    fit(f, tol, out, um, u1, depth + 1)
}

/// How far the chain turns at the joint of s and t (radians; 0 = smooth).
pub fn turn(s: &Seg, t: &Seg) -> f64 {
    let a = tangent_at(s, true);
    let b = tangent_at(t, false);
    m::atan2(m::cross(a, b), m::dot(a, b)).abs()
}
fn join_segs(s: &Seg, t: &Seg) -> Option<Seg> {
    if falsy(s.bulge) && falsy(t.bulge) {
        return if turn(s, t) < 1e-9 { Some(Seg { a: s.a, b: t.b, bulge: 0.0 }) } else { None };
    }
    let k = arc(s.a, s.b, s.bulge)?;
    let l = arc(t.a, t.b, t.bulge)?;
    if m::sign(k.theta) != m::sign(l.theta) || m::dist(k.c, l.c) > 0.05 || (k.r - l.r).abs() > 0.05 {
        return None;
    }
    let th = k.theta + l.theta;
    if th.abs() <= std::f64::consts::PI + 1e-6 { Some(Seg { a: s.a, b: t.b, bulge: m::tan(th / 4.0) }) } else { None }
}
/// Neighbours on one circle (up to a half circle together) or in one straight line become one piece; scraps under 1 mm go.
pub fn tidy(segs: &[Seg], closed: bool) -> Vec<Seg> {
    let mut out: Vec<Seg> = Vec::new();
    for s in segs {
        let merged = out.last().and_then(|l| join_segs(l, s));
        if let Some(mg) = merged {
            if let Some(l) = out.last_mut() {
                *l = mg;
            }
        } else if !out.is_empty() && m::dist(s.a, s.b) < 1.0 {
            if let Some(l) = out.last_mut() {
                l.b = s.b;
            }
        } else {
            out.push(*s);
        }
    }
    if closed && out.len() > 2 {
        let n = out.len();
        if let Some(mg) = join_segs(&out[n - 1], &out[0]) {
            out[0] = mg;
            out.pop();
        }
    }
    out
}
pub fn path_of(segs: &[Seg], closed: bool) -> Path {
    let mut points: Vec<V2> = segs.iter().map(|s| s.a).collect();
    if !closed && let Some(l) = segs.last() {
        points.push(l.b);
    }
    Path { points, bulges: segs.iter().map(|s| s.bulge).collect(), closed, smooth: true }
}
pub fn segs_in(path: &Path) -> Vec<Seg> {
    let p = &path.points;
    let n = p.len();
    let cnt = if path.closed { n } else { n.saturating_sub(1) };
    (0..cnt).map(|i| Seg { a: p[i], b: p[(i + 1) % n], bulge: or0(path.bulges.get(i).copied().unwrap_or(0.0)) }).collect()
}

/// `circleArcs(c, r)`: the circle as two half circles, anticlockwise.
pub fn circle_arcs(c: V2, r: f64) -> Result<Path, WallsErr> {
    if !(r >= MIN) {
        return fail("walls.err.small");
    }
    Ok(Path { points: vec![[c[0] + r, c[1]], [c[0] - r, c[1]]], bulges: vec![1.0, 1.0], closed: true, smooth: true })
}

/// `ellipseArcs(c, a, b, rot, { tol })`
pub fn ellipse_arcs(c: V2, a: f64, b: f64, rot: f64, tol: f64) -> Result<Path, WallsErr> {
    if !(a >= MIN) || !(b >= MIN) {
        return fail("walls.err.small");
    }
    let (co, si) = (m::cos(rot), m::sin(rot));
    let place = |p: V2| [c[0] + p[0] * co - p[1] * si, c[1] + p[0] * si + p[1] * co];
    let mut q: Vec<Seg> = Vec::new();
    if (a - b).abs() < 1e-6 {
        q.push(Seg { a: [a, 0.0], b: [0.0, b], bulge: m::tan(std::f64::consts::PI / 8.0) });
    } else {
        let f = |u: f64| {
            let f = u * std::f64::consts::PI / 2.0;
            Pd { p: [a * m::cos(f), b * m::sin(f)], d: [-a * m::sin(f), b * m::cos(f)] }
        };
        fit(&f, tol, &mut q, 0.0, 1.0, 0)?;
    }
    // a mirror turns an arc the other way and walking it backwards turns it back: the bulge is the same in all four quarters
    let flip = |sx: f64, sy: f64| -> Vec<Seg> {
        let mp = |p: V2| [p[0] * sx, p[1] * sy];
        if sx * sy > 0.0 {
            q.iter().map(|s| Seg { a: mp(s.a), b: mp(s.b), bulge: s.bulge }).collect()
        } else {
            q.iter().rev().map(|s| Seg { a: mp(s.b), b: mp(s.a), bulge: s.bulge }).collect()
        }
    };
    let mut all = flip(1.0, 1.0);
    all.extend(flip(-1.0, 1.0));
    all.extend(flip(-1.0, -1.0));
    all.extend(flip(1.0, -1.0));
    let placed: Vec<Seg> = tidy(&all, true).iter().map(|s| Seg { a: place(s.a), b: place(s.b), bulge: s.bulge }).collect();
    Ok(path_of(&placed, true))
}

/// `curveArcs(points, { closed, tol })`: a centripetal Catmull-Rom curve through every point, as biarcs within tol.
pub fn curve_arcs(points: &[V2], closed: bool, tol: f64) -> Result<Path, WallsErr> {
    let mut pp: Vec<V2> = Vec::new();
    for p in points {
        if pp.last().is_none_or(|l| m::dist(*l, *p) >= MIN) {
            pp.push([p[0], p[1]]);
        }
    }
    if closed && pp.len() > 1 && m::dist(pp[0], pp[pp.len() - 1]) < MIN {
        pp.pop();
    }
    let n = pp.len();
    if n < 3 {
        return fail("walls.err.curvepoints");
    }
    let ni = n as i64;
    // the neighbours of the first and last point of an open curve are its second point mirrored through the end
    let at = |i: i64| -> V2 {
        if closed {
            pp[(((i % ni) + ni) % ni) as usize]
        } else if i < 0 {
            m::sub(m::mul(pp[0], 2.0), pp[1])
        } else if i >= ni {
            m::sub(m::mul(pp[n - 1], 2.0), pp[n - 2])
        } else {
            pp[i as usize]
        }
    };
    let gap = |i: i64| m::dist(at(i), at(i + 1)).sqrt(); // centripetal knot spacing: no cusps or loops inside a span
    let slope = |i: i64| -> V2 {
        let (h0, h1) = (gap(i - 1), gap(i));
        m::add(
            m::sub(m::mul(m::sub(at(i), at(i - 1)), 1.0 / h0), m::mul(m::sub(at(i + 1), at(i - 1)), 1.0 / (h0 + h1))),
            m::mul(m::sub(at(i + 1), at(i)), 1.0 / h1),
        )
    };
    let mut out: Vec<Seg> = Vec::new();
    let cnt = if closed { ni } else { ni - 1 };
    for i in 0..cnt {
        let (p0, p1, h) = (at(i), at(i + 1), gap(i));
        let m0 = m::mul(slope(i), h);
        let m1 = m::mul(slope(i + 1), h);
        let f = move |u: f64| -> Pd {
            let (u2, u3) = (u * u, u * u * u);
            let mut p = [0.0; 2];
            let mut d = [0.0; 2];
            for k in 0..2 {
                p[k] =
                    (2.0 * u3 - 3.0 * u2 + 1.0) * p0[k] + (u3 - 2.0 * u2 + u) * m0[k] + (-2.0 * u3 + 3.0 * u2) * p1[k] + (u3 - u2) * m1[k];
                d[k] = (6.0 * u2 - 6.0 * u) * (p0[k] - p1[k]) + (3.0 * u2 - 4.0 * u + 1.0) * m0[k] + (3.0 * u2 - 2.0 * u) * m1[k];
            }
            Pd { p, d }
        };
        fit(&f, tol, &mut out, 0.0, 1.0, 0)?;
    }
    let segs = tidy(&out, closed);
    let l = segs.len();
    let back = segs.iter().enumerate().any(|(i, s)| (i > 0 || closed) && turn(&segs[(i + l - 1) % l], s) > 0.01);
    if back {
        return fail("walls.err.curveback");
    }
    Ok(path_of(&segs, closed))
}

/// `offsetSmooth(path, d)`: the path d to its left (+) or right (−): every joint moved square to its tangent.
pub fn offset_smooth(path: &Path, d: f64) -> Result<Path, WallsErr> {
    if falsy(d) {
        return Ok(path.clone());
    }
    let mut segs = Vec::new();
    for s in segs_in(path) {
        let k = arc(s.a, s.b, s.bulge);
        if let Some(k) = k
            && k.r - m::sign(k.theta) * d <= 0.0
        {
            return tight(k.r);
        }
        let ta = tangent_at(&s, false);
        let tb = tangent_at(&s, true);
        segs.push(Seg { a: [s.a[0] - ta[1] * d, s.a[1] + ta[0] * d], b: [s.b[0] - tb[1] * d, s.b[1] + tb[0] * d], bulge: s.bulge });
    }
    Ok(path_of(&segs, path.closed))
}

/// `tightest(path)`: the smallest arc radius (∞: all straight).
pub fn tightest(path: &Path) -> f64 {
    segs_in(path).iter().fold(f64::INFINITY, |a, s| m::min(a, radius_of(s)))
}
/// `checkRadius(path, min)`: refuses a path with an arc radius under min, naming the radius.
pub fn check_radius(path: &Path, min: f64) -> Result<(), WallsErr> {
    let r = tightest(path);
    if r < min - 1e-6 {
        return tight(r);
    }
    Ok(())
}
/// `loopArea(path)`: the signed area of a closed path with its arcs (anticlockwise > 0).
pub fn loop_area(path: &Path) -> f64 {
    let mut sum = 0.0;
    let closed = Path { closed: true, ..path.clone() };
    for s in segs_in(&closed) {
        sum += m::cross(s.a, s.b) / 2.0;
        if let Some(k) = arc(s.a, s.b, s.bulge) {
            sum += k.r * k.r * (k.theta - m::sin(k.theta)) / 2.0;
        }
    }
    sum
}
