//! intersection-corridor.js (0.17.0): the outside of a figure drawn by lines (`outerLoop`) and the closing of small gaps in
//! it (`closeGaps`). The Project methods the JS installs (`installIntersections`) and `createRuledSync` stand on
//! `curve-return.js` and the project's change events: see the ledger.

use std::collections::HashMap;

use crate::geo::P3;
use crate::js::{self, JsMath};

/// A joint between lines.
#[derive(Clone, Debug)]
struct Node {
    x: f64,
    y: f64,
    z: f64,
    /// the nodes joined to this one, in the order they were joined (a JS `Set`)
    e: Vec<usize>,
}

fn add(v: &mut Vec<usize>, k: usize) {
    if !v.contains(&k) {
        v.push(k);
    }
}
fn del(v: &mut Vec<usize>, k: usize) {
    v.retain(|q| *q != k);
}

struct Graph {
    n: Vec<Node>,
    grid: HashMap<(i64, i64), Vec<usize>>,
    tol: f64,
    cell: f64,
}
impl Graph {
    fn node(&mut self, x: f64, y: f64, z: f64) -> usize {
        let i = js::round(x / self.cell) as i64;
        let j = js::round(y / self.cell) as i64;
        for a in (i - 1)..=(i + 1) {
            for b in (j - 1)..=(j + 1) {
                for k in self.grid.get(&(a, b)).map(Vec::as_slice).unwrap_or(&[]) {
                    if let Some(q) = self.n.get(*k)
                        && js::hypot(q.x - x, q.y - y) <= self.tol
                    {
                        return *k;
                    }
                }
            }
        }
        let k = self.n.len();
        self.n.push(Node { x, y, z, e: Vec::new() });
        self.grid.entry((i, j)).or_default().push(k);
        k
    }
    fn link_edge(&mut self, a: usize, b: usize) {
        if let Some(q) = self.n.get_mut(a) {
            add(&mut q.e, b);
        }
        if let Some(q) = self.n.get_mut(b) {
            add(&mut q.e, a);
        }
    }
    fn deg(&self, k: usize) -> usize {
        self.n.get(k).map_or(0, |q| q.e.len())
    }
    fn at(&self, k: usize) -> Node {
        self.n.get(k).cloned().unwrap_or(Node { x: f64::NAN, y: f64::NAN, z: f64::NAN, e: Vec::new() })
    }
}

/// What `outerLoop` reports through its `found` argument: the joints made and the loose ends left.
#[derive(Clone, Debug, Default)]
pub struct Found {
    /// each joint made: where, and how long it is
    pub gaps: Vec<(f64, f64, f64)>,
    /// the loose ends left (x, y)
    pub loose: Vec<(f64, f64)>,
}

