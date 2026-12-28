//! kernel-smlib/profile2d.js — exact regions of the plane bounded by lines and circle arcs, taken from distance
//! definitions: the boundary of `{ p : inside(p) }` among candidate curves (the source's own, their offsets, circles about
//! their ends). Every candidate is cut at every meeting with every other; a piece is on the boundary when the two sides of
//! it differ. No approximation: every piece is a piece of a candidate line or circle. Ported from
//! `modelcraft-0.17.0/app/kernel-smlib/profile2d.js` (shipped unchanged by ModelCraft and PartCraft).
//!
//! `line(a, b)` is `C2::L`; `arc(c, r, a0, sw)` is `C2::A` (counter-clockwise from `a0` by `sw` in (0, 2π]).

use crate::smlib_topo::{TAU, V2, cos, sin, v2_add, v2_crs, v2_dot, v2_len, v2_mul, v2_sub};

/// A line or a circle arc of the plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum C2 {
    L { a: V2, b: V2 },
    A { c: V2, r: f64, a0: f64, sw: f64 },
}

/// `{ c, back }`: a curve run forward or backward.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub c: C2,
    pub back: bool,
}

/// `nearest(c, p)`: `d` the distance, `q` the nearest point, `u` its parameter, `end` (the nearest is one of the ends).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near {
    pub d: f64,
    pub q: V2,
    pub u: f64,
    pub end: bool,
}

pub fn line(a: V2, b: V2) -> C2 {
    C2::L { a, b }
}
pub fn arc(c: V2, r: f64, a0: f64, sw: f64) -> C2 {
    C2::A { c, r, a0, sw }
}
pub fn len(a: V2) -> f64 {
    v2_len(a)
}
pub fn dist2(a: V2, b: V2) -> f64 {
    crate::js::hypot2(a[0] - b[0], a[1] - b[1])
}
fn wrap(a: f64) -> f64 {
    let x = a % TAU;
    if x < 0.0 { x + TAU } else { x }
}
pub fn wrap_angle(a: f64) -> f64 {
    wrap(a)
}

pub fn point_at(c: &C2, u: f64) -> V2 {
    match *c {
        C2::L { a, b } => [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u],
        C2::A { c, r, a0, sw } => {
            let a = a0 + sw * u;
            [c[0] + r * cos(a), c[1] + r * sin(a)]
        }
    }
}
pub fn tangent_at(c: &C2, u: f64) -> V2 {
    match *c {
        C2::L { a, b } => {
            let d = v2_sub(b, a);
            v2_mul(d, 1.0 / len(d))
        }
        C2::A { a0, sw, .. } => {
            let a = a0 + sw * u;
            [-sin(a), cos(a)]
        }
    }
}
pub fn length_of(c: &C2) -> f64 {
    match *c {
        C2::L { a, b } => dist2(a, b),
        C2::A { r, sw, .. } => r * sw,
    }
}
pub fn start_of(c: &C2) -> V2 {
    point_at(c, 0.0)
}
pub fn end_of(c: &C2) -> V2 {
    point_at(c, 1.0)
}

/// The nearest point of the curve to `p`.
pub fn nearest(c: &C2, p: V2) -> Near {
    match *c {
        C2::L { a, b } => {
            let d = v2_sub(b, a);
            let u0 = v2_dot(v2_sub(p, a), d) / v2_dot(d, d);
            let u = 0f64.max(1f64.min(u0));
            let q = point_at(c, u);
            Near { d: dist2(p, q), q, u, end: u0 <= 0.0 || u0 >= 1.0 }
        }
        C2::A { c: cc, r, a0, sw } => {
            let v = v2_sub(p, cc);
            let l = len(v);
            if l > 0.0 {
                let w = wrap(libm::atan2(v[1], v[0]) - a0);
                if sw >= TAU - 1e-12 || w <= sw {
                    return Near { d: (l - r).abs(), q: v2_add(cc, v2_mul(v, r / l)), u: w / sw, end: false };
                }
            } else {
                return Near { d: r, q: start_of(c), u: 0.5, end: false };
            }
            let (a, b) = (start_of(c), end_of(c));
            let (da, db) = (dist2(p, a), dist2(p, b));
            if da <= db { Near { d: da, q: a, u: 0.0, end: true } } else { Near { d: db, q: b, u: 1.0, end: true } }
        }
    }
}

