//! site3d-clip.js (0.17.0, s-3212): a corridor's 3D meshes cut by its clip boundaries. [`ClipBuilder`] stands in for a mesh builder:
//! triangles given to it are cut at the rings' edges and only the parts inside one of the rings go on to the real builder. Triangles
//! given between `body()` and `end_body()` are one closed solid: where a ring edge cuts through it, the cut is closed with a face.
//!
//! [`Sink`] is the surface both builders share (`owner`, `vert`, `tri`, and the clip builder's `body` / `done`); it is implemented for
//! the landscape module's [`Builder`] (where `body` and `done` do nothing, as the JS `B.body?.()` / `B.done?.()` calls do).
//!
//! Where the JS meets an edge list with no edge at all (a ring of zero-length sides), `Math.min()` of nothing is `Infinity` and the grid
//! turns to NaN; here such a builder simply drops every triangle (nothing is inside nothing).

use crate::js::JsHypot;
use std::collections::HashMap;

use crate::geo::P2;
use crate::massing::triangulate;
use crate::site3d_landscape::{Builder, Owner};

/// A vertex of a mesh being built: position, normal, colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct V {
    pub p: [f64; 3],
    pub n: [f64; 3],
    pub c: [f64; 3],
}

/// The part of `meshBuilder()` the corridor and clip code writes through.
pub trait Sink {
    fn owner(&mut self, o: Owner);
    fn vert(&mut self, p: [f64; 3], n: [f64; 3], c: [f64; 3]) -> u32;
    fn tri(&mut self, a: u32, b: u32, c: u32);
    /// `B.body?.()`: a closed solid starts (only the clip builder uses it).
    fn body(&mut self) {}
    /// `B.done?.()`: the closed solid ends.
    fn end_body(&mut self) {}
}
impl Sink for Builder {
    fn owner(&mut self, o: Owner) {
        Builder::owner(self, o);
    }
    fn vert(&mut self, p: [f64; 3], n: [f64; 3], c: [f64; 3]) -> u32 {
        Builder::vert(self, p, n, c)
    }
    fn tri(&mut self, a: u32, b: u32, c: u32) {
        Builder::tri(self, a, b, c);
    }
}

