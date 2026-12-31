//! slice-query.js (0.17.0, 0.14 MW.279): the outlines and area of a part cut by a plane (DOM-free; the Measure tool's Slice, the script call
//! `sliceAt` and the assistant tool `slice_at` answer from here). 64-bit throughout; the figures are those of the triangle mesh given.
//! Millimeters.
//!
//! Plane coordinates: x = p·u, y = p·v, so they are model coordinates. top (XZ): x = X, y = −Z. front (XY): x = X, y = Y. right (YZ): x = −Z, y = Y.
//! An index of the mesh that is not there reads as NaN, as `undefined` does in the JS (no triangle is cut by it). The refusals are the
//! catalog keys `slice.err.*` (`t` answers the key until the catalog is read by `t`).

use crate::i18n::{F, t};
use crate::js;
use serde_json::{Value, json};
use std::collections::HashMap;

pub const MAX_ROWS: usize = 500;
type V3 = [f64; 3];
type P2 = [f64; 2];

/// `SLICE_PLANES[name]`.
pub fn slice_plane_normal(name: &str) -> Option<V3> {
    match name {
        "front" => Some([0.0, 0.0, 1.0]),
        "top" => Some([0.0, 1.0, 0.0]),
        "right" => Some([1.0, 0.0, 0.0]),
        _ => None,
    }
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn plus0(v: V3) -> V3 {
    [v[0] + 0.0, v[1] + 0.0, v[2] + 0.0]
}
/// `finite3(v)`.
fn finite3(v: &[f64]) -> bool {
    v.len() == 3 && v.iter().all(|x| x.is_finite())
}
/// `unit(v)`: throws `slice.err.normal` for a vector that is not three finite numbers or is too short.
fn unit(v: &[f64]) -> Result<V3, String> {
    let l = if finite3(v) { js::hypot3(v[0], v[1], v[2]) } else { 0.0 };
    if !(l > 1e-12) || !l.is_finite() {
        return Err(t("slice.err.normal", &[]));
    }
    Ok([v[0] / l + 0.0, v[1] / l + 0.0, v[2] / l + 0.0])
}

/// A plane: `n·p = c`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    pub n: V3,
    pub c: f64,
}
/// `slicePlane({ plane, normal, point, height })`'s argument.
#[derive(Clone, Debug)]
pub struct PlaneSpec<'a> {
    pub plane: &'a str,
    pub normal: Option<Vec<f64>>,
    pub point: Option<Vec<f64>>,
    pub height: f64,
}
impl Default for PlaneSpec<'_> {
    fn default() -> Self {
        PlaneSpec { plane: "top", normal: None, point: None, height: 0.0 }
    }
}
/// `slicePlane(spec)`.
pub fn slice_plane(spec: &PlaneSpec) -> Result<Plane, String> {
    if !spec.height.is_finite() {
        return Err(t("slice.err.height", &[]));
    }
    if spec.normal.is_none() && slice_plane_normal(spec.plane).is_none() {
        return Err(t("slice.err.plane", &[]));
    }
    let n = match &spec.normal {
        Some(v) => unit(v)?,
        None => unit(&slice_plane_normal(spec.plane).unwrap_or([0.0; 3]))?,
    };
    if let Some(p) = &spec.point {
        if !finite3(p) {
            return Err(t("slice.err.point", &[]));
        }
    }
    let base = spec.point.as_ref().map_or(0.0, |p| dot(n, [p[0], p[1], p[2]]));
    Ok(Plane { n, c: base + spec.height })
}

/// A plane's frame: `n`, the x and y directions (u × v = n) and the offset `c`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub n: V3,
    pub u: V3,
    pub v: V3,
    pub c: f64,
}
impl Frame {
    pub fn to_json(&self) -> Value {
        json!({"n": self.n, "u": self.u, "v": self.v, "c": self.c})
    }
}
/// `basis(n)`: the plane's x and y directions, u × v = n, as the standard views show them.
fn basis(n: V3) -> Result<(V3, V3), String> {
    if n[1].abs() > 0.999999 {
        let u = unit(&[1.0 - n[0] * n[0], -n[0] * n[1], -n[0] * n[2]])?;
        return Ok((u, plus0(cross(n, u))));
    }
    let v = unit(&[-n[1] * n[0], 1.0 - n[1] * n[1], -n[1] * n[2]])?;
    Ok((plus0(cross(v, n)), v))
}
/// `toWorld(frame, [x, y])`.
pub fn to_world(f: &Frame, p: P2) -> V3 {
    let k = |i: usize| f.n[i] * f.c + f.u[i] * p[0] + f.v[i] * p[1];
    [k(0), k(1), k(2)]
}

