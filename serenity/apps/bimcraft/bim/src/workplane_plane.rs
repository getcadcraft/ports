//! workplane/plane.js 0.17: the rest of the work-plane mathematics that `draw/model_workplane.rs` does not carry: `line_plane` (the
//! upright plane through a plan line), `across_plane` (the plane through a line drawn in a view, square to it), `is_level`,
//! `face_outline` (the outer boundary of the triangles lying in a plane) and `inset_convex` (a convex polygon moved in on every side),
//! with `clip_convex` and `poly_area` they stand on. Lengths are whatever the caller uses (the apps: millimetres). No DOM, no IFC.

use std::collections::HashMap;

use crate::draw::model_workplane::{Frame, from_plane, to_plane};
use crate::js::{self, round};

type V3 = [f64; 3];
type V2 = [f64; 2];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn unit(a: V3) -> Option<V3> {
    let l = js::hypot3(a[0], a[1], a[2]);
    if l > 1e-12 { Some([a[0] / l, a[1] / l, a[2] / l]) } else { None }
}
/// `Math.sign` (NaN stays NaN, 0 stays 0).
fn sign(c: f64) -> f64 {
    if c.is_nan() || c == 0.0 {
        c
    } else if c > 0.0 {
        1.0
    } else {
        -1.0
    }
}
fn snap0(v: V3) -> V3 {
    let f = |c: f64| {
        if c.abs() < 1e-12 {
            0.0
        } else if (c.abs() - 1.0).abs() < 1e-12 {
            sign(c)
        } else {
            c
        }
    };
    [f(v[0]), f(v[1]), f(v[2])]
}

/// `linePlane(a, b, z)`: the upright plane through the plan line a → b: x runs along the line, y is up. None for a point.
pub fn line_plane(a: V2, b: V2, z: f64) -> Option<Frame> {
    let x = unit([b[0] - a[0], b[1] - a[1], 0.0])?;
    let y = [0.0, 0.0, 1.0];
    Some(Frame { o: [a[0], a[1], z], x: snap0(x), y, n: snap0(cross(x, y)) })
}

/// `acrossPlane(F, p, q)`: the plane through the line p → q (plane coordinates of F) standing square to F: what a line drawn in a view
/// becomes (a reference plane drawn in plan is upright).
pub fn across_plane(f: &Frame, p: V2, q: V2) -> Option<Frame> {
    let a = from_plane(f, p[0], p[1], 0.0);
    let b = from_plane(f, q[0], q[1], 0.0);
    let x = unit(sub(b, a))?;
    // y is the way the view looks back at you: a line drawn in plan (n up) stands up; x cross y = the new normal
    let y = f.n;
    Some(Frame { o: a, x: snap0(x), y: snap0(y), n: snap0(cross(x, y)) })
}

/// `isLevel(F)`: n is vertical (within 1e-6).
pub fn is_level(f: &Frame) -> bool {
    (f.n[2].abs() - 1.0).abs() < 1e-6
}

/// `polyArea(p)`: signed.
pub fn poly_area(p: &[V2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}

/// `clipConvex(subject, clip)`: the part of a polygon inside a convex one (Sutherland-Hodgman).
pub fn clip_convex(subject: &[V2], clip: &[V2]) -> Vec<V2> {
    let mut out: Vec<V2> = subject.to_vec();
    let ccw: Vec<V2> = if poly_area(clip) >= 0.0 { clip.to_vec() } else { clip.iter().rev().copied().collect() };
    for i in 0..ccw.len() {
        if out.is_empty() {
            break;
        }
        let (a, b) = (ccw[i], ccw[(i + 1) % ccw.len()]);
        let inp = std::mem::take(&mut out);
        let side = |p: V2| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        for k in 0..inp.len() {
            let (p, q) = (inp[k], inp[(k + 1) % inp.len()]);
            let (sp, sq) = (side(p), side(q));
            if sp >= -1e-9 {
                out.push(p);
            }
            if (sp > 1e-9 && sq < -1e-9) || (sp < -1e-9 && sq > 1e-9) {
                let t = sp / (sp - sq);
                out.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]);
            }
        }
    }
    // points that fell together
    let mut res: Vec<V2> = Vec::new();
    for p in out {
        match res.last() {
            Some(l) if (p[0] - l[0]).hypot(p[1] - l[1]) <= 1e-7 => {}
            _ => res.push(p),
        }
    }
    if res.len() > 1 {
        let (f, l) = (res[0], res[res.len() - 1]);
        if (f[0] - l[0]).hypot(f[1] - l[1]) <= 1e-7 {
            res.pop();
        }
    }
    if res.len() >= 3 { res } else { Vec::new() }
}