/// `inRing(x, y, r)`: even-odd point in a ring of `[x, y]`.
pub fn in_ring(x: f64, y: f64, r: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let mut j = r.len().wrapping_sub(1);
    for (i, a) in r.iter().enumerate() {
        let Some(b) = r.get(j) else { break };
        if (a[1] > y) != (b[1] > y) && x < ((b[0] - a[0]) * (y - a[1])) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn mix(a: &V, b: &V, t: f64) -> V {
    let mut p = [0.0; 3];
    for (k, o) in p.iter_mut().enumerate() {
        *o = a.p[k] + (b.p[k] - a.p[k]) * t;
    }
    V { p, n: a.n, c: a.c }
}

/// `split(poly, side)`: one convex polygon cut by the line through a ring edge: one or two convex polygons.
pub fn split(poly: &[V], side: &dyn Fn(&[f64; 3]) -> f64) -> Vec<Vec<V>> {
    let d: Vec<f64> = poly.iter().map(|v| side(&v.p)).collect();
    if !d.iter().any(|v| *v > 1e-7) || !d.iter().any(|v| *v < -1e-7) {
        return vec![poly.to_vec()];
    }
    let mut a: Vec<V> = Vec::new();
    let mut b: Vec<V> = Vec::new();
    for (i, vi) in poly.iter().enumerate() {
        let j = (i + 1) % poly.len();
        let (di, dj) = (d.get(i).copied().unwrap_or(0.0), d.get(j).copied().unwrap_or(0.0));
        if di >= 0.0 {
            a.push(*vi);
        }
        if di <= 0.0 {
            b.push(*vi);
        }
        if ((di > 0.0 && dj < 0.0) || (di < 0.0 && dj > 0.0))
            && let Some(vj) = poly.get(j)
        {
            let q = mix(vi, vj, di / (di - dj));
            a.push(q);
            b.push(q);
        }
    }
    [a, b].into_iter().filter(|p| p.len() >= 3).collect()
}

#[derive(Clone, Copy, Debug)]
struct Edge {
    x0: f64,
    x1: f64,
    y0: f64,
    y1: f64,
    ax: f64,
    ay: f64,
    bx: f64,
    by: f64,
    ux: f64,
    uy: f64,
    len: f64,
}
impl Edge {
    fn side(&self, p: &[f64; 3]) -> f64 {
        ((self.bx - self.ax) * (p[1] - self.ay) - (self.by - self.ay) * (p[0] - self.ax)) / self.len
    }
}

/// `clipBuilder(B, rings)`: rings are in the scene's local plan coordinates.
pub struct ClipBuilder<'a, S: Sink> {
    b: &'a mut S,
    verts: Vec<V>,
    edges: Vec<Edge>,
    g: usize,
    gx: f64,
    gy: f64,
    cw: f64,
    ch: f64,
    cells: HashMap<usize, Vec<usize>>,
    seen: Vec<u32>,
    stamp: u32,
    sides: Vec<Vec<Vec<([f64; 2], [f64; 2])>>>,
    solid: Option<Vec<[V; 3]>>,
}

fn min_of(it: impl Iterator<Item = f64>) -> f64 {
    it.fold(f64::INFINITY, f64::min)
}
fn max_of(it: impl Iterator<Item = f64>) -> f64 {
    it.fold(f64::NEG_INFINITY, f64::max)
}

impl<'a, S: Sink> ClipBuilder<'a, S> {
    pub fn new(b: &'a mut S, rings: &[Vec<[f64; 2]>]) -> ClipBuilder<'a, S> {
        let mut edges: Vec<Edge> = Vec::new();
        for r in rings {
            for (i, a) in r.iter().enumerate() {
                let Some(bb) = r.get((i + 1) % r.len()) else { continue };
                let len = (bb[0] - a[0]).hypot2(bb[1] - a[1]);
                if len > 1e-9 {
                    edges.push(Edge {
                        x0: a[0].min(bb[0]),
                        x1: a[0].max(bb[0]),
                        y0: a[1].min(bb[1]),
                        y1: a[1].max(bb[1]),
                        ax: a[0],
                        ay: a[1],
                        bx: bb[0],
                        by: bb[1],
                        ux: (bb[0] - a[0]) / len,
                        uy: (bb[1] - a[1]) / len,
                        len,
                    });
                }
            }
        }
        let g = (edges.len() as f64).sqrt().ceil().clamp(1.0, 256.0) as usize;
        let gx = min_of(edges.iter().map(|e| e.x0));
        let gy = min_of(edges.iter().map(|e| e.y0));
        let cw0 = (max_of(edges.iter().map(|e| e.x1)) - gx) / g as f64;
        let ch0 = (max_of(edges.iter().map(|e| e.y1)) - gy) / g as f64;
        let cw = if cw0 != 0.0 && !cw0.is_nan() { cw0 } else { 1.0 };
        let ch = if ch0 != 0.0 && !ch0.is_nan() { ch0 } else { 1.0 };
        let mut me = ClipBuilder {
            b,
            verts: Vec::new(),
            seen: vec![0; edges.len()],
            edges,
            g,
            gx,
            gy,
            cw,
            ch,
            cells: HashMap::new(),
            stamp: 0,
            sides: Vec::new(),
            solid: None,
        };
        if me.edges.is_empty() {
            return me;
        }
        for i in 0..me.edges.len() {
            let Some(e) = me.edges.get(i).copied() else { continue };
            for y in me.row(e.y0)..=me.row(e.y1) {
                for x in me.col(e.x0)..=me.col(e.x1) {
                    me.cells.entry(y * me.g + x).or_default().push(i);
                }
            }
        }
        let mut sides = Vec::with_capacity(rings.len());
        for r in rings {
            let mut rows: Vec<Vec<([f64; 2], [f64; 2])>> = vec![Vec::new(); me.g];
            let mut j = r.len().wrapping_sub(1);
            for (i, a) in r.iter().enumerate() {
                if let Some(bj) = r.get(j) {
                    for y in me.row(a[1].min(bj[1]))..=me.row(a[1].max(bj[1])) {
                        if let Some(row) = rows.get_mut(y) {
                            row.push((*a, *bj));
                        }
                    }
                }
                j = i;
            }
            sides.push(rows);
        }
        me.sides = sides;
        me
    }

    fn col(&self, x: f64) -> usize {
        ((x - self.gx) / self.cw).floor().clamp(0.0, (self.g - 1) as f64) as usize
    }
    fn row(&self, y: f64) -> usize {
        ((y - self.gy) / self.ch).floor().clamp(0.0, (self.g - 1) as f64) as usize
    }
    fn inside(&self, x: f64, y: f64) -> bool {
        let r = self.row(y);
        self.sides.iter().any(|rows| {
            let mut is = false;
            for (a, b) in rows.get(r).map(Vec::as_slice).unwrap_or(&[]) {
                if (a[1] > y) != (b[1] > y) && x < ((b[0] - a[0]) * (y - a[1])) / (b[1] - a[1]) + a[0] {
                    is = !is;
                }
            }
            is
        })
    }
    /// The edges near a triangle or a solid's box.
    fn near(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Edge> {
        let mut found = Vec::new();
        self.stamp += 1;
        for y in self.row(y0)..=self.row(y1) {
            for x in self.col(x0)..=self.col(x1) {
                let Some(list) = self.cells.get(&(y * self.g + x)) else { continue };
                for &n in list {
                    if self.seen.get(n).copied() == Some(self.stamp) {
                        continue;
                    }
                    if let Some(s) = self.seen.get_mut(n) {
                        *s = self.stamp;
                    }
                    if let Some(e) = self.edges.get(n)
                        && e.x0 <= x1
                        && e.x1 >= x0
                        && e.y0 <= y1
                        && e.y1 >= y0
                    {
                        found.push(*e);
                    }
                }
            }
        }
        found
    }

    /// The faces where ring edges cut the closed solid `tris`: its outline in each edge's upright plane, filled.
    fn caps(&mut self, tris: &[[V; 3]]) {
        let xs = tris.iter().flat_map(|t| t.iter().map(|v| v.p[0]));
        let ys = tris.iter().flat_map(|t| t.iter().map(|v| v.p[1]));
        let (bx0, bx1) = (min_of(xs.clone()), max_of(xs));
        let (by0, by1) = (min_of(ys.clone()), max_of(ys));
        for e in self.near(bx0, by0, bx1, by1) {
            let d: Vec<[f64; 3]> = tris.iter().map(|t| [e.side(&t[0].p), e.side(&t[1].p), e.side(&t[2].p)]).collect();
            if !d.iter().any(|t| t.iter().any(|v| *v > 1e-6)) || !d.iter().any(|t| t.iter().any(|v| *v < -1e-6)) {
                continue;
            }
            let along = |p: &[f64; 3]| (p[0] - e.ax) * e.ux + (p[1] - e.ay) * e.uy;
            let mut segs: Vec<[Hit; 2]> = Vec::new();
            for (t, dk) in tris.iter().zip(&d) {
                let mut hit: Vec<Hit> = Vec::new();
                for i in 0..3 {
                    let j = (i + 1) % 3;
                    let (a, b) = (dk[i], dk[j]);
                    if (a >= 0.0) != (b >= 0.0) {
                        let f = a / (a - b);
                        let mut p = [0.0; 3];
                        for (m, o) in p.iter_mut().enumerate() {
                            *o = t[i].p[m] + (t[j].p[m] - t[i].p[m]) * f;
                        }
                        hit.push(Hit { u: along(&p), z: p[2], c: t[i].c });
                    }
                }
                let (Some(h0), Some(h1)) = (hit.first().copied(), hit.get(1).copied()) else { continue };
                if hit.len() != 2 {
                    continue;
                }
                let (mut a, mut b) = if h0.u <= h1.u { (h0, h1) } else { (h1, h0) };
                if b.u < 0.0 || a.u > e.len {
                    continue;
                }
                let at = |u: f64, a: &Hit, b: &Hit| Hit {
                    u,
                    z: if b.u - a.u < 1e-9 { a.z } else { a.z + ((b.z - a.z) * (u - a.u)) / (b.u - a.u) },
                    c: a.c,
                };
                if a.u < 0.0 {
                    a = at(0.0, &a, &b);
                }
                if b.u > e.len {
                    b = at(e.len, &a, &b);
                }
                if (b.u - a.u).hypot2(b.z - a.z) > 1e-6 {
                    segs.push([a, b]);
                }
            }
            let same = |p: &Hit, q: &Hit| (p.u - q.u).abs() < 1e-5 && (p.z - q.z).abs() < 1e-5;
            while let Some(first) = segs.pop() {
                let mut line: Vec<Hit> = first.to_vec();
                loop {
                    let mut more = false;
                    for i in 0..segs.len() {
                        let Some([a, b]) = segs.get(i).copied() else { continue };
                        let (Some(end), Some(start)) = (line.last().copied(), line.first().copied()) else { break };
                        if same(&end, &a) {
                            line.push(b);
                        } else if same(&end, &b) {
                            line.push(a);
                        } else if same(&start, &b) {
                            line.insert(0, a);
                        } else if same(&start, &a) {
                            line.insert(0, b);
                        } else {
                            continue;
                        }
                        segs.remove(i);
                        more = true;
                        break;
                    }
                    if !more {
                        break;
                    }
                }
                if line.len() > 2
                    && let (Some(f), Some(l)) = (line.first(), line.last())
                    && same(f, l)
                {
                    line.pop();
                }
                if line.len() < 3 {
                    continue;
                }
                let poly: Vec<P2> = line.iter().map(|p| P2 { x: p.u, y: p.z }).collect();
                let idx = triangulate(&poly);
                let mu = line.iter().fold(0.0, |s, p| s + p.u) / line.len() as f64;
                let (nx, ny) = (-e.uy, e.ux);
                let out = if self.inside(e.ax + e.ux * mu + nx * 1e-3, e.ay + e.uy * mu + ny * 1e-3) { -1.0 } else { 1.0 };
                let c0 = line.first().map_or([0.0; 3], |h| h.c);
                let at: Vec<u32> =
                    line.iter().map(|p| self.b.vert([e.ax + e.ux * p.u, e.ay + e.uy * p.u, p.z], [nx * out, ny * out, 0.0], c0)).collect();
                let mut i = 0;
                while i + 2 < idx.len() {
                    let g = |k: usize| idx.get(i + k).and_then(|&q| at.get(q)).copied().unwrap_or(0);
                    self.b.tri(g(0), g(1), g(2));
                    i += 3;
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Hit {
    u: f64,
    z: f64,
    c: [f64; 3],
}

impl<S: Sink> Sink for ClipBuilder<'_, S> {
    fn owner(&mut self, o: Owner) {
        self.b.owner(o);
    }
    fn vert(&mut self, p: [f64; 3], n: [f64; 3], c: [f64; 3]) -> u32 {
        self.verts.push(V { p, n, c });
        (self.verts.len() - 1) as u32
    }
    fn body(&mut self) {
        self.solid = Some(Vec::new());
    }
    fn end_body(&mut self) {
        if let Some(s) = self.solid.take()
            && !s.is_empty()
        {
            self.caps(&s);
        }
    }
    fn tri(&mut self, i: u32, j: u32, k: u32) {
        let (Some(a), Some(b), Some(c)) =
            (self.verts.get(i as usize).copied(), self.verts.get(j as usize).copied(), self.verts.get(k as usize).copied())
        else {
            return;
        };
        let t = [a, b, c];
        let x0 = a.p[0].min(b.p[0]).min(c.p[0]);
        let x1 = a.p[0].max(b.p[0]).max(c.p[0]);
        let y0 = a.p[1].min(b.p[1]).min(c.p[1]);
        let y1 = a.p[1].max(b.p[1]).max(c.p[1]);
        let mut parts: Vec<Vec<V>> = vec![t.to_vec()];
        if let Some(s) = self.solid.as_mut() {
            s.push(t);
        }
        for e in self.near(x0, y0, x1, y1) {
            let side = |p: &[f64; 3]| e.side(p);
            parts = parts.iter().flat_map(|q| split(q, &side)).collect();
        }
        for q in parts {
            let n = q.len() as f64;
            let cx = q.iter().fold(0.0, |s, v| s + v.p[0]) / n;
            let cy = q.iter().fold(0.0, |s, v| s + v.p[1]) / n;
            if !self.inside(cx, cy) {
                continue;
            }
            let at: Vec<u32> = q.iter().map(|v| self.b.vert(v.p, v.n, v.c)).collect();
            if let Some(a0) = at.first().copied() {
                for m in 1..at.len().saturating_sub(1) {
                    if let (Some(&p), Some(&r)) = (at.get(m), at.get(m + 1)) {
                        self.b.tri(a0, p, r);
                    }
                }
            }
        }
    }
}