/// A triangle mesh: positions (x, y, z per node) and indices (three per triangle).
#[derive(Clone, Copy, Debug)]
pub struct Mesh<'a> {
    pub positions: &'a [f64],
    pub indices: &'a [usize],
}

/// The answer of one cut.
#[derive(Clone, Debug)]
pub struct Slice {
    pub loops: Vec<Vec<P2>>,
    pub area: f64,
    pub perimeter: f64,
    pub pieces: usize,
    pub holes: usize,
    pub centroid: Option<P2>,
    pub size: P2,
    pub open: usize,
    pub nudged: f64,
    pub frame: Frame,
}
impl Slice {
    pub fn to_json(&self) -> Value {
        json!({
            "loops": self.loops, "area": self.area, "perimeter": self.perimeter, "pieces": self.pieces, "holes": self.holes,
            "centroid": self.centroid, "size": self.size, "open": self.open, "nudged": self.nudged, "frame": self.frame.to_json(),
        })
    }
}

struct Loop {
    pts: Vec<P2>,
    area: f64,
    mx: f64,
    my: f64,
    length: f64,
    bbox: [f64; 4],
    hole: bool,
}
struct Seg {
    a: usize,
    b: usize,
    used: bool,
}

/// What `slicer(mesh, n)` returns: `at(c)` cuts at `c`.
pub struct Slicer<'a> {
    idx: &'a [usize],
    d: Vec<f64>,
    x: Vec<f64>,
    y: Vec<f64>,
    tol: f64,
    n: V3,
    u: V3,
    v: V3,
}

/// `slicer(mesh, normal)`: for many heights of one plane. `None` for the mesh is "no solid".
pub fn slicer<'a>(mesh: Option<Mesh<'a>>, normal: &[f64]) -> Result<Slicer<'a>, String> {
    let Some(mesh) = mesh else { return Err(t("slice.err.no_solid", &[])) };
    let n = unit(normal)?;
    let (u, v) = basis(n)?;
    let count = mesh.positions.len() / 3;
    let (mut d, mut x, mut y) = (vec![0.0; count], vec![0.0; count], vec![0.0; count]);
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for i in 0..count {
        let p = |k: usize| mesh.positions.get(3 * i + k).copied().unwrap_or(f64::NAN);
        let (px, py, pz) = (p(0), p(1), p(2));
        d[i] = n[0] * px + n[1] * py + n[2] * pz;
        x[i] = u[0] * px + u[1] * py + u[2] * pz;
        y[i] = v[0] * px + v[1] * py + v[2] * pz;
        for k in 0..3 {
            let q = p(k);
            if q < lo[k] {
                lo[k] = q;
            }
            if q > hi[k] {
                hi[k] = q;
            }
        }
    }
    // the join tolerance follows the part's size
    let tol = 1e-6 * js::max(1.0, if count > 0 { js::hypot3(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]) } else { 1.0 });
    Ok(Slicer { idx: mesh.indices, d, x, y, tol, n, u, v })
}

/// `slicePart(mesh, plane)`.
pub fn slice_part(mesh: Option<Mesh>, plane: &Plane) -> Result<Slice, String> {
    slicer(mesh, &plane.n)?.at(plane.c)
}