/// `insetConvex(poly, d)`: a convex polygon moved in by d on every side (None when nothing is left).
pub fn inset_convex(poly: &[V2], d: f64) -> Option<Vec<V2>> {
    let p: Vec<V2> = if poly_area(poly) >= 0.0 { poly.to_vec() } else { poly.iter().rev().copied().collect() };
    let mut out = p.clone();
    for i in 0..p.len() {
        if out.is_empty() {
            break;
        }
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l < 1e-9 {
            continue;
        }
        // inward: left of a → b on a counter-clockwise polygon
        let (nx, ny) = (-(b[1] - a[1]) / l, (b[0] - a[0]) / l);
        let a2 = [a[0] + nx * d, a[1] + ny * d];
        let b2 = [b[0] + nx * d, b[1] + ny * d];
        let far = 1e9;
        let c2 = [b2[0] + nx * far, b2[1] + ny * far];
        let d2 = [a2[0] + nx * far, a2[1] + ny * far];
        out = clip_convex(&out, &[a2, b2, c2, d2]);
    }
    if out.len() >= 3 && poly_area(&out).abs() > 1e-6 { Some(out) } else { None }
}

/// A `Map` that keeps the order things were added in, with deletion.
struct Ordered<V> {
    slots: Vec<Option<(String, V)>>,
    at: HashMap<String, usize>,
}
impl<V> Ordered<V> {
    fn new() -> Self {
        Ordered { slots: Vec::new(), at: HashMap::new() }
    }
    fn has(&self, k: &str) -> bool {
        self.at.contains_key(k)
    }
    fn set(&mut self, k: String, v: V) {
        match self.at.get(&k) {
            Some(&i) => self.slots[i] = Some((k, v)),
            None => {
                self.at.insert(k.clone(), self.slots.len());
                self.slots.push(Some((k, v)));
            }
        }
    }
    fn delete(&mut self, k: &str) {
        if let Some(i) = self.at.remove(k) {
            self.slots[i] = None;
        }
    }
    fn get_mut(&mut self, k: &str) -> Option<&mut V> {
        let i = *self.at.get(k)?;
        self.slots[i].as_mut().map(|x| &mut x.1)
    }
    fn get(&self, k: &str) -> Option<&V> {
        let i = *self.at.get(k)?;
        self.slots[i].as_ref().map(|x| &x.1)
    }
    fn first_key(&self) -> Option<String> {
        self.slots.iter().flatten().next().map(|x| x.0.clone())
    }
    fn values(&self) -> impl Iterator<Item = &V> {
        self.slots.iter().flatten().map(|x| &x.1)
    }
    fn is_empty(&self) -> bool {
        self.at.is_empty()
    }
}

/// `simplify(loop, tol)`: points on a straight run between their neighbours are dropped.
fn simplify(lp: &[V2], tol: f64) -> Vec<V2> {
    let mut p = lp.to_vec();
    let mut changed = true;
    while changed && p.len() > 3 {
        changed = false;
        for i in 0..p.len() {
            let a = p[(i + p.len() - 1) % p.len()];
            let b = p[i];
            let c = p[(i + 1) % p.len()];
            let l = (c[0] - a[0]).hypot(c[1] - a[1]);
            let d = if l < 1e-9 {
                (b[0] - a[0]).hypot(b[1] - a[1])
            } else {
                ((c[0] - a[0]) * (a[1] - b[1]) - (a[0] - b[0]) * (c[1] - a[1])).abs() / l
            };
            if d <= tol * 0.5 {
                p.remove(i);
                changed = true;
                break;
            }
        }
    }
    p
}

/// The outer boundary of the triangles lying in a plane.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceOutline {
    /// counter-clockwise
    pub outline: Vec<V2>,
    pub area: f64,
    pub holes: usize,
}

