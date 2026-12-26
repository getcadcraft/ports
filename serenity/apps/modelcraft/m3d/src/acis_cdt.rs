//! acis/cdt.js — constrained Delaunay triangulation of a region in the plane (cc-acis' faces in their own (u, v)).
//! Ported from `modelcraft-v0.16.0/app/acis/cdt.js` (shipped unchanged by CadCraft, ModelCraft and PartCraft).
//!
//! Points are inserted one by one (Lawson: split the triangle the point falls in, flip edges until Delaunay), each
//! boundary segment is then forced in by flipping the edges that cross it (Sloan, 1993), and the triangles inside the
//! rings are kept by parity: crossing a boundary segment goes from outside to inside and back.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::js;

const K: u64 = 4_294_967_296;

fn ek(a: i64, b: i64) -> u64 {
    let (x, y) = if a < b { (a, b) } else { (b, a) };
    (x as u64) * K + (y as u64)
}
fn dk(a: i64, b: i64) -> u64 {
    (a as u64).wrapping_mul(K).wrapping_add(b as u64)
}

struct Cdt {
    x: Vec<f64>,
    y: Vec<f64>,
    /// triangle corners, three per triangle (anticlockwise)
    v: Vec<i64>,
    /// the triangle across edge k (corner k → corner k+1), or -1
    nb: Vec<i64>,
    alias: Vec<i64>,
    fixed: HashSet<u64>,
    last: i64,
    n: i64,
    eps: f64,
    eps_a: f64,
}