/// Is `p` inside the closed set of curves (even-odd, along a ray at an angle no drawing is likely to use)?
pub fn inside(curves: &[C2], p: V2) -> bool {
    let dir = [cos(0.7390851332), sin(0.7390851332)];
    let n = [-dir[1], dir[0]];
    let mut hits = 0;
    for c in curves {
        match *c {
            C2::L { a, b } => {
                let s0 = v2_dot(v2_sub(a, p), n);
                let s1 = v2_dot(v2_sub(b, p), n);
                if (s0 > 0.0) == (s1 > 0.0) {
                    continue;
                }
                let q = point_at(c, s0 / (s0 - s1));
                if v2_dot(v2_sub(q, p), dir) > 0.0 {
                    hits += 1;
                }
            }
            C2::A { c: cc, r, a0, sw } => {
                let h = v2_dot(v2_sub(p, cc), n);
                if h.abs() >= r {
                    continue;
                }
                let m = v2_dot(v2_sub(cc, p), dir);
                let w = (r * r - h * h).sqrt();
                for s in [m - w, m + w] {
                    if !(s > 0.0) {
                        continue;
                    }
                    let q = v2_sub(v2_add(p, v2_mul(dir, s)), cc);
                    let at = wrap(libm::atan2(q[1], q[0]) - a0);
                    if sw >= TAU - 1e-12 || at < sw {
                        hits += 1;
                    }
                }
            }
        }
    }
    hits % 2 == 1
}

/// The parameters (on `a`) where `a` meets `b`, touches it, or starts to run along it.
pub fn cuts(a: &C2, b: &C2, eps: f64) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    fn on_a(a: &C2, p: V2, eps: f64, out: &mut Vec<f64>) {
        let n = nearest(a, p);
        if n.d <= eps {
            out.push(n.u);
        }
    }
    fn hit(a: &C2, b: &C2, p: V2, eps: f64, out: &mut Vec<f64>) {
        if nearest(b, p).d <= eps {
            on_a(a, p, eps, out);
        }
    }
    on_a(a, start_of(b), eps, &mut out);
    on_a(a, end_of(b), eps, &mut out);
    match (a, b) {
        (C2::L { a: a0, b: a1 }, C2::L { a: b0, b: b1 }) => {
            let d = v2_sub(*a1, *a0);
            let e = v2_sub(*b1, *b0);
            let den = v2_crs(d, e);
            if den.abs() > 1e-12 * len(d) * len(e) {
                hit(a, b, point_at(a, v2_crs(v2_sub(*b0, *a0), e) / den), eps, &mut out);
            }
        }
        (C2::A { c: ac, r: ar, .. }, C2::A { c: bc, r: br, .. }) => {
            let dd = v2_sub(*bc, *ac);
            let d = len(dd);
            if d > eps && d <= ar + br + eps && d >= (ar - br).abs() - eps {
                let x = (d * d + ar * ar - br * br) / (2.0 * d);
                let h2 = ar * ar - x * x;
                let h = if h2 > 0.0 { h2.sqrt() } else { 0.0 };
                let e = v2_mul(dd, 1.0 / d);
                let m = v2_add(*ac, v2_mul(e, x));
                let n = [-e[1], e[0]];
                let tang = (d - (ar + br)).abs() <= eps || (d - (ar - br).abs()).abs() <= eps;
                let list: Vec<f64> = if tang || h == 0.0 { vec![0.0] } else { vec![-h, h] };
                for s in list {
                    hit(a, b, v2_add(m, v2_mul(n, s)), eps, &mut out);
                }
            }
        }
        _ => {
            // one line, one circle
            let (l, o) = if matches!(a, C2::L { .. }) { (a, b) } else { (b, a) };
            if let (C2::L { a: la, b: lb }, C2::A { c: oc, r: or, .. }) = (l, o) {
                let d = v2_sub(*lb, *la);
                let ll = len(d);
                let e = v2_mul(d, 1.0 / ll);
                let m = v2_dot(v2_sub(*oc, *la), e);
                let foot = v2_add(*la, v2_mul(e, m));
                let h = dist2(foot, *oc);
                if h <= or + eps {
                    let w = if h >= or - eps { 0.0 } else { (or * or - h * h).sqrt() };
                    let list: Vec<f64> = if w != 0.0 { vec![-w, w] } else { vec![0.0] };
                    for s in list {
                        hit(a, b, v2_add(foot, v2_mul(e, s)), eps, &mut out);
                    }
                }
            }
        }
    }
    out
}