/// `faceOutline(F, tris, tol)`: the outer boundary of the triangles that lie in the plane (within tol of it): edges used once, chained.
/// `tris` is a flat array, nine numbers a triangle. None when they bound nothing.
pub fn face_outline(f: &Frame, tris: &[f64], tol: f64) -> Option<FaceOutline> {
    let key = |p: V2| format!("{}:{}", js::num_str(round(p[0] / tol)), js::num_str(round(p[1] / tol)));
    let mut edges: Ordered<(String, String)> = Ordered::new();
    let mut pt: HashMap<String, V2> = HashMap::new();
    let mut i = 0;
    while i + 8 < tris.len() {
        let g = |k: usize| to_plane(f, [tris[i + k], tris[i + k + 1], tris[i + k + 2]]);
        let ps = [g(0), g(3), g(6)];
        i += 9;
        if ps.iter().any(|p| p[2].abs() > tol.max(1.0)) {
            continue;
        }
        let mut t: Vec<V2> = ps.iter().map(|p| [p[0], p[1]]).collect();
        let a2 = poly_area(&t);
        if a2.abs() < tol * tol * 1e-3 {
            continue;
        }
        if a2 < 0.0 {
            t.reverse();
        }
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let (ka, kb) = (key(a), key(b));
            if ka == kb {
                continue;
            }
            pt.insert(ka.clone(), a);
            pt.insert(kb.clone(), b);
            let rev = format!("{kb}>{ka}");
            if edges.has(&rev) {
                edges.delete(&rev);
            } else {
                edges.set(format!("{ka}>{kb}"), (ka, kb));
            }
        }
    }
    if edges.is_empty() {
        return None;
    }
    let mut next: Ordered<Vec<String>> = Ordered::new();
    for (a, b) in edges.values() {
        if !next.has(a) {
            next.set(a.clone(), Vec::new());
        }
        if let Some(v) = next.get_mut(a) {
            v.push(b.clone());
        }
    }
    let mut loops: Vec<Vec<V2>> = Vec::new();
    while !next.is_empty() {
        let Some(start) = next.first_key() else { break };
        let mut lp: Vec<V2> = Vec::new();
        let mut at = start.clone();
        let mut guard = 0;
        while guard < 100_000 {
            guard += 1;
            if let Some(p) = pt.get(&at) {
                lp.push(*p);
            }
            let empty = next.get(&at).is_none_or(Vec::is_empty);
            if empty {
                break;
            }
            let to = next.get_mut(&at).map(|o| o.remove(0));
            let now_empty = next.get(&at).is_none_or(Vec::is_empty);
            if now_empty {
                next.delete(&at);
            }
            let Some(to) = to else { break };
            at = to;
            if at == start {
                break;
            }
        }
        if lp.len() >= 3 {
            loops.push(simplify(&lp, tol));
        }
    }
    let mut good: Vec<(Vec<V2>, f64)> = loops
        .into_iter()
        .filter(|l| l.len() >= 3)
        .map(|l| {
            let a = poly_area(&l);
            (l, a)
        })
        .collect();
    good.sort_by(|p, q| js::num_cmp(q.1.abs(), p.1.abs()));
    let first = good.first()?;
    let outline = if first.1 < 0.0 { first.0.iter().rev().copied().collect() } else { first.0.clone() };
    Some(FaceOutline { outline, area: first.1.abs(), holes: good.len() - 1 })
}

/// `isConvex(p)`: no turn of the polygon goes the other way (a straight run is no turn).
pub fn is_convex(p: &[V2]) -> bool {
    let mut sg = 0.0f64;
    let n = p.len();
    for i in 0..n {
        let (a, b, c) = (p[i], p[(i + 1) % n], p[(i + 2) % n]);
        let z = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
        if z.abs() < 1e-9 {
            continue;
        }
        if sg != 0.0 && sign(z) != sg {
            return false;
        }
        sg = sign(z);
    }
    true
}

/// `inside(poly, x, y)`: the even-odd test.
fn inside(poly: &[V2], x: f64, y: f64) -> bool {
    let mut c = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > y) != (b[1] > y) && x < a[0] + ((y - a[1]) / (b[1] - a[1])) * (b[0] - a[0]) {
            c = !c;
        }
        j = i;
    }
    c
}

/// `inPolygon(poly, p)`: a point inside a polygon (even-odd; any polygon).
pub fn in_polygon(poly: &[V2], p: V2) -> bool {
    inside(poly, p[0], p[1])
}

/// `clipSegment(poly, a, b)`: the pieces of a → b inside a polygon (even-odd; any polygon) → `[[a', b'] …]`.
pub fn clip_segment(poly: &[V2], a: V2, b: V2) -> Vec<[V2; 2]> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let mut ts: Vec<f64> = vec![0.0, 1.0];
    let n = poly.len();
    for i in 0..n {
        let (p, q) = (poly[i], poly[(i + 1) % n]);
        let (ex, ey) = (q[0] - p[0], q[1] - p[1]);
        let den = dx * ey - dy * ex;
        if den.abs() < 1e-12 {
            continue;
        }
        let t = ((p[0] - a[0]) * ey - (p[1] - a[1]) * ex) / den;
        let s = ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx) / den;
        if t > 1e-9 && t < 1.0 - 1e-9 && s >= -1e-9 && s <= 1.0 + 1e-9 {
            ts.push(t);
        }
    }
    // an insertion sort: the order of equal values is kept and a NaN never breaks it
    for i in 1..ts.len() {
        let mut k = i;
        while k > 0 && ts[k - 1] - ts[k] > 0.0 {
            ts.swap(k - 1, k);
            k -= 1;
        }
    }
    let mut out: Vec<[V2; 2]> = Vec::new();
    for w in 0..ts.len().saturating_sub(1) {
        let (t0, t1) = (ts[w], ts[w + 1]);
        if t1 - t0 < 1e-9 {
            continue;
        }
        let m = (t0 + t1) / 2.0;
        if !inside(poly, a[0] + dx * m, a[1] + dy * m) {
            continue;
        }
        let s = [a[0] + dx * t0, a[1] + dy * t0];
        let e = [a[0] + dx * t1, a[1] + dy * t1];
        match out.last_mut() {
            Some(last) if (last[1][0] - s[0]).hypot(last[1][1] - s[1]) < 1e-7 => last[1] = e,
            _ => out.push([s, e]),
        }
    }
    out
}
