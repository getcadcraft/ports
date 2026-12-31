//! clash.js, the parts `clash::clashes` lacks: the `skip` and `touch` options of `clashes(A, B, {…})`, `triTouch`
//! (do two triangles lie flat against each other), `touching` (the first such pair of two elements) and `nearness`.
//! `clash::clashes` stays as it is (tolerance only); [`clashes_opts`] is the whole JavaScript function.

use std::collections::HashSet;

use cc_io_ifc::model::id_key;

use crate::clash::{Element, crossing, overlap, tri_box};
use crate::js::{hypot3, max, min, sign_ord};

/// How near (metres) two faces must be to count as touching: the gap, the box test and the least width of the shared area.
pub const TOUCH: f64 = 0.001;

/// A clash or a touch: `{ a, b, point, depth, touch? }`.
#[derive(Clone, Debug, PartialEq)]
pub struct ClashT {
    pub a: f64,
    pub b: f64,
    pub point: [f64; 3],
    pub depth: f64,
    pub touch: bool,
}

/// `skip`: pairs left out. A function, or (for a worker, which cannot be sent one) a list of `[key, key]` pairs.
pub enum SkipPairs<'a> {
    Fn(&'a dyn Fn(f64, f64) -> bool),
    List(&'a [[f64; 2]]),
}

/// The options of `clashes(A, B, { tolerance, onProgress, shouldStop, skip, touch })`.
pub struct ClashOpts<'a> {
    pub tolerance: f64,
    pub on_progress: Option<&'a mut dyn FnMut(usize, usize)>,
    pub should_stop: Option<&'a dyn Fn() -> bool>,
    pub skip: Option<SkipPairs<'a>>,
    pub touch: bool,
}

impl Default for ClashOpts<'_> {
    fn default() -> Self {
        ClashOpts { tolerance: 0.01, on_progress: None, should_stop: None, skip: None, touch: false }
    }
}

/// `nearness(a, b)`: the least overlap of two boxes over the three axes (negative: a gap).
pub fn nearness(a: &[f64; 6], b: &[f64; 6]) -> f64 {
    min(min(min(a[3], b[3]) - max(a[0], b[0]), min(a[4], b[4]) - max(a[1], b[1])), min(a[5], b[5]) - max(a[2], b[2]))
}

fn pair_id(a: f64, b: f64) -> (u64, u64) {
    if a < b { (id_key(a), id_key(b)) } else { (id_key(b), id_key(a)) }
}

/// `clashes(A, B, { tolerance, onProgress, shouldStop, skip, touch })`, deepest first.
pub fn clashes_opts(a: &[Element], b: &[Element], mut o: ClashOpts<'_>) -> Vec<ClashT> {
    let skip_set: Option<HashSet<(u64, u64)>> = match &o.skip {
        Some(SkipPairs::List(l)) => Some(l.iter().map(|p| pair_id(p[0], p[1])).collect()),
        _ => None,
    };
    let skipped = |x: f64, y: f64| -> bool {
        match (&o.skip, &skip_set) {
            (Some(SkipPairs::Fn(f)), _) => f(x, y),
            (Some(SkipPairs::List(_)), Some(s)) => s.contains(&pair_id(x, y)),
            _ => false,
        }
    };
    let pad = if o.touch { TOUCH } else { 0.0 };
    let mut all: Vec<(&Element, u8)> = a.iter().map(|e| (e, 0u8)).chain(b.iter().map(|e| (e, 1u8))).collect();
    all.sort_by(|p, q| sign_ord(p.0.bx[0] - q.0.bx[0]));
    let mut pairs: Vec<(&Element, &Element, f64, bool)> = Vec::new();
    let mut active: Vec<(&Element, u8)> = Vec::new();
    let mut seen: HashSet<(u64, u64)> = HashSet::new();
    for it in &all {
        active.retain(|x| !(x.0.bx[3] + pad < it.0.bx[0]));
        for x in &active {
            if x.1 == it.1 || x.0.key == it.0.key {
                continue;
            }
            if skipped(x.0.key, it.0.key) {
                continue;
            }
            let id = pair_id(x.0.key, it.0.key);
            if seen.contains(&id) {
                continue;
            }
            let d = overlap(&x.0.bx, &it.0.bx);
            let meets = o.touch && nearness(&x.0.bx, &it.0.bx) >= -TOUCH;
            if d > o.tolerance || meets {
                seen.insert(id);
                pairs.push(if x.1 == 0 { (x.0, it.0, d, meets) } else { (it.0, x.0, d, meets) });
            }
        }
        active.push(*it);
    }
    let mut out: Vec<ClashT> = Vec::new();
    let total = pairs.len();
    for (i, (ea, eb, d, meets)) in pairs.into_iter().enumerate() {
        if o.should_stop.is_some_and(|f| f()) {
            continue;
        }
        if let Some(p) = crossing(ea, eb) {
            if d > o.tolerance {
                out.push(ClashT { a: ea.key, b: eb.key, point: p, depth: d, touch: false });
            }
        } else if meets && let Some(q) = touching(ea, eb, nearness(&ea.bx, &eb.bx) > TOUCH, o.should_stop) {
            out.push(ClashT { a: ea.key, b: eb.key, point: q, depth: 0.0, touch: true });
        }
        if i % 25 == 0
            && let Some(f) = o.on_progress.as_mut()
        {
            f(i.saturating_add(1), total);
        }
    }
    if let Some(f) = o.on_progress.as_mut() {
        f(total, total);
    }
    out.sort_by(|x, y| sign_ord(y.depth - x.depth));
    out
}

