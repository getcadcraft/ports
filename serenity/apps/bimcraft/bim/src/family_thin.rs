//! family-thin.js (MW.1802, the JavaScript 0.17.0 `app/family-thin.js`): a thin sheet form, an open line given a thickness.
//! No DOM, no IFC. `thin_ring` turns a line `[[u, v, bulge?]…]` (mm; bulge = tan(angle / 4) of the piece that starts at the
//! point, + counter-clockwise) into a closed outline in the same point form: the left boundary forward, the end, the right
//! boundary back and the start. A line offsets to a line, an arc to an arc about the same centre; sharp corners are mitred up to
//! `MITRE_LIMIT` times the offset, past that bevelled.

#![allow(clippy::arithmetic_side_effects)]

use serde_json::Value as J;

use crate::jsv::num;

pub const SIDES: [&str; 3] = ["left", "right", "center"];
pub const ENDS: [&str; 2] = ["square", "round"];
pub const MITRE_LIMIT: f64 = 4.0;

const TAU: f64 = std::f64::consts::PI * 2.0;
type V2 = [f64; 2];
fn sub(a: V2, b: V2) -> V2 {
    [a[0] - b[0], a[1] - b[1]]
}
fn add(a: V2, b: V2) -> V2 {
    [a[0] + b[0], a[1] + b[1]]
}
fn mul(a: V2, k: f64) -> V2 {
    [a[0] * k, a[1] * k]
}
fn len(a: V2) -> f64 {
    a[0].hypot(a[1])
}
fn unit(a: V2) -> V2 {
    let l = len(a);
    mul(a, 1.0 / if l == 0.0 { 1.0 } else { l })
}
fn cross(a: V2, b: V2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn dot(a: V2, b: V2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
/// to the left of direction d
fn normal(d: V2) -> V2 {
    [-d[1], d[0]]
}
fn norm(a: f64) -> f64 {
    ((a % TAU) + TAU) % TAU
}
/// `Math.sign`
fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}

/// A piece of the line: `a`, `b` and, for an arc, centre `c`, radius `r` and signed sweep `th`.
#[derive(Clone, Copy, Debug)]
struct Piece {
    a: V2,
    b: V2,
    c: Option<V2>,
    r: f64,
    th: f64,
}
fn piece(a: V2, b: V2, bulge: f64) -> Piece {
    let mut s = Piece { a, b, c: None, r: 0.0, th: 0.0 };
    if bulge != 0.0 && !bulge.is_nan() {
        let th = 4.0 * bulge.atan();
        let d = sub(b, a);
        let c = len(d);
        let h = c / (2.0 * (th / 2.0).tan());
        let ctr = add(mul(add(a, b), 0.5), mul(normal(unit(d)), h));
        s.c = Some(ctr);
        s.r = len(sub(a, ctr));
        s.th = th;
    }
    s
}
/// The direction of travel at a piece's start (`end` false) or end.
fn tangent(s: &Piece, end: bool) -> V2 {
    match s.c {
        None => unit(sub(s.b, s.a)),
        Some(c) => mul(normal(unit(sub(if end { s.b } else { s.a }, c))), sign(s.th)),
    }
}
/// A piece moved `o` to the left (negative: to the right); `None` when an arc cannot take it.
fn offset_piece(s: &Piece, o: f64) -> Option<Piece> {
    match s.c {
        None => {
            let n = mul(normal(unit(sub(s.b, s.a))), o);
            Some(Piece { a: add(s.a, n), b: add(s.b, n), c: None, r: 0.0, th: 0.0 })
        }
        Some(c) => {
            let r = s.r - sign(s.th) * o;
            if r.is_nan() || r <= 1e-6 {
                return None;
            }
            let k = r / s.r;
            Some(Piece { a: add(c, mul(sub(s.a, c), k)), b: add(c, mul(sub(s.b, c), k)), c: Some(c), r, th: s.th })
        }
    }
}
/// Where point p lies along a piece: the angle run from its start (arc) or the fraction of its length (line).
fn along(s: &Piece, p: V2) -> f64 {
    match s.c {
        None => {
            let d = sub(s.b, s.a);
            let dd = dot(d, d);
            dot(sub(p, s.a), d) / if dd == 0.0 { 1.0 } else { dd }
        }
        Some(c) => {
            let sg = sign(s.th);
            let v0 = sub(s.a, c);
            let v = sub(p, c);
            let run = norm(sg * (v[1].atan2(v[0]) - v0[1].atan2(v0[0])));
            if run > (s.th.abs() + TAU) / 2.0 { run - TAU } else { run }
        }
    }
}
/// The points where the whole line / circle of one piece meets that of another.
fn meets(p: &Piece, q: &Piece) -> Vec<V2> {
    match (p.c, q.c) {
        (None, None) => {
            let d = sub(p.b, p.a);
            let e = sub(q.b, q.a);
            let den = cross(d, e);
            if den.abs() < 1e-9 * len(d) * len(e) {
                return vec![];
            }
            vec![add(p.a, mul(d, cross(sub(q.a, p.a), e) / den))]
        }
        (Some(pc), Some(qc)) => {
            let d = sub(qc, pc);
            let dl = len(d);
            if dl < 1e-9 {
                return vec![];
            }
            let x = (dl * dl + p.r * p.r - q.r * q.r) / (2.0 * dl);
            let h2 = p.r * p.r - x * x;
            if h2 < -1e-6 * p.r * p.r {
                return vec![];
            }
            let h = h2.max(0.0).sqrt();
            let u = unit(d);
            let m = add(pc, mul(u, x));
            let n = mul(normal(u), h);
            vec![add(m, n), sub(m, n)]
        }
        _ => {
            let (l, c) = if p.c.is_some() { (q, p) } else { (p, q) };
            let cc = c.c.unwrap_or([0.0, 0.0]);
            let u = unit(sub(l.b, l.a));
            let m = add(l.a, mul(u, dot(sub(cc, l.a), u)));
            let h2 = c.r * c.r - dot(sub(m, cc), sub(m, cc));
            if h2 < -1e-6 * c.r * c.r {
                return vec![];
            }
            let h = h2.max(0.0).sqrt();
            vec![add(m, mul(u, h)), sub(m, mul(u, h))]
        }
    }
}
/// The bulge of an arc about `c` run from a to b, turning the way `sg` says (+1 counter-clockwise).
fn bulge_of(c: V2, a: V2, b: V2, sg: f64) -> f64 {
    let va = sub(a, c);
    let vb = sub(b, c);
    let mut th = norm(sg * (vb[1].atan2(vb[0]) - va[1].atan2(va[0])));
    if th > TAU - 1e-9 {
        th = 0.0;
    }
    sg * (th / 4.0).tan()
}

/// A boundary point and the bulge of the piece that starts there.
#[derive(Clone, Copy, Debug)]
struct Bp {
    p: V2,
    b: f64,
}
/// One boundary of the sheet: the line moved `o` to the left, joined at its corners. `Err((why, at))` on a refusal.
fn boundary(segs: &[Piece], o: f64) -> Result<Vec<Bp>, (&'static str, usize)> {
    let mut off: Vec<Piece> = Vec::with_capacity(segs.len());
    for (i, s0) in segs.iter().enumerate() {
        let s = if o.abs() < 1e-12 { Some(*s0) } else { offset_piece(s0, o) };
        match s {
            Some(s) => off.push(s),
            None => return Err(("arc", i + 1)),
        }
    }
    let mut bevels = vec![false; off.len()];
    for i in 0..off.len().saturating_sub(1) {
        let (p, q) = (off[i], off[i + 1]);
        if len(sub(p.b, q.a)) < 1e-7 {
            off[i + 1].a = p.b;
            continue;
        }
        let at = segs[i].b;
        let turn = cross(tangent(&segs[i], true), tangent(&segs[i + 1], false));
        let outer = turn * o < 0.0;
        let mut best: Option<V2> = None;
        let mut bd = f64::INFINITY;
        for x in meets(&p, &q) {
            let d = len(sub(x, at));
            if d < bd {
                bd = d;
                best = Some(x);
            }
        }
        if let (Some(b), false) = (best, outer) {
            let tp = along(&p, b);
            let tq = along(&q, b);
            let full = if q.c.is_some() { q.th.abs() } else { 1.0 };
            if tp < -1e-9 || tq > full + 1e-9 {
                return Err(("cross", i + 1));
            }
        }
        match best {
            Some(b) if bd <= MITRE_LIMIT * o.abs() + 1e-9 => {
                off[i].b = b;
                off[i + 1].a = b;
            }
            _ => bevels[i] = true,
        }
    }
    let mut list = Vec::new();
    for (i, s) in off.iter().enumerate() {
        if s.c.is_none() && dot(sub(s.b, s.a), sub(segs[i].b, segs[i].a)) <= 0.0 {
            return Err(("cross", i + 1));
        }
        let mut b = 0.0;
        if let Some(c) = s.c {
            b = bulge_of(c, s.a, s.b, sign(s.th));
            if (4.0 * b.atan()).abs() > s.th.abs() + std::f64::consts::PI {
                return Err(("cross", i + 1));
            }
        }
        list.push(Bp { p: s.a, b });
        if i + 1 == off.len() || bevels[i] {
            list.push(Bp { p: s.b, b: 0.0 });
        }
    }
    Ok(list)
}
/// A boundary walked the other way.
fn reversed(list: &[Bp]) -> Vec<Bp> {
    let n = list.len();
    (0..n).map(|i| Bp { p: list[n - 1 - i].p, b: if i + 1 < n { -list[n - 2 - i].b } else { 0.0 } }).collect()
}
/// Does a closed outline with arcs cross or touch itself? Arcs are looked at as chords, 24 to a full turn or finer.
fn crosses(ring: &[Bp]) -> bool {
    let mut flat: Vec<V2> = Vec::new();
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        flat.push(a.p);
        if a.b == 0.0 {
            continue;
        }
        let s = piece(a.p, b.p, a.b);
        let c = s.c.unwrap_or([0.0, 0.0]);
        let n = (s.th.abs() / (std::f64::consts::PI / 24.0)).ceil().max(2.0) as usize;
        let a0 = (s.a[1] - c[1]).atan2(s.a[0] - c[0]);
        for k in 1..n {
            let t = a0 + s.th * k as f64 / n as f64;
            flat.push([c[0] + s.r * t.cos(), c[1] + s.r * t.sin()]);
        }
    }
    let n = flat.len();
    let side = |a: V2, b: V2, c: V2| cross(sub(b, a), sub(c, a));
    let on_seg = |a: V2, b: V2, p: V2| side(a, b, p).abs() < 1e-7 * len(sub(b, a)) && dot(sub(p, a), sub(p, b)) < 0.0;
    for i in 0..n {
        for j in (i + 1)..n {
            let (a, b, c, d) = (flat[i], flat[(i + 1) % n], flat[j], flat[(j + 1) % n]);
            if len(sub(a, c)) < 1e-6 {
                return true;
            }
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            if side(a, b, c) * side(a, b, d) < -1e-9 && side(c, d, a) * side(c, d, b) < -1e-9 {
                return true;
            }
            if on_seg(a, b, c) || on_seg(a, b, d) || on_seg(c, d, a) || on_seg(c, d, b) {
                return true;
            }
        }
    }
    false
}