/// `outerLoop(lines, tol, join, found)`: the outside boundary of the largest connected figure the lines draw; loose ends are
/// left out. None when there is no closed figure or the lines are too many (more than 6000 pieces). `join` > 0 first closes
/// gaps of up to that length.
pub fn outer_loop(lines: &[Vec<P3>], tol: f64, join: f64, mut found: Option<&mut Found>) -> Option<Vec<P3>> {
    let mut g = Graph { n: Vec::new(), grid: HashMap::new(), tol, cell: tol * 4.0 };
    let mut s: Vec<(P3, P3)> = Vec::new();
    for l in lines {
        for w in l.windows(2) {
            if js::hypot(w[1].x - w[0].x, w[1].y - w[0].y) > tol {
                s.push((w[0], w[1]));
            }
        }
    }
    if s.len() > 6000 {
        return None;
    }
    let mut cuts: Vec<Vec<f64>> = s.iter().map(|_| vec![0.0, 1.0]).collect();
    for i in 0..s.len() {
        let (a, b) = s[i];
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l1 = js::hypot(dx, dy);
        for j in (i + 1)..s.len() {
            let (c, d) = s[j];
            if js::max(a.x, b.x) < js::min(c.x, d.x) - tol
                || js::max(c.x, d.x) < js::min(a.x, b.x) - tol
                || js::max(a.y, b.y) < js::min(c.y, d.y) - tol
                || js::max(c.y, d.y) < js::min(a.y, b.y) - tol
            {
                continue;
            }
            let (ex, ey) = (d.x - c.x, d.y - c.y);
            let l2 = js::hypot(ex, ey);
            let den = dx * ey - dy * ex;
            // an end that touches the other piece
            let mut on = |p: P3, q: P3, wx: f64, wy: f64, l: f64, k: usize| {
                let u = ((p.x - q.x) * wx + (p.y - q.y) * wy) / (l * l);
                let off = ((p.x - q.x) * wy - (p.y - q.y) * wx).abs() / l;
                if off <= tol
                    && u > 0.0
                    && u < 1.0
                    && let Some(c) = cuts.get_mut(k)
                {
                    c.push(u);
                }
            };
            on(c, a, dx, dy, l1, i);
            on(d, a, dx, dy, l1, i);
            on(a, c, ex, ey, l2, j);
            on(b, c, ex, ey, l2, j);
            if den.abs() < 1e-12 * l1 * l2 {
                continue;
            }
            let u = ((c.x - a.x) * ey - (c.y - a.y) * ex) / den;
            let v = ((c.x - a.x) * dy - (c.y - a.y) * dx) / den;
            if u > 0.0 && u < 1.0 && v > 0.0 && v < 1.0 {
                if let Some(c) = cuts.get_mut(i) {
                    c.push(u);
                }
                if let Some(c) = cuts.get_mut(j) {
                    c.push(v);
                }
            }
        }
    }
    for (i, (a, b)) in s.iter().enumerate() {
        let mut us = cuts.get(i).cloned().unwrap_or_default();
        js::sort_by(&mut us, |m, n| m - n);
        let mut was = g.node(a.x, a.y, a.z);
        for u in us.iter().skip(1) {
            let k = g.node(a.x + (b.x - a.x) * u, a.y + (b.y - a.y) * u, a.z + (b.z - a.z) * u);
            if k != was {
                g.link_edge(k, was);
                was = k;
            }
        }
    }
    if join > 0.0 {
        close_gaps(&mut g, join, found.as_deref_mut());
    }
    if let Some(f) = found {
        f.loose = g.n.iter().filter(|q| q.e.len() == 1).map(|q| (q.x, q.y)).collect();
    }
    // loose ends go
    let mut loose: Vec<usize> = (0..g.n.len()).filter(|k| g.deg(*k) == 1).collect();
    while let Some(k) = loose.pop() {
        let es = g.at(k).e;
        for m in es {
            if let Some(q) = g.n.get_mut(m) {
                del(&mut q.e, k);
                if q.e.len() == 1 {
                    loose.push(m);
                }
            }
        }
        if let Some(q) = g.n.get_mut(k) {
            q.e.clear();
        }
    }
    // each connected figure: walk its outside counter-clockwise from its lowest-left node, always the first way to the right
    let mut seen = vec![false; g.n.len()];
    let mut best: Option<Vec<P3>> = None;
    let mut best_a = 0.0;
    for s0 in 0..g.n.len() {
        if seen[s0] || g.deg(s0) == 0 {
            continue;
        }
        let mut comp = vec![s0];
        seen[s0] = true;
        let mut i = 0;
        while i < comp.len() {
            for m in g.at(comp[i]).e {
                if !seen[m] {
                    seen[m] = true;
                    comp.push(m);
                }
            }
            i += 1;
        }
        let k0 = comp.iter().copied().fold(comp[0], |m, k| {
            let (qk, qm) = (g.at(k), g.at(m));
            if qk.x < qm.x || (qk.x == qm.x && qk.y < qm.y) { k } else { m }
        });
        let mut lp: Vec<usize> = Vec::new();
        let mut k = k0;
        let mut back = std::f64::consts::PI;
        let mut first: Option<usize> = None;
        for _ in 0..(comp.len() * 4 + 8) {
            let mut nx: Option<usize> = None;
            let mut turn = f64::INFINITY;
            let here = g.at(k);
            for m in &here.e {
                let q = g.at(*m);
                let mut a = (q.y - here.y).jatan2(q.x - here.x) - back;
                while a <= 1e-9 {
                    a += 2.0 * std::f64::consts::PI;
                }
                while a > 2.0 * std::f64::consts::PI + 1e-9 {
                    a -= 2.0 * std::f64::consts::PI;
                }
                if a < turn {
                    turn = a;
                    nx = Some(*m);
                }
            }
            let Some(nx) = nx else { break };
            if k == k0 && first.is_some() && Some(nx) == first {
                break;
            }
            if first.is_none() {
                first = Some(nx);
            }
            lp.push(k);
            let q = g.at(nx);
            back = (here.y - q.y).jatan2(here.x - q.x);
            k = nx;
        }
        let o = g.at(k0);
        let mut area = 0.0;
        for i in 0..lp.len() {
            let p = g.at(lp[i]);
            let q = g.at(lp[(i + 1) % lp.len()]);
            area += (p.x - o.x) * (q.y - o.y) - (q.x - o.x) * (p.y - o.y);
        }
        let mut uniq = lp.clone();
        uniq.sort_unstable();
        uniq.dedup();
        if area.abs() / 2.0 > best_a && uniq.len() == lp.len() {
            best_a = area.abs() / 2.0;
            best = Some(
                lp.iter()
                    .map(|i| {
                        let q = g.at(*i);
                        P3 { x: q.x, y: q.y, z: q.z }
                    })
                    .collect(),
            );
        }
    }
    best
}