impl Slicer<'_> {
    fn dv(&self, i: usize) -> f64 {
        self.d.get(i).copied().unwrap_or(f64::NAN)
    }
    fn xv(&self, i: usize) -> f64 {
        self.x.get(i).copied().unwrap_or(f64::NAN)
    }
    fn yv(&self, i: usize) -> f64 {
        self.y.get(i).copied().unwrap_or(f64::NAN)
    }
    /// The three indices of the triangle at `k` (a missing one is `usize::MAX`: a node that is not there).
    fn tri(&self, k: usize) -> [usize; 3] {
        let g = |o: usize| self.idx.get(k + o).copied().unwrap_or(usize::MAX);
        [g(0), g(1), g(2)]
    }
    /// Is the plane lying in a flat face (a triangle wholly within the tolerance of it)?
    fn in_face(&self, c: f64) -> bool {
        (0..self.idx.len()).step_by(3).any(|k| {
            let [a, b, d] = self.tri(k);
            (self.dv(a) - c).abs() <= self.tol && (self.dv(b) - c).abs() <= self.tol && (self.dv(d) - c).abs() <= self.tol
        })
    }

    fn cut(&self, c: f64) -> Cut {
        let tol = self.tol;
        let (mut px, mut py): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
        let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        let mut node = |x: f64, y: f64| -> usize {
            let i = (x / (2.0 * tol)).floor();
            let j = (y / (2.0 * tol)).floor();
            let (ii, jj) = (i as i64, j as i64);
            for a in ii.saturating_sub(1)..=ii.saturating_add(1) {
                for b in jj.saturating_sub(1)..=jj.saturating_add(1) {
                    for &q in cells.get(&(a, b)).map_or(&[][..], Vec::as_slice) {
                        if (px[q] - x).abs() <= tol && (py[q] - y).abs() <= tol {
                            return q;
                        }
                    }
                }
            }
            px.push(x);
            py.push(y);
            let q = px.len() - 1;
            cells.entry((ii, jj)).or_default().push(q);
            q
        };
        let mut segs: Vec<Seg> = Vec::new();
        let mut at: Vec<Vec<usize>> = Vec::new();
        let mut seen: HashMap<(usize, usize), usize> = HashMap::new();
        for k in (0..self.idx.len()).step_by(3) {
            let [a, b, d] = self.tri(k);
            let (sa, sb, sd) = (self.dv(a) > c, self.dv(b) > c, self.dv(d) > c);
            if sa == sb && sb == sd {
                continue;
            }
            let (mut from, mut to): (Option<usize>, Option<usize>) = (None, None);
            for (p, q, sp, sq) in [(a, b, sa, sb), (b, d, sb, sd), (d, a, sd, sa)] {
                if sp == sq {
                    continue;
                }
                // worked from the lower end up, so the two triangles of an edge get the very same point
                let (l, h) = if sp { (q, p) } else { (p, q) };
                let s = (c - self.dv(l)) / (self.dv(h) - self.dv(l));
                let id = node(self.xv(l) + s * (self.xv(h) - self.xv(l)), self.yv(l) + s * (self.yv(h) - self.yv(l)));
                // an outward triangle leaves the material on the left going from the edge that climbs to the one that falls
                if sq {
                    from = Some(id);
                } else {
                    to = Some(id);
                }
            }
            let (Some(from), Some(to)) = (from, to) else { continue };
            if from == to {
                continue;
            }
            let key = if from < to { (from, to) } else { (to, from) };
            if seen.contains_key(&key) {
                continue;
            }
            segs.push(Seg { a: from, b: to, used: false });
            let s = segs.len() - 1;
            seen.insert(key, s);
            let top = from.max(to);
            if at.len() <= top {
                at.resize(top + 1, Vec::new());
            }
            at[from].push(s);
            at[to].push(s);
        }

        // join end to end; at a meeting of several, go the way the triangles face
        let walk = |segs: &mut Vec<Seg>, first: usize, start: usize| -> (Vec<usize>, bool) {
            let mut path = vec![start];
            let mut s = Some(first);
            let mut here = start;
            while let Some(si) = s {
                segs[si].used = true;
                here = if segs[si].a == here { segs[si].b } else { segs[si].a };
                if here == start {
                    return (path, true);
                }
                path.push(here);
                let free: Vec<usize> = at[here].iter().copied().filter(|i| !segs[*i].used).collect();
                s = free.iter().copied().find(|i| segs[*i].a == here).or_else(|| free.first().copied());
            }
            (path, false)
        };
        let mut rings: Vec<Vec<usize>> = Vec::new();
        let mut open = 0usize;
        // open runs first, from their loose ends
        for q in 0..at.len() {
            if at[q].is_empty() || at[q].len() % 2 == 0 {
                continue;
            }
            for si in at[q].clone() {
                if !segs[si].used {
                    let (path, closed) = walk(&mut segs, si, q);
                    if closed {
                        rings.push(path);
                    } else {
                        open += 1;
                    }
                }
            }
        }
        for si in 0..segs.len() {
            if segs[si].used {
                continue;
            }
            let a = segs[si].a;
            let (path, closed) = walk(&mut segs, si, a);
            if closed {
                rings.push(path);
            } else {
                open += 1;
            }
        }

        // tidy: points that lie on the straight line between their neighbours go; slivers with no width go
        let mut loops: Vec<Loop> = Vec::new();
        for ring in &rings {
            let pts = straighten(ring.iter().map(|q| [px[*q] + 0.0, py[*q] + 0.0]).collect(), tol);
            if pts.len() < 3 {
                continue;
            }
            let m = measure_loop(&pts);
            if m.0.abs() <= tol * m.3 {
                continue;
            }
            loops.push(Loop { pts, area: m.0, mx: m.1, my: m.2, length: m.3, bbox: m.4, hole: false });
        }

        // a hole is an outline inside an odd number of others
        let holes_of: Vec<bool> = (0..loops.len())
            .map(|li| {
                let l = &loops[li];
                let p = [(l.pts[0][0] + l.pts[1][0]) / 2.0, (l.pts[0][1] + l.pts[1][1]) / 2.0];
                let mut depth = 0;
                for (oi, o) in loops.iter().enumerate() {
                    if oi == li || o.area.abs() <= l.area.abs() {
                        continue;
                    }
                    if p[0] < o.bbox[0] || p[0] > o.bbox[2] || p[1] < o.bbox[1] || p[1] > o.bbox[3] {
                        continue;
                    }
                    if inside(p, &o.pts) {
                        depth += 1;
                    }
                }
                depth % 2 == 1
            })
            .collect();
        for (l, h) in loops.iter_mut().zip(holes_of) {
            l.hole = h;
        }
        loops.sort_by(|a, b| {
            let v = f64::from(u8::from(a.hole)) - f64::from(u8::from(b.hole));
            let v = if v == 0.0 || v.is_nan() { b.area.abs() - a.area.abs() } else { v };
            v.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
        });
        let (mut area, mut perimeter, mut mx, mut my, mut holes) = (0.0, 0.0, 0.0, 0.0, 0usize);
        let mut bx = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for l in &mut loops {
            if (l.area < 0.0) != l.hole {
                l.pts.reverse();
                l.area = -l.area;
                l.mx = -l.mx;
                l.my = -l.my;
            }
            area += l.area;
            mx += l.mx;
            my += l.my;
            perimeter += l.length;
            if l.hole {
                holes += 1;
            }
            for k in 0..2 {
                bx[k] = js::min(bx[k], l.bbox[k]);
                bx[k + 2] = js::max(bx[k + 2], l.bbox[k + 2]);
            }
        }
        let n_loops = loops.len();
        Cut {
            loops: loops.into_iter().map(|l| l.pts).collect(),
            area,
            perimeter,
            pieces: n_loops - holes,
            holes,
            centroid: if area > 0.0 { Some([mx / area + 0.0, my / area + 0.0]) } else { None },
            size: if n_loops > 0 { [bx[2] - bx[0], bx[3] - bx[1]] } else { [0.0, 0.0] },
            open,
        }
    }

    /// The cut at `c`: a plane that lies in a flat face is moved a hair (below first, above when there is nothing below).
    pub fn at(&self, c: f64) -> Result<Slice, String> {
        if !c.is_finite() {
            return Err(t("slice.err.height", &[]));
        }
        let tol = self.tol;
        let mut used = c;
        let r = if self.in_face(c) {
            used = c - 4.0 * tol;
            let below = self.cut(used);
            if below.loops.is_empty() {
                let above = self.cut(c + 4.0 * tol);
                if above.loops.is_empty() {
                    below
                } else {
                    used = c + 4.0 * tol;
                    above
                }
            } else {
                below
            }
        } else {
            self.cut(c)
        };
        Ok(Slice {
            loops: r.loops,
            area: r.area,
            perimeter: r.perimeter,
            pieces: r.pieces,
            holes: r.holes,
            centroid: r.centroid,
            size: r.size,
            open: r.open,
            nudged: used - c,
            frame: Frame { n: self.n, u: self.u, v: self.v, c: used },
        })
    }
}

