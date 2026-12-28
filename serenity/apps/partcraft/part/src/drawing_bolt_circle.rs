//! drawing-bolt-circle.js (0.14 MW.165, 0.17.0): which round edges of a view are a ring of holes. A ring is three or more
//! holes of one diameter (within 0.01 mm) in one plane whose centers lie on one circle. Holes are objects
//! `{ uv: [u, v], r, w, ... }` as the JS holds them.

use crate::js;
use serde_json::Value;

type P2 = [f64; 2];

/// `RING_TOL` (mm).
pub const RING_TOL: f64 = 0.01;
/// `MAX_RING`: holes one bolt circle can hold (also the file's limit).
pub const MAX_RING: usize = 200;
const MAX_GROUP: usize = 100;
const MAX_SWELL: f64 = 5.0;

/// A circle `{ c, r }`.
#[derive(Clone, Copy, Debug)]
pub struct Circle {
    pub c: P2,
    pub r: f64,
}

/// One ring `{ holes, c, r }` of `findRings`.
#[derive(Clone, Debug)]
pub struct Ring {
    pub holes: Vec<Value>,
    pub c: P2,
    pub r: f64,
}

fn through(a: P2, b: P2, c: P2) -> Option<Circle> {
    let (bx, by, cx, cy) = (b[0] - a[0], b[1] - a[1], c[0] - a[0], c[1] - a[1]);
    let d = 2.0 * (bx * cy - by * cx);
    let (bb, cc) = (bx * bx + by * by, cx * cx + cy * cy);
    if !(d.abs() > 1e-9 * (bb + cc)) {
        return None;
    }
    let ux = (cy * bb - by * cc) / d;
    let uy = (bx * cc - cx * bb) / d;
    Some(Circle { c: [a[0] + ux, a[1] + uy], r: js::hypot2(ux, uy) })
}

/// `fitCircle(pts)`: the best circle through three or more points (least squares about their middle).
pub fn fit_circle(pts: &[P2]) -> Option<Circle> {
    let n = pts.len();
    if n < 3 {
        return None;
    }
    let nf = n as f64;
    let mx = pts.iter().fold(0.0, |s, p| s + p[0]) / nf;
    let my = pts.iter().fold(0.0, |s, p| s + p[1]) / nf;
    let (mut uu, mut uv, mut vv, mut uz, mut vz, mut z) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for p in pts {
        let (u, v) = (p[0] - mx, p[1] - my);
        let w = u * u + v * v;
        uu += u * u;
        uv += u * v;
        vv += v * v;
        uz += u * w;
        vz += v * w;
        z += w;
    }
    let det = uu * vv - uv * uv;
    if !(det > 1e-12 * (uu + vv) * (uu + vv)) {
        return None;
    }
    let a = (uz * vv - vz * uv) / (2.0 * det);
    let b = (vz * uu - uz * uv) / (2.0 * det);
    Some(Circle { c: [mx + a, my + b], r: js::sqrt(a * a + b * b + z / nf) })
}

fn off(c: &Circle, p: P2) -> f64 {
    (js::hypot2(p[0] - c.c[0], p[1] - c.c[1]) - c.r).abs()
}

/// `onOneCircle(pts, tol)`: do all the points lie on the circle fitted to them? → the circle.
pub fn on_one_circle(pts: &[P2], tol: f64) -> Option<Circle> {
    let c = fit_circle(pts)?;
    if pts.iter().all(|p| off(&c, *p) <= tol) { Some(c) } else { None }
}

struct Cand {
    members: Vec<usize>,
    r: f64,
}

/// `circlesOf(pts)`: every circle three of these points name, with the points on it.
fn circles_of(pts: &[P2]) -> Vec<Cand> {
    let mut out: Vec<(String, Cand)> = Vec::new();
    let n = pts.len();
    for i in 0..n {
        for j in i + 1..n {
            for k in j + 1..n {
                let Some(q) = through(pts[i], pts[j], pts[k]) else { continue };
                let members: Vec<usize> = (0..n).filter(|&m| off(&q, pts[m]) <= RING_TOL).collect();
                if members.len() < 3 {
                    continue;
                }
                let key = members.iter().map(usize::to_string).collect::<Vec<_>>().join(",");
                if out.iter().any(|(kk, _)| *kk == key) {
                    continue;
                }
                let mut spread: f64 = 0.0;
                for &a in &members {
                    for &b in &members {
                        spread = js::max(spread, js::hypot2(pts[a][0] - pts[b][0], pts[a][1] - pts[b][1]));
                    }
                }
                if q.r <= MAX_SWELL * spread {
                    out.push((key, Cand { members, r: q.r }));
                }
            }
        }
    }
    out.into_iter().map(|(_, c)| c).collect()
}

fn uv_of(h: &Value) -> P2 {
    let a = crate::jv::arr(h.get("uv"));
    let g = |i: usize| crate::jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1)]
}
fn nf(h: &Value, k: &str) -> f64 {
    crate::jv::as_num(h.get(k)).unwrap_or(f64::NAN)
}