fn padded_box(t: &[f32], i: usize) -> [f64; 6] {
    let b = tri_box(t, i);
    [b[0] - TOUCH, b[1] - TOUCH, b[2] - TOUCH, b[3] + TOUCH, b[4] + TOUCH, b[5] + TOUCH]
}

/// The first pair of triangles of the two elements that touch → the middle of the shared area, else None.
pub fn touching(a: &Element, b: &Element, opposed_only: bool, should_stop: Option<&dyn Fn() -> bool>) -> Option<[f64; 3]> {
    let ab = &a.bx;
    let mut near: Vec<(usize, [f64; 6])> = Vec::new();
    for j in 0..b.tris.len() / 9 {
        let q = padded_box(&b.tris, j);
        if q[0] <= ab[3] && q[3] >= ab[0] && q[1] <= ab[4] && q[4] >= ab[1] && q[2] <= ab[5] && q[5] >= ab[2] {
            near.push((j, q));
        }
    }
    if near.is_empty() {
        return None;
    }
    for i in 0..a.tris.len() / 9 {
        if i % 64 == 63 && should_stop.is_some_and(|f| f()) {
            return None;
        }
        let p = padded_box(&a.tris, i);
        for (j, q) in &near {
            if p[0] > q[3] || p[3] < q[0] || p[1] > q[4] || p[4] < q[1] || p[2] > q[5] || p[5] < q[2] {
                continue;
            }
            if let Some(hit) = tri_touch(&a.tris, i.saturating_mul(9), &b.tris, j.saturating_mul(9), opposed_only) {
                return Some(hit);
            }
        }
    }
    None
}

type V = [f64; 3];
const EDGES: [(usize, usize); 3] = [(0, 1), (1, 2), (2, 0)];

