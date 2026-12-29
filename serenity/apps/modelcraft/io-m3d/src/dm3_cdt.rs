//! `io/3dm/cdt.js` (cc-3dm): points added inside a triangulated polygon (with holes), keeping it Delaunay: each point splits
//! the triangle it falls in, then edges are flipped while the opposite corner lies inside a circumcircle (Lawson's
//! algorithm). The polygon's own sides are never flipped, because no triangle lies on their far side.

use std::collections::HashMap;

use cc_m3d::js::min as jmin;

fn orient(x: &[f64], y: &[f64], a: usize, b: usize, c: usize) -> f64 {
    (g(x, b) - g(x, a)) * (g(y, c) - g(y, a)) - (g(y, b) - g(y, a)) * (g(x, c) - g(x, a))
}
fn g(a: &[f64], i: usize) -> f64 {
    a.get(i).copied().unwrap_or(f64::NAN)
}

fn in_circle(x: &[f64], y: &[f64], a: usize, b: usize, c: usize, d: usize) -> f64 {
    let ax = g(x, a) - g(x, d);
    let ay = g(y, a) - g(y, d);
    let bx = g(x, b) - g(x, d);
    let by = g(y, b) - g(y, d);
    let cx = g(x, c) - g(x, d);
    let cy = g(y, c) - g(y, d);
    (ax * ax + ay * ay) * (bx * cy - cx * by) - (bx * bx + by * by) * (ax * cy - cx * ay) + (cx * cx + cy * cy) * (ax * by - bx * ay)
}

type Tri = [usize; 3];

/// `Mesh2`: triangles with a half-edge map (a → b gives the triangle that has the directed edge).
struct Mesh2<'a> {
    x: &'a mut Vec<f64>,
    y: &'a mut Vec<f64>,
    t: Vec<Option<Tri>>,
    he: HashMap<(usize, usize), usize>,
    last: usize,
}

/// The corner of the triangle `n` that is not on the edge (b, a): `N[0] === b ? N[2] : N[1] === b ? N[0] : N[1]`.
fn far(n: &Tri, b: usize) -> usize {
    if n[0] == b {
        n[2]
    } else if n[1] == b {
        n[0]
    } else {
        n[1]
    }
}