struct Cut {
    loops: Vec<Vec<P2>>,
    area: f64,
    perimeter: f64,
    pieces: usize,
    holes: usize,
    centroid: Option<P2>,
    size: P2,
    open: usize,
}

/// `straighten(pts, tol)`: points that lie on the straight line between their neighbours go.
fn straighten(pts: Vec<P2>, tol: f64) -> Vec<P2> {
    let flat = |a: P2, b: P2, c: P2| -> bool {
        let (dx, dy) = (c[0] - a[0], c[1] - a[1]);
        let l = js::hypot2(dx, dy);
        if l <= tol {
            return false;
        }
        let along = ((b[0] - a[0]) * dx + (b[1] - a[1]) * dy) / l;
        ((b[0] - a[0]) * dy - (b[1] - a[1]) * dx).abs() / l <= tol && along >= -tol && along <= l + tol
    };
    let mut keep: Vec<P2> = Vec::new();
    for p in pts {
        while keep.len() > 1 && flat(keep[keep.len() - 2], keep[keep.len() - 1], p) {
            keep.pop();
        }
        keep.push(p);
    }
    while keep.len() > 3 && flat(keep[keep.len() - 2], keep[keep.len() - 1], keep[0]) {
        keep.pop();
    }
    while keep.len() > 3 && flat(keep[keep.len() - 1], keep[0], keep[1]) {
        keep.remove(0);
    }
    keep
}