fn corner(t: &[f32], o: usize) -> V {
    let g = |k: usize| t.get(o.saturating_add(k)).map_or(f64::NAN, |&x| f64::from(x));
    [g(0), g(1), g(2)]
}
fn minus(p: &V, q: &V) -> V {
    [p[0] - q[0], p[1] - q[1], p[2] - q[2]]
}
fn cross3(a: &V, b: &V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot3(a: &V, b: &V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(v: &V) -> Option<V> {
    let l = hypot3(v[0], v[1], v[2]);
    if l > 1e-12 { Some([v[0] / l, v[1] / l, v[2] / l]) } else { None }
}
fn hypot2(x: f64, y: f64) -> f64 {
    cc_io_ifc::jsmath::hypot2(x, y)
}
fn max_of(v: &[f64; 3]) -> f64 {
    max(max(v[0], v[1]), v[2])
}
fn min_of(v: &[f64; 3]) -> f64 {
    min(min(v[0], v[1]), v[2])
}

/// `triTouch(T, o, U, u, opposedOnly)`: do two triangles lie flat against each other? Both in one plane within
/// [`TOUCH`], normals opposed or equal (opposed only when asked), and their outlines overlapping in that plane by more
/// than `TOUCH` across every edge direction (so a shared edge or corner is nothing). → the middle of the shared area.
pub fn tri_touch(t: &[f32], o: usize, u_: &[f32], u: usize, opposed_only: bool) -> Option<[f64; 3]> {
    let p: [V; 3] = [corner(t, o), corner(t, o.saturating_add(3)), corner(t, o.saturating_add(6))];
    let q: [V; 3] = [corner(u_, u), corner(u_, u.saturating_add(3)), corner(u_, u.saturating_add(6))];
    let n1 = unit(&cross3(&minus(&p[1], &p[0]), &minus(&p[2], &p[0])))?;
    let n2 = unit(&cross3(&minus(&q[1], &q[0]), &minus(&q[2], &q[0])))?;
    let facing = dot3(&n1, &n2);
    let not_flat = if opposed_only { facing > -0.999 } else { facing.abs() < 0.999 };
    if not_flat {
        return None;
    }
    if q.iter().any(|x| dot3(&n1, &minus(x, &p[0])).abs() > TOUCH) || p.iter().any(|x| dot3(&n2, &minus(x, &q[0])).abs() > TOUCH) {
        return None;
    }
    let e1 = unit(&minus(&p[1], &p[0]))?;
    let e2 = cross3(&n1, &e1);
    let flat = |x: &V| -> [f64; 2] {
        let d = minus(x, &p[0]);
        [dot3(&d, &e1), dot3(&d, &e2)]
    };
    let fa: [[f64; 2]; 3] = [flat(&p[0]), flat(&p[1]), flat(&p[2])];
    let fb: [[f64; 2]; 3] = [flat(&q[0]), flat(&q[1]), flat(&q[2])];
    for s in [&fa, &fb] {
        for (k0, k1) in EDGES {
            let (s0, s1) = (s[k0], s[k1]);
            let (x, y) = (s1[0] - s0[0], s1[1] - s0[1]);
            let l = hypot2(x, y);
            if l < 1e-12 {
                return None;
            }
            let along = |v: &[[f64; 2]; 3]| -> [f64; 3] { v.map(|w| (w[1] * x - w[0] * y) / l) };
            let (a, b) = (along(&fa), along(&fb));
            if min(max_of(&a), max_of(&b)) - max(min_of(&a), min_of(&b)) <= TOUCH {
                return None;
            }
        }
    }
    let area = (fb[1][0] - fb[0][0]) * (fb[2][1] - fb[0][1]) - (fb[1][1] - fb[0][1]) * (fb[2][0] - fb[0][0]);
    let turn = if area > 0.0 {
        1.0
    } else if area < 0.0 {
        -1.0
    } else {
        1.0
    };
    let mut poly: Vec<[f64; 2]> = fa.to_vec();
    for (k0, k1) in EDGES {
        if poly.is_empty() {
            break;
        }
        let (s, e) = (fb[k0], fb[k1]);
        let side = |pt: &[f64; 2]| turn * ((e[0] - s[0]) * (pt[1] - s[1]) - (e[1] - s[1]) * (pt[0] - s[0]));
        let mut next: Vec<[f64; 2]> = Vec::new();
        let n = poly.len();
        for (i, pt) in poly.iter().enumerate() {
            let qq = poly.get((i + 1) % n).copied().unwrap_or(*pt);
            let (dp, dq) = (side(pt), side(&qq));
            if dp >= 0.0 {
                next.push(*pt);
            }
            if (dp >= 0.0) != (dq >= 0.0) {
                let f = dp / (dp - dq);
                next.push([pt[0] + f * (qq[0] - pt[0]), pt[1] + f * (qq[1] - pt[1])]);
            }
        }
        poly = next;
    }
    if poly.is_empty() {
        return None;
    }
    let cnt = f64::from(u32::try_from(poly.len()).unwrap_or(u32::MAX));
    let mx = poly.iter().fold(0.0, |s, v| s + v[0]) / cnt;
    let my = poly.iter().fold(0.0, |s, v| s + v[1]) / cnt;
    Some([0, 1, 2].map(|k| p[0][k] + mx * e1[k] + my * e2[k]))
}