fn dist(a: &Node, b: &Node) -> f64 {
    js::hypot(a.x - b.x, a.y - b.y)
}

/// The nodes within `3 * join` of `k` along the lines, with their distance.
fn near(g: &Graph, k: usize, join: f64) -> HashMap<usize, f64> {
    let mut d: HashMap<usize, f64> = HashMap::new();
    d.insert(k, 0.0);
    let mut todo = vec![k];
    while let Some(a) = todo.pop() {
        let na = g.at(a);
        for b in &na.e {
            let v = d.get(&a).copied().unwrap_or(f64::NAN) + dist(&na, &g.at(*b));
            if v <= join * 3.0 && !d.get(b).is_some_and(|x| *x <= v) {
                d.insert(*b, v);
                todo.push(*b);
            }
        }
    }
    d
}

/// `closeGaps(N, join, node, found)`: a line that stops a little short of the line it should meet is run on to it (to another
/// loose end first, else to the nearest place on a line). A place reached from the end by a short way along the lines is its
/// own line, not a gap. Each joint made is pushed to `found.gaps`.
fn close_gaps(g: &mut Graph, join: f64, mut found: Option<&mut Found>) {
    let mut link = |g: &mut Graph, a: usize, b: usize, found: &mut Option<&mut Found>| {
        g.link_edge(a, b);
        if let Some(f) = found.as_deref_mut() {
            let (na, nb) = (g.at(a), g.at(b));
            f.gaps.push((na.x, na.y, dist(&na, &nb)));
        }
    };
    let ends: Vec<usize> = (0..g.n.len()).filter(|k| g.deg(*k) == 1).collect();
    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for i in 0..ends.len() {
        for j in (i + 1)..ends.len() {
            if dist(&g.at(ends[i]), &g.at(ends[j])) <= join {
                pairs.push((ends[i], ends[j]));
            }
        }
    }
    js::sort_by(&mut pairs, |p, q| dist(&g.at(p.0), &g.at(p.1)) - dist(&g.at(q.0), &g.at(q.1)));
    for (a, b) in pairs {
        if g.deg(a) == 1 && g.deg(b) == 1 && !near(g, a, join).contains_key(&b) {
            link(g, a, b, &mut found);
        }
    }
    for k in ends {
        if g.deg(k) != 1 {
            continue;
        }
        let own = near(g, k, join);
        let p = g.at(k);
        let mut best: Option<(f64, usize, usize, f64)> = None;
        for a in 0..g.n.len() {
            if own.contains_key(&a) {
                continue;
            }
            let q = g.at(a);
            for b in &q.e {
                if *b < a || own.contains_key(b) {
                    continue;
                }
                let r = g.at(*b);
                let (dx, dy) = (r.x - q.x, r.y - q.y);
                let den = dx * dx + dy * dy;
                let u =
                    js::max(0.0, js::min(1.0, ((p.x - q.x) * dx + (p.y - q.y) * dy) / if den == 0.0 || den.is_nan() { 1.0 } else { den }));
                let d = js::hypot(p.x - q.x - dx * u, p.y - q.y - dy * u);
                if d <= join && best.is_none_or(|bst| d < bst.0) {
                    best = Some((d, a, *b, u));
                }
            }
        }
        let Some((_, ba, bb, bu)) = best else { continue };
        let (q, r) = (g.at(ba), g.at(bb));
        let m = if bu < 1e-6 {
            ba
        } else if bu > 1.0 - 1e-6 {
            bb
        } else {
            g.node(q.x + (r.x - q.x) * bu, q.y + (r.y - q.y) * bu, q.z + (r.z - q.z) * bu)
        };
        if m == k {
            continue;
        }
        if m != ba && m != bb {
            if let Some(n) = g.n.get_mut(ba) {
                del(&mut n.e, bb);
            }
            if let Some(n) = g.n.get_mut(bb) {
                del(&mut n.e, ba);
            }
            g.link_edge(ba, m);
            g.link_edge(m, bb);
        }
        link(g, k, m, &mut found);
    }
}