/// `measureLoop(pts)`: signed area (shoelace, about the first point), first moments, length and box.
fn measure_loop(pts: &[P2]) -> (f64, f64, f64, f64, [f64; 4]) {
    let [ox, oy] = pts[0];
    let (mut a2, mut mx, mut my, mut length) = (0.0, 0.0, 0.0, 0.0);
    let mut bx = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for i in 0..pts.len() {
        let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
        let (x0, y0, x1, y1) = (p[0] - ox, p[1] - oy, q[0] - ox, q[1] - oy);
        let w = x0 * y1 - x1 * y0;
        a2 += w;
        mx += (x0 + x1) * w;
        my += (y0 + y1) * w;
        length += js::hypot2(q[0] - p[0], q[1] - p[1]);
        bx[0] = js::min(bx[0], p[0]);
        bx[1] = js::min(bx[1], p[1]);
        bx[2] = js::max(bx[2], p[0]);
        bx[3] = js::max(bx[3], p[1]);
    }
    let area = a2 / 2.0;
    (area, mx / 6.0 + ox * area, my / 6.0 + oy * area, length, bx)
}

/// `inside(p, pts)`: the even-odd rule.
fn inside(p: P2, pts: &[P2]) -> bool {
    let mut odd = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
            odd = !odd;
        }
        j = i;
    }
    odd
}

/// `sliceHeights(from, to, step)`: the heights of a table (at most `MAX_ROWS`).
pub fn slice_heights(from: f64, to: f64, step: f64) -> Result<Vec<f64>, String> {
    if ![from, to, step].iter().all(|x| x.is_finite()) || !(step > 0.0) || to < from {
        return Err(t("slice.err.table", &[]));
    }
    let n = ((to - from) / step + 1e-9).floor() + 1.0;
    if n > MAX_ROWS as f64 {
        return Err(t("slice.err.rows", &[("n", F::N(MAX_ROWS as f64))]));
    }
    Ok((0..(n as usize)).map(|i| from + i as f64 * step).collect())
}