/// `plainRing({ holes, c })`: is a ring of findRings one without asking?
pub fn plain_ring(ring: &Ring) -> bool {
    let n = ring.holes.len();
    let at = |i: usize| uv_of(&ring.holes[i % n]);
    let dist = |p: P2, q: P2| js::hypot2(p[0] - q[0], p[1] - q[1]);
    let middle = |p: P2, q: P2| [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
    if n > 4 || (n == 4 && ![0usize, 1].iter().all(|&i| dist(middle(at(i), at(i + 2)), ring.c) <= RING_TOL)) {
        return true;
    }
    let gaps: Vec<f64> = (0..n).map(|i| dist(at(i), at(i + 1))).collect();
    js::max_of(gaps.iter().copied()) - js::min_of(gaps.iter().copied()) <= 2.0 * RING_TOL
}

/// The JS comparator value `a || b` chain: the first operand that is neither 0 nor NaN, else the last.
fn or_chain(xs: &[f64]) -> f64 {
    for (i, x) in xs.iter().enumerate() {
        if i + 1 == xs.len() || !(*x == 0.0 || x.is_nan()) {
            return *x;
        }
    }
    0.0
}

/// `findRings(holes)`: the rings among a view's round edges, the most holes first.
pub fn find_rings(holes: &[Value]) -> Vec<Ring> {
    // a stable sort by (b.r - a.r) || (b.w - a.w)
    let mut sorted: Vec<&Value> = Vec::new();
    for h in holes {
        let mut at = sorted.len();
        while at > 0 {
            let a = sorted[at - 1];
            // h goes before a when the comparator (a, h) is > 0
            let cmp_a_h = or_chain(&[nf(h, "r") - nf(a, "r"), nf(h, "w") - nf(a, "w")]);
            if cmp_a_h > 0.0 {
                at -= 1;
            } else {
                break;
            }
        }
        sorted.insert(at, h);
    }
    struct Group<'a> {
        r: f64,
        w: f64,
        list: Vec<&'a Value>,
    }
    let mut groups: Vec<Group> = Vec::new();
    for h in sorted {
        let (hr, hw) = (nf(h, "r"), nf(h, "w"));
        let idx = groups.iter().position(|q| (q.r - hr).abs() <= RING_TOL / 2.0 && (q.w - hw).abs() <= RING_TOL);
        let gi = match idx {
            Some(i) => i,
            None => {
                groups.push(Group { r: hr, w: hw, list: Vec::new() });
                groups.len() - 1
            }
        };
        let g = &mut groups[gi];
        let p = uv_of(h);
        if !g.list.iter().any(|o| {
            let q = uv_of(o);
            js::hypot2(q[0] - p[0], q[1] - p[1]) <= RING_TOL
        }) {
            g.list.push(h);
        }
    }
    struct C<'a> {
        holes: Vec<&'a Value>,
        r: f64,
        hole: f64,
        w: f64,
    }
    let mut cands: Vec<C> = Vec::new();
    for g in &groups {
        if g.list.len() < 3 || g.list.len() > MAX_GROUP {
            continue;
        }
        let pts: Vec<P2> = g.list.iter().map(|h| uv_of(h)).collect();
        for c in circles_of(&pts) {
            cands.push(C { holes: c.members.iter().map(|&i| g.list[i]).collect(), r: c.r, hole: g.r, w: g.w });
        }
    }
    let mut out: Vec<Ring> = Vec::new();
    let mut used: Vec<P2> = Vec::new();
    loop {
        let free = |h: &Value, used: &[P2]| {
            let p = uv_of(h);
            !used.iter().any(|q| js::hypot2(q[0] - p[0], q[1] - p[1]) <= 0.05)
        };
        let mut best: Option<(usize, Vec<&Value>)> = None;
        for (ci, c) in cands.iter().enumerate() {
            let left: Vec<&Value> = c.holes.iter().copied().filter(|h| free(h, &used)).collect();
            if left.len() < 3 {
                continue;
            }
            let better = match &best {
                None => 1.0,
                Some((bi, bl)) => {
                    let b = &cands[*bi];
                    or_chain(&[left.len() as f64 - bl.len() as f64, c.hole - b.hole, c.w - b.w, b.r - c.r])
                }
            };
            if best.is_none() || better > 0.0 {
                best = Some((ci, left));
            }
        }
        let Some((bi, left)) = best else { break };
        let pts: Vec<P2> = left.iter().map(|h| uv_of(h)).collect();
        if let Some(fit) = on_one_circle(&pts, RING_TOL) {
            let ang = |h: &Value| {
                let p = uv_of(h);
                js::atan2(p[1] - fit.c[1], p[0] - fit.c[0])
            };
            let mut ordered: Vec<&Value> = Vec::new();
            for h in &left {
                let mut at = ordered.len();
                while at > 0 && ang(ordered[at - 1]) - ang(h) > 0.0 {
                    at -= 1;
                }
                ordered.insert(at, h);
            }
            out.push(Ring { holes: ordered.iter().take(MAX_RING).map(|h| (*h).clone()).collect(), c: fit.c, r: fit.r });
            used.extend(pts);
        } else {
            cands.remove(bi);
        }
    }
    out
}