/// The piece of `c` between parameters `u0` and `u1`.
fn part(c: &C2, u0: f64, u1: f64) -> C2 {
    match *c {
        C2::L { .. } => line(point_at(c, u0), point_at(c, u1)),
        C2::A { c: cc, r, a0, sw } => arc(cc, r, wrap(a0 + sw * u0), sw * (u1 - u0)),
    }
}

pub fn reversed(p: &Piece) -> Piece {
    Piece { c: p.c, back: !p.back }
}
pub fn piece_from(p: &Piece) -> V2 {
    if p.back { end_of(&p.c) } else { start_of(&p.c) }
}
pub fn piece_to(p: &Piece) -> V2 {
    if p.back { start_of(&p.c) } else { end_of(&p.c) }
}
pub fn piece_heading(p: &Piece, u: f64) -> V2 {
    let t = tangent_at(&p.c, if p.back { 1.0 - u } else { u });
    if p.back { v2_mul(t, -1.0) } else { t }
}

/// The boundary of the region `pred` as closed loops of directed pieces, the region on the left of each. `pred` must change
/// only across the candidate curves. `eps`: what counts as the same point. `None` when the pieces do not close up.
pub fn region(cands: &[C2], pred: &dyn Fn(V2) -> bool, eps: f64) -> Option<Vec<Vec<Piece>>> {
    let mut pieces: Vec<C2> = Vec::new();
    for (i, a) in cands.iter().enumerate() {
        if !(length_of(a) > eps) {
            continue;
        }
        let mut us = vec![0.0, 1.0];
        for (j, b) in cands.iter().enumerate() {
            if j != i && length_of(b) > eps {
                us.extend(cuts(a, b, eps));
            }
        }
        us.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        let du = eps / length_of(a);
        let mut keep = vec![us[0]];
        for &u in &us {
            if u - keep[keep.len() - 1] > du * 4.0 {
                keep.push(u);
            }
        }
        let last = keep.len() - 1;
        keep[last] = 1.0;
        for i in 0..keep.len() - 1 {
            let c = part(a, keep[i], keep[i + 1]);
            if length_of(&c) > eps * 4.0 {
                pieces.push(c);
            }
        }
    }
    struct Seen {
        m: V2,
        a: V2,
        b: V2,
    }
    let mut out: Vec<Piece> = Vec::new();
    let mut seen: Vec<Seen> = Vec::new();
    for c in &pieces {
        let m = point_at(c, 0.5);
        let t = tangent_at(c, 0.5);
        let n = [-t[1], t[0]];
        let h = eps * 20.0;
        let l = pred(v2_add(m, v2_mul(n, h)));
        let r = pred(v2_sub(m, v2_mul(n, h)));
        if l == r {
            continue;
        }
        let (sc, ec) = (start_of(c), end_of(c));
        if seen.iter().any(|s| {
            (dist2(s.m, m) <= eps * 8.0 && dist2(s.a, sc) + dist2(s.b, ec) <= eps * 16.0)
                || (dist2(s.m, m) <= eps * 8.0 && dist2(s.a, ec) + dist2(s.b, sc) <= eps * 16.0)
        }) {
            continue;
        }
        seen.push(Seen { m, a: sc, b: ec });
        out.push(Piece { c: *c, back: !l });
    }
    let mut used = vec![false; out.len()];
    let mut loops: Vec<Vec<Piece>> = Vec::new();
    let same = |p: V2, q: V2| dist2(p, q) <= eps * 16.0;
    for first in 0..out.len() {
        if used[first] {
            continue;
        }
        let mut lp = vec![out[first]];
        used[first] = true;
        let mut cur = first;
        let mut guard = 0usize;
        while !same(piece_to(&out[cur]), piece_from(&out[first])) {
            if guard > out.len() {
                return None;
            }
            guard += 1;
            let next: Vec<usize> = (0..out.len()).filter(|&k| !used[k] && same(piece_from(&out[k]), piece_to(&out[cur]))).collect();
            if next.is_empty() {
                return None;
            }
            // the region is on the left: of the ways on, the one turning most to the left (seen a little way along each)
            let h = piece_heading(&out[cur], 1.0);
            let turn = |k: usize| {
                let p = &out[k];
                let s = 0.5f64.min((eps * 1000.0) / length_of(&p.c));
                let q = point_at(&p.c, if p.back { 1.0 - s } else { s });
                let v = v2_sub(q, piece_from(p));
                libm::atan2(v2_crs(h, v), v2_dot(h, v))
            };
            let mut best = next[0];
            let mut best_turn = turn(best);
            for &k in &next[1..] {
                let t = turn(k);
                if t > best_turn {
                    best = k;
                    best_turn = t;
                }
            }
            cur = best;
            used[cur] = true;
            lp.push(out[cur]);
        }
        loops.push(lp);
    }
    Some(loops)
}