impl Cdt {
    fn xs(&self, i: i64) -> f64 {
        usize::try_from(i).ok().and_then(|i| self.x.get(i)).copied().unwrap_or(f64::NAN)
    }
    fn ys(&self, i: i64) -> f64 {
        usize::try_from(i).ok().and_then(|i| self.y.get(i)).copied().unwrap_or(f64::NAN)
    }
    fn vv(&self, i: i64) -> i64 {
        usize::try_from(i).ok().and_then(|i| self.v.get(i)).copied().unwrap_or(-1)
    }
    fn nn(&self, i: i64) -> i64 {
        usize::try_from(i).ok().and_then(|i| self.nb.get(i)).copied().unwrap_or(-1)
    }
    fn set_v(&mut self, i: i64, val: i64) {
        if let Some(s) = usize::try_from(i).ok().and_then(|i| self.v.get_mut(i)) {
            *s = val;
        }
    }
    fn set_nn(&mut self, i: i64, val: i64) {
        if let Some(s) = usize::try_from(i).ok().and_then(|i| self.nb.get_mut(i)) {
            *s = val;
        }
    }
    fn ntri(&self) -> i64 {
        (self.v.len() / 3) as i64
    }
    fn orient(&self, a: i64, b: i64, c: i64) -> f64 {
        (self.xs(b) - self.xs(a)) * (self.ys(c) - self.ys(a)) - (self.ys(b) - self.ys(a)) * (self.xs(c) - self.xs(a))
    }
    fn in_circle(&self, a: i64, b: i64, c: i64, d: i64) -> f64 {
        let adx = self.xs(a) - self.xs(d);
        let ady = self.ys(a) - self.ys(d);
        let bdx = self.xs(b) - self.xs(d);
        let bdy = self.ys(b) - self.ys(d);
        let cdx = self.xs(c) - self.xs(d);
        let cdy = self.ys(c) - self.ys(d);
        (adx * adx + ady * ady) * (bdx * cdy - cdx * bdy) - (bdx * bdx + bdy * bdy) * (adx * cdy - cdx * ady)
            + (cdx * cdx + cdy * cdy) * (adx * bdy - bdx * ady)
    }
    fn edge_of(&self, t: i64, a: i64) -> i64 {
        for k in 0..3 {
            if self.vv(t * 3 + k) == a {
                return k;
            }
        }
        -1
    }
    fn set_n_edge(&mut self, t: i64, a: i64, b: i64, u: i64) {
        if t < 0 {
            return;
        }
        for k in 0..3 {
            if self.vv(t * 3 + k) == a && self.vv(t * 3 + (k + 1) % 3) == b {
                self.set_nn(t * 3 + k, u);
                return;
            }
        }
    }
    fn locate(&self, p: i64) -> i64 {
        let mut t = self.last;
        let limit = 4 * self.v.len();
        for _ in 0..limit {
            let mut moved = false;
            for k in 0..3 {
                let a = self.vv(t * 3 + k);
                let b = self.vv(t * 3 + (k + 1) % 3);
                if self.orient(a, b, p) < -self.eps_a && self.nn(t * 3 + k) >= 0 {
                    t = self.nn(t * 3 + k);
                    moved = true;
                    break;
                }
            }
            if !moved {
                return t;
            }
        }
        // walking failed (rounding): look at every triangle
        for t2 in 0..self.ntri() {
            let (a, b, c) = (self.vv(t2 * 3), self.vv(t2 * 3 + 1), self.vv(t2 * 3 + 2));
            if self.orient(a, b, p) >= -self.eps_a && self.orient(b, c, p) >= -self.eps_a && self.orient(c, a, p) >= -self.eps_a {
                return t2;
            }
        }
        -1
    }
    /// Flip the edge of t at corner k with the triangle across; the two triangles (t keeps corner a).
    fn flip(&mut self, t: i64, k: i64) -> (i64, i64) {
        let u = self.nn(t * 3 + k);
        let a = self.vv(t * 3 + k);
        let b = self.vv(t * 3 + (k + 1) % 3);
        let c = self.vv(t * 3 + (k + 2) % 3);
        let ku = self.edge_of(u, b); // in u the edge runs b → a
        let d = self.vv(u * 3 + (ku + 2) % 3);
        let t_na = self.nn(t * 3 + (k + 2) % 3); // across c → a
        let t_nb = self.nn(t * 3 + (k + 1) % 3); // across b → c
        let u_na = self.nn(u * 3 + (ku + 1) % 3); // across a → d
        let u_nb = self.nn(u * 3 + (ku + 2) % 3); // across d → b
        // t = (a, d, c), u = (d, b, c)
        self.set_v(t * 3, a);
        self.set_v(t * 3 + 1, d);
        self.set_v(t * 3 + 2, c);
        self.set_nn(t * 3, u_na);
        self.set_nn(t * 3 + 1, u);
        self.set_nn(t * 3 + 2, t_na);
        self.set_v(u * 3, d);
        self.set_v(u * 3 + 1, b);
        self.set_v(u * 3 + 2, c);
        self.set_nn(u * 3, u_nb);
        self.set_nn(u * 3 + 1, t_nb);
        self.set_nn(u * 3 + 2, t);
        self.set_n_edge(u_na, d, a, t);
        self.set_n_edge(t_nb, c, b, u);
        (t, u)
    }
    fn legalize(&mut self, stack: &mut Vec<(i64, i64)>) {
        let mut guard = 0u64;
        while !stack.is_empty() && guard < 10_000_000 {
            guard += 1;
            let Some((t, p)) = stack.pop() else { break };
            // the edge of t opposite p
            let kp = self.edge_of(t, p);
            if kp < 0 {
                continue;
            }
            let k = (kp + 1) % 3;
            let u = self.nn(t * 3 + k);
            if u < 0 {
                continue;
            }
            let a = self.vv(t * 3 + k);
            let b = self.vv(t * 3 + (k + 1) % 3);
            if self.fixed.contains(&ek(a, b)) {
                continue;
            }
            let ku = self.edge_of(u, b);
            let d = self.vv(u * 3 + (ku + 2) % 3);
            // t = (p, a, b) anticlockwise with p at kp: p, then a, then b
            if self.in_circle(p, a, b, d) > 0.0 {
                let kk = self.edge_of(t, a); // the edge a → b of t
                let (t1, u1) = self.flip(t, kk);
                stack.push((t1, p));
                stack.push((u1, p));
            }
        }
    }
    fn add_point(&mut self, p: i64) -> bool {
        let t = self.locate(p);
        if t < 0 {
            return false;
        }
        // on top of a corner?
        for k in 0..3 {
            let q = self.vv(t * 3 + k);
            if (self.xs(q) - self.xs(p)).abs() <= self.eps && (self.ys(q) - self.ys(p)).abs() <= self.eps {
                if let Some(s) = usize::try_from(p).ok().and_then(|i| self.alias.get_mut(i)) {
                    *s = if q < self.n { q } else { -1 };
                }
                return true;
            }
        }
        let (a, b, c) = (self.vv(t * 3), self.vv(t * 3 + 1), self.vv(t * 3 + 2));
        let (n_a, n_b, n_c) = (self.nn(t * 3), self.nn(t * 3 + 1), self.nn(t * 3 + 2));
        // on an edge? split it and the triangle across
        let mut on_k = -1;
        for k in 0..3 {
            if self.orient(self.vv(t * 3 + k), self.vv(t * 3 + (k + 1) % 3), p).abs() <= self.eps_a {
                on_k = k;
                break;
            }
        }
        if on_k >= 0 && self.nn(t * 3 + on_k) >= 0 {
            let k = on_k;
            let ea = self.vv(t * 3 + k);
            let eb = self.vv(t * 3 + (k + 1) % 3);
            let ec = self.vv(t * 3 + (k + 2) % 3);
            let u = self.nn(t * 3 + k);
            let ku = self.edge_of(u, eb);
            let ed = self.vv(u * 3 + (ku + 2) % 3);
            let t_ca = self.nn(t * 3 + (k + 2) % 3);
            let t_bc = self.nn(t * 3 + (k + 1) % 3);
            let u_ad = self.nn(u * 3 + (ku + 1) % 3);
            let u_db = self.nn(u * 3 + (ku + 2) % 3);
            let t2 = self.ntri();
            let u2 = t2 + 1;
            // t = (ea, p, ec), t2 = (p, eb, ec), u = (eb, p, ed), u2 = (p, ea, ed)
            self.set_v(t * 3, ea);
            self.set_v(t * 3 + 1, p);
            self.set_v(t * 3 + 2, ec);
            self.set_nn(t * 3, u2);
            self.set_nn(t * 3 + 1, t2);
            self.set_nn(t * 3 + 2, t_ca);
            self.v.extend_from_slice(&[p, eb, ec]);
            self.nb.extend_from_slice(&[u, t_bc, t]);
            self.set_v(u * 3, eb);
            self.set_v(u * 3 + 1, p);
            self.set_v(u * 3 + 2, ed);
            self.set_nn(u * 3, t2);
            self.set_nn(u * 3 + 1, u2);
            self.set_nn(u * 3 + 2, u_db);
            self.v.extend_from_slice(&[p, ea, ed]);
            self.nb.extend_from_slice(&[t, u_ad, u]);
            self.set_n_edge(t_bc, ec, eb, t2);
            self.set_n_edge(u_ad, ed, ea, u2);
            // a boundary edge split in two stays boundary in its halves
            if self.fixed.remove(&ek(ea, eb)) {
                self.fixed.insert(ek(ea, p));
                self.fixed.insert(ek(p, eb));
            }
            self.last = t;
            let mut st = vec![(t, p), (t2, p), (u, p), (u2, p)];
            self.legalize(&mut st);
            return true;
        }
        let t2 = self.ntri();
        let t3 = t2 + 1;
        // t = (a, b, p), t2 = (b, c, p), t3 = (c, a, p)
        self.set_v(t * 3, a);
        self.set_v(t * 3 + 1, b);
        self.set_v(t * 3 + 2, p);
        self.set_nn(t * 3, n_a);
        self.set_nn(t * 3 + 1, t2);
        self.set_nn(t * 3 + 2, t3);
        self.v.extend_from_slice(&[b, c, p]);
        self.nb.extend_from_slice(&[n_b, t3, t]);
        self.v.extend_from_slice(&[c, a, p]);
        self.nb.extend_from_slice(&[n_c, t, t2]);
        self.set_n_edge(n_b, c, b, t2);
        self.set_n_edge(n_c, a, c, t3);
        self.last = t;
        let mut st = vec![(t, p), (t2, p), (t3, p)];
        self.legalize(&mut st);
        true
    }
    fn crosses(&self, a: i64, b: i64, c: i64, d: i64) -> bool {
        let (o1, o2, o3, o4) = (self.orient(a, b, c), self.orient(a, b, d), self.orient(c, d, a), self.orient(c, d, b));
        let e = self.eps_a;
        ((o1 > e && o2 < -e) || (o1 < -e && o2 > e)) && ((o3 > e && o4 < -e) || (o3 < -e && o4 > e))
    }
    fn edge_set(&self) -> HashMap<u64, i64> {
        let mut m = HashMap::new();
        for t in 0..self.ntri() {
            for k in 0..3 {
                m.insert(dk(self.vv(t * 3 + k), self.vv(t * 3 + (k + 1) % 3)), t * 3 + k);
            }
        }
        m
    }
}