impl<'a> Mesh2<'a> {
    fn new(x: &'a mut Vec<f64>, y: &'a mut Vec<f64>, tris: &[usize]) -> Self {
        let mut m = Mesh2 { x, y, t: Vec::new(), he: HashMap::new(), last: 0 };
        for k in (0..tris.len().saturating_sub(2)).step_by(3) {
            let (a, mut b, mut c) = (tris[k], tris[k + 1], tris[k + 2]);
            let o = orient(m.x, m.y, a, b, c);
            if o == 0.0 {
                continue;
            }
            if o < 0.0 {
                std::mem::swap(&mut b, &mut c);
            }
            let at = m.t.len();
            m.put(at, a, b, c);
        }
        m
    }
    fn put(&mut self, t: usize, a: usize, b: usize, c: usize) {
        if t < self.t.len() && self.t[t].is_some() {
            self.drop_tri(t);
        }
        if t >= self.t.len() {
            self.t.resize(t + 1, None);
        }
        self.t[t] = Some([a, b, c]);
        self.he.insert((a, b), t);
        self.he.insert((b, c), t);
        self.he.insert((c, a), t);
    }
    fn drop_tri(&mut self, t: usize) {
        let Some([a, b, c]) = self.t.get(t).copied().flatten() else { return };
        for (p, q) in [(a, b), (b, c), (c, a)] {
            if self.he.get(&(p, q)) == Some(&t) {
                self.he.remove(&(p, q));
            }
        }
        self.t[t] = None;
    }
    /// The triangle holding (x, y): a walk from the last one, then every triangle when the walk gets lost.
    fn locate(&self, x: f64, y: f64) -> Option<usize> {
        // -2: inside; -1: lost; else the triangle across the side the point lies most outside of
        let inside = |t: usize| -> i64 {
            let Some([a, b, c]) = self.t.get(t).copied().flatten() else { return -1 };
            let o = |p: usize, q: usize| {
                (g(self.x, q) - g(self.x, p)) * (y - g(self.y, p)) - (g(self.y, q) - g(self.y, p)) * (x - g(self.x, p))
            };
            let (e0, e1, e2) = (o(a, b), o(b, c), o(c, a));
            if e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0 {
                return -2;
            }
            let m = jmin(jmin(e0, e1), e2);
            let (p, q) = if m == e0 {
                (a, b)
            } else if m == e1 {
                (b, c)
            } else {
                (c, a)
            };
            match self.he.get(&(q, p)) {
                Some(n) => *n as i64,
                None => -1,
            }
        };
        let mut t: i64 = if self.t.get(self.last).is_some_and(Option::is_some) {
            self.last as i64
        } else {
            self.t.iter().position(Option::is_some).map_or(-1, |i| i as i64)
        };
        let mut step = 0;
        while step < 4096 && t >= 0 {
            let r = inside(t as usize);
            if r == -2 {
                return Some(t as usize);
            }
            t = r;
            step += 1;
        }
        (0..self.t.len()).find(|k| inside(*k) == -2)
    }
    fn insert(&mut self, x: f64, y: f64) -> bool {
        let Some(t) = self.locate(x, y) else { return false };
        let Some([a, b, c]) = self.t[t] else { return false };
        // too close to a side or corner: leave it out (the refinement after this fills in where needed)
        let area = orient(self.x, self.y, a, b, c);
        let p = self.x.len();
        self.x.push(x);
        self.y.push(y);
        let w0 = orient(self.x, self.y, a, b, p);
        let w1 = orient(self.x, self.y, b, c, p);
        let w2 = orient(self.x, self.y, c, a, p);
        let eps = area * 1e-6;
        let mn = jmin(jmin(w0, w1), w2);
        if mn <= eps {
            // on a side (the other two well inside): split it and the triangle beyond; on a corner or a polygon side: leave it out
            let on = [w0, w1, w2].iter().filter(|w| **w <= eps).count();
            let (q, r, o) = if w0 <= eps {
                (a, b, c)
            } else if w1 <= eps {
                (b, c, a)
            } else {
                (c, a, b)
            };
            let n = self.he.get(&(r, q)).copied();
            let n = match n {
                Some(n) if on == 1 && !(mn < -eps) => n,
                _ => {
                    self.x.pop();
                    self.y.pop();
                    return false;
                }
            };
            let Some(nt) = self.t[n] else {
                self.x.pop();
                self.y.pop();
                return false;
            };
            let d = far(&nt, r);
            if orient(self.x, self.y, r, p, d) <= 0.0 || orient(self.x, self.y, p, q, d) <= 0.0 {
                self.x.pop();
                self.y.pop();
                return false;
            }
            self.drop_tri(n);
            self.put(t, q, p, o);
            self.put(n, p, r, o);
            let t3 = self.t.len();
            self.put(t3, r, p, d);
            let t4 = self.t.len();
            self.put(t4, p, q, d);
            self.last = t;
            self.legalize(r, o, p, 0);
            self.legalize(o, q, p, 0);
            self.legalize(q, d, p, 0);
            self.legalize(d, r, p, 0);
            return true;
        }
        self.put(t, a, b, p);
        let t1 = self.t.len();
        self.put(t1, b, c, p);
        let t2 = self.t.len();
        self.put(t2, c, a, p);
        self.last = t;
        self.legalize(a, b, p, 0);
        self.legalize(b, c, p, 0);
        self.legalize(c, a, p, 0);
        true
    }
    /// Edge a→b of triangle (a, b, p): flip it while the far corner lies in the circle.
    fn legalize(&mut self, a: usize, b: usize, p: usize, depth: u32) {
        if depth > 64 {
            return;
        }
        let (Some(t), Some(n)) = (self.he.get(&(a, b)).copied(), self.he.get(&(b, a)).copied()) else { return };
        let Some(nt) = self.t.get(n).copied().flatten() else { return };
        let d = far(&nt, b);
        if in_circle(self.x, self.y, a, b, p, d) <= 0.0 {
            return;
        }
        // the new edge p–d must leave both triangles turning the same way
        if orient(self.x, self.y, a, d, p) <= 0.0 || orient(self.x, self.y, d, b, p) <= 0.0 {
            return;
        }
        self.drop_tri(n);
        self.put(t, a, d, p);
        self.put(n, d, b, p);
        self.legalize(a, d, p, depth + 1);
        self.legalize(d, b, p, depth + 1);
    }
    fn out(&self) -> Vec<usize> {
        let mut r = Vec::new();
        for t in self.t.iter().flatten() {
            r.extend_from_slice(t);
        }
        r
    }
}

/// `insertPoints(X, Y, tris, points)`: X, Y are growable (the new points are pushed onto them); returns the new triangle
/// list (counter-clockwise).
pub fn insert_points(x: &mut Vec<f64>, y: &mut Vec<f64>, tris: &[usize], points: &[[f64; 2]]) -> Vec<usize> {
    let mut m = Mesh2::new(x, y, tris);
    for p in points {
        m.insert(p[0], p[1]);
    }
    m.out()
}

/// `flipAll(X, Y, tris)`: the same flips with no new points (makes earcut's fans Delaunay).
pub fn flip_all(x: &mut Vec<f64>, y: &mut Vec<f64>, tris: &[usize]) -> Vec<usize> {
    let mut m = Mesh2::new(x, y, tris);
    for _pass in 0..8 {
        let mut flips = 0;
        for t in 0..m.t.len() {
            let Some(tt) = m.t[t] else { continue };
            for k in 0..3 {
                let (a, b, p) = (tt[k], tt[(k + 1) % 3], tt[(k + 2) % 3]);
                let Some(n) = m.he.get(&(b, a)).copied() else { continue };
                let Some(nt) = m.t.get(n).copied().flatten() else { continue };
                let d = far(&nt, b);
                if in_circle(m.x, m.y, a, b, p, d) > 0.0 && orient(m.x, m.y, a, d, p) > 0.0 && orient(m.x, m.y, d, b, p) > 0.0 {
                    m.drop_tri(n);
                    m.put(t, a, d, p);
                    m.put(n, d, b, p);
                    flips += 1;
                    break;
                }
            }
        }
        if flips == 0 {
            break;
        }
    }
    m.out()
}