/// Neighbouring pieces of one line or one circle made one.
pub fn merged(lp: &[Piece], eps: f64) -> Vec<Piece> {
    let mut list: Vec<Piece> = lp.to_vec();
    fn join(p: &Piece, q: &Piece, eps: f64) -> Option<Piece> {
        match (p.c, q.c) {
            (C2::L { .. }, C2::L { .. }) => {
                let (a, b, c) = (piece_from(p), piece_to(p), piece_to(q));
                let d = v2_sub(c, a);
                let l = len(d);
                if l > eps && v2_crs(d, v2_sub(b, a)).abs() / l <= eps && v2_dot(v2_sub(b, a), v2_sub(c, b)) > 0.0 {
                    return Some(Piece { c: line(a, c), back: false });
                }
                None
            }
            (C2::A { c: pc, r: pr, sw: psw, .. }, C2::A { c: qc, r: qr, sw: qsw, .. }) => {
                if p.back == q.back && dist2(pc, qc) <= eps && (pr - qr).abs() <= eps && psw + qsw <= TAU + 1e-9 {
                    let first = if p.back { q.c } else { p.c };
                    let a0 = match first {
                        C2::A { a0, .. } => a0,
                        C2::L { .. } => 0.0,
                    };
                    return Some(Piece { c: arc(pc, pr, a0, TAU.min(psw + qsw)), back: p.back });
                }
                None
            }
            _ => None,
        }
    }
    let mut i = 0usize;
    while i < list.len() && list.len() > 1 {
        let j = (i + 1) % list.len();
        if let Some(m) = join(&list[i], &list[j], eps) {
            list[i] = m;
            list.remove(j);
            if j < i {
                i -= 1;
            }
        } else {
            i += 1;
        }
    }
    list
}

/// Where two lines or circles, run on, meet: the meeting nearest `near` (or `None`).
pub fn meet(a: &C2, b: &C2, near: V2) -> Option<V2> {
    fn line_of(c: &C2) -> (V2, V2) {
        match *c {
            C2::L { a, b } => (a, v2_mul(v2_sub(b, a), 1.0 / dist2(a, b))),
            C2::A { .. } => ([0.0; 2], [0.0; 2]),
        }
    }
    let mut pts: Vec<V2> = Vec::new();
    match (a, b) {
        (C2::L { .. }, C2::L { .. }) => {
            let (xp, xd) = line_of(a);
            let (yp, yd) = line_of(b);
            let den = v2_crs(xd, yd);
            if den.abs() > 1e-9 {
                pts = vec![v2_add(xp, v2_mul(xd, v2_crs(v2_sub(yp, xp), yd) / den))];
            }
        }
        (C2::A { c: ac, r: ar, .. }, C2::A { c: bc, r: br, .. }) => {
            let dd = v2_sub(*bc, *ac);
            let d = len(dd);
            if d > 0.0 && d <= (ar + br) * (1.0 + 1e-12) && d >= (ar - br).abs() * (1.0 - 1e-12) {
                let x = (d * d + ar * ar - br * br) / (2.0 * d);
                let h = 0f64.max(ar * ar - x * x).sqrt();
                let e = v2_mul(dd, 1.0 / d);
                let m = v2_add(*ac, v2_mul(e, x));
                let n = [-e[1], e[0]];
                pts = vec![v2_add(m, v2_mul(n, h)), v2_add(m, v2_mul(n, -h))];
            }
        }
        _ => {
            let (l, o) = if matches!(a, C2::L { .. }) { (a, b) } else { (b, a) };
            let (xp, xd) = line_of(l);
            if let C2::A { c: oc, r: or, .. } = o {
                let m = v2_dot(v2_sub(*oc, xp), xd);
                let foot = v2_add(xp, v2_mul(xd, m));
                let h = dist2(foot, *oc);
                if h <= or * (1.0 + 1e-12) {
                    let w = 0f64.max(or * or - h * h).sqrt();
                    pts = vec![v2_add(foot, v2_mul(xd, w)), v2_add(foot, v2_mul(xd, -w))];
                }
            }
        }
    }
    pts.sort_by(|p, q| dist2(*p, near).partial_cmp(&dist2(*q, near)).unwrap_or(std::cmp::Ordering::Equal));
    pts.first().copied()
}