/// A refusal of `thin_ring`: `why` is `points`, `thickness`, `arc` (an arc tighter than the offset on its inner side; `at` =
/// the piece from 1) or `cross` (the outline crosses or touches itself).
#[derive(Clone, Debug, PartialEq)]
pub struct ThinErr {
    pub why: &'static str,
    pub at: usize,
}
/// One point of the ring: `[u, v]` or `[u, v, bulge]` (`bulge` is `None` for a straight piece).
pub type RingPt = (f64, f64, Option<f64>);

/// `thinRing(line, { t, side, ends })`: `line` is the JSON list of `[u, v, bulge?]`; `side` and `ends` are as in the JavaScript
/// (anything but `right` / `center` is `left`; anything but `round` is `square`).
pub fn thin_ring(line: &J, t: f64, side: &str, ends: &str) -> Result<Vec<RingPt>, ThinErr> {
    let fail = |why: &'static str, at: usize| ThinErr { why, at };
    let Some(arr) = line.as_array() else { return Err(fail("points", 0)) };
    let mut pts: Vec<[f64; 3]> = Vec::new();
    for p in arr {
        let Some(pa) = p.as_array() else { return Err(fail("points", 0)) };
        let n = |i: usize| num(pa.get(i));
        let b = n(2);
        let q = [n(0), n(1), if b.is_nan() { 0.0 } else { b }];
        if !q[0].is_finite() || !q[1].is_finite() {
            return Err(fail("points", 0));
        }
        match pts.last_mut() {
            Some(l) if len([q[0] - l[0], q[1] - l[1]]) < 1e-4 => l[2] = q[2],
            _ => pts.push(q),
        }
    }
    if pts.len() < 2 {
        return Err(fail("points", 0));
    }
    if !(t > 0.01) || !t.is_finite() {
        return Err(fail("thickness", 0));
    }
    let segs: Vec<Piece> = pts.windows(2).map(|w| piece([w[0][0], w[0][1]], [w[1][0], w[1][1]], w[0][2])).collect();
    let lo = if side == "left" {
        t
    } else if side == "right" {
        0.0
    } else {
        t / 2.0
    };
    let ro = lo - t;
    let l = boundary(&segs, lo).map_err(|(w, a)| fail(w, a))?;
    let r = boundary(&segs, ro).map_err(|(w, a)| fail(w, a))?;
    let mut left = l;
    let mut back = reversed(&r);
    let cap = if ends == "round" { 1.0 } else { 0.0 };
    if let Some(x) = left.last_mut() {
        x.b = -cap;
    }
    if let Some(x) = back.last_mut() {
        x.b = -cap;
    }
    let ring: Vec<Bp> = left.into_iter().chain(back).collect();
    let out: Vec<RingPt> = ring.iter().map(|b| (b.p[0], b.p[1], if b.b != 0.0 { Some(b.b) } else { None })).collect();
    if crosses(&ring) {
        return Err(fail("cross", 0));
    }
    Ok(out)
}
/// `thin_ring` as the JavaScript object: `{ ok, ring }` or `{ ok: false, why, at }`.
pub fn thin_ring_json(line: &J, t: f64, side: &str, ends: &str) -> J {
    match thin_ring(line, t, side, ends) {
        Ok(r) => serde_json::json!({ "ok": true, "ring": r.iter().map(|(u, v, b)| match b {
            Some(b) => serde_json::json!([crate::jsv::jnum(*u), crate::jsv::jnum(*v), crate::jsv::jnum(*b)]),
            None => serde_json::json!([crate::jsv::jnum(*u), crate::jsv::jnum(*v)]),
        }).collect::<Vec<_>>() }),
        Err(e) => serde_json::json!({ "ok": false, "why": e.why, "at": e.at }),
    }
}