/// Constrained Delaunay triangulation: `xy` is flat [x0, y0, x1, y1, …] (the rings' points first, ring after ring, then
/// any points inside); `rings` are [start, count] runs of points (closed: the last joins the first). Every point is
/// used (none dropped for lying in a line with others); triangles come anticlockwise.
pub fn cdt(xy: &[f64], rings: &[[usize; 2]]) -> Vec<usize> {
    let n = xy.len() >> 1;
    if n < 3 {
        return Vec::new();
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for i in 0..n {
        let (x, y) = (xy[2 * i], xy[2 * i + 1]);
        if x < x0 {
            x0 = x;
        }
        if x > x1 {
            x1 = x;
        }
        if y < y0 {
            y0 = y;
        }
        if y > y1 {
            y1 = y;
        }
    }
    let d = js::or(js::max(x1 - x0, y1 - y0), 1.0);
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    // the points, then three far corners of a triangle around all of them
    let mut xs: Vec<f64> = (0..n).map(|i| xy[2 * i]).collect();
    let mut ys: Vec<f64> = (0..n).map(|i| xy[2 * i + 1]).collect();
    xs.extend_from_slice(&[cx - 20.0 * d, cx + 20.0 * d, cx]);
    ys.extend_from_slice(&[cy - 10.0 * d, cy - 10.0 * d, cy + 20.0 * d]);
    let ni = n as i64;
    let mut c = Cdt {
        x: xs,
        y: ys,
        v: vec![ni, ni + 1, ni + 2],
        nb: vec![-1, -1, -1],
        alias: vec![-1; n],
        fixed: HashSet::new(),
        last: 0,
        n: ni,
        eps: d * 1e-13,
        eps_a: d * d * 1e-13,
    };
    for i in 0..ni {
        c.add_point(i);
    }
    let real = |c: &Cdt, i: i64| -> i64 {
        let al = usize::try_from(i).ok().and_then(|i| c.alias.get(i)).copied().unwrap_or(-1);
        if al >= 0 { al } else { i }
    };

    // force the boundary segments in
    let mut segs: Vec<(i64, i64)> = Vec::new();
    for &[s, cnt] in rings {
        for i in 0..cnt {
            let a = real(&c, (s + i) as i64);
            let b = real(&c, (s + (i + 1) % cnt) as i64);
            if a != b {
                segs.push((a, b));
            }
        }
    }
    let mut e = c.edge_set();
    for (a, b) in segs {
        if e.contains_key(&dk(a, b)) || e.contains_key(&dk(b, a)) {
            c.fixed.insert(ek(a, b));
            continue;
        }
        // the edges that cross a–b
        let mut queue: VecDeque<(i64, i64)> = VecDeque::new();
        for t in 0..c.ntri() {
            for k in 0..3 {
                let p = c.vv(t * 3 + k);
                let q = c.vv(t * 3 + (k + 1) % 3);
                if p < q && c.nn(t * 3 + k) >= 0 && c.crosses(a, b, p, q) {
                    queue.push_back((p, q));
                }
            }
        }
        let mut guard = 0;
        while !queue.is_empty() && guard < 100_000 {
            guard += 1;
            let Some((p, q)) = queue.pop_front() else { break };
            let Some(at) = e.get(&dk(p, q)).or_else(|| e.get(&dk(q, p))).copied() else { continue };
            let (t, k) = (at / 3, at % 3);
            let u = c.nn(t * 3 + k);
            if u < 0 {
                continue;
            }
            let cc = c.vv(t * 3 + (k + 2) % 3);
            let ku = c.edge_of(u, c.vv(t * 3 + (k + 1) % 3));
            let dd = c.vv(u * 3 + (ku + 2) % 3);
            let ea = c.vv(t * 3 + k);
            let eb = c.vv(t * 3 + (k + 1) % 3);
            // a convex quad c, ea, d, eb: flip to c–d
            if !(c.orient(ea, dd, cc) > c.eps_a && c.orient(dd, eb, cc) > c.eps_a) {
                queue.push_back((p, q));
                continue;
            }
            c.flip(t, k);
            e = c.edge_set();
            if c.crosses(a, b, cc, dd) {
                queue.push_back(if cc < dd { (cc, dd) } else { (dd, cc) });
            }
        }
        c.fixed.insert(ek(a, b));
    }

    // inside or out: start outside at the far triangle corners, change side across each boundary segment
    let nt = c.ntri();
    let mut side = vec![-1i8; nt as usize];
    let mut stack: Vec<i64> = Vec::new();
    for t in 0..nt {
        if c.vv(t * 3) >= ni || c.vv(t * 3 + 1) >= ni || c.vv(t * 3 + 2) >= ni {
            side[t as usize] = 0;
            stack.push(t);
        }
    }
    while let Some(t) = stack.pop() {
        for k in 0..3 {
            let u = c.nn(t * 3 + k);
            if u < 0 || side[u as usize] >= 0 {
                continue;
            }
            let crossing = c.fixed.contains(&ek(c.vv(t * 3 + k), c.vv(t * 3 + (k + 1) % 3)));
            side[u as usize] = if crossing { 1 - side[t as usize] } else { side[t as usize] };
            stack.push(u);
        }
    }
    let mut out = Vec::new();
    for t in 0..nt {
        if side[t as usize] != 1 {
            continue;
        }
        let (a, b, cc) = (c.vv(t * 3), c.vv(t * 3 + 1), c.vv(t * 3 + 2));
        if a >= ni || b >= ni || cc >= ni {
            continue;
        }
        out.push(a as usize);
        out.push(b as usize);
        out.push(cc as usize);
    }
    out
}
