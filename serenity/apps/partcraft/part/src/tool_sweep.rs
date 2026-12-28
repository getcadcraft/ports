//! tool-sweep.js (0.17.0): the solid a flat, ball-end, bull-nose or plain ball tool leaves along a path, written as plain
//! topology (planes, cylinders, cones, spheres, tori and spline surfaces bounded by lines, circles and splines).
//!
//! The tool is a body of revolution about the upright axis: a flat floor of radius `a`, a round corner of radius `c`
//! (R = a + c), a straight shank up to `top`. A plain ball (`sphere`) is a sphere about its centre. Straight moves,
//! level arcs, sloped arcs, helices and splines each give one body or several (`path_pieces`); overlapping level passes
//! of one height are one body per separate region (`level_region` for a flat tool, `ridge_region` for a round one).
//! Every function follows the JavaScript's order of operations so the numbers agree; refusals are `SweepRefuse(code)`.
//!
//! Not carried over: the `retry(k)` closure of a `ridge_region` body (a JS closure; call `ridge_region_shift` with the
//! shift instead, `Topo::retry` says whether the JS gave the body one).

#![allow(clippy::too_many_arguments)]

use crate::js;
use crate::vec::{V3, add, cross, dot, len, mul, norm, sub};
use cc_m3d::nurbs_basis::{basis_funs, find_span};
use cc_m3d::nurbs_vec::solve as solve_rows;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

type P2 = [f64; 2];
const PI: f64 = std::f64::consts::PI;
const Z: V3 = [0.0, 0.0, 1.0];

/// `SweepRefuse(code)`: a sweep this file does not write (`kind`, `diameter`, `corner`, `top`, `tight`, `fit`, `empty`,
/// `solve`, `open_loop`, `shape`).
#[derive(Clone, Debug, PartialEq)]
pub struct SweepRefuse {
    pub code: String,
}
impl SweepRefuse {
    /// `'tool sweep: ' + code`, the JS error's message.
    pub fn message(&self) -> String {
        format!("tool sweep: {}", self.code)
    }
}
pub type R<T> = Result<T, SweepRefuse>;
fn refuse<T>(code: &str) -> R<T> {
    Err(SweepRefuse { code: code.to_string() })
}

pub const FIT_TOL: f64 = 0.001;
pub const KINDS: [&str; 4] = ["flat", "ball", "bull", "sphere"];

fn at(o: V3, terms: &[(f64, V3)]) -> V3 {
    let mut p = o;
    for (k, v) in terms {
        p = add(p, mul(*v, *k));
    }
    p
}
fn hyp(p: P2, q: P2) -> f64 {
    js::hypot2(p[0] - q[0], p[1] - q[1])
}
fn neg(v: V3) -> V3 {
    mul(v, -1.0)
}
fn min_of(a: f64, b: f64) -> f64 {
    js::min(a, b)
}
fn max_of(a: f64, b: f64) -> f64 {
    js::max(a, b)
}
fn clamp11(x: f64) -> f64 {
    js::max(-1.0, js::min(1.0, x))
}

// ------------------------------------------------------------------------------------------------ the tool

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Flat,
    Ball,
    Bull,
    Sphere,
}
/// The tool as asked for: `{ kind, d, cornerR }` (`corner_r` NaN when absent).
#[derive(Clone, Debug)]
pub struct Tool {
    pub kind: String,
    pub d: f64,
    pub corner_r: f64,
}
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub kind: Kind,
    pub r: f64,
    pub a: f64,
    pub c: f64,
}

pub fn tool_shape(tool: &Tool) -> R<Shape> {
    let r = tool.d / 2.0;
    if !KINDS.contains(&tool.kind.as_str()) {
        return refuse("kind");
    }
    if !(r > 0.0) || !r.is_finite() {
        return refuse("diameter");
    }
    match tool.kind.as_str() {
        "flat" => return Ok(Shape { kind: Kind::Flat, r, a: r, c: 0.0 }),
        "ball" => return Ok(Shape { kind: Kind::Ball, r, a: 0.0, c: r }),
        "sphere" => return Ok(Shape { kind: Kind::Sphere, r, a: 0.0, c: r }),
        _ => {}
    }
    let c = tool.corner_r;
    if !(c > 0.0) || c > r + 1e-9 {
        return refuse("corner");
    }
    if (c - r).abs() <= 1e-9 {
        return Ok(Shape { kind: Kind::Ball, r, a: 0.0, c: r });
    }
    Ok(Shape { kind: Kind::Bull, r, a: r - c, c })
}

pub fn tool_volume(tool: &Tool, top: f64) -> R<f64> {
    let s = tool_shape(tool)?;
    let (r, a, c) = (s.r, s.a, s.c);
    if s.kind == Kind::Sphere {
        return Ok(4.0 / 3.0 * PI * r.powi(3));
    }
    let corner = if c > 0.0 { PI * a * a * c + (PI * c * c / 4.0) * 2.0 * PI * a + 2.0 / 3.0 * PI * c.powi(3) } else { 0.0 };
    Ok(corner + PI * r * r * (top - c))
}

// ------------------------------------------------------------------------------------------------ topology records

#[derive(Clone, Debug)]
pub struct BsData {
    pub deg: usize,
    pub knots: Vec<f64>,
    pub cps: Vec<V3>,
    pub w: Option<Vec<f64>>,
}
#[derive(Clone, Debug)]
pub enum Curve {
    Line { p: V3, q: V3 },
    Arc { c: V3, x: V3, y: V3, r: f64, t0: f64, t1: f64 },
    Bs(BsData),
    Ell { c: V3, x: V3, y: V3, a: f64, b: f64, t0: f64, t1: f64 },
}
fn line_c(p: V3, q: V3) -> Curve {
    Curve::Line { p, q }
}
fn arc_c(c: V3, x: V3, y: V3, r: f64, t0: f64, t1: f64) -> Curve {
    Curve::Arc { c, x, y, r, t0, t1 }
}
fn ell_c(c: V3, x: V3, y: V3, a: f64, b: f64, t0: f64, t1: f64) -> Curve {
    Curve::Ell { c, x, y, a, b, t0, t1 }
}
fn bs_c(d: &BsData) -> Curve {
    Curve::Bs(d.clone())
}
fn arc_at(c: V3, x: V3, y: V3, r: f64, t: f64) -> V3 {
    at(c, &[(r * js::cos(t), x), (r * js::sin(t), y)])
}

/// `bsPoint(deg, knots, cps, w, u)`.
pub fn bs_point(deg: usize, knots: &[f64], cps: &[V3], w: Option<&[f64]>, u: f64) -> V3 {
    let n = cps.len().saturating_sub(1);
    let span = find_span(n, deg, u, knots);
    let nb = basis_funs(span, u, deg, knots);
    let (mut x, mut y, mut z, mut s) = (0.0, 0.0, 0.0, 0.0);
    for j in 0..=deg {
        let i = (span + j).wrapping_sub(deg);
        let (Some(p), Some(b)) = (cps.get(i), nb.get(j)) else { continue };
        let wi = match w {
            Some(w) => w.get(i).copied().unwrap_or(f64::NAN),
            None => 1.0,
        };
        let k = b * wi;
        x += p[0] * k;
        y += p[1] * k;
        z += p[2] * k;
        s += k;
    }
    [x / s, y / s, z / s]
}
fn curve_point(e: &Curve, f: f64) -> V3 {
    match e {
        Curve::Line { p, q } => add(*p, mul(sub(*q, *p), f)),
        Curve::Arc { c, x, y, r, t0, t1 } => arc_at(*c, *x, *y, *r, t0 + (t1 - t0) * f),
        Curve::Ell { c, x, y, a, b, t0, t1 } => {
            let t = t0 + (t1 - t0) * f;
            at(*c, &[(a * js::cos(t), *x), (b * js::sin(t), *y)])
        }
        Curve::Bs(d) => {
            let a = d.knots.first().copied().unwrap_or(0.0);
            let b = d.knots.last().copied().unwrap_or(0.0);
            bs_point(d.deg, &d.knots, &d.cps, d.w.as_deref(), a + (b - a) * f)
        }
    }
}

#[derive(Clone, Debug)]
pub enum Surface {
    Plane { o: V3, x: V3, y: V3, n: V3 },
    Cylinder { o: V3, x: V3, y: V3, z: V3, r: f64 },
    Sphere { o: V3, x: V3, y: V3, z: V3, r: f64 },
    Torus { o: V3, x: V3, y: V3, z: V3, big: f64, r: f64 },
    Nurbs { du: usize, dv: usize, nu: usize, nv: usize, ku: Vec<f64>, kv: Vec<f64>, cps: Vec<f64>, w: Option<Vec<f64>> },
}
fn any_perp(n: V3) -> V3 {
    norm(cross(n, if n[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }))
}
fn plane(o: V3, n: V3) -> Surface {
    let x = any_perp(n);
    Surface::Plane { o, x, y: cross(n, x), n }
}
fn cyl(o: V3, z: V3, r: f64, x: V3) -> Surface {
    Surface::Cylinder { o, x, y: cross(z, x), z, r }
}
fn sph(o: V3, r: f64, z: V3, x: V3) -> Surface {
    Surface::Sphere { o, x, y: cross(z, x), z, r }
}
fn tor(o: V3, z: V3, big: f64, r: f64, x: V3) -> Surface {
    Surface::Torus { o, x, y: cross(z, x), z, big, r }
}

#[derive(Clone, Debug)]
pub enum EdgeCurve {
    Line { p: V3, d: V3 },
    Circle { c: V3, x: V3, y: V3, a: f64, b: f64 },
    Ellipse { c: V3, x: V3, y: V3, a: f64, b: f64 },
    Nurbs { degree: usize, knots: Vec<f64>, cps: Vec<f64>, w: Option<Vec<f64>> },
}
#[derive(Clone, Debug)]
pub struct Edge {
    pub c: EdgeCurve,
    pub t: [f64; 2],
    pub v: [usize; 2],
}
#[derive(Clone, Debug)]
pub struct Face {
    pub name: String,
    pub s: Surface,
    pub out: f64,
    pub loops: Vec<Vec<i64>>,
}
/// The plain topology both exact engines read (`krn.topo`), plus the placement and flags the sweep adds.
#[derive(Clone, Debug)]
pub struct Topo {
    pub vertices: Vec<V3>,
    pub edges: Vec<Edge>,
    pub faces: Vec<Face>,
    pub min: V3,
    pub max: V3,
    pub place: Option<[f64; 16]>,
    pub ridge: bool,
    /// The JS gave this body a `retry(k)` closure (a `ridge_region` body written about the first origin).
    pub retry: bool,
}

fn box_of(vertices: &[V3], edges: &[Edge], faces: &[&Face]) -> (V3, V3) {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut put = |p: V3, r: f64| {
        for k in 0..3 {
            min[k] = js::min(min[k], p[k] - r);
            max[k] = js::max(max[k], p[k] + r);
        }
    };
    for p in vertices {
        put(*p, 0.0);
    }
    for e in edges {
        if let EdgeCurve::Circle { c, a, .. } = &e.c {
            put(*c, *a);
        }
    }
    for f in faces {
        match &f.s {
            Surface::Sphere { o, r, .. } => put(*o, *r),
            Surface::Torus { o, big, r, .. } => put(*o, big + r),
            _ => {}
        }
    }
    (min, max)
}

fn num(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}
fn v3j(v: V3) -> Value {
    json!([num(v[0]), num(v[1]), num(v[2])])
}
fn arrj(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|x| num(*x)).collect())
}
impl Topo {
    /// The topology as the JS object `JSON.stringify` would write it.
    pub fn to_json(&self) -> Value {
        let edges: Vec<Value> = self
            .edges
            .iter()
            .map(|e| {
                let c = match &e.c {
                    EdgeCurve::Line { p, d } => json!({"kind": "line", "p": v3j(*p), "d": v3j(*d)}),
                    EdgeCurve::Circle { c, x, y, a, b } => {
                        json!({"kind": "circle", "c": v3j(*c), "x": v3j(*x), "y": v3j(*y), "a": num(*a), "b": num(*b)})
                    }
                    EdgeCurve::Ellipse { c, x, y, a, b } => {
                        json!({"kind": "ellipse", "c": v3j(*c), "x": v3j(*x), "y": v3j(*y), "a": num(*a), "b": num(*b)})
                    }
                    EdgeCurve::Nurbs { degree, knots, cps, w } => {
                        let mut o = json!({"kind": "nurbs", "degree": degree, "knots": arrj(knots), "cps": arrj(cps)});
                        if let (Some(w), Some(m)) = (w, o.as_object_mut()) {
                            m.insert("w".into(), arrj(w));
                        }
                        o
                    }
                };
                json!({"c": c, "t": arrj(&e.t), "v": e.v})
            })
            .collect();
        let faces: Vec<Value> = self
            .faces
            .iter()
            .map(|f| {
                let s = match &f.s {
                    Surface::Plane { o, x, y, n } => json!({"kind": "plane", "o": v3j(*o), "x": v3j(*x), "y": v3j(*y), "n": v3j(*n)}),
                    Surface::Cylinder { o, x, y, z, r } => json!({"kind": "cylinder", "o": v3j(*o), "x": v3j(*x), "y": v3j(*y), "z": v3j(*z), "r": num(*r)}),
                    Surface::Sphere { o, x, y, z, r } => json!({"kind": "sphere", "o": v3j(*o), "x": v3j(*x), "y": v3j(*y), "z": v3j(*z), "r": num(*r)}),
                    Surface::Torus { o, x, y, z, big, r } => json!({"kind": "torus", "o": v3j(*o), "x": v3j(*x), "y": v3j(*y), "z": v3j(*z), "R": num(*big), "r": num(*r)}),
                    Surface::Nurbs { du, dv, nu, nv, ku, kv, cps, w } => {
                        let mut o = json!({"kind": "nurbs", "du": du, "dv": dv, "nu": nu, "nv": nv, "ku": arrj(ku), "kv": arrj(kv), "cps": arrj(cps)});
                        if let (Some(w), Some(m)) = (w, o.as_object_mut()) {
                            m.insert("w".into(), arrj(w));
                        }
                        o
                    }
                };
                json!({"name": f.name, "s": s, "out": num(f.out), "loops": f.loops})
            })
            .collect();
        let mut o = json!({
            "vertices": self.vertices.iter().map(|v| v3j(*v)).collect::<Vec<_>>(),
            "edges": edges, "faces": faces,
            "box": {"min": v3j(self.min), "max": v3j(self.max)},
        });
        if let Some(m) = o.as_object_mut() {
            if let Some(p) = &self.place {
                m.insert("place".into(), arrj(p));
            }
            if self.ridge {
                m.insert("ridge".into(), json!(true));
            }
        }
        o
    }
}

// ------------------------------------------------------------------------------------------------ curves and the welder

struct Rec {
    a: usize,
    b: usize,
    m: V3,
    e: Curve,
}
/// A closed shell written face by face: vertices and edges that are the same place are the same record.
struct Shell {
    eps: f64,
    vertices: Vec<V3>,
    edges: Vec<Edge>,
    recs: Vec<Rec>,
    faces: Vec<Face>,
    grid: HashMap<(i64, i64, i64), Vec<usize>>,
}
impl Shell {
    fn new(eps: f64) -> Shell {
        Shell { eps, vertices: vec![], edges: vec![], recs: vec![], faces: vec![], grid: HashMap::new() }
    }
    fn vtx(&mut self, p: V3) -> usize {
        let q = [js::round(p[0] / 1e-3) as i64, js::round(p[1] / 1e-3) as i64, js::round(p[2] / 1e-3) as i64];
        for i in -1..=1 {
            for j in -1..=1 {
                for k in -1..=1 {
                    if let Some(list) = self.grid.get(&(q[0] + i, q[1] + j, q[2] + k)) {
                        for &n in list {
                            if len(sub(self.vertices[n], p)) < self.eps {
                                return n;
                            }
                        }
                    }
                }
            }
        }
        self.vertices.push(p);
        let n = self.vertices.len() - 1;
        self.grid.entry((q[0], q[1], q[2])).or_default().push(n);
        n
    }
    fn edge(&mut self, e: &Curve) -> i64 {
        let p = curve_point(e, 0.0);
        let q = curve_point(e, 1.0);
        let m = curve_point(e, 0.5);
        if len(sub(p, q)) < self.eps && len(sub(p, m)) < self.eps {
            return 0;
        }
        let a = self.vtx(p);
        let b = self.vtx(q);
        for (i, r) in self.recs.iter().enumerate() {
            if ((r.a == a && r.b == b) || (r.a == b && r.b == a)) && len(sub(r.m, m)) < 2e-5 {
                let i = i as i64;
                return if r.a == a && a != b { i + 1 } else { -(i + 1) };
            }
        }
        let (c, t) = match e {
            Curve::Line { .. } => {
                let d = sub(self.vertices[b], self.vertices[a]);
                let l = len(d);
                (EdgeCurve::Line { p: self.vertices[a], d: mul(d, 1.0 / l) }, [0.0, l])
            }
            Curve::Arc { c, x, y, r, t0, t1 } => (EdgeCurve::Circle { c: *c, x: *x, y: *y, a: *r, b: *r }, [*t0, *t1]),
            Curve::Ell { c, x, y, a, b, t0, t1 } => (EdgeCurve::Ellipse { c: *c, x: *x, y: *y, a: *a, b: *b }, [*t0, *t1]),
            Curve::Bs(d) => (
                EdgeCurve::Nurbs {
                    degree: d.deg,
                    knots: d.knots.clone(),
                    cps: d.cps.iter().flat_map(|p| p.iter().copied()).collect(),
                    w: d.w.clone(),
                },
                [d.knots.first().copied().unwrap_or(0.0), d.knots.last().copied().unwrap_or(0.0)],
            ),
        };
        self.edges.push(Edge { c, t, v: [a, b] });
        self.recs.push(Rec { a, b, m, e: e.clone() });
        self.edges.len() as i64
    }
    fn pts(&self, ce: i64) -> Vec<V3> {
        let r = &self.recs[(ce.unsigned_abs() as usize) - 1];
        (0..8).map(|i| curve_point(&r.e, if ce > 0 { i as f64 / 8.0 } else { 1.0 - i as f64 / 8.0 })).collect()
    }
    fn ends(&self, ce: i64) -> [usize; 2] {
        let e = &self.edges[(ce.unsigned_abs() as usize) - 1];
        if ce > 0 { e.v } else { [e.v[1], e.v[0]] }
    }
    fn chain(&self, list: &[i64]) -> R<Vec<Vec<i64>>> {
        let mut left: Vec<i64> = list.iter().copied().filter(|c| *c != 0).collect();
        let mut loops = vec![];
        while !left.is_empty() {
            let first_ce = left.remove(0);
            let mut lp = vec![first_ce];
            let first = self.ends(first_ce)[0];
            let mut end = self.ends(first_ce)[1];
            while end != first {
                let mut flip = false;
                let mut i = left.iter().position(|ce| self.ends(*ce)[0] == end);
                if i.is_none() {
                    i = left.iter().position(|ce| self.ends(*ce)[1] == end);
                    flip = true;
                }
                let Some(i) = i else { return refuse("open_loop") };
                let ce = if flip { -left[i] } else { left[i] };
                left.remove(i);
                lp.push(ce);
                end = self.ends(ce)[1];
            }
            loops.push(lp);
        }
        Ok(loops)
    }
    fn area(&self, lp: &[i64]) -> V3 {
        let p: Vec<V3> = lp.iter().flat_map(|c| self.pts(*c)).collect();
        let mut s = [0.0, 0.0, 0.0];
        for q in &p {
            s = add(s, *q);
        }
        let o = mul(s, 1.0 / p.len() as f64);
        let mut n = [0.0, 0.0, 0.0];
        for i in 0..p.len() {
            n = add(n, cross(sub(p[i], o), sub(p[(i + 1) % p.len()], o)));
        }
        n
    }
    /// One face: `out` +1 / −1, `n_out` the outward direction about the middle (turns the loops).
    fn face(&mut self, name: &str, s: Surface, out: f64, n_out: V3, curves: &[Curve], holes: &[Vec<Curve>]) -> R<()> {
        let ids: Vec<i64> = curves.iter().map(|c| self.edge(c)).collect();
        let outer = self.chain(&ids)?;
        if outer.is_empty() {
            return Ok(());
        }
        let turn = |sh: &Shell, lp: Vec<i64>, sign: f64| -> Vec<i64> {
            if dot(sh.area(&lp), n_out) * sign < 0.0 { lp.iter().rev().map(|e| -e).collect() } else { lp }
        };
        let mut loops: Vec<Vec<i64>> = outer.into_iter().map(|l| turn(self, l, 1.0)).collect();
        for h in holes {
            let ids: Vec<i64> = h.iter().map(|c| self.edge(c)).collect();
            for l in self.chain(&ids)? {
                loops.push(turn(self, l, -1.0));
            }
        }
        self.faces.push(Face { name: name.to_string(), s, out, loops });
        Ok(())
    }
    fn plane_face(&mut self, name: &str, o: V3, n: V3, curves: &[Curve], holes: &[Vec<Curve>]) -> R<()> {
        self.face(name, plane(o, n), 1.0, n, curves, holes)
    }
    fn topo(&self) -> Topo {
        let fs: Vec<&Face> = self.faces.iter().filter(|f| !matches!(f.s, Surface::Torus { .. })).collect();
        let (min, max) = box_of(&self.vertices, &self.edges, &fs);
        Topo {
            vertices: self.vertices.clone(),
            edges: self.edges.clone(),
            faces: self.faces.clone(),
            min,
            max,
            place: None,
            ridge: false,
            retry: false,
        }
    }
}

// ------------------------------------------------------------------------------------------------ surfaces

/// A circular arc of up to half a turn as a rational quadratic.
pub fn arc_bs(c: V3, x: V3, y: V3, r: f64, t0: f64, t1: f64) -> BsData {
    let n = js::max(1.0, ((t1 - t0).abs() / (PI / 2.0) - 1e-9).ceil()) as usize;
    let h = (t1 - t0) / n as f64;
    let w1 = js::cos(h / 2.0);
    let mut cps = vec![arc_at(c, x, y, r, t0)];
    let mut w = vec![1.0];
    let mut knots = vec![0.0, 0.0, 0.0];
    for i in 0..n {
        let a = t0 + h * i as f64;
        let mid = a + h / 2.0;
        cps.push(at(c, &[(r * js::cos(mid) / w1, x), (r * js::sin(mid) / w1, y)]));
        cps.push(arc_at(c, x, y, r, a + h));
        w.push(w1);
        w.push(1.0);
        if i + 1 < n {
            knots.push((i + 1) as f64 / n as f64);
            knots.push((i + 1) as f64 / n as f64);
        }
    }
    knots.extend_from_slice(&[1.0, 1.0, 1.0]);
    BsData { deg: 2, knots, cps, w: Some(w) }
}
/// The surface swept from curve g by the straight move d: u along the curve, v along the move.
pub fn drawn(g: &BsData, d: V3) -> Surface {
    Surface::Nurbs {
        du: g.deg,
        dv: 1,
        nu: g.cps.len(),
        nv: 2,
        ku: g.knots.clone(),
        kv: vec![0.0, 0.0, 1.0, 1.0],
        cps: g.cps.iter().flat_map(|p| p.iter().copied().chain(add(*p, d))).collect(),
        w: g.w.as_ref().map(|w| w.iter().flat_map(|v| [*v, *v]).collect()),
    }
}
fn basis_at(knots: &[f64], deg: usize, n: usize, u: f64) -> Vec<(usize, f64)> {
    let span = find_span(n.saturating_sub(1), deg, u, knots);
    basis_funs(span, u, deg, knots).into_iter().enumerate().map(|(k, v)| ((span + k).wrapping_sub(deg), v)).collect()
}
/// +1 when the natural normal of a spline surface at its middle points along n.
pub fn nurbs_side(s: &Surface, n: V3) -> f64 {
    let Surface::Nurbs { du, dv, nu, nv, ku, kv, cps, w } = s else { return 1.0 };
    let p_at = |i: usize, j: usize| -> V3 {
        let b = (i * nv + j) * 3;
        [cps.get(b).copied().unwrap_or(f64::NAN), cps.get(b + 1).copied().unwrap_or(f64::NAN), cps.get(b + 2).copied().unwrap_or(f64::NAN)]
    };
    let point = |u: f64, v: f64| -> V3 {
        let mut rows = vec![];
        let mut ws = vec![];
        for i in 0..*nu {
            let mut p = [0.0, 0.0, 0.0];
            let mut wsum = 0.0;
            for (j, b) in basis_at(kv, *dv, *nv, v) {
                let wv = match w {
                    Some(w) => w.get(i * nv + j).copied().unwrap_or(f64::NAN),
                    None => 1.0,
                };
                p = add(p, mul(p_at(i, j), b * wv));
                wsum += b * wv;
            }
            rows.push(mul(p, 1.0 / wsum));
            ws.push(wsum);
        }
        bs_point(*du, ku, &rows, Some(&ws), u)
    };
    let mid = |a: &Vec<f64>| (a[0] + a[a.len() - 1]) / 2.0;
    let (um, vm, e) = (mid(ku), mid(kv), 1e-5);
    let eu = e * (ku[ku.len() - 1] - ku[0]);
    let ev = e * (kv[kv.len() - 1] - kv[0]);
    let su = sub(point(um + eu, vm), point(um - eu, vm));
    let sv = sub(point(um, vm + ev), point(um, vm - ev));
    if dot(cross(su, sv), n) >= 0.0 { 1.0 } else { -1.0 }
}

// ------------------------------------------------------------------------------------------------ the tool

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub x: V3,
    pub y: V3,
}
/// The horizontal frame of a heading: X forward, Y to the left, Z up.
pub fn frame_of(dir: V3) -> Frame {
    let x = norm([dir[0], dir[1], 0.0]);
    Frame { x, y: cross(Z, x) }
}

/// Half the upright tool at tip P: side +1 the half ahead of the heading, −1 the half behind.
fn half_tool(s: &mut Shell, t: &Shape, p: V3, f: Frame, top: f64, side: f64, tag: &str) -> R<()> {
    let (a, c, r) = (t.a, t.c, t.r);
    let (x, y) = (f.x, f.y);
    let h0 = -PI / 2.0 + if side < 0.0 { PI } else { 0.0 };
    let h1 = h0 + PI;
    let pc = at(p, &[(c, Z)]);
    let pt = at(p, &[(top, Z)]);
    let back = mul(x, side);
    let semi = |z: f64, rr: f64| arc_c(at(p, &[(z, Z)]), x, y, rr, h0, h1);
    let merid = |sv: f64| arc_c(at(p, &[(sv * a, y), (c, Z)]), mul(y, sv), Z, c, -PI / 2.0, 0.0);
    let wall = |sv: f64| line_c(at(pc, &[(sv * r, y)]), at(pt, &[(sv * r, y)]));
    let hm = (h0 + h1) / 2.0;
    let lower = if a > 0.0 && c > 0.0 { vec![arc_c(pc, x, y, r, h0, hm), arc_c(pc, x, y, r, hm, h1)] } else { vec![semi(c, r)] };
    let mut cs = lower;
    cs.extend([wall(1.0), semi(top, r), wall(-1.0)]);
    s.face(&format!("{tag}.shank"), cyl(p, Z, r, x), 1.0, back, &cs, &[])?;
    s.plane_face(&format!("{tag}.top"), pt, Z, &[semi(top, r), line_c(pt, at(pt, &[(r, y)])), line_c(pt, at(pt, &[(-r, y)]))], &[])?;
    let half = |rr: f64| vec![arc_c(p, x, y, rr, h0, hm), arc_c(p, x, y, rr, hm, h1)];
    if a > 0.0 {
        let mut cs = if c > 0.0 { half(a) } else { vec![semi(0.0, a)] };
        cs.extend([line_c(p, at(p, &[(a, y)])), line_c(p, at(p, &[(-a, y)]))]);
        s.plane_face(&format!("{tag}.floor"), p, neg(Z), &cs, &[])?;
    }
    if c > 0.0 {
        if a > 0.0 {
            let q = |z: f64, rr: f64, s0: f64, s1: f64| arc_c(at(p, &[(z, Z)]), x, y, rr, s0, s1);
            let mid = add(mul(x, js::cos(hm)), mul(y, js::sin(hm)));
            let cm = arc_c(at(p, &[(a, mid), (c, Z)]), mid, Z, c, -PI / 2.0, 0.0);
            let spans = [(h0, hm, if side > 0.0 { -1.0 } else { 1.0 }, "a"), (hm, h1, if side > 0.0 { 1.0 } else { -1.0 }, "b")];
            for (s0, s1, sv, k) in spans {
                let om = (s0 + s1) / 2.0;
                let out = add(mul(x, js::cos(om)), mul(y, js::sin(om)));
                s.face(
                    &format!("{tag}.corner:{k}"),
                    tor(pc, Z, a, c, neg(out)),
                    1.0,
                    add(out, neg(Z)),
                    &[q(c, r, s0, s1), q(0.0, a, s0, s1), merid(sv), cm.clone()],
                    &[],
                )?;
            }
        } else {
            s.face(&format!("{tag}.corner"), sph(pc, c, y, back), 1.0, add(back, neg(Z)), &[semi(c, r), merid(1.0), merid(-1.0)], &[])?;
        }
    }
    Ok(())
}

/// One half of the upright section: floor radius, corner arc, wall and top radius.
#[derive(Clone, Debug)]
pub struct HalfCurves {
    pub floor: Option<Curve>,
    pub corner: Option<Curve>,
    pub wall: Curve,
    pub top: Curve,
}
/// The upright section at tip P across the heading: the floor radii, corner arcs, walls and top radii of both halves
/// (left, right). Not called by the JS module itself.
pub fn section_curves(t: &Shape, p: V3, f: Frame, top: f64) -> (HalfCurves, HalfCurves) {
    let (a, c, r) = (t.a, t.c, t.r);
    let y = f.y;
    let pt = at(p, &[(top, Z)]);
    let half = |sv: f64| HalfCurves {
        floor: if a > 0.0 { Some(line_c(p, at(p, &[(sv * a, y)]))) } else { None },
        corner: if c > 0.0 { Some(arc_c(at(p, &[(sv * a, y), (c, Z)]), mul(y, sv), Z, c, -PI / 2.0, 0.0)) } else { None },
        wall: line_c(at(p, &[(sv * r, y), (c, Z)]), at(pt, &[(sv * r, y)])),
        top: line_c(pt, at(pt, &[(sv * r, y)])),
    };
    (half(1.0), half(-1.0))
}
impl Curve {
    /// The curve record as the JS writes it (`{ k: 'line' | 'arc' | 'bs' | 'ell', ... }`).
    pub fn to_json(&self) -> Value {
        match self {
            Curve::Line { p, q } => json!({"k": "line", "p": v3j(*p), "q": v3j(*q)}),
            Curve::Arc { c, x, y, r, t0, t1 } => {
                json!({"k": "arc", "c": v3j(*c), "x": v3j(*x), "y": v3j(*y), "r": num(*r), "t0": num(*t0), "t1": num(*t1)})
            }
            Curve::Ell { c, x, y, a, b, t0, t1 } => {
                json!({"k": "ell", "c": v3j(*c), "x": v3j(*x), "y": v3j(*y), "a": num(*a), "b": num(*b), "t0": num(*t0), "t1": num(*t1)})
            }
            Curve::Bs(d) => {
                json!({"k": "bs", "deg": d.deg, "knots": arrj(&d.knots), "cps": d.cps.iter().map(|p| v3j(*p)).collect::<Vec<_>>(), "w": d.w.as_ref().map_or(Value::Null, |w| arrj(w))})
            }
        }
    }
}

// ------------------------------------------------------------------------------------------------ a level run of lines and arcs

#[derive(Clone, Debug)]
pub struct ArcInfo {
    pub o: V3,
    pub rho: f64,
    pub sg: f64,
    pub ang: f64,
}
/// A segment of a level run: `{ p, q, t0, t1 (headings), len, arc? }`.
#[derive(Clone, Debug)]
pub struct Seg {
    pub p: V3,
    pub q: V3,
    pub t0: V3,
    pub t1: V3,
    pub len: f64,
    pub arc: Option<ArcInfo>,
}
pub fn turn_of(t1: V3, t2: V3) -> f64 {
    js::atan2(t1[0] * t2[1] - t1[1] * t2[0], t1[0] * t2[0] + t1[1] * t2[1])
}

struct HalfSec {
    floor: Option<Curve>,
    corner: Option<Curve>,
    wall: Curve,
    top: Curve,
    p: V3,
    m: V3,
}
impl HalfSec {
    fn at(&self, d: f64, h: f64) -> V3 {
        at(self.p, &[(d, self.m), (h, Z)])
    }
}

/// One body for a run of level moves at one height.
fn level_run(t: &Shape, segs: &[Seg], closed: bool, top: f64, tag: &str) -> R<Topo> {
    let mut s = Shell::new(2e-6);
    let (a, c, r) = (t.a, t.c, t.r);
    let z = segs[0].p[2];
    let h = top - z;
    let n = segs.len();
    if !(h > c + 1e-6) {
        return refuse("top");
    }
    let turn_after: Vec<f64> =
        segs.iter().enumerate().map(|(i, g)| if i == n - 1 && !closed { 0.0 } else { turn_of(g.t1, segs[(i + 1) % n].t0) }).collect();
    let half = |p: V3, tv: V3, side: f64, lean: f64| -> HalfSec {
        let f = frame_of(tv);
        let out = mul(f.y, side);
        let m = at(out, &[(lean, f.x)]);
        let pt = |d: f64, hh: f64| at(p, &[(d, m), (hh, Z)]);
        let k = len(m);
        HalfSec {
            floor: if a > 0.0 { Some(line_c(p, pt(a, 0.0))) } else { None },
            corner: if c > 0.0 {
                Some(if lean != 0.0 {
                    ell_c(at(p, &[(a, m), (c, Z)]), mul(m, 1.0 / k), Z, c * k, c, -PI / 2.0, 0.0)
                } else {
                    arc_c(pt(a, c), out, Z, c, -PI / 2.0, 0.0)
                })
            } else {
                None
            },
            wall: line_c(pt(r, c), pt(r, h)),
            top: line_c(at(p, &[(h, Z)]), pt(r, h)),
            p,
            m,
        }
    };
    let lean_of = |turn: f64, side: f64, end: bool| -> f64 {
        if turn.abs() > 1e-7 && js::sign(turn) == side { (if end { -1.0 } else { 1.0 }) * js::tan(turn.abs() / 2.0) } else { 0.0 }
    };
    if !closed {
        half_tool(&mut s, t, segs[0].p, frame_of(segs[0].t0), h, -1.0, &format!("{tag}.start"))?;
        half_tool(&mut s, t, segs[n - 1].q, frame_of(segs[n - 1].t1), h, 1.0, &format!("{tag}.end"))?;
    }
    for (i, g) in segs.iter().enumerate() {
        let before = if i == 0 { if closed { turn_after[n - 1] } else { 0.0 } } else { turn_after[i - 1] };
        let after = turn_after[i];
        let nm = format!("{tag}.s{i}");
        let mut ends: Vec<(HalfSec, HalfSec)> = vec![];
        for side in [1.0, -1.0] {
            let s0 = half(g.p, g.t0, side, lean_of(before, side, false));
            let s1 = half(g.q, g.t1, side, lean_of(after, side, true));
            ends.push((s0, s1));
        }
        let rail = |si: usize, side: f64, d: f64, hh: f64| -> Curve {
            let (s0, s1) = &ends[si];
            match &g.arc {
                None => line_c(s0.at(d, hh), s1.at(d, hh)),
                Some(ar) => {
                    let x = norm(sub(g.p, ar.o));
                    let y = mul(cross(Z, x), ar.sg);
                    let rr = ar.rho - side * ar.sg * d;
                    arc_c(at(ar.o, &[(hh, Z)]), x, y, rr, 0.0, ar.ang)
                }
            }
        };
        let mid = g.arc.as_ref().map(|ar| {
            let x = norm(sub(g.p, ar.o));
            norm(add(mul(x, js::cos(ar.ang / 2.0)), mul(mul(cross(Z, x), ar.sg), js::sin(ar.ang / 2.0))))
        });
        for (si, side) in [(0usize, 1.0), (1usize, -1.0)] {
            let (s0, s1) = &ends[si];
            let away = match &g.arc {
                Some(ar) => -side * ar.sg,
                None => 0.0,
            };
            let out = match (&g.arc, mid) {
                (Some(_), Some(m)) => mul(m, away),
                _ => mul(frame_of(g.t0).y, side),
            };
            let curves = |u: &Curve, v: &Curve, d0: f64, h0: f64, d1: f64, h1: f64| {
                vec![u.clone(), rail(si, side, d1, h1), v.clone(), rail(si, side, d0, h0)]
            };
            let wall = curves(&s0.wall, &s1.wall, r, c, r, h);
            match &g.arc {
                None => s.plane_face(&format!("{nm}.wall:{side}"), s0.at(r, c), out, &wall, &[])?,
                Some(ar) => s.face(
                    &format!("{nm}.wall:{side}"),
                    cyl(ar.o, mul(Z, ar.sg), ar.rho + away * r, norm(sub(g.p, ar.o))),
                    away,
                    out,
                    &wall,
                    &[],
                )?,
            }
            if c > 0.0 && a > 0.0 {
                let (Some(c0), Some(c1)) = (&s0.corner, &s1.corner) else { return refuse("shape") };
                let round = curves(c0, c1, a, 0.0, r, c);
                let n_out = add(out, neg(Z));
                match &g.arc {
                    None => s.face(
                        &format!("{nm}.round:{side}"),
                        cyl(at(g.p, &[(side * a, frame_of(g.t0).y), (c, Z)]), g.t0, c, any_perp(g.t0)),
                        1.0,
                        n_out,
                        &round,
                        &[],
                    )?,
                    Some(ar) => {
                        let m = mid.unwrap_or(Z);
                        s.face(
                            &format!("{nm}.round:{side}"),
                            tor(at(ar.o, &[(c, Z)]), mul(Z, ar.sg), ar.rho + away * a, c, neg(m)),
                            1.0,
                            n_out,
                            &round,
                            &[],
                        )?
                    }
                }
            }
        }
        let (l0, l1) = (&ends[0].0, &ends[0].1);
        let (r0, r1) = (&ends[1].0, &ends[1].1);
        if c > 0.0 && !(a > 0.0) {
            let (Some(a0), Some(b0), Some(a1), Some(b1)) = (&l0.corner, &r0.corner, &l1.corner, &r1.corner) else { return refuse("shape") };
            let curves = vec![a0.clone(), b0.clone(), rail(0, 1.0, r, c), a1.clone(), b1.clone(), rail(1, -1.0, r, c)];
            match &g.arc {
                None => {
                    s.face(&format!("{nm}.channel"), cyl(at(g.p, &[(c, Z)]), g.t0, c, any_perp(g.t0)), 1.0, mul(Z, -1.0), &curves, &[])?
                }
                Some(ar) => {
                    let m = mid.unwrap_or(Z);
                    s.face(
                        &format!("{nm}.channel"),
                        tor(at(ar.o, &[(c, Z)]), mul(Z, ar.sg), ar.rho, c, neg(m)),
                        1.0,
                        mul(Z, -1.0),
                        &curves,
                        &[],
                    )?
                }
            }
        }
        if a > 0.0 {
            let (Some(f0), Some(f1), Some(f2), Some(f3)) = (&l0.floor, &r0.floor, &l1.floor, &r1.floor) else { return refuse("shape") };
            s.plane_face(
                &format!("{nm}.bottom"),
                g.p,
                neg(Z),
                &[f0.clone(), f1.clone(), rail(0, 1.0, a, 0.0), f2.clone(), f3.clone(), rail(1, -1.0, a, 0.0)],
                &[],
            )?;
        }
        s.plane_face(
            &format!("{nm}.lid"),
            at(g.p, &[(h, Z)]),
            Z,
            &[l0.top.clone(), r0.top.clone(), rail(0, 1.0, r, h), l1.top.clone(), r1.top.clone(), rail(1, -1.0, r, h)],
            &[],
        )?;
        if after.abs() > 1e-7 {
            turned(&mut s, t, g.q, g.t1, segs[(i + 1) % n].t0, -js::sign(after), h, &format!("{tag}.k{i}"))?;
        }
    }
    Ok(s.topo())
}

/// Side `side` of the section at J, turned from the heading t1 to the heading t2.
fn turned(s: &mut Shell, t: &Shape, j: V3, t1: V3, t2: V3, side: f64, h: f64, tag: &str) -> R<()> {
    let (a, c, r) = (t.a, t.c, t.r);
    let turn = turn_of(t1, t2);
    let sg = js::sign(turn);
    let ang = turn.abs();
    let axis = mul(Z, sg);
    let n1 = mul(frame_of(t1).y, side);
    let n2 = mul(frame_of(t2).y, side);
    let x = n1;
    let y = mul(cross(Z, x), sg);
    let mid = at([0.0, 0.0, 0.0], &[(js::cos(ang / 2.0), x), (js::sin(ang / 2.0), y)]);
    let circle = |rr: f64, hh: f64| arc_c(at(j, &[(hh, Z)]), x, y, rr, 0.0, ang);
    struct E {
        floor: Option<Curve>,
        corner: Option<Curve>,
        wall: Curve,
        top: Curve,
    }
    let e: Vec<E> = [n1, n2]
        .iter()
        .map(|o| E {
            floor: if a > 0.0 { Some(line_c(j, at(j, &[(a, *o)]))) } else { None },
            corner: if c > 0.0 { Some(arc_c(at(j, &[(a, *o), (c, Z)]), *o, Z, c, -PI / 2.0, 0.0)) } else { None },
            wall: line_c(at(j, &[(r, *o), (c, Z)]), at(j, &[(r, *o), (h, Z)])),
            top: line_c(at(j, &[(h, Z)]), at(j, &[(r, *o), (h, Z)])),
        })
        .collect();
    s.face(&format!("{tag}.wall"), cyl(j, axis, r, x), 1.0, mid, &[e[0].wall.clone(), circle(r, h), e[1].wall.clone(), circle(r, c)], &[])?;
    if c > 0.0 {
        let sf = if a > 0.0 { tor(at(j, &[(c, Z)]), axis, a, c, neg(mid)) } else { sph(at(j, &[(c, Z)]), c, axis, neg(mid)) };
        let (Some(c0), Some(c1)) = (&e[0].corner, &e[1].corner) else { return refuse("shape") };
        let mut cs = vec![c0.clone()];
        if a > 0.0 {
            cs.push(circle(a, 0.0));
        }
        cs.push(c1.clone());
        cs.push(circle(r, c));
        s.face(&format!("{tag}.round"), sf, 1.0, add(mid, neg(Z)), &cs, &[])?;
    }
    if a > 0.0 {
        let (Some(f0), Some(f1)) = (&e[0].floor, &e[1].floor) else { return refuse("shape") };
        s.plane_face(&format!("{tag}.bottom"), j, neg(Z), &[f0.clone(), circle(a, 0.0), f1.clone()], &[])?;
    }
    s.plane_face(&format!("{tag}.lid"), at(j, &[(h, Z)]), Z, &[e[0].top.clone(), circle(r, h), e[1].top.clone()], &[])?;
    Ok(())
}

/// A level move as a segment of a run.
#[derive(Clone)]
pub enum Move {
    Line { a: V3, b: V3 },
    Arc { a: V3, b: V3, c: P2, sweep: f64 },
    Arc3 { a: V3, b: V3, c: V3, n: V3, sweep: f64 },
    Curve { f: Rc<dyn Fn(f64) -> (V3, V3)> },
}
fn seg_of(m: &Move) -> Option<Seg> {
    match m {
        Move::Line { a, b } => {
            let t = norm([b[0] - a[0], b[1] - a[1], 0.0]);
            Some(Seg { p: *a, q: [b[0], b[1], a[2]], t0: t, t1: t, len: js::hypot2(b[0] - a[0], b[1] - a[1]), arc: None })
        }
        Move::Arc { a, c, sweep, .. } => {
            let o = [c[0], c[1], a[2]];
            let rv = sub(*a, o);
            let rho = len(rv);
            let sg = js::sign(*sweep);
            let ang = sweep.abs();
            let x = norm(rv);
            let y = mul(cross(Z, x), sg);
            let end = at(o, &[(rho * js::cos(ang), x), (rho * js::sin(ang), y)]);
            Some(Seg {
                p: *a,
                q: end,
                t0: y,
                t1: at([0.0, 0.0, 0.0], &[(-js::sin(ang), x), (js::cos(ang), y)]),
                len: rho * ang,
                arc: Some(ArcInfo { o, rho, sg, ang }),
            })
        }
        _ => None,
    }
}
fn placed(mut topo: Topo, turn: f64, x: f64, y: f64) -> Topo {
    let (cc, ss) = (js::cos(turn), js::sin(turn));
    topo.place = Some([cc, -ss, 0.0, x, ss, cc, 0.0, y, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
    topo
}
/// A run built along +X from the origin, then placed where it is.
fn placed_run(t: &Shape, segs: &[Seg], closed: bool, top: f64, tag: &str) -> R<Topo> {
    let o = segs[0].p;
    let turn = js::atan2(segs[0].t0[1], segs[0].t0[0]);
    let (cc, sn) = (js::cos(turn), js::sin(turn));
    let rot = |v: V3| -> V3 { [cc * v[0] + sn * v[1], -sn * v[0] + cc * v[1], v[2]] };
    let pp = |p: V3| rot([p[0] - o[0], p[1] - o[1], p[2]]);
    let local: Vec<Seg> = segs
        .iter()
        .map(|g| Seg {
            p: pp(g.p),
            q: pp(g.q),
            t0: rot(g.t0),
            t1: rot(g.t1),
            len: g.len,
            arc: g.arc.as_ref().map(|a| ArcInfo { o: pp(a.o), ..a.clone() }),
        })
        .collect();
    Ok(placed(level_run(t, &local, closed, top, tag)?, turn, o[0], o[1]))
}
/// Does the path of a run come back within the tool's width of itself (its sides would then cross)?
fn crowds(t: &Shape, segs: &[Seg], closed: bool) -> bool {
    let mut pts: Vec<(V3, f64, usize)> = vec![];
    let mut s = 0.0;
    for (k, g) in segs.iter().enumerate() {
        let n = js::max(2.0, (g.len / (t.r / 3.0)).ceil()) as usize;
        for i in 0..n.min(2000) {
            let f = i as f64 / n as f64;
            let p = match &g.arc {
                None => add(g.p, mul(sub(g.q, g.p), f)),
                Some(ar) => {
                    let x = norm(sub(g.p, ar.o));
                    let y = mul(cross(Z, x), ar.sg);
                    at(ar.o, &[(ar.rho * js::cos(ar.ang * f), x), (ar.rho * js::sin(ar.ang * f), y)])
                }
            };
            pts.push((p, s + g.len * f, k));
        }
        s += g.len;
    }
    if !closed {
        if let Some(l) = segs.last() {
            pts.push((l.q, s, segs.len() - 1));
        }
    }
    if pts.len() > 4000 {
        return true;
    }
    let cell = 2.0 * t.r + 1e-3;
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for i in 0..pts.len() {
        let (p, along, seg) = pts[i];
        let x = (p[0] / cell).floor() as i64;
        let y = (p[1] / cell).floor() as i64;
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(list) = grid.get(&(x + dx, y + dy)) {
                    for &j in list {
                        let mut d = along - pts[j].1;
                        if closed {
                            d = js::min(d, s - d);
                        }
                        let apart = (seg as f64 - pts[j].2 as f64).abs();
                        if apart <= 1.0 || (closed && apart == (segs.len() - 1) as f64) {
                            continue;
                        }
                        if d > PI * t.r && js::hypot2(p[0] - pts[j].0[0], p[1] - pts[j].0[1]) < cell {
                            return true;
                        }
                    }
                }
            }
        }
        grid.entry((x, y)).or_default().push(i);
    }
    false
}
/// May segment h follow g in one run?
fn follows(g: &Seg, h: &Seg) -> bool {
    if (g.q[2] - h.p[2]).abs() > 1e-7 || len(sub(g.q, h.p)) > 1e-6 {
        return false;
    }
    let turn = turn_of(g.t1, h.t0).abs();
    turn < 1e-6 || (g.arc.is_none() && h.arc.is_none() && turn < 2.62)
}
/// Are the mitres of a run shorter than its lines?
fn fits(t: &Shape, segs: &[Seg], closed: bool) -> bool {
    let n = segs.len();
    let inner: Vec<f64> = segs
        .iter()
        .enumerate()
        .map(|(i, g)| if i == n - 1 && !closed { 0.0 } else { t.r * js::tan(turn_of(g.t1, segs[(i + 1) % n].t0).abs() / 2.0) })
        .collect();
    segs.iter().enumerate().all(|(i, g)| {
        g.len
            > inner[i]
                + (if i > 0 {
                    inner[i - 1]
                } else if closed {
                    inner[n - 1]
                } else {
                    0.0
                })
                + 1e-3
    })
}
/// The whole upright tool at tip P (a plunge ends in this too).
fn upright_tool(t: &Shape, p: V3, top: f64, tag: &str) -> R<Topo> {
    let mut s = Shell::new(2e-6);
    let f = frame_of([1.0, 0.0, 0.0]);
    half_tool(&mut s, t, p, f, top - p[2], 1.0, &format!("{tag}.tool"))?;
    half_tool(&mut s, t, p, f, top - p[2], -1.0, &format!("{tag}.tool"))?;
    Ok(s.topo())
}

// ------------------------------------------------------------------------------------------------ sloped moves: the outline

pub fn under(f: Frame, beta: f64) -> V3 {
    add(mul(f.x, -js::sin(beta)), mul(Z, -js::cos(beta)))
}
pub fn corner_point(t: &Shape, p: V3, f: Frame, beta: f64, psi: f64) -> V3 {
    let n = add(mul(f.y, js::cos(psi)), mul(under(f, beta), js::sin(psi)));
    let h = [n[0], n[1], 0.0];
    at(p, &[(t.a / len(h), h), (t.c, n), (t.c, Z)])
}
const FIT_N: usize = 56;
/// Interpolation through points at parameters `u` (0..1): a cubic with knots from the parameters.
struct Cubic {
    deg: usize,
    knots: Vec<f64>,
    a: Vec<Vec<f64>>,
}
fn cubic(u: &[f64]) -> Cubic {
    let n = u.len();
    let deg = 3.min(n.saturating_sub(1));
    let mut knots = vec![0.0; deg + 1];
    for j in 1..n.saturating_sub(deg) {
        let mut s = 0.0;
        for i in j..j + deg {
            s += u[i];
        }
        knots.push(s / deg as f64);
    }
    knots.extend(std::iter::repeat_n(1.0, deg + 1));
    let a: Vec<Vec<f64>> = u
        .iter()
        .map(|v| {
            let mut row = vec![0.0; n];
            for (j, b) in basis_at(&knots, deg, n, *v) {
                if let Some(slot) = row.get_mut(j) {
                    *slot = b;
                }
            }
            row
        })
        .collect();
    Cubic { deg, knots, a }
}
impl Cubic {
    fn solve(&self, values: &[Vec<f64>]) -> R<Vec<Vec<f64>>> {
        match solve_rows(&self.a, values) {
            Some(r) => Ok(r),
            None => refuse("solve"),
        }
    }
    fn solve3(&self, values: &[V3]) -> R<Vec<V3>> {
        let rows: Vec<Vec<f64>> = values.iter().map(|v| v.to_vec()).collect();
        Ok(self.solve(&rows)?.into_iter().map(|r| [r[0], r[1], r[2]]).collect())
    }
}
struct Fit {
    deg: usize,
    knots: Vec<f64>,
    cub: Cubic,
    t: Shape,
    cache: std::cell::RefCell<Vec<(f64, Vec<f64>)>>,
}
fn spread(t: &Shape, b: f64) -> Vec<(f64, f64)> {
    let f = frame_of([1.0, 0.0, 0.0]);
    let m = 2000usize;
    let mut l = vec![0.0];
    let mut q = corner_point(t, [0.0, 0.0, 0.0], f, b, 0.0);
    for i in 1..=m {
        let p = corner_point(t, [0.0, 0.0, 0.0], f, b, PI * i as f64 / m as f64);
        let v = l[i - 1] + len(sub(p, q));
        l.push(v);
        q = p;
    }
    let g: Vec<f64> = l.iter().enumerate().map(|(i, v)| (v / l[m] + i as f64 / m as f64) / 2.0).collect();
    (0..FIT_N)
        .map(|k| {
            let want = k as f64 / (FIT_N - 1) as f64;
            let (mut lo, mut hi) = (0usize, m);
            while hi - lo > 1 {
                let mid = (lo + hi) >> 1;
                if g[mid] < want {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            (want, PI * (lo as f64 + if g[hi] > g[lo] { (want - g[lo]) / (g[hi] - g[lo]) } else { 0.0 }) / m as f64)
        })
        .collect()
}
/// The parameters of the bull-nose fit: the same at every station.
fn corner_fit(t: &Shape, beta: f64) -> Option<Fit> {
    if !(t.a > 0.0 && t.c > 0.0) {
        return None;
    }
    let base = spread(t, beta);
    let us: Vec<f64> = base.iter().map(|x| x.0).collect();
    let c = cubic(&us);
    Some(Fit { deg: c.deg, knots: c.knots.clone(), cub: c, t: *t, cache: std::cell::RefCell::new(vec![]) })
}
impl Fit {
    fn psi(&self, b: f64) -> Vec<f64> {
        if let Some((_, v)) = self.cache.borrow().iter().find(|(k, _)| *k == b) {
            return v.clone();
        }
        let v: Vec<f64> = spread(&self.t, b).iter().map(|x| x.1).collect();
        self.cache.borrow_mut().push((b, v.clone()));
        v
    }
}
/// The corner outline as a curve: exact for a flat floor (the rim) and a ball (a great circle), fitted for a bull-nose.
fn corner_curve(t: &Shape, p: V3, f: Frame, beta: f64, fit: &Option<Fit>) -> R<BsData> {
    if !(t.c > 0.0) {
        return Ok(arc_bs(p, f.x, f.y, t.a, PI / 2.0, 3.0 * PI / 2.0));
    }
    if !(t.a > 0.0) {
        return Ok(arc_bs(at(p, &[(t.c, Z)]), f.y, under(f, beta), t.c, 0.0, PI));
    }
    let Some(u) = fit else { return refuse("solve") };
    let psi = u.psi(beta);
    let vals: Vec<V3> = psi.iter().map(|q| corner_point(t, p, f, beta, *q)).collect();
    Ok(BsData { deg: u.deg, knots: u.knots.clone(), cps: u.cub.solve3(&vals)?, w: None })
}

/// The faces of the tool's half at one end of a sloped move (side +1: the front end, −1: the back end).
fn slope_end(s: &mut Shell, t: &Shape, p: V3, f: Frame, h: f64, side: f64, curve: &BsData, tag: &str) -> R<()> {
    let (a, c, r) = (t.a, t.c, t.r);
    let (x, y) = (f.x, f.y);
    let pc = at(p, &[(c, Z)]);
    let pt = at(p, &[(h, Z)]);
    let h0 = -PI / 2.0 + if side < 0.0 { PI } else { 0.0 };
    let h1 = h0 + PI;
    let back = mul(x, side);
    let semi = |z: f64, rr: f64, s0: f64, s1: f64| arc_c(at(p, &[(z, Z)]), x, y, rr, s0, s1);
    let wall = |sv: f64| line_c(at(pc, &[(sv * r, y)]), at(pt, &[(sv * r, y)]));
    let cb = bs_c(curve);
    let corner = if !(c > 0.0) { semi(0.0, r, PI / 2.0, 3.0 * PI / 2.0) } else { cb };
    s.face(&format!("{tag}.shank"), cyl(p, Z, r, x), 1.0, back, &[semi(c, r, h0, h1), wall(1.0), semi(h, r, h0, h1), wall(-1.0)], &[])?;
    if side < 0.0 {
        if c > 0.0 {
            let sf = if a > 0.0 { tor(pc, Z, a, c, neg(back)) } else { sph(pc, c, y, Z) };
            s.face(&format!("{tag}.corner"), sf, 1.0, add(back, mul(Z, -0.3)), &[semi(c, r, h0, h1), corner], &[])?;
        }
    } else {
        let floor = if a > 0.0 { vec![semi(0.0, a, -PI / 2.0, PI / 2.0), semi(0.0, a, PI / 2.0, 3.0 * PI / 2.0)] } else { vec![] };
        if c > 0.0 {
            if a > 0.0 {
                s.plane_face(&format!("{tag}.floor"), p, neg(Z), &floor, &[])?;
            }
            let sf = if a > 0.0 { tor(pc, Z, a, c, neg(back)) } else { sph(pc, c, y, Z) };
            let holes = if a > 0.0 { vec![floor] } else { vec![] };
            s.face(&format!("{tag}.corner"), sf, 1.0, add(x, neg(Z)), &[semi(c, r, h0, h1), corner], &holes)?;
        } else {
            s.plane_face(&format!("{tag}.floor"), p, neg(Z), &[semi(0.0, r, h0, h1), corner], &[])?;
        }
    }
    Ok(())
}

/// A sloped straight move, any tool but the plain ball. p0 is the higher end.
fn slope_line(t: &Shape, p0: V3, p1: V3, top: f64, tag: &str) -> R<Topo> {
    let mut s = Shell::new(2e-6);
    let d = sub(p1, p0);
    let f = frame_of(d);
    let (c, r) = (t.c, t.r);
    let h0 = top - p0[2];
    let h1 = top - p1[2];
    if !(js::min(h0, h1) > c + 1e-6) {
        return refuse("top");
    }
    let beta = js::atan2(-d[2], js::hypot2(d[0], d[1]));
    let fit = corner_fit(t, beta);
    let c0 = corner_curve(t, p0, f, beta, &fit)?;
    let (x, y) = (f.x, f.y);
    let c1 = BsData { cps: c0.cps.iter().map(|p| add(*p, d)).collect(), ..c0.clone() };
    slope_end(&mut s, t, p0, f, h0, -1.0, &c0, &format!("{tag}.start"))?;
    slope_end(&mut s, t, p1, f, h1, 1.0, &c1, &format!("{tag}.end"))?;
    let mv = |p: V3| add(p, d);
    let rail = |p: V3| line_c(p, mv(p));
    let c_ends = if !(c > 0.0) {
        [arc_c(p0, x, y, r, PI / 2.0, 3.0 * PI / 2.0), arc_c(p1, x, y, r, PI / 2.0, 3.0 * PI / 2.0)]
    } else {
        [bs_c(&c0), bs_c(&c1)]
    };
    let surf = if !(t.a > 0.0) && c > 0.0 { cyl(at(p0, &[(c, Z)]), norm(d), c, any_perp(norm(d))) } else { drawn(&c0, d) };
    let n_out = under(f, beta);
    let out = if matches!(surf, Surface::Nurbs { .. }) { nurbs_side(&surf, n_out) } else { 1.0 };
    s.face(
        &format!("{tag}.channel"),
        surf,
        out,
        n_out,
        &[c_ends[0].clone(), rail(at(p0, &[(r, y), (c, Z)])), c_ends[1].clone(), rail(at(p0, &[(-r, y), (c, Z)]))],
        &[],
    )?;
    for (nm, side) in [("l", 1.0), ("r", -1.0)] {
        let n = mul(y, side);
        let q = at(p0, &[(side * r, y), (c, Z)]);
        let qt = at(p0, &[(side * r, y), (h0, Z)]);
        let e = mv(q);
        let et = at(p1, &[(side * r, y), (h1, Z)]);
        s.plane_face(&format!("{tag}.wall:{nm}"), q, n, &[line_c(q, qt), line_c(qt, et), line_c(e, et), rail(q)], &[])?;
    }
    let pt = at(p0, &[(h0, Z)]);
    let qt = at(p1, &[(h1, Z)]);
    s.plane_face(
        &format!("{tag}.lid"),
        pt,
        Z,
        &[
            arc_c(pt, x, y, r, PI / 2.0, 3.0 * PI / 2.0),
            line_c(at(pt, &[(r, y)]), at(qt, &[(r, y)])),
            arc_c(qt, x, y, r, -PI / 2.0, PI / 2.0),
            line_c(at(qt, &[(-r, y)]), at(pt, &[(-r, y)])),
        ],
        &[],
    )?;
    Ok(s.topo())
}

// ------------------------------------------------------------------------------------------------ the plain ball

fn ball_tube(t: &Shape, p0: V3, p1: V3, tag: &str) -> R<Topo> {
    let mut s = Shell::new(2e-6);
    let r = t.r;
    let d = sub(p1, p0);
    let z = norm(d);
    let x = any_perp(z);
    let y = cross(z, x);
    let ring = |p: V3, t0: f64, t1: f64| arc_c(p, x, y, r, t0, t1);
    for (p, sv, n) in [(p0, -1.0, "start"), (p1, 1.0, "end")] {
        s.face(&format!("{tag}.{n}"), sph(p, r, z, x), 1.0, mul(z, sv), &[ring(p, 0.0, PI), ring(p, PI, 2.0 * PI)], &[])?;
    }
    for (t0, t1, k) in [(0.0, PI, "a"), (PI, 2.0 * PI, "b")] {
        let n = add(mul(x, js::cos((t0 + t1) / 2.0)), mul(y, js::sin((t0 + t1) / 2.0)));
        s.face(
            &format!("{tag}.tube:{k}"),
            cyl(p0, z, r, x),
            1.0,
            n,
            &[
                ring(p0, t0, t1),
                line_c(arc_at(p0, x, y, r, t1), arc_at(p1, x, y, r, t1)),
                ring(p1, t0, t1),
                line_c(arc_at(p0, x, y, r, t0), arc_at(p1, x, y, r, t0)),
            ],
            &[],
        )?;
    }
    Ok(s.topo())
}
fn ball_sphere(t: &Shape, p: V3, tag: &str) -> R<Topo> {
    let mut s = Shell::new(2e-6);
    let r = t.r;
    let (x, y) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let ring = [arc_c(p, x, y, r, 0.0, PI), arc_c(p, x, y, r, PI, 2.0 * PI)];
    s.face(&format!("{tag}.under"), sph(p, r, Z, x), 1.0, mul(Z, -1.0), &ring, &[])?;
    s.face(&format!("{tag}.over"), sph(p, r, Z, x), 1.0, Z, &ring, &[])?;
    Ok(s.topo())
}
/// A plain ball along an arc in any plane: centre cc, plane normal n, signed sweep.
fn ball_arc(t: &Shape, p0: V3, cc: V3, n: V3, sweep: f64, tag: &str) -> R<Topo> {
    let mut s = Shell::new(2e-6);
    let r = t.r;
    let rv = sub(p0, cc);
    let rho = len(rv);
    let sg = js::sign(sweep);
    let ang = sweep.abs();
    let axis = mul(norm(n), sg);
    let x = norm(rv);
    let y = cross(axis, x);
    let tang = |tt: f64| add(mul(x, -js::sin(tt)), mul(y, js::cos(tt)));
    let rad = |tt: f64| add(mul(x, js::cos(tt)), mul(y, js::sin(tt)));
    let ring = |tt: f64, a0: f64, a1: f64| arc_c(at(cc, &[(rho, rad(tt))]), rad(tt), axis, r, a0, a1);
    let long = |a: f64| arc_c(at(cc, &[(r * js::sin(a), axis)]), x, y, rho + r * js::cos(a), 0.0, ang);
    for (tt, sv, nm) in [(0.0, -1.0, "start"), (ang, 1.0, "end")] {
        s.face(
            &format!("{tag}.{nm}"),
            sph(at(cc, &[(rho, rad(tt))]), r, tang(tt), rad(tt)),
            1.0,
            mul(tang(tt), sv),
            &[ring(tt, 0.0, PI), ring(tt, PI, 2.0 * PI)],
            &[],
        )?;
    }
    for (a0, a1, k) in [(0.0, PI, "a"), (PI, 2.0 * PI, "b")] {
        let n_out = mul(axis, js::sin((a0 + a1) / 2.0));
        s.face(
            &format!("{tag}.tube:{k}"),
            tor(cc, axis, rho, r, x),
            1.0,
            n_out,
            &[ring(0.0, a0, a1), long(a1), ring(ang, a0, a1), long(a0)],
            &[],
        )?;
    }
    Ok(s.topo())
}

struct Corner {
    th: f64,
    b: V3,
    w: [V3; 2],
    t: [V3; 2],
}
/// A plain ball along a polyline in space, one body.
fn ball_run(t: &Shape, pts: &[V3], tag: &str) -> R<Topo> {
    let mut s = Shell::new(2e-6);
    let r = t.r;
    let n = pts.len() - 1;
    let dirs: Vec<V3> = (0..n).map(|i| norm(sub(pts[i + 1], pts[i]))).collect();
    let corner = |i: usize| -> Option<Corner> {
        let (t1, t2) = (dirs[i - 1], dirs[i]);
        let cs = clamp11(dot(t1, t2));
        let th = js::acos(cs);
        if th < 1e-6 {
            return None;
        }
        let w1 = norm(sub(t2, mul(t1, cs)));
        let w2 = norm(sub(mul(t2, cs), t1));
        let b = norm(cross(t1, t2));
        Some(Corner { th, b, w: [w1, w2], t: [t1, t2] })
    };
    let mut corners: Vec<Option<Corner>> = vec![None];
    for k in 0..n.saturating_sub(1) {
        corners.push(corner(k + 1));
    }
    corners.push(None);
    struct Ring {
        t: V3,
        e1: V3,
        e2: V3,
        j: V3,
        e: usize,
    }
    let ring_curve = |rg: &Ring, c: &Option<Corner>, a0: f64, a1: f64| -> Curve {
        let own = |al: f64| add(mul(rg.e1, js::cos(al)), mul(rg.e2, js::sin(al)));
        let Some(c) = c else { return arc_c(rg.j, rg.e1, rg.e2, r, a0, a1) };
        let w = c.w[if rg.e == 1 { 0 } else { 1 }];
        let y = cross(rg.t, w);
        let mid = own((a0 + a1) / 2.0);
        let f0 = js::atan2(dot(own(a0), y), dot(own(a0), w));
        let f1 = f0 + (a1 - a0);
        if dot(mid, w) <= 0.0 {
            return arc_c(rg.j, w, y, r, f0, f1);
        }
        let x = mul(w, 1.0);
        let lean = mul(rg.t, (if rg.e == 1 { -1.0 } else { 1.0 }) * js::tan(c.th / 2.0));
        let m = add(x, lean);
        let k = len(m);
        ell_c(rg.j, mul(m, 1.0 / k), y, r * k, r, f0, f1)
    };
    let mk_ring = |i: usize, e: usize| -> Ring {
        let tt = dirs[i];
        let e1 = any_perp(tt);
        Ring { t: tt, e1, e2: cross(tt, e1), j: pts[i + e], e }
    };
    let cuts_of = |rg: &Ring, c: &Option<Corner>| -> Vec<f64> {
        match c {
            Some(c) => {
                let angle = |v: V3| js::atan2(dot(v, rg.e2), dot(v, rg.e1));
                vec![angle(c.b), angle(mul(c.b, -1.0))]
            }
            None => vec![],
        }
    };
    let mut outer_arcs: Vec<(Vec<Curve>, Vec<Curve>)> = vec![];
    for i in 0..n {
        let tt = dirs[i];
        let (g0, g1) = (mk_ring(i, 0), mk_ring(i, 1));
        let e1 = any_perp(tt);
        let ring2 = |rg: &Ring, c: &Option<Corner>| -> Vec<Curve> {
            let cuts = cuts_of(rg, c);
            let a0 = cuts.first().copied().unwrap_or(0.0);
            vec![ring_curve(rg, c, a0, a0 + PI), ring_curve(rg, c, a0 + PI, a0 + 2.0 * PI)]
        };
        let r0 = ring2(&g0, &corners[i]);
        let r1 = ring2(&g1, &corners[i + 1]);
        s.face(&format!("{tag}.s{i}.tube"), cyl(pts[i], tt, r, e1), 1.0, tt, &r0, &[r1.clone()])?;
        if i == 0 {
            s.face(&format!("{tag}.start"), sph(pts[0], r, tt, e1), 1.0, mul(tt, -1.0), &r0, &[])?;
        }
        if i == n - 1 {
            s.face(&format!("{tag}.end"), sph(pts[n], r, tt, e1), 1.0, tt, &r1, &[])?;
        }
        let arcs = |l: &Vec<Curve>| -> Vec<Curve> { l.iter().filter(|c| matches!(c, Curve::Arc { .. })).cloned().collect() };
        outer_arcs.push((arcs(&r0), arcs(&r1)));
    }
    for i in 1..n {
        let Some(c) = &corners[i] else { continue };
        let outer = norm(sub(c.t[0], c.t[1]));
        let mut cs = outer_arcs[i - 1].1.clone();
        cs.extend(outer_arcs[i].0.iter().cloned());
        s.face(&format!("{tag}.k{i}"), sph(pts[i], r, c.b, mul(outer, -1.0)), 1.0, outer, &cs, &[])?;
    }
    Ok(s.topo())
}
/// May a plain ball's line h carry on from line g in one body?
pub fn ball_follows(r: f64, g: [V3; 2], h: [V3; 2], g_len: f64, h_len: f64) -> bool {
    if len(sub(g[1], h[0])) > 1e-6 {
        return false;
    }
    let th = js::acos(clamp11(dot(norm(sub(g[1], g[0])), norm(sub(h[1], h[0])))));
    th < 2.62 && js::min(g_len, h_len) > 2.0 * r * js::tan(th / 2.0) + 1e-3
}

// ------------------------------------------------------------------------------------------------ stations (fitted moves)

/// One outline segment at a station: `{ name, deg, knots, cps, w, edge }`.
#[derive(Clone)]
struct OSeg {
    name: String,
    d: BsData,
    edge: Option<Curve>,
}
/// A piece through stations: `u` station parameters; `outlines[k]` the closed outline at station k.
fn skin(s: &mut Shell, u: &[f64], outlines: &[Vec<OSeg>], n_outs: &[V3], tag: &str) -> R<()> {
    let ic = cubic(u);
    let ns = u.len();
    for (q, seg0) in outlines[0].iter().enumerate() {
        let mut rows: Vec<(Vec<V3>, Vec<f64>)> = vec![];
        for i in 0..seg0.d.cps.len() {
            let wof = |o: &Vec<OSeg>| o[q].d.w.as_ref().map(|w| w[i]).unwrap_or(1.0);
            let h: Vec<V3> = outlines.iter().map(|o| mul(o[q].d.cps[i], wof(o))).collect();
            let ws: Vec<f64> = outlines.iter().map(|o| wof(o)).collect();
            let p = ic.solve3(&h)?;
            let wrows: Vec<Vec<f64>> = ws.iter().map(|w| vec![*w, 0.0, 0.0]).collect();
            let wv: Vec<f64> = ic.solve(&wrows)?.into_iter().map(|v| v[0]).collect();
            rows.push((p.iter().enumerate().map(|(k, pp)| mul(*pp, 1.0 / wv[k])).collect(), wv));
        }
        let rational = seg0.d.w.is_some();
        let surf = Surface::Nurbs {
            du: seg0.d.deg,
            dv: ic.deg,
            nu: rows.len(),
            nv: ns,
            ku: seg0.d.knots.clone(),
            kv: ic.knots.clone(),
            cps: rows.iter().flat_map(|r| r.0.iter().flat_map(|p| p.iter().copied())).collect(),
            w: if rational { Some(rows.iter().flat_map(|r| r.1.iter().copied()).collect()) } else { None },
        };
        let along = |r: &(Vec<V3>, Vec<f64>)| -> Curve {
            let w = if rational && r.1.iter().any(|w| (w - 1.0).abs() > 1e-12) { Some(r.1.clone()) } else { None };
            Curve::Bs(BsData { deg: ic.deg, knots: ic.knots.clone(), cps: r.0.clone(), w })
        };
        let (Some(first), Some(last)) = (rows.first(), rows.last()) else { continue };
        let n = n_outs[q];
        let lastseg = &outlines[ns - 1][q];
        let e0 = seg0.edge.clone().unwrap_or_else(|| bs_c(&seg0.d));
        let e1 = lastseg.edge.clone().unwrap_or_else(|| {
            Curve::Bs(BsData { deg: seg0.d.deg, knots: seg0.d.knots.clone(), cps: lastseg.d.cps.clone(), w: lastseg.d.w.clone() })
        });
        let out = nurbs_side(&surf, n);
        s.face(&format!("{tag}.{}", seg0.name), surf, out, n, &[e0, along(last), e1, along(first)], &[])?;
    }
    Ok(())
}
fn line_bs(p: V3, q: V3) -> BsData {
    BsData { deg: 1, knots: vec![0.0, 0.0, 1.0, 1.0], cps: vec![p, q], w: None }
}
/// The outline of a sloped station (descending): the corner outline, the two walls, the rim of the top.
fn slope_outline(t: &Shape, p: V3, f: Frame, beta: f64, h: f64, fit: &Option<Fit>) -> R<Vec<OSeg>> {
    let (c, r) = (t.c, t.r);
    let (x, y) = (f.x, f.y);
    let cc = corner_curve(t, p, f, beta, fit)?;
    let corner =
        OSeg { name: "channel".into(), d: cc, edge: if !(c > 0.0) { Some(arc_c(p, x, y, r, PI / 2.0, 3.0 * PI / 2.0)) } else { None } };
    let wall = |sv: f64| {
        let a = at(p, &[(sv * r, y), (c, Z)]);
        let b = at(p, &[(sv * r, y), (h, Z)]);
        OSeg { name: format!("wall:{}", if sv > 0.0 { "l" } else { "r" }), d: line_bs(a, b), edge: Some(line_c(a, b)) }
    };
    let pt = at(p, &[(h, Z)]);
    let l = at(pt, &[(r, y)]);
    let rr = at(pt, &[(-r, y)]);
    Ok(vec![corner, wall(1.0), OSeg { name: "lid".into(), d: line_bs(l, rr), edge: Some(line_c(l, rr)) }, wall(-1.0)])
}
/// The outline of a level station: walls, round corners (or the channel), floor and top.
fn level_outline(t: &Shape, p: V3, f: Frame, h: f64) -> Vec<OSeg> {
    let (a, c, r) = (t.a, t.c, t.r);
    let y = f.y;
    let mut out = vec![];
    let mut l = |name: &str, p: V3, q: V3| out.push(OSeg { name: name.to_string(), d: line_bs(p, q), edge: Some(line_c(p, q)) });
    l("wall:l", at(p, &[(r, y), (c, Z)]), at(p, &[(r, y), (h, Z)]));
    l("wall:r", at(p, &[(-r, y), (c, Z)]), at(p, &[(-r, y), (h, Z)]));
    l("lid", at(p, &[(r, y), (h, Z)]), at(p, &[(-r, y), (h, Z)]));
    let mut ar = |name: String, ctr: V3, x: V3, yy: V3, rr: f64, t0: f64, t1: f64| {
        out.push(OSeg { name, d: arc_bs(ctr, x, yy, rr, t0, t1), edge: Some(arc_c(ctr, x, yy, rr, t0, t1)) })
    };
    if c > 0.0 && a > 0.0 {
        for sv in [1.0, -1.0] {
            ar(format!("round:{}", if sv > 0.0 { "l" } else { "r" }), at(p, &[(sv * a, y), (c, Z)]), mul(y, sv), Z, c, -PI / 2.0, 0.0);
        }
    }
    if c > 0.0 && !(a > 0.0) {
        ar("channel".into(), at(p, &[(c, Z)]), y, mul(Z, -1.0), c, 0.0, PI);
    }
    if a > 0.0 {
        let (p1, p2) = (at(p, &[(a, y)]), at(p, &[(-a, y)]));
        out.push(OSeg { name: "bottom".into(), d: line_bs(p1, p2), edge: Some(line_c(p1, p2)) });
    }
    out
}

pub type PathFn<'a> = &'a dyn Fn(f64) -> (V3, V3);

/// One fitted piece over u in [u0, u1] of path, with n stations; slope: down, up, level or ball.
fn station_piece(t: &Shape, path: PathFn, u0: f64, u1: f64, n: usize, slope: &str, top: f64, tag: &str) -> R<Topo> {
    let mut s = Shell::new(2e-6);
    let rev = slope == "up";
    let f = |sv: f64| -> (V3, V3) {
        let u = if rev { u1 - (u1 - u0) * sv } else { u0 + (u1 - u0) * sv };
        let (p, d) = path(u);
        (p, if rev { mul(d, -1.0) } else { d })
    };
    let sts: Vec<(V3, V3)> = (0..n).map(|k| f(k as f64 / (n - 1) as f64)).collect();
    let mut u = vec![0.0];
    for k in 1..n {
        let v = u[k - 1] + len(sub(sts[k].0, sts[k - 1].0));
        u.push(v);
    }
    let total = u[n - 1];
    if !(total > 1e-9) {
        return refuse("empty");
    }
    for v in u.iter_mut() {
        *v /= total;
    }
    u[n - 1] = 1.0;
    if slope == "ball" {
        let mut x = any_perp(norm(sts[0].1));
        let mut frames: Vec<(V3, V3, V3, V3)> = vec![];
        for (p, d) in &sts {
            let tt = norm(*d);
            x = norm(sub(x, mul(tt, dot(x, tt))));
            frames.push((*p, tt, x, cross(tt, x)));
        }
        let outlines: Vec<Vec<OSeg>> = frames
            .iter()
            .map(|g| {
                [(0.0, PI, "a"), (PI, 2.0 * PI, "b")]
                    .iter()
                    .map(|(a0, a1, k)| OSeg {
                        name: format!("tube:{k}"),
                        d: arc_bs(g.0, g.2, g.3, t.r, *a0, *a1),
                        edge: Some(arc_c(g.0, g.2, g.3, t.r, *a0, *a1)),
                    })
                    .collect()
            })
            .collect();
        for (gi, sv, nm) in [(0usize, -1.0, "start"), (n - 1, 1.0, "end")] {
            let g = frames[gi];
            s.face(
                &format!("{tag}.{nm}"),
                sph(g.0, t.r, g.1, g.2),
                1.0,
                mul(g.1, sv),
                &[arc_c(g.0, g.2, g.3, t.r, 0.0, PI), arc_c(g.0, g.2, g.3, t.r, PI, 2.0 * PI)],
                &[],
            )?;
        }
        let gm = frames[(n - 1) / 2];
        skin(&mut s, &u, &outlines, &[gm.3, mul(gm.3, -1.0)], tag)?;
        return Ok(s.topo());
    }
    let zlo = js::min(sts[0].0[2], sts[n - 1].0[2]);
    let h = js::max(top - zlo, t.c + 1e-3);
    let fs: Vec<Frame> = sts.iter().map(|(_, d)| frame_of(*d)).collect();
    let betas: Vec<f64> = sts.iter().map(|(_, d)| js::atan2(-d[2], js::hypot2(d[0], d[1]))).collect();
    let m = (n - 1) / 2;
    let fm = fs[m];
    if slope == "level" {
        let outlines: Vec<Vec<OSeg>> = sts.iter().enumerate().map(|(k, (p, _))| level_outline(t, *p, fs[k], h)).collect();
        half_tool(&mut s, t, sts[0].0, fs[0], h, -1.0, &format!("{tag}.start"))?;
        half_tool(&mut s, t, sts[n - 1].0, fs[n - 1], h, 1.0, &format!("{tag}.end"))?;
        let n_outs: Vec<V3> = outlines[0]
            .iter()
            .map(|g| {
                let nm = g.name.as_str();
                let sg = if nm.ends_with('l') { 1.0 } else { -1.0 };
                if nm == "lid" {
                    Z
                } else if nm == "bottom" || nm == "channel" {
                    mul(Z, -1.0)
                } else if nm.starts_with("wall") {
                    mul(fm.y, sg)
                } else {
                    add(mul(fm.y, sg), mul(Z, -1.0))
                }
            })
            .collect();
        skin(&mut s, &u, &outlines, &n_outs, tag)?;
        return Ok(s.topo());
    }
    let fit = corner_fit(t, betas[m]);
    let hs: Vec<f64> = sts.iter().map(|(p, _)| top - p[2]).collect();
    let hmin = hs.iter().copied().fold(f64::INFINITY, js::min);
    if !(hmin > t.c + 1e-6) {
        return refuse("top");
    }
    let mut outlines = vec![];
    for (k, (p, _)) in sts.iter().enumerate() {
        outlines.push(slope_outline(t, *p, fs[k], betas[k], hs[k], &fit)?);
    }
    slope_end(&mut s, t, sts[0].0, fs[0], hs[0], -1.0, &outlines[0][0].d, &format!("{tag}.start"))?;
    slope_end(&mut s, t, sts[n - 1].0, fs[n - 1], hs[n - 1], 1.0, &outlines[n - 1][0].d, &format!("{tag}.end"))?;
    for (k, side) in [(0usize, -1.0), (n - 1, 1.0)] {
        let pt = at(sts[k].0, &[(hs[k], Z)]);
        let fk = fs[k];
        let h0 = -PI / 2.0 + if side < 0.0 { PI } else { 0.0 };
        s.plane_face(
            &format!("{tag}.lid:{}", if k > 0 { "end" } else { "start" }),
            pt,
            Z,
            &[arc_c(pt, fk.x, fk.y, t.r, h0, h0 + PI), line_c(at(pt, &[(t.r, fk.y)]), at(pt, &[(-t.r, fk.y)]))],
            &[],
        )?;
    }
    skin(&mut s, &u, &outlines, &[under(fm, betas[m]), fm.y, Z, mul(fm.y, -1.0)], tag)?;
    Ok(s.topo())
}

/// The largest distance between the exact outline positions and the fitted ones, sampled between stations.
pub fn fit_error(t: &Shape, path: PathFn, u0: f64, u1: f64, n: usize) -> R<f64> {
    let pts: Vec<(V3, V3)> = (0..n).map(|k| path(u0 + (u1 - u0) * k as f64 / (n - 1) as f64)).collect();
    let mut u = vec![0.0];
    for k in 1..n {
        let v = u[k - 1] + len(sub(pts[k].0, pts[k - 1].0));
        u.push(v);
    }
    let last = u[n - 1];
    for v in u.iter_mut() {
        *v /= last;
    }
    u[n - 1] = 1.0;
    let ic = cubic(&u);
    let side = |p: V3, d: V3| -> [V3; 3] {
        let tt = norm([d[0], d[1], 0.0]);
        if tt[0].is_finite() { [p, at(p, &[(t.r, cross(Z, tt))]), at(p, &[(t.r, tt)])] } else { [p, p, p] }
    };
    let mut sets: Vec<Vec<V3>> = vec![];
    for i in 0..3 {
        let vals: Vec<V3> = pts.iter().map(|(p, d)| side(*p, *d)[i]).collect();
        sets.push(ic.solve3(&vals)?);
    }
    let mut worst = 0.0;
    for k in 0..n - 1 {
        for j in 1..20 {
            let par = u[k] + (u[k + 1] - u[k]) * j as f64 / 20.0;
            let (p, d) = path(u0 + (u1 - u0) * (k as f64 + j as f64 / 20.0) / (n - 1) as f64);
            let want = side(p, d);
            for i in 0..3 {
                let mut sv = par;
                let mut best = f64::INFINITY;
                let mut step = (u[k + 1] - u[k]) / 8.0;
                for _ in 0..24 {
                    let cs = [sv, sv - step, sv + step];
                    for cc in cs {
                        if cc < 0.0 || cc > 1.0 {
                            continue;
                        }
                        let e = len(sub(bs_point(ic.deg, &ic.knots, &sets[i], None, cc), want[i]));
                        if e < best - 1e-12 {
                            best = e;
                            sv = cc;
                        }
                    }
                    step /= 2.0;
                }
                worst = js::max(worst, best);
            }
        }
    }
    Ok(worst)
}
/// The smallest radius the path turns with, seen from above (a plain ball: in space).
pub fn bend(path: PathFn, u0: f64, u1: f64, level: bool) -> f64 {
    let mut worst = f64::INFINITY;
    let e = (u1 - u0) * 1e-5;
    for i in 0..=200 {
        let u = js::min(u1 - e, js::max(u0 + e, u0 + (u1 - u0) * i as f64 / 200.0));
        let (_, mut d) = path(u);
        let (_, da) = path(u - e);
        let (_, db) = path(u + e);
        let mut dd = mul(sub(db, da), 1.0 / (2.0 * e));
        if level {
            d = [d[0], d[1], 0.0];
            dd = [dd[0], dd[1], 0.0];
        }
        let l = len(d);
        let k = len(cross(d, dd));
        if k > 1e-12 {
            worst = js::min(worst, l.powi(3) / k);
        }
    }
    worst
}
/// Straight pieces along the curve, within FIT_TOL of it.
pub fn chords(path: PathFn, u0: f64, u1: f64) -> Vec<V3> {
    fn walk(path: PathFn, a: f64, b: f64, pa: V3, pb: V3, depth: usize, out: &mut Vec<V3>) {
        let m = (a + b) / 2.0;
        let pm = path(m).0;
        let d = sub(pb, pa);
        let l = len(d);
        let off = if l > 1e-12 { len(cross(sub(pm, pa), d)) / l } else { len(sub(pm, pa)) };
        if depth < 3 || (off > FIT_TOL && depth < 12) {
            walk(path, a, m, pa, pm, depth + 1, out);
            walk(path, m, b, pm, pb, depth + 1, out);
        } else {
            out.push(pb);
        }
    }
    let first = path(u0).0;
    let mut out = vec![first];
    walk(path, u0, u1, first, path(u1).0, 0, &mut out);
    let mut keep = vec![out[0]];
    for i in 1..out.len() - 1 {
        let a = keep[keep.len() - 1];
        let d = sub(out[i + 1], a);
        let l = len(d);
        if !(l > 1e-12 && len(cross(sub(out[i], a), d)) / l < FIT_TOL / 4.0 && dot(sub(out[i], a), d) > 0.0) {
            keep.push(out[i]);
        }
    }
    keep.push(out[out.len() - 1]);
    keep
}

// ------------------------------------------------------------------------------------------------ overlapping level passes (flat tool)

/// A level move as a plain line or arc (seen from above): `{ a, b }` or `{ c, rho, t0, span }`.
#[derive(Clone, Debug)]
pub enum FSeg {
    Line { a: P2, b: P2 },
    Arc { c: P2, rho: f64, t0: f64, span: f64 },
}
pub fn flat_seg(m: &Move) -> Option<FSeg> {
    match m {
        Move::Line { a, b } => Some(FSeg::Line { a: [a[0], a[1]], b: [b[0], b[1]] }),
        Move::Arc { a, c, sweep, .. } => {
            let rho = js::hypot2(a[0] - c[0], a[1] - c[1]);
            let start = js::atan2(a[1] - c[1], a[0] - c[0]);
            let span = js::min(2.0 * PI, sweep.abs());
            Some(FSeg::Arc { c: *c, rho, t0: if *sweep > 0.0 { start } else { start - span }, span })
        }
        _ => None,
    }
}
fn turn_pos(t: f64) -> f64 {
    let v = t % (2.0 * PI);
    if v < 0.0 { v + 2.0 * PI } else { v }
}
fn on_span(t: f64, t0: f64, span: f64) -> bool {
    let d = turn_pos(t - t0);
    d <= span + 1e-9 || d >= 2.0 * PI - 1e-9
}
fn circle_pt(c: P2, r: f64, t: f64) -> P2 {
    [c[0] + r * js::cos(t), c[1] + r * js::sin(t)]
}
/// How far is p from the segment g?
pub fn seg_dist(g: &FSeg, p: P2) -> f64 {
    match g {
        FSeg::Line { a, b } => {
            let dx = b[0] - a[0];
            let dy = b[1] - a[1];
            let l = dx * dx + dy * dy;
            let f = if l > 0.0 { js::max(0.0, js::min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l)) } else { 0.0 };
            js::hypot2(p[0] - a[0] - dx * f, p[1] - a[1] - dy * f)
        }
        FSeg::Arc { c, rho, t0, span } => {
            if on_span(js::atan2(p[1] - c[1], p[0] - c[0]), *t0, *span) {
                return (hyp(p, *c) - rho).abs();
            }
            js::min(hyp(p, circle_pt(*c, *rho, *t0)), hyp(p, circle_pt(*c, *rho, t0 + span)))
        }
    }
}

/// An outline element: a line `{ a, b }` (with its source segment and side) or a circle `{ c, r, t0, span }`.
#[derive(Clone, Debug)]
pub struct Prim {
    pub is_c: bool,
    pub c: P2,
    pub r: f64,
    pub t0: f64,
    pub span: f64,
    pub id: String,
    pub k: f64,
    pub m: f64,
    pub a: P2,
    pub b: P2,
    pub ga: P2,
    pub gb: P2,
    pub s: f64,
}
pub fn line_prim(a: P2, b: P2, id: String, ga: P2, gb: P2, s: f64) -> Prim {
    Prim { is_c: false, c: [0.0; 2], r: 0.0, t0: 0.0, span: 0.0, id, k: 0.0, m: 1.0, a, b, ga, gb, s }
}
/// A circle element `{ c, r, t0, span }` of the outline.
pub fn circle_prim(c: P2, r: f64, t0: f64, span: f64) -> Prim {
    Prim { is_c: true, c, r, t0, span, id: String::new(), k: 0.0, m: 1.0, a: [0.0; 2], b: [0.0; 2], ga: [0.0; 2], gb: [0.0; 2], s: 0.0 }
}
/// Where two outline elements meet or touch.
pub fn meets(g: &Prim, h: &Prim) -> Vec<P2> {
    if g.is_c && !h.is_c {
        return meets(h, g);
    }
    let mut out = vec![];
    if !g.is_c && !h.is_c {
        let r = [g.b[0] - g.a[0], g.b[1] - g.a[1]];
        let s = [h.b[0] - h.a[0], h.b[1] - h.a[1]];
        let den = r[0] * s[1] - r[1] * s[0];
        if den.abs() > 1e-9 * js::hypot2(r[0], r[1]) * js::hypot2(s[0], s[1]) {
            let u = ((h.a[0] - g.a[0]) * s[1] - (h.a[1] - g.a[1]) * s[0]) / den;
            out.push([g.a[0] + r[0] * u, g.a[1] + r[1] * u]);
        } else {
            out.extend([g.a, g.b, h.a, h.b]);
        }
    } else if !g.is_c {
        let d = [g.b[0] - g.a[0], g.b[1] - g.a[1]];
        let l = js::hypot2(d[0], d[1]);
        let e = [d[0] / l, d[1] / l];
        let w = (h.c[0] - g.a[0]) * e[0] + (h.c[1] - g.a[1]) * e[1];
        let foot = [g.a[0] + e[0] * w, g.a[1] + e[1] * w];
        let off = hyp(foot, h.c);
        if (off - h.r).abs() < 1e-7 {
            out.push(foot);
        } else if off < h.r {
            let k = (h.r * h.r - off * off).sqrt();
            out.push([foot[0] - e[0] * k, foot[1] - e[1] * k]);
            out.push([foot[0] + e[0] * k, foot[1] + e[1] * k]);
        }
    } else {
        let d = hyp(g.c, h.c);
        if d < 1e-7 {
            if (g.r - h.r).abs() < 1e-7 {
                for (x, y) in [(g, h), (h, g)] {
                    out.push(circle_pt(x.c, x.r, x.t0));
                    out.push(circle_pt(y.c, y.r, y.t0 + y.span));
                }
            }
        } else {
            let u = [(h.c[0] - g.c[0]) / d, (h.c[1] - g.c[1]) / d];
            let w = (d * d + g.r * g.r - h.r * h.r) / (2.0 * d);
            let foot = [g.c[0] + u[0] * w, g.c[1] + u[1] * w];
            if (d - g.r - h.r).abs() < 1e-7 || (d - (g.r - h.r).abs()).abs() < 1e-7 {
                out.push(foot);
            } else if d < g.r + h.r && d > (g.r - h.r).abs() {
                let k = js::max(0.0, g.r * g.r - w * w).sqrt();
                out.push([foot[0] - u[1] * k, foot[1] + u[0] * k]);
                out.push([foot[0] + u[1] * k, foot[1] - u[0] * k]);
            }
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct OEdge {
    pub line: bool,
    pub c: P2,
    pub r: f64,
    pub t0: f64,
    pub t1: f64,
    pub from: usize,
    pub to: usize,
    pub prim: Prim,
}
/// A closed loop of the outline: edges, a polygon sample, the signed area and the shared points.
#[derive(Clone, Debug)]
pub struct OutLoop {
    pub edges: Vec<OEdge>,
    pub poly: Vec<P2>,
    pub area: f64,
    pub points: Vec<P2>,
}
fn nudge(p: P2, k: f64) -> P2 {
    let f = |i: usize| p[i] + 3e-5 * k * js::sin(12.9898 * p[0] + 78.233 * p[1] + 37.7 * i as f64 + k);
    [f(0), f(1)]
}
fn nudged(segs: &[FSeg], k: f64) -> Vec<FSeg> {
    segs.iter()
        .map(|g| match g {
            FSeg::Arc { c, rho, t0, span } => FSeg::Arc { c: nudge(*c, k), rho: *rho, t0: *t0, span: *span },
            FSeg::Line { a, b } => FSeg::Line { a: nudge(*a, k), b: nudge(*b, k) },
        })
        .collect()
}
/// The outline of everything within R of the segments: closed loops of lines and arcs, the area on the left.
pub fn region_outline(segs: &[FSeg], r: f64) -> R<Vec<OutLoop>> {
    let mut k = 0;
    loop {
        let res = if k > 0 { outline_of(&nudged(segs, k as f64), r) } else { outline_of(segs, r) };
        match res {
            Ok(v) => return Ok(v),
            Err(e) => {
                if e.code != "open_loop" || k == 4 {
                    return Err(e);
                }
            }
        }
        k += 1;
    }
}
fn outline_of(segs: &[FSeg], r: f64) -> R<Vec<OutLoop>> {
    let mut prims: Vec<Prim> = vec![];
    let full = 2.0 * PI;
    let circle = |prims: &mut Vec<Prim>, c: P2, rr: f64, t0: f64, span: f64, id: String, k: f64, m: f64| {
        if rr > 1e-6 && !prims.iter().any(|p| p.is_c && hyp(p.c, c) < 1e-9 && (p.r - rr).abs() < 1e-9 && p.span >= full - 1e-9) {
            prims.push(Prim { is_c: true, c, r: rr, t0, span, id, k, m, a: [0.0; 2], b: [0.0; 2], ga: [0.0; 2], gb: [0.0; 2], s: 0.0 });
        }
    };
    for (gi, g) in segs.iter().enumerate() {
        match g {
            FSeg::Line { a, b } => {
                let l = hyp(*a, *b);
                let n = [-(b[1] - a[1]) / l * r, (b[0] - a[0]) / l * r];
                for sv in [1.0, -1.0] {
                    prims.push(line_prim(
                        [a[0] + sv * n[0], a[1] + sv * n[1]],
                        [b[0] + sv * n[0], b[1] + sv * n[1]],
                        format!("{gi}s{}", sv as i64),
                        *a,
                        *b,
                        sv,
                    ));
                }
                circle(&mut prims, *a, r, 0.0, full, format!("{gi}a"), 0.0, 1.0);
                circle(&mut prims, *b, r, 0.0, full, format!("{gi}b"), 0.0, 1.0);
            }
            FSeg::Arc { c, rho, t0, span } => {
                circle(&mut prims, *c, rho + r, *t0, *span, format!("{gi}o"), *rho, 1.0);
                circle(&mut prims, *c, rho - r, *t0, *span, format!("{gi}i"), *rho, -1.0);
                circle(&mut prims, circle_pt(*c, *rho, *t0), r, 0.0, full, format!("{gi}a"), 0.0, 1.0);
                circle(&mut prims, circle_pt(*c, *rho, t0 + span), r, 0.0, full, format!("{gi}b"), 0.0, 1.0);
            }
        }
    }
    if prims.len() > 6000 {
        return refuse("shape");
    }
    let bx: Vec<[f64; 4]> = prims
        .iter()
        .map(|p| {
            if p.is_c {
                [p.c[0] - p.r, p.c[1] - p.r, p.c[0] + p.r, p.c[1] + p.r]
            } else {
                [js::min(p.a[0], p.b[0]), js::min(p.a[1], p.b[1]), js::max(p.a[0], p.b[0]), js::max(p.a[1], p.b[1])]
            }
        })
        .collect();
    let mut points: Vec<P2> = vec![];
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut pid = |p: P2, points: &mut Vec<P2>| -> usize {
        let q = [js::round(p[0] / 1e-4) as i64, js::round(p[1] / 1e-4) as i64];
        for i in -1..=1 {
            for j in -1..=1 {
                if let Some(list) = grid.get(&(q[0] + i, q[1] + j)) {
                    for &n in list {
                        if hyp(points[n], p) < 2e-6 {
                            return n;
                        }
                    }
                }
            }
        }
        points.push(p);
        let n = points.len() - 1;
        grid.entry((q[0], q[1])).or_default().push(n);
        n
    };
    let mut cuts: Vec<Vec<f64>> = prims
        .iter()
        .map(|p| {
            if p.is_c {
                if p.span >= full - 1e-9 {
                    vec![p.t0, p.t0 + PI / 2.0, p.t0 + PI, p.t0 + 3.0 * PI / 2.0]
                } else {
                    vec![p.t0, p.t0 + p.span]
                }
            } else {
                vec![0.0, 1.0]
            }
        })
        .collect();
    let param = |p: &Prim, q: P2| -> Option<f64> {
        if p.is_c {
            if (hyp(q, p.c) - p.r).abs() > 1e-6 {
                return None;
            }
            let t = js::atan2(q[1] - p.c[1], q[0] - p.c[0]);
            let mut d = turn_pos(t - p.t0);
            if d > full - 1e-6 / p.r {
                d = 0.0;
            }
            return if d <= p.span + 1e-6 / p.r { Some(p.t0 + js::min(d, p.span)) } else { None };
        }
        let d = [p.b[0] - p.a[0], p.b[1] - p.a[1]];
        let l2 = d[0] * d[0] + d[1] * d[1];
        let f = ((q[0] - p.a[0]) * d[0] + (q[1] - p.a[1]) * d[1]) / l2;
        if f > -1e-9 && f < 1.0 + 1e-9 && js::hypot2(p.a[0] + d[0] * f - q[0], p.a[1] + d[1] * f - q[1]) < 1e-6 {
            return Some(js::max(0.0, js::min(1.0, f)));
        }
        None
    };
    for i in 0..prims.len() {
        for j in i + 1..prims.len() {
            let (a, b) = (bx[i], bx[j]);
            if a[0] > b[2] + 1e-6 || b[0] > a[2] + 1e-6 || a[1] > b[3] + 1e-6 || b[1] > a[3] + 1e-6 {
                continue;
            }
            for q in meets(&prims[i], &prims[j]) {
                if let (Some(s), Some(t)) = (param(&prims[i], q), param(&prims[j], q)) {
                    cuts[i].push(s);
                    cuts[j].push(t);
                }
            }
        }
    }
    let sbox: Vec<[f64; 4]> = segs
        .iter()
        .map(|g| {
            let (xs, ys) = match g {
                FSeg::Arc { c, rho, .. } => ([c[0] - rho, c[0] + rho], [c[1] - rho, c[1] + rho]),
                FSeg::Line { a, b } => ([a[0], b[0]], [a[1], b[1]]),
            };
            [js::min(xs[0], xs[1]) - r, js::min(ys[0], ys[1]) - r, js::max(xs[0], xs[1]) + r, js::max(ys[0], ys[1]) + r]
        })
        .collect();
    let inside = |q: P2| {
        segs.iter()
            .enumerate()
            .any(|(k, g)| q[0] >= sbox[k][0] && q[0] <= sbox[k][2] && q[1] >= sbox[k][1] && q[1] <= sbox[k][3] && seg_dist(g, q) < r - 1e-9)
    };
    let mut edges: Vec<OEdge> = vec![];
    let mut seen: HashSet<(usize, usize, usize)> = HashSet::new();
    for (i, p) in prims.iter().enumerate() {
        let at2 = |t: f64| -> P2 {
            if p.is_c { circle_pt(p.c, p.r, t) } else { [p.a[0] + (p.b[0] - p.a[0]) * t, p.a[1] + (p.b[1] - p.a[1]) * t] }
        };
        let mut ts = cuts[i].clone();
        ts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let is_full = p.is_c && p.span >= full - 1e-9;
        if is_full {
            ts.push(p.t0 + full);
        }
        let mut t0 = ts[0];
        let mut from = pid(at2(t0), &mut points);
        for k in 1..ts.len() {
            let t1 = ts[k];
            let to = pid(at2(t1), &mut points);
            let scale = if p.is_c { p.r } else { hyp(p.a, p.b) };
            if to == from && (t1 - t0) * scale < 1e-3 {
                continue;
            }
            let tm = (t0 + t1) / 2.0;
            let m = at2(tm);
            let s = 2e-8;
            let n = if p.is_c {
                [-js::cos(tm), -js::sin(tm)]
            } else {
                let l = hyp(p.a, p.b);
                [-(p.b[1] - p.a[1]) / l, (p.b[0] - p.a[0]) / l]
            };
            let left = inside([m[0] + n[0] * s, m[1] + n[1] * s]);
            let right = inside([m[0] - n[0] * s, m[1] - n[1] * s]);
            if left != right {
                let key = (from.min(to), from.max(to), pid(m, &mut points));
                if seen.insert(key) {
                    let mut e = OEdge {
                        line: !p.is_c,
                        c: if p.is_c { p.c } else { [0.0; 2] },
                        r: if p.is_c { p.r } else { 0.0 },
                        t0,
                        t1,
                        from,
                        to,
                        prim: p.clone(),
                    };
                    if !left {
                        e.from = to;
                        e.to = from;
                        if p.is_c {
                            e.t0 = t1;
                            e.t1 = t0;
                        }
                    }
                    edges.push(e);
                }
            }
            t0 = t1;
            from = to;
        }
    }
    let mut starts: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, e) in edges.iter().enumerate() {
        starts.entry(e.from).or_default().push(i);
    }
    let heading = |e: &OEdge, end: bool, points: &Vec<P2>| -> f64 {
        if e.line {
            let (a, b) = (points[e.from], points[e.to]);
            return js::atan2(b[1] - a[1], b[0] - a[0]);
        }
        (if end { e.t1 } else { e.t0 }) + if e.t1 > e.t0 { PI / 2.0 } else { -PI / 2.0 }
    };
    let mut used = vec![false; edges.len()];
    let mut loops: Vec<Vec<usize>> = vec![];
    for i in 0..edges.len() {
        if used[i] {
            continue;
        }
        let mut lp = vec![i];
        used[i] = true;
        let mut e = i;
        while edges[e].to != edges[i].from {
            let h = heading(&edges[e], true, &points);
            let mut best: Option<usize> = None;
            let mut turn = f64::NEG_INFINITY;
            if let Some(list) = starts.get(&edges[e].to) {
                for &j in list {
                    if used[j] {
                        continue;
                    }
                    let mut d = turn_pos(heading(&edges[j], false, &points) - h);
                    if d > PI {
                        d -= 2.0 * PI;
                    }
                    if d > turn {
                        turn = d;
                        best = Some(j);
                    }
                }
            }
            let Some(b) = best else { return refuse("open_loop") };
            used[b] = true;
            e = b;
            lp.push(e);
        }
        loops.push(lp);
    }
    let mut out = vec![];
    for lp in loops {
        let es: Vec<OEdge> = lp.iter().map(|i| edges[*i].clone()).collect();
        let mut poly: Vec<P2> = vec![];
        for e in &es {
            if e.line {
                poly.push(points[e.from]);
            } else {
                for k in 0..8 {
                    poly.push(circle_pt(e.c, e.r, e.t0 + (e.t1 - e.t0) * k as f64 / 8.0));
                }
            }
        }
        let mut area = 0.0;
        for k in 0..poly.len() {
            let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
            area += (a[0] * b[1] - b[0] * a[1]) / 2.0;
        }
        out.push(OutLoop { edges: es, poly, area, points: points.clone() });
    }
    Ok(out)
}
fn within(q: P2, poly: &[P2]) -> bool {
    let mut odd = false;
    let mut j = poly.len().wrapping_sub(1);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < a[0] + (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) {
            odd = !odd;
        }
        j = i;
    }
    odd
}

/// One upright body per separate part of the outline, from the floor at z up to `top`.
pub fn level_region(segs: &[FSeg], r: f64, z: f64, top: f64, tag: &str) -> R<Vec<Topo>> {
    if !(top - z > 1e-6) {
        return refuse("top");
    }
    let loops: Vec<OutLoop> = region_outline(segs, r)?.into_iter().filter(|l| l.area.abs() > 1e-6).collect();
    let mut outers: Vec<(usize, Vec<usize>)> = loops.iter().enumerate().filter(|(_, l)| l.area > 0.0).map(|(i, _)| (i, vec![])).collect();
    for (hi, h) in loops.iter().enumerate().filter(|(_, l)| l.area < 0.0) {
        let mut best: Option<usize> = None;
        for (oi, (li, _)) in outers.iter().enumerate() {
            let o = &loops[*li];
            if o.area > -h.area && within(h.poly[0], &o.poly) && best.map_or(true, |b| o.area < loops[outers[b].0].area) {
                best = Some(oi);
            }
        }
        let Some(b) = best else { return refuse("open_loop") };
        outers[b].1.push(hi);
    }
    let mut res = vec![];
    for (n, (oi, holes)) in outers.iter().enumerate() {
        let mut s = Shell::new(2e-6);
        let name = format!("{tag}.r{n}");
        let curve = |l: &OutLoop, e: &OEdge, h: f64| -> Curve {
            let (p, q) = (l.points[e.from], l.points[e.to]);
            if e.line {
                line_c([p[0], p[1], h], [q[0], q[1], h])
            } else {
                arc_c([e.c[0], e.c[1], h], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], e.r, e.t0, e.t1)
            }
        };
        let mut all: Vec<&OutLoop> = vec![&loops[*oi]];
        all.extend(holes.iter().map(|h| &loops[*h]));
        for (k, l) in all.iter().enumerate() {
            for (i, e) in l.edges.iter().enumerate() {
                let (p, q) = (l.points[e.from], l.points[e.to]);
                let up = |v: P2| line_c([v[0], v[1], z], [v[0], v[1], top]);
                let curves = [curve(l, e, z), up(q), curve(l, e, top), up(p)];
                let face = format!("{name}.wall:{k}.{i}");
                if e.line {
                    let ln = hyp(p, q);
                    let o = [(q[1] - p[1]) / ln, -(q[0] - p[0]) / ln, 0.0];
                    s.plane_face(&face, [p[0], p[1], z], o, &curves, &[])?;
                } else {
                    let tm = (e.t0 + e.t1) / 2.0;
                    let away = if e.t1 > e.t0 { 1.0 } else { -1.0 };
                    s.face(
                        &face,
                        cyl([e.c[0], e.c[1], z], Z, e.r, [1.0, 0.0, 0.0]),
                        away,
                        [away * js::cos(tm), away * js::sin(tm), 0.0],
                        &curves,
                        &[],
                    )?;
                }
            }
        }
        for (face, h, o) in [("floor", z, mul(Z, -1.0)), ("lid", top, Z)] {
            let rings: Vec<Vec<Curve>> = all.iter().map(|l| l.edges.iter().map(|e| curve(l, e, h)).collect()).collect();
            s.plane_face(&format!("{name}.{face}"), [0.0, 0.0, h], o, &rings[0], &rings[1..])?;
        }
        res.push(s.topo());
    }
    Ok(res)
}

// ------------------------------------------------------------------------------------------------ overlapping passes of a round tool

/// A part of the outline at the radius r: a line `{ p, e, n }` or a circle `{ c, rad }`.
#[derive(Clone, Copy, Debug)]
struct RC {
    is_c: bool,
    c: P2,
    rad: f64,
    p: P2,
    e: P2,
    n: P2,
}
fn ridge_curve(pr: &Prim, r: f64) -> RC {
    if pr.is_c {
        return RC { is_c: true, c: pr.c, rad: pr.k + pr.m * r, p: [0.0; 2], e: [0.0; 2], n: [0.0; 2] };
    }
    let l = hyp(pr.ga, pr.gb);
    let e = [(pr.gb[0] - pr.ga[0]) / l, (pr.gb[1] - pr.ga[1]) / l];
    let n = [-e[1] * pr.s, e[0] * pr.s];
    RC { is_c: false, c: [0.0; 2], rad: 0.0, p: [pr.ga[0] + n[0] * r, pr.ga[1] + n[1] * r], e, n }
}
/// Where two of them meet: the two branches, always in the same order.
fn crossing(g: &RC, h: &RC) -> Vec<P2> {
    if g.is_c && !h.is_c {
        return crossing(h, g);
    }
    if !g.is_c && !h.is_c {
        let den = g.e[0] * h.e[1] - g.e[1] * h.e[0];
        if den.abs() < 1e-9 {
            return vec![];
        }
        let u = ((h.p[0] - g.p[0]) * h.e[1] - (h.p[1] - g.p[1]) * h.e[0]) / den;
        let q = [g.p[0] + g.e[0] * u, g.p[1] + g.e[1] * u];
        return vec![q, q];
    }
    let (foot, dir, k2);
    if !g.is_c {
        let w = (h.c[0] - g.p[0]) * g.e[0] + (h.c[1] - g.p[1]) * g.e[1];
        foot = [g.p[0] + g.e[0] * w, g.p[1] + g.e[1] * w];
        dir = g.e;
        k2 = h.rad * h.rad - ((foot[0] - h.c[0]).powi(2) + (foot[1] - h.c[1]).powi(2));
    } else {
        let d = hyp(g.c, h.c);
        if d < 1e-7 {
            return vec![];
        }
        let u = [(h.c[0] - g.c[0]) / d, (h.c[1] - g.c[1]) / d];
        let w = (d * d + g.rad * g.rad - h.rad * h.rad) / (2.0 * d);
        foot = [g.c[0] + u[0] * w, g.c[1] + u[1] * w];
        dir = [-u[1], u[0]];
        k2 = g.rad * g.rad - w * w;
    }
    let k = if k2 > 1e-11 { k2.sqrt() } else { 0.0 };
    vec![[foot[0] - dir[0] * k, foot[1] - dir[1] * k], [foot[0] + dir[0] * k, foot[1] + dir[1] * k]]
}
/// Positive while two parts cross, negative while they are apart (two lines, or centres that coincide: none).
fn gap(g: &RC, h: &RC) -> Option<f64> {
    if g.is_c && !h.is_c {
        return gap(h, g);
    }
    if !g.is_c && !h.is_c {
        return None;
    }
    if !g.is_c {
        let w = (h.c[0] - g.p[0]) * g.e[0] + (h.c[1] - g.p[1]) * g.e[1];
        return Some(h.rad * h.rad - ((g.p[0] + g.e[0] * w - h.c[0]).powi(2) + (g.p[1] + g.e[1] * w - h.c[1]).powi(2)));
    }
    let d = hyp(g.c, h.c);
    if d < 1e-7 {
        return None;
    }
    let w = (d * d + g.rad * g.rad - h.rad * h.rad) / (2.0 * d);
    Some(g.rad * g.rad - w * w)
}
/// How a corner is followed by radius.
#[derive(Clone)]
enum RvAt {
    Straight { foot: P2, n: P2 },
    Circ { c: P2, k: f64, m: f64, t: f64 },
    Lines { p0: P2, d: P2 },
    Cross { g: Box<Prim>, h: Box<Prim>, b: usize },
}
#[derive(Clone)]
struct RV {
    at: RvAt,
    dir: Option<P2>,
    foot: Option<P2>,
    stretch: Option<f64>,
}
impl RV {
    fn at(&self, r: f64) -> Option<P2> {
        match &self.at {
            RvAt::Straight { foot, n } => Some([foot[0] + n[0] * r, foot[1] + n[1] * r]),
            RvAt::Circ { c, k, m, t } => Some(circle_pt(*c, k + m * r, *t)),
            RvAt::Lines { p0, d } => Some([p0[0] + d[0] * r, p0[1] + d[1] * r]),
            RvAt::Cross { g, h, b } => crossing(&ridge_curve(g.as_ref(), r), &ridge_curve(h.as_ref(), r)).get(*b).copied(),
        }
    }
}
/// The corner between two parts, followed by radius. `seen`: the corner at the radius rm.
fn ridge_vertex(g: &Prim, h: &Prim, seen: P2, rm: f64) -> R<RV> {
    if !g.is_c && !h.is_c {
        let x = ridge_curve(g, 0.0);
        let y = ridge_curve(h, 0.0);
        if (x.e[0] * y.e[1] - x.e[1] * y.e[0]).abs() < 1e-9 && x.n[0] * y.n[0] + x.n[1] * y.n[1] > 0.0 {
            let foot = [seen[0] - x.n[0] * rm, seen[1] - x.n[1] * rm];
            return Ok(RV { at: RvAt::Straight { foot, n: x.n }, dir: Some(x.n), foot: Some(foot), stretch: None });
        }
    }
    if g.id == h.id || (g.is_c && h.is_c && g.m == h.m && (g.k - h.k).abs() < 1e-7 && hyp(g.c, h.c) < 1e-7) {
        let t = js::atan2(seen[1] - g.c[1], seen[0] - g.c[0]);
        return Ok(RV {
            at: RvAt::Circ { c: g.c, k: g.k, m: g.m, t },
            dir: Some([js::cos(t) * g.m, js::sin(t) * g.m]),
            foot: Some(circle_pt(g.c, g.k, t)),
            stretch: None,
        });
    }
    if !g.is_c && !h.is_c {
        let p0 = crossing(&ridge_curve(g, 0.0), &ridge_curve(h, 0.0)).first().copied();
        let p1 = crossing(&ridge_curve(g, 1.0), &ridge_curve(h, 1.0)).first().copied();
        let (Some(p0), Some(p1)) = (p0, p1) else { return refuse("shape") };
        let d = [p1[0] - p0[0], p1[1] - p0[1]];
        let l = js::hypot2(d[0], d[1]);
        return Ok(RV { at: RvAt::Lines { p0, d }, dir: Some([d[0] / l, d[1] / l]), foot: Some(p0), stretch: Some(l) });
    }
    let two = crossing(&ridge_curve(g, rm), &ridge_curve(h, rm));
    if two.is_empty() {
        return refuse("shape");
    }
    let b = if hyp(two[0], seen) <= hyp(two[1], seen) { 0 } else { 1 };
    if hyp(two[0], two[1]) < 1e-5 {
        let c = if g.is_c { g } else { h };
        let q = two[b];
        let l = hyp(q, c.c);
        let dir = [(q[0] - c.c[0]) / l * c.m, (q[1] - c.c[1]) / l * c.m];
        let foot = circle_pt(c.c, c.k, js::atan2(q[1] - c.c[1], q[0] - c.c[0]));
        return Ok(RV { at: RvAt::Straight { foot, n: dir }, dir: Some(dir), foot: Some(foot), stretch: None });
    }
    Ok(RV { at: RvAt::Cross { g: Box::new(g.clone()), h: Box::new(h.clone()), b }, dir: None, foot: None, stretch: None })
}
/// The corner's way from the radius a + c sin f0 to a + c sin f1, as a curve in space.
fn ridge_edge(t: &Shape, v: &RV, z: f64, f0: f64, f1: f64, p0: V3, p1: V3) -> R<Curve> {
    let (a, c) = (t.a, t.c);
    if let (Some(dir), Some(foot)) = (v.dir, v.foot) {
        let st = v.stretch.unwrap_or(1.0);
        let st = if st == 0.0 || st.is_nan() { 1.0 } else { st };
        let o = [foot[0] + dir[0] * a * st, foot[1] + dir[1] * a * st, z + c];
        let x = [dir[0], dir[1], 0.0];
        return Ok(if matches!(v.stretch, Some(s) if s != 0.0 && !s.is_nan()) && (st - 1.0).abs() > 1e-9 {
            ell_c(o, x, Z, c * st, c, f0 - PI / 2.0, f1 - PI / 2.0)
        } else {
            arc_c(o, x, Z, c, f0 - PI / 2.0, f1 - PI / 2.0)
        });
    }
    let sharp = |f: f64, g: f64| -> bool {
        let q = |e: f64| v.at(a + c * js::sin(f + (g - f) * e));
        let (o, p, r) = (q(0.0), q(1e-4), q(4e-4));
        match (o, p, r) {
            (Some(o), Some(p), Some(r)) => hyp(o, p) > 1e-9 && hyp(o, r) < 3.0 * hyp(o, p),
            _ => false,
        }
    };
    let s0 = sharp(f0, f1);
    let s1 = sharp(f1, f0);
    let ease = |u: f64| -> f64 {
        if s0 && s1 {
            u * u * (3.0 - 2.0 * u)
        } else if s0 {
            u * u
        } else if s1 {
            u * (2.0 - u)
        } else {
            u
        }
    };
    let point = |u: f64| -> R<V3> {
        let f = f0 + (f1 - f0) * ease(u);
        let Some(q) = v.at(a + c * js::sin(f)) else { return refuse("shape") };
        Ok([q[0], q[1], z + c * (1.0 - js::cos(f))])
    };
    let mut n = 17usize;
    loop {
        let us: Vec<f64> = (0..n).map(|k| k as f64 / (n - 1) as f64).collect();
        let ic = cubic(&us);
        let mut vals = vec![];
        for (k, u) in us.iter().enumerate() {
            vals.push(if k == 0 {
                p0
            } else if k == n - 1 {
                p1
            } else {
                point(*u)?
            });
        }
        let cps = ic.solve3(&vals)?;
        let mut err = 0.0;
        for k in 0..n - 1 {
            let u = (k as f64 + 0.5) / (n - 1) as f64;
            err = js::max(err, len(sub(bs_point(ic.deg, &ic.knots, &cps, None, u), point(u)?)));
        }
        if err < 1e-6 || n > 250 {
            return Ok(Curve::Bs(BsData { deg: ic.deg, knots: ic.knots.clone(), cps, w: None }));
        }
        n = 2 * n - 1;
    }
}
/// Lines on one straight line that touch or overlap are one line.
fn one_lines(segs: &[FSeg]) -> Vec<FSeg> {
    let mut out: Vec<FSeg> = segs.iter().filter(|g| matches!(g, FSeg::Arc { .. })).cloned().collect();
    let mut lines: Vec<(P2, P2)> = segs.iter().filter_map(|g| if let FSeg::Line { a, b } = g { Some((*a, *b)) } else { None }).collect();
    while !lines.is_empty() {
        let (ga, gb) = lines.remove(0);
        let l = hyp(ga, gb);
        let e = [(gb[0] - ga[0]) / l, (gb[1] - ga[1]) / l];
        let along = |p: P2| (p[0] - ga[0]) * e[0] + (p[1] - ga[1]) * e[1];
        let off = |p: P2| ((p[0] - ga[0]) * e[1] - (p[1] - ga[1]) * e[0]).abs();
        let (mut lo, mut hi) = (0.0, l);
        let mut i: i64 = 0;
        while (i as usize) < lines.len() {
            let (ha, hb) = lines[i as usize];
            let (s, t) = (along(ha), along(hb));
            if off(ha) > 1e-7 || off(hb) > 1e-7 || js::min(s, t) > hi + 1e-6 || js::max(s, t) < lo - 1e-6 {
                i += 1;
                continue;
            }
            lo = js::min(js::min(lo, s), t);
            hi = js::max(js::max(hi, s), t);
            lines.remove(i as usize);
            i = 0;
        }
        out.push(if lo == 0.0 && hi == l {
            FSeg::Line { a: ga, b: gb }
        } else {
            FSeg::Line { a: [ga[0] + e[0] * lo, ga[1] + e[1] * lo], b: [ga[0] + e[0] * hi, ga[1] + e[1] * hi] }
        });
    }
    out
}

/// The body of overlapping level passes `segs` of a ball-end or bull-nose tool with the floor at z, up to `top`.
pub fn ridge_region(t: &Shape, segs: &[FSeg], z: f64, top: f64, tag: &str) -> R<Vec<Topo>> {
    ridge_region_shift(t, segs, z, top, tag, 0)
}
/// The same body written about another origin (shift 1 to 3), what the JS `retry(k)` gives.
pub fn ridge_region_shift(t: &Shape, segs: &[FSeg], z: f64, top: f64, tag: &str, shift: usize) -> R<Vec<Topo>> {
    let (c, r) = (t.c, t.r);
    if !(top - z > c + 1e-6) {
        return refuse("top");
    }
    let mut xs = vec![];
    let mut ys = vec![];
    for g in segs {
        match g {
            FSeg::Arc { c, rho, .. } => {
                xs.extend([c[0] - rho, c[0] + rho]);
                ys.extend([c[1] - rho, c[1] + rho]);
            }
            FSeg::Line { a, b } => {
                xs.extend([a[0], b[0]]);
                ys.extend([a[1], b[1]]);
            }
        }
    }
    let mn = |v: &Vec<f64>| v.iter().copied().fold(f64::INFINITY, js::min);
    let mx = |v: &Vec<f64>| v.iter().copied().fold(f64::NEG_INFINITY, js::max);
    let lo = [mn(&xs), mn(&ys)];
    let mid = [(lo[0] + mx(&xs)) / 2.0, (lo[1] + mx(&ys)) / 2.0];
    let origins = [mid, lo, [mid[0] + 7.3125, mid[1] + 3.1875], [lo[0] - r - 1.5, lo[1] - r - 2.25]];
    let Some(&[ox, oy]) = origins.get(shift) else { return refuse("shape") };
    let mv = |p: P2| [p[0] - ox, p[1] - oy];
    let local: Vec<FSeg> = one_lines(segs)
        .iter()
        .map(|g| match g {
            FSeg::Arc { c, rho, t0, span } => FSeg::Arc { c: mv(*c), rho: *rho, t0: *t0, span: *span },
            FSeg::Line { a, b } => FSeg::Line { a: mv(*a), b: mv(*b) },
        })
        .collect();
    let mut k = 0;
    loop {
        let res =
            if k > 0 { ridge_bodies(t, &nudged(&local, k as f64), 0.0, top - z, tag) } else { ridge_bodies(t, &local, 0.0, top - z, tag) };
        match res {
            Ok(out) => {
                return Ok(out
                    .into_iter()
                    .map(|mut tp| {
                        tp.place = Some([1.0, 0.0, 0.0, ox, 0.0, 1.0, 0.0, oy, 0.0, 0.0, 1.0, z, 0.0, 0.0, 0.0, 1.0]);
                        tp.retry = shift == 0;
                        tp
                    })
                    .collect());
            }
            Err(e) => {
                if e.code != "open_loop" || k == 3 {
                    return Err(e);
                }
            }
        }
        k += 1;
    }
}

struct Near {
    f: f64,
    loops: Vec<OutLoop>,
    s: String,
}
struct RunPiece {
    c: Curve,
    p: P2,
    q: P2,
    high: Option<Curve>,
}
struct Corner2 {
    v: RV,
    p: P2,
    q: P2,
}
struct Part {
    e: OEdge,
    prim: Prim,
    s: usize,
    t: usize,
    ccw: bool,
}
struct Band {
    f0: f64,
    f1: f64,
    rm: f64,
    parts: Vec<Part>,
    corners: Vec<Corner2>,
}
struct RoundFace {
    shell: usize,
    surf: Surface,
    n_out: V3,
    name: String,
    curves: Vec<(Curve, bool)>,
}
struct FlatLoop {
    lp: Vec<RunPiece>,
    poly: Vec<P2>,
    area: f64,
}

struct Ridge<'a> {
    t: Shape,
    segs: &'a [FSeg],
    cuts: Vec<f64>,
    evals: usize,
}
impl Ridge<'_> {
    fn r_of(&self, f: f64) -> f64 {
        self.t.a + self.t.c * js::sin(f)
    }
    fn outline(&self, r: f64) -> R<Vec<OutLoop>> {
        Ok(outline_of(self.segs, r)?.into_iter().filter(|l| l.area.abs() > 1e-9).collect())
    }
    fn tried(&self, r: f64) -> R<Vec<OutLoop>> {
        let ds = [0.0, 1e-9, -1e-9, 7e-9, 3e-6, -3e-6];
        for d in ds {
            match self.outline(r + d) {
                Ok(v) => return Ok(v),
                Err(e) => {
                    if d == -3e-6 {
                        return Err(e);
                    }
                }
            }
        }
        refuse("shape")
    }
    fn make(loops: &[OutLoop]) -> String {
        let mut v: Vec<String> = vec![];
        for l in loops {
            let ids: Vec<&str> = l.edges.iter().map(|e| e.prim.id.as_str()).collect();
            let n = ids.len();
            for i in 0..n {
                v.push(format!("{}>{}>{}", ids[(i + n - 1) % n], ids[i], ids[(i + 1) % n]));
            }
        }
        v.sort();
        v.join(" ")
    }
    fn near(&self, f: f64, w: f64) -> Option<Near> {
        for d in [0.0, 0.13, -0.19, 0.31, -0.37, 0.41] {
            if let Ok(loops) = self.outline(self.r_of(f + d * w)) {
                let s = Self::make(&loops);
                return Some(Near { f: f + d * w, loops, s });
            }
        }
        None
    }
    fn exact(&self, f0: f64, f1: f64) -> f64 {
        let (a, c) = (self.t.a, self.t.c);
        let lo = 2e-3;
        let mid = (f0 + f1) / 2.0;
        let rm = self.r_of(mid);
        let mut best: Option<f64> = None;
        fn root(best: &mut Option<f64>, rm: f64, f: &dyn Fn(f64) -> Option<f64>) {
            let (mut x0, mut x1) = (rm - 3e-4, rm + 3e-4);
            let (Some(mut y0), Some(y1)) = (f(x0), f(x1)) else { return };
            if y0 * y1 > 0.0 || y0 == y1 {
                return;
            }
            for _ in 0..60 {
                let m = (x0 + x1) / 2.0;
                let Some(y) = f(m) else { return };
                if y * y0 > 0.0 {
                    x0 = m;
                    y0 = y;
                } else {
                    x1 = m;
                }
            }
            let r = (x0 + x1) / 2.0;
            if best.map_or(true, |b| (r - rm).abs() < (b - rm).abs()) {
                *best = Some(r);
            }
        }
        for side in [f0 - 2e-4, f1 + 2e-4] {
            let Some(q) = self.near(js::max(lo, js::min(PI / 2.0 - lo, side)), 1e-4) else { continue };
            let r = self.r_of(q.f);
            for l in &q.loops {
                let n = l.edges.len();
                let v: Vec<Option<RV>> = (0..n)
                    .map(|i| ridge_vertex(&l.edges[(i + n - 1) % n].prim, &l.edges[i].prim, l.points[l.edges[i].from], r).ok())
                    .collect();
                for (i, e) in l.edges.iter().enumerate() {
                    let g = &l.edges[(i + n - 1) % n].prim;
                    let h = &e.prim;
                    let (Some(vs), Some(vt)) = (&v[i], &v[(i + 1) % n]) else { continue };
                    if g.id != h.id && vs.dir.is_none() {
                        root(&mut best, rm, &|x| gap(&ridge_curve(g, x), &ridge_curve(h, x)));
                    }
                    let (Some(sp), Some(tp)) = (vs.at(r), vt.at(r)) else { continue };
                    let mut dx = tp[0] - sp[0];
                    let mut dy = tp[1] - sp[1];
                    let ln = js::hypot2(dx, dy);
                    if ln < 1e-7 {
                        continue;
                    }
                    dx /= ln;
                    dy /= ln;
                    root(&mut best, rm, &|x| match (vs.at(x), vt.at(x)) {
                        (Some(p), Some(q2)) => Some((q2[0] - p[0]) * dx + (q2[1] - p[1]) * dy),
                        _ => None,
                    });
                }
            }
        }
        match best {
            Some(b) if (b - rm).abs() <= 2e-4 => js::asin(clamp11((b - a) / c)),
            _ => mid,
        }
    }
    fn walk(&mut self, p0: &Near, p1: &Near) -> R<()> {
        if p0.s == p1.s {
            return Ok(());
        }
        self.evals += 1;
        if self.evals > 1500 {
            return refuse("shape");
        }
        let w = p1.f - p0.f;
        let m = if w > 2e-5 { self.near((p0.f + p1.f) / 2.0, w) } else { None };
        match m {
            Some(m) if m.f > p0.f && m.f < p1.f => {
                self.walk(p0, &m)?;
                self.walk(&m, p1)?;
            }
            _ => {
                let f = self.exact(p0.f, p1.f);
                if f - self.cuts[self.cuts.len() - 1] > 1e-4 {
                    self.cuts.push(f);
                }
            }
        }
        Ok(())
    }
}

fn ridge_bodies(t: &Shape, segs: &[FSeg], z: f64, top: f64, tag: &str) -> R<Vec<Topo>> {
    let (a, c, r) = (t.a, t.c, t.r);
    let mut rd = Ridge { t: *t, segs, cuts: vec![0.0], evals: 0 };
    let n_samples = 40usize;
    let lo = 2e-3;
    let samples: Vec<f64> = (0..=n_samples)
        .map(|i| {
            if i == 0 {
                lo
            } else if i == n_samples {
                PI / 2.0 - lo
            } else {
                PI / 2.0 * i as f64 / n_samples as f64
            }
        })
        .collect();
    let mut prev = rd.near(samples[0], 1e-4);
    for i in 1..=n_samples {
        let q = rd.near(samples[i], 1e-4);
        let (Some(p), Some(qq)) = (&prev, &q) else { return refuse("open_loop") };
        rd.walk(p, qq)?;
        prev = q;
    }
    while rd.cuts.len() > 1 && PI / 2.0 - rd.cuts[rd.cuts.len() - 1] < 1e-4 {
        rd.cuts.pop();
    }
    rd.cuts.push(PI / 2.0);
    let cuts = rd.cuts.clone();
    let r_of = |f: f64| a + c * js::sin(f);
    let z_of = |f: f64| z + c * (1.0 - js::cos(f));
    // corners at each cut radius, shared by the band under it and the band over it
    let mut levels: Vec<Vec<P2>> = cuts.iter().map(|_| vec![]).collect();
    let shared = |levels: &mut Vec<Vec<P2>>, k: usize, p: P2| -> P2 {
        if let Some(q) = levels[k].iter().find(|o| hyp(**o, p) < 6e-5) {
            return *q;
        }
        levels[k].push(p);
        p
    };
    let mut bands: Vec<Band> = vec![];
    for k in 0..cuts.len() - 1 {
        let (f0, f1) = (cuts[k], cuts[k + 1]);
        let rm = r_of((f0 + f1) / 2.0);
        let loops = rd.tried(rm)?;
        let mut parts = vec![];
        let mut corners_all: Vec<Corner2> = vec![];
        for l in &loops {
            let n = l.edges.len();
            let base = corners_all.len();
            for (i, e) in l.edges.iter().enumerate() {
                let before = &l.edges[(i + n - 1) % n];
                let v = ridge_vertex(&before.prim, &e.prim, l.points[e.from], rm)?;
                let (p, q) = (v.at(r_of(f0)), v.at(r_of(f1)));
                let (Some(p), Some(q)) = (p, q) else { return refuse("shape") };
                let (p, q) = (shared(&mut levels, k, p), shared(&mut levels, k + 1, q));
                corners_all.push(Corner2 { v, p, q });
            }
            for (i, e) in l.edges.iter().enumerate() {
                parts.push(Part { e: e.clone(), prim: e.prim.clone(), s: base + i, t: base + (i + 1) % n, ccw: e.line || e.t1 > e.t0 });
            }
        }
        bands.push(Band { f0, f1, rm, parts, corners: corners_all });
    }
    // one part of the outline between two corners at radius r, cut at every other corner that lies on it
    let run = |levels: &Vec<Vec<P2>>, part: &Part, rr: f64, p: P2, q: P2, k: usize| -> Vec<RunPiece> {
        let g = ridge_curve(&part.prim, rr);
        let h = z_of(cuts[k]);
        let up = |v: P2| [v[0], v[1], h];
        if !g.is_c {
            let d = [q[0] - p[0], q[1] - p[1]];
            let l = js::hypot2(d[0], d[1]);
            if l < 3e-5 {
                return vec![];
            }
            let mut on: Vec<(f64, P2)> = levels[k]
                .iter()
                .map(|v| (((v[0] - p[0]) * d[0] + (v[1] - p[1]) * d[1]) / (l * l), *v))
                .filter(|(t, v)| t * l > 3e-5 && (1.0 - t) * l > 3e-5 && ((v[0] - p[0]) * d[1] - (v[1] - p[1]) * d[0]).abs() / l < 3e-5)
                .collect();
            on.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
            let mut pts = vec![p];
            pts.extend(on.iter().map(|x| x.1));
            pts.push(q);
            return (1..pts.len())
                .map(|i| RunPiece { c: line_c(up(pts[i - 1]), up(pts[i])), p: pts[i - 1], q: pts[i], high: None })
                .collect();
        }
        if g.rad < 3e-5 || hyp(p, q) < 3e-5 {
            return vec![];
        }
        let ang = |v: P2| js::atan2(v[1] - g.c[1], v[0] - g.c[0]);
        let t0 = ang(p);
        let sg = if part.ccw { 1.0 } else { -1.0 };
        let span = turn_pos(sg * (ang(q) - t0));
        if span > 2.0 * PI - 1e-4 {
            return vec![];
        }
        let mut on: Vec<(f64, P2)> = levels[k]
            .iter()
            .map(|v| (turn_pos(sg * (ang(*v) - t0)), *v))
            .filter(|(t, v)| t * g.rad > 3e-5 && (span - t) * g.rad > 3e-5 && (hyp(*v, g.c) - g.rad).abs() < 3e-5)
            .collect();
        on.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut pts = vec![(0.0, p)];
        pts.extend(on);
        pts.push((span, q));
        (1..pts.len())
            .map(|i| RunPiece {
                c: arc_c([g.c[0], g.c[1], h], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], g.rad, t0 + sg * pts[i - 1].0, t0 + sg * pts[i].0),
                p: pts[i - 1].1,
                q: pts[i].1,
                high: None,
            })
            .collect()
    };
    // which separate body each part belongs to: the loops of the top outline, a hole with its outer loop
    let top_loops: Vec<OutLoop> = outline_of(segs, r)?.into_iter().filter(|l| l.area.abs() > 1e-6).collect();
    let outers: Vec<&OutLoop> = top_loops.iter().filter(|l| l.area > 0.0).collect();
    if outers.is_empty() {
        return refuse("open_loop");
    }
    let home_of = |p: P2| -> R<usize> {
        let mut best: Option<usize> = None;
        for (i, o) in outers.iter().enumerate() {
            if within(p, &o.poly) && best.map_or(true, |b| o.area < outers[b].area) {
                best = Some(i);
            }
        }
        match best {
            Some(b) => Ok(b),
            None => refuse("open_loop"),
        }
    };
    let mut shells: Vec<Shell> = outers.iter().map(|_| Shell::new(2e-5)).collect();
    let left_of = |cv: &Curve| -> P2 {
        let m = curve_point(cv, 0.5);
        let f = curve_point(cv, 0.501);
        let d = [f[0] - m[0], f[1] - m[1]];
        let l = js::hypot2(d[0], d[1]);
        [m[0] - d[1] / l * 2e-3, m[1] + d[0] / l * 2e-3]
    };
    let side_of = |e: &OEdge| -> R<usize> {
        let s = &e.prim;
        if !s.is_c {
            return home_of([s.ga[0] / 2.0 + s.gb[0] / 2.0, s.ga[1] / 2.0 + s.gb[1] / 2.0]);
        }
        let tt = (e.t0 + e.t1) / 2.0;
        home_of(circle_pt(s.c, js::max(0.0, s.k + s.m * (r - r / 2.0)), tt))
    };
    // the round faces, band by band; those of one part on one surface are then one face
    let mut round_keys: Vec<(String, Vec<RoundFace>)> = vec![];
    for (k, band) in bands.iter().enumerate() {
        let (f0, f1) = (band.f0, band.f1);
        let fm = (f0 + f1) / 2.0;
        for (i, part) in band.parts.iter().enumerate() {
            let pr = &part.prim;
            let sh = side_of(&part.e)?;
            let (ps, pt) = (&band.corners[part.s], &band.corners[part.t]);
            let low = run(&levels, part, r_of(f0), ps.p, pt.p, k);
            let high = run(&levels, part, r_of(f1), ps.q, pt.q, k + 1);
            let rail = |cn: &Corner2| ridge_edge(t, &cn.v, z, f0, f1, [cn.p[0], cn.p[1], z_of(f0)], [cn.q[0], cn.q[1], z_of(f1)]);
            let mut curves: Vec<(Curve, bool)> = low.into_iter().chain(high).map(|x| (x.c, true)).collect();
            curves.push((rail(pt)?, false));
            curves.push((rail(ps)?, false));
            let g = ridge_curve(pr, band.rm);
            let seen = if part.e.line { 0.0 } else { (part.e.t0 + part.e.t1) / 2.0 };
            let hh = if pr.is_c { [js::cos(seen) * pr.m, js::sin(seen) * pr.m, 0.0] } else { [g.n[0], g.n[1], 0.0] };
            let n_out = add(mul(hh, js::sin(fm)), mul(Z, -js::cos(fm)));
            let surf = if !pr.is_c {
                let b = ridge_curve(pr, a);
                let ax = [b.e[0], b.e[1], 0.0];
                cyl([b.p[0], b.p[1], z + c], ax, c, any_perp(ax))
            } else {
                let m = pr.k + pr.m * a;
                let o = [pr.c[0], pr.c[1], z + c];
                let away = [-js::cos(seen), -js::sin(seen), 0.0];
                if m < -1e-9 {
                    return refuse("tight");
                }
                if m < 1e-9 { sph(o, c, Z, away) } else { tor(o, Z, m, c, away) }
            };
            let key = format!("{} {}", sh, pr.id);
            let rf = RoundFace { shell: sh, surf, n_out, name: format!("{tag}.b{k}.{i}"), curves };
            match round_keys.iter_mut().find(|(kk, _)| *kk == key) {
                Some((_, l)) => l.push(rf),
                None => round_keys.push((key, vec![rf])),
            }
        }
    }
    let same = |x: &Curve, y: &Curve| -> bool {
        let ends = [curve_point(x, 0.0), curve_point(x, 1.0)];
        let other = [curve_point(y, 0.0), curve_point(y, 1.0)];
        let m = len(sub(curve_point(x, 0.5), curve_point(y, 0.5))) < 2e-4;
        m && ((len(sub(ends[0], other[0])) < 1e-4 && len(sub(ends[1], other[1])) < 1e-4)
            || (len(sub(ends[0], other[1])) < 1e-4 && len(sub(ends[1], other[0])) < 1e-4))
    };
    for (_, list) in round_keys.iter_mut() {
        let mut i = 0;
        while i < list.len() {
            let mut j = i + 1;
            while j < list.len() {
                let mut shared_idx: HashSet<usize> = HashSet::new();
                let mut gone: Vec<usize> = vec![];
                for (xi, x) in list[i].curves.iter().enumerate() {
                    if !x.1 {
                        continue;
                    }
                    let n = list[j].curves.iter().enumerate().position(|(q, y)| y.1 && !shared_idx.contains(&q) && same(&x.0, &y.0));
                    if let Some(n) = n {
                        shared_idx.insert(n);
                        gone.push(xi);
                    }
                }
                if gone.is_empty() {
                    j += 1;
                    continue;
                }
                let g = list.remove(j);
                let f = &mut list[i];
                let mut nc: Vec<(Curve, bool)> =
                    f.curves.iter().enumerate().filter(|(xi, _)| !gone.contains(xi)).map(|(_, x)| x.clone()).collect();
                nc.extend(g.curves.iter().enumerate().filter(|(q, _)| !shared_idx.contains(q)).map(|(_, x)| x.clone()));
                f.curves = nc;
                f.n_out = add(f.n_out, g.n_out);
                j = i + 1;
            }
            i += 1;
        }
        for f in list.iter() {
            let cs: Vec<Curve> = f.curves.iter().map(|x| x.0.clone()).collect();
            shells[f.shell].face(&f.name, f.surf.clone(), 1.0, norm(f.n_out), &cs, &[])?;
        }
    }
    // the floor (a bull-nose tool has one), the walls above the corner and the lid
    let flats = |levels: &Vec<Vec<P2>>, band: &Band, k: usize, rr: f64, level: bool| -> R<Vec<FlatLoop>> {
        let mut all: Vec<RunPiece> = vec![];
        for part in &band.parts {
            let (ps, pt) = (&band.corners[part.s], &band.corners[part.t]);
            let (s, tt) = if level { (ps.q, pt.q) } else { (ps.p, pt.p) };
            all.extend(run(levels, part, rr, s, tt, k));
        }
        let mid = |x: &RunPiece| curve_point(&x.c, 0.5);
        let twin: Vec<Option<usize>> = (0..all.len())
            .map(|i| {
                (0..all.len()).find(|&j| {
                    j != i
                        && hyp(all[i].p, all[j].q) < 6e-5
                        && hyp(all[i].q, all[j].p) < 6e-5
                        && len(sub(mid(&all[i]), mid(&all[j]))) < 1e-4
                })
            })
            .collect();
        let mut left: Vec<RunPiece> = all.into_iter().enumerate().filter(|(i, _)| twin[*i].is_none()).map(|(_, x)| x).collect();
        let mut loops = vec![];
        while !left.is_empty() {
            let mut lp = vec![left.remove(0)];
            loop {
                let last_q = lp[lp.len() - 1].q;
                if !(hyp(last_q, lp[0].p) > 6e-5 || lp.len() < 2) {
                    break;
                }
                let i = left.iter().position(|x| hyp(x.p, last_q) < 6e-5);
                let Some(i) = i else {
                    if hyp(last_q, lp[0].p) <= 6e-5 {
                        break;
                    }
                    return refuse("open_loop");
                };
                lp.push(left.remove(i));
            }
            let poly3: Vec<V3> = lp.iter().flat_map(|x| (0..8).map(|j| curve_point(&x.c, j as f64 / 8.0)).collect::<Vec<_>>()).collect();
            let mut area = 0.0;
            for j in 0..poly3.len() {
                let (p, q) = (poly3[j], poly3[(j + 1) % poly3.len()]);
                area += (p[0] * q[1] - q[0] * p[1]) / 2.0;
            }
            loops.push(FlatLoop { lp, poly: poly3.iter().map(|p| [p[0], p[1]]).collect(), area });
        }
        Ok(loops)
    };
    // faceOf(loops, height, n, name, level)
    let face_of = |shells: &mut Vec<Shell>, loops: &Vec<FlatLoop>, n: V3, name: &str, level: bool| -> R<()> {
        let mut out: Vec<(usize, Vec<usize>)> = loops.iter().enumerate().filter(|(_, l)| l.area > 1e-6).map(|(i, _)| (i, vec![])).collect();
        for (hi, hole) in loops.iter().enumerate().filter(|(_, l)| l.area < -1e-6) {
            let mut best: Option<usize> = None;
            for (oi, (li, _)) in out.iter().enumerate() {
                let o = &loops[*li];
                if o.area > -hole.area && within(hole.poly[0], &o.poly) && best.map_or(true, |b| o.area < loops[out[b].0].area) {
                    best = Some(oi);
                }
            }
            let Some(b) = best else { return refuse("open_loop") };
            out[b].1.push(hi);
        }
        for (i, (li, holes)) in out.iter().enumerate() {
            let l = &loops[*li];
            let home = home_of(if level { left_of(&l.lp[0].c) } else { l.poly[1] })?;
            let curves: Vec<Curve> = l.lp.iter().map(|x| x.c.clone()).collect();
            let hs: Vec<Vec<Curve>> = holes.iter().map(|q| loops[*q].lp.iter().map(|x| x.c.clone()).collect()).collect();
            shells[home].plane_face(&format!("{tag}.{name}.{i}"), curve_point(&l.lp[0].c, 0.0), n, &curves, &hs)?;
        }
        Ok(())
    };
    if a > 0.0 {
        let fl = flats(&levels, &bands[0], 0, a, false)?;
        face_of(&mut shells, &fl, mul(Z, -1.0), "floor", false)?;
    }
    let last = bands.len() - 1;
    let kk = cuts.len() - 1;
    let mut rim = flats(&levels, &bands[last], kk, r, true)?;
    for (n, l) in rim.iter_mut().enumerate() {
        for (i, x) in l.lp.iter_mut().enumerate() {
            let sh = home_of(left_of(&x.c))?;
            let lift = |v: P2, h: f64| [v[0], v[1], h];
            let up = |v: P2| line_c(lift(v, z + c), lift(v, top));
            let high = match &x.c {
                Curve::Line { .. } => line_c(lift(x.p, top), lift(x.q, top)),
                Curve::Arc { c: cc, x: ax, y: ay, r: rr, t0, t1 } => arc_c([cc[0], cc[1], top], *ax, *ay, *rr, *t0, *t1),
                other => other.clone(),
            };
            let curves = [x.c.clone(), up(x.q), high.clone(), up(x.p)];
            let name = format!("{tag}.wall:{n}.{i}");
            match &x.c {
                Curve::Line { .. } => {
                    let ln = hyp(x.p, x.q);
                    shells[sh].plane_face(&name, lift(x.p, z + c), [(x.q[1] - x.p[1]) / ln, -(x.q[0] - x.p[0]) / ln, 0.0], &curves, &[])?;
                }
                Curve::Arc { c: cc, r: rr, t0, t1, .. } => {
                    let tm = (t0 + t1) / 2.0;
                    let away = if t1 > t0 { 1.0 } else { -1.0 };
                    shells[sh].face(
                        &name,
                        cyl([cc[0], cc[1], z + c], Z, *rr, [1.0, 0.0, 0.0]),
                        away,
                        [away * js::cos(tm), away * js::sin(tm), 0.0],
                        &curves,
                        &[],
                    )?;
                }
                _ => {}
            }
            x.high = Some(high);
        }
    }
    let lid_loops: Vec<FlatLoop> = rim
        .into_iter()
        .map(|l| FlatLoop {
            lp: l.lp.into_iter().map(|x| RunPiece { c: x.high.clone().unwrap_or(x.c), p: x.p, q: x.q, high: None }).collect(),
            poly: l.poly,
            area: l.area,
        })
        .collect();
    face_of(&mut shells, &lid_loops, Z, "lid", true)?;
    Ok(shells
        .iter()
        .map(|s| {
            let mut tp = s.topo();
            tp.ridge = true;
            tp
        })
        .collect())
}

/// For a flat, ball-end or bull-nose tool: the level moves at one height that do not make one run of their own are left
/// to one body per height. Returns the bodies and the indices of the moves they took.
fn flat_passes(t: &Shape, moves: &[Move], top: f64, tag: &str) -> R<(Vec<Piece>, HashSet<usize>)> {
    let mut bodies = vec![];
    let mut taken: HashSet<usize> = HashSet::new();
    let flat_len = |a: V3, b: V3| js::hypot2(b[0] - a[0], b[1] - a[1]);
    let level = |m: &Move| -> bool {
        match m {
            Move::Line { a, b } => flat_len(*a, *b) > 1e-3 && (b[2] - a[2]).abs() < 1e-7,
            Move::Arc { a, b, c, .. } => (b[2] - a[2]).abs() < 1e-7 && js::hypot2(a[0] - c[0], a[1] - c[1]) > 1e-3,
            _ => false,
        }
    };
    let mut by_z: Vec<(i64, Vec<usize>)> = vec![];
    for (i, m) in moves.iter().enumerate() {
        if !level(m) {
            continue;
        }
        let az = match m {
            Move::Line { a, .. } | Move::Arc { a, .. } => a[2],
            _ => continue,
        };
        let key = js::round(az * 1e5) as i64;
        match by_z.iter_mut().find(|(k, _)| *k == key) {
            Some((_, l)) => l.push(i),
            None => by_z.push((key, vec![i])),
        }
    }
    let one_run = |ids: &Vec<usize>| -> bool {
        if ids.iter().enumerate().any(|(k, i)| k > 0 && *i != ids[k - 1] + 1) {
            return false;
        }
        let mut segs: Vec<Seg> = vec![];
        for i in ids {
            let m = &moves[*i];
            if let Move::Arc { a, c, .. } = m {
                if !(js::hypot2(a[0] - c[0], a[1] - c[1]) > t.r * 1.001) {
                    return false;
                }
            }
            let Some(g) = seg_of(m) else { return false };
            if let Some(l) = segs.last() {
                if !follows(l, &g) {
                    return false;
                }
            }
            segs.push(g);
        }
        let shut = segs.len() > 1 && follows(&segs[segs.len() - 1], &segs[0]);
        fits(t, &segs, shut) && !crowds(t, &segs, shut)
    };
    let mut done: Vec<Vec<FSeg>> = vec![];
    let mut keys: Vec<i64> = by_z.iter().map(|(k, _)| *k).collect();
    keys.sort();
    for key in keys {
        let Some((_, ids)) = by_z.iter().find(|(k, _)| *k == key) else { continue };
        let segs: Vec<FSeg> = ids.iter().filter_map(|i| flat_seg(&moves[*i])).collect();
        let covered = |g: &FSeg| -> bool {
            (0..9)
                .map(|k| match g {
                    FSeg::Arc { c, rho, t0, span } => circle_pt(*c, *rho, t0 + span * k as f64 / 8.0),
                    FSeg::Line { a, b } => [a[0] + (b[0] - a[0]) * k as f64 / 8.0, a[1] + (b[1] - a[1]) * k as f64 / 8.0],
                })
                .all(|q| done.iter().any(|d| d.iter().any(|h| seg_dist(h, q) < 1e-6)))
        };
        if !done.is_empty() && segs.iter().all(covered) {
            taken.extend(ids.iter().copied());
            continue;
        }
        done.push(segs.clone());
        if ids.len() < 2 || one_run(ids) {
            continue;
        }
        let z = match &moves[ids[0]] {
            Move::Line { a, .. } | Move::Arc { a, .. } => a[2],
            _ => 0.0,
        };
        let name = format!("{tag}.z{}", done.len());
        let topos = if t.kind == Kind::Flat { level_region(&segs, t.r, z, top, &name)? } else { ridge_region(t, &segs, z, top, &name)? };
        for topo in topos {
            bodies.push(Piece { topo, move_: Some(ids[0]), fit: false });
        }
        taken.extend(ids.iter().copied());
    }
    for (i, m) in moves.iter().enumerate() {
        if taken.contains(&i) || level(m) {
            continue;
        }
        let (a, b) = match m {
            Move::Line { a, b } | Move::Arc { a, b, .. } => (a, b),
            _ => continue,
        };
        let low = js::round(js::min(a[2], b[2]) * 1e5) as i64;
        let deep: Vec<Vec<FSeg>> =
            by_z.iter().filter(|(key, _)| *key <= low).map(|(_, ids)| ids.iter().filter_map(|j| flat_seg(&moves[*j])).collect()).collect();
        if deep.is_empty() {
            continue;
        }
        let pts: Vec<P2> = match m {
            Move::Line { a, b } => {
                (0..33).map(|k| [a[0] + (b[0] - a[0]) * k as f64 / 32.0, a[1] + (b[1] - a[1]) * k as f64 / 32.0]).collect()
            }
            Move::Arc { a, c, sweep, .. } => {
                let rho = js::hypot2(a[0] - c[0], a[1] - c[1]);
                let t0 = js::atan2(a[1] - c[1], a[0] - c[0]);
                (0..65).map(|k| circle_pt(*c, rho, t0 + sweep * k as f64 / 64.0)).collect()
            }
            _ => continue,
        };
        if pts.iter().all(|q| deep.iter().any(|d| d.iter().any(|h| seg_dist(h, *q) < 1e-6))) {
            taken.insert(i);
        }
    }
    Ok((bodies, taken))
}

// ------------------------------------------------------------------------------------------------ pieces

#[derive(Clone, Debug)]
pub struct Piece {
    pub topo: Topo,
    pub move_: Option<usize>,
    pub fit: bool,
}

pub fn line_piece(tool: &Tool, p0: V3, p1: V3, top: f64, tag: &str) -> R<Topo> {
    let t = tool_shape(tool)?;
    let d = sub(p1, p0);
    let l = len(d);
    if t.kind == Kind::Sphere {
        if l < 1e-7 {
            return ball_sphere(&t, p0, tag);
        }
        let run = js::hypot2(d[0], d[1]);
        return Ok(placed(ball_tube(&t, [0.0, 0.0, p0[2]], [run, 0.0, p1[2]], tag)?, js::atan2(d[1], d[0]), p0[0], p0[1]));
    }
    let flat = js::hypot2(d[0], d[1]);
    let low = if p0[2] <= p1[2] { p0 } else { p1 };
    for p in [p0, p1] {
        if !(top - p[2] > t.c + 1e-6) {
            return refuse("top");
        }
    }
    if flat < 1e-7 {
        return upright_tool(&t, low, top, tag);
    }
    let from_p0 = d[2] <= 0.0 || d[2].abs() < 1e-7;
    let (from, to) = if from_p0 { (p0, p1) } else { (p1, p0) };
    let a = [0.0, 0.0, from[2]];
    let b = [flat, 0.0, to[2]];
    if d[2].abs() < 1e-7 {
        return placed_run(&t, &[seg_of(&Move::Line { a: p0, b: p1 }).ok_or(SweepRefuse { code: "shape".into() })?], false, top, tag);
    }
    let topo = slope_line(&t, a, b, top, tag)?;
    Ok(placed(topo, js::atan2(to[1] - from[1], to[0] - from[0]), from[0], from[1]))
}
/// A level arc piece: `{ p0, p1, c: [cx, cy], sweep }` (sweep at most a half turn).
pub fn arc_piece(tool: &Tool, p0: V3, p1: V3, c: P2, sweep: f64, top: f64, tag: &str) -> R<Topo> {
    let t = tool_shape(tool)?;
    if t.kind == Kind::Sphere {
        let r = js::hypot2(p0[0] - c[0], p0[1] - c[1]);
        let turn = js::atan2(p0[1] - c[1], p0[0] - c[0]);
        return Ok(placed(ball_arc(&t, [r, 0.0, p0[2]], [0.0, 0.0, p0[2]], Z, sweep, tag)?, turn, c[0], c[1]));
    }
    if !(js::hypot2(p0[0] - c[0], p0[1] - c[1]) > t.r * 1.001) {
        return refuse("tight");
    }
    if !(top - p0[2] > t.c + 1e-6) {
        return refuse("top");
    }
    let g = seg_of(&Move::Arc { a: p0, b: p1, c, sweep }).ok_or(SweepRefuse { code: "shape".into() })?;
    placed_run(&t, &[g], false, top, tag)
}

pub struct Span {
    pub u0: f64,
    pub u1: f64,
    pub slope: &'static str,
}
/// The spans of a curve by which way it slopes, so each is walked one way.
pub fn slope_spans(path: PathFn) -> Vec<Span> {
    let n = 400usize;
    let sign = |u: f64| -> i32 {
        let (_, d) = path(u);
        let s = d[2] / js::max(1e-12, len(d));
        if s.abs() < 1e-7 {
            0
        } else if s < 0.0 {
            -1
        } else {
            1
        }
    };
    let mut cuts = vec![0.0];
    let mut kinds = vec![];
    let mut cur = sign(0.5 / n as f64);
    for i in 1..n {
        let s = sign((i as f64 + 0.5) / n as f64);
        if s != cur {
            let mut a = (i as f64 - 0.5) / n as f64;
            let mut b = (i as f64 + 0.5) / n as f64;
            for _ in 0..40 {
                let m = (a + b) / 2.0;
                if sign(m) == cur {
                    a = m;
                } else {
                    b = m;
                }
            }
            cuts.push((a + b) / 2.0);
            kinds.push(cur);
            cur = s;
        }
    }
    cuts.push(1.0);
    kinds.push(cur);
    kinds
        .iter()
        .enumerate()
        .map(|(i, k)| Span {
            u0: cuts[i],
            u1: cuts[i + 1],
            slope: if *k == 0 {
                "level"
            } else if *k < 0 {
                "down"
            } else {
                "up"
            },
        })
        .filter(|s| s.u1 - s.u0 > 1e-6)
        .collect()
}

/// A curved move that is not a level arc: fitted pieces (or short straight ones where it bends tighter than the tool).
pub fn fitted_piece(tool: &Tool, path: PathFn, top: f64, tag: &str) -> R<Vec<Piece>> {
    let t = tool_shape(tool)?;
    let ball = t.kind == Kind::Sphere;
    let mut out = vec![];
    let spans = if ball {
        vec![Span { u0: 0.0, u1: 1.0, slope: "ball" }]
    } else if t.a > 0.0 {
        slope_spans(path)
    } else if slope_spans(path).len() > 1 {
        vec![Span { u0: 0.0, u1: 1.0, slope: "down" }]
    } else {
        slope_spans(path)
    };
    for (i, sp) in spans.iter().enumerate() {
        let heading = |u: f64| -> V3 {
            let (_, d) = path(u);
            if ball { norm(d) } else { norm([d[0], d[1], 0.0]) }
        };
        let mut turn = 0.0;
        let mut prev = heading(sp.u0 + 1e-9);
        for k in 1..=200 {
            let h = heading(sp.u0 + (sp.u1 - sp.u0) * js::min(k as f64, 199.999) / 200.0);
            turn += js::acos(clamp11(dot(prev, h)));
            prev = h;
        }
        let near: Vec<V3> = (0..121).map(|k| path(sp.u0 + (sp.u1 - sp.u0) * k as f64 / 120.0).0).collect();
        let mut back = turn > 1.6 * PI;
        let mut along = 0.0;
        let run: Vec<f64> = near
            .iter()
            .enumerate()
            .map(|(k, p)| {
                if k > 0 {
                    along += len(sub(*p, near[k - 1]));
                }
                along
            })
            .collect();
        let mut k = 0;
        while k < near.len() && !back {
            for m in k + 1..near.len() {
                if run[m] - run[k] > PI * t.r && len(sub(near[m], near[k])) < 2.0 * t.r {
                    back = true;
                    break;
                }
            }
            k += 1;
        }
        let parts = if back { js::max(2.0, (turn / PI - 1e-6).ceil()) as usize } else { 1 };
        for q in 0..parts {
            let u0 = sp.u0 + (sp.u1 - sp.u0) * q as f64 / parts as f64;
            let u1 = sp.u0 + (sp.u1 - sp.u0) * (q + 1) as f64 / parts as f64;
            let name = format!("{tag}.{i}{}", if parts > 1 { format!("-{q}") } else { String::new() });
            if bend(path, u0, u1, !ball) < t.r * 1.05 {
                let pts = chords(path, u0, u1);
                for k in 0..pts.len() - 1 {
                    if len(sub(pts[k + 1], pts[k])) > 1e-6 {
                        out.push(Piece {
                            topo: line_piece(tool, pts[k], pts[k + 1], top, &format!("{name}.c{k}"))?,
                            move_: None,
                            fit: true,
                        });
                    }
                }
                continue;
            }
            let mut n = 5usize;
            let mut err = fit_error(&t, path, u0, u1, n)?;
            while err > FIT_TOL * 0.5 && n < 129 {
                n = 2 * n - 1;
                err = fit_error(&t, path, u0, u1, n)?;
            }
            if err > FIT_TOL {
                return refuse("fit");
            }
            out.push(Piece { topo: station_piece(&t, path, u0, u1, n, sp.slope, top, &name)?, move_: None, fit: true });
        }
    }
    Ok(out)
}

/// An arc in space `{ a, b, c, n, sweep }` as a path on [0, 1].
pub fn arc_path(a: V3, c: V3, n: V3, sweep: f64, rise: f64) -> impl Fn(f64) -> (V3, V3) {
    let rv = sub(a, c);
    let axis = norm(n);
    let up = mul(axis, dot(rv, axis));
    let x = sub(rv, up);
    let y = cross(axis, x);
    let base = add(c, up);
    move |u: f64| {
        let t = sweep * u;
        let (cc, ss) = (js::cos(t), js::sin(t));
        (at(base, &[(cc, x), (ss, y), (rise * u, axis)]), at([0.0, 0.0, 0.0], &[(-ss * sweep, x), (cc * sweep, y), (rise, axis)]))
    }
}

/// A level arc no wider than the floor: the sector from the arc's centre out to the tool's far side.
fn sector(t: &Shape, p0: V3, cc: P2, sweep: f64, top: f64, tag: &str) -> R<Topo> {
    let mut s = Shell::new(2e-6);
    let (a, c, r) = (t.a, t.c, t.r);
    let h = top - p0[2];
    let o = [cc[0], cc[1], p0[2]];
    let rv = sub(p0, o);
    let rho = len(rv);
    let sg = js::sign(sweep);
    let ang = sweep.abs();
    let x = norm(rv);
    let y = mul(cross(Z, x), sg);
    let axis = mul(Z, sg);
    let rad = |tt: f64| add(mul(x, js::cos(tt)), mul(y, js::sin(tt)));
    let circle = |rr: f64, zz: f64| arc_c(at(o, &[(zz, Z)]), x, y, rr, 0.0, ang);
    struct E {
        floor: Curve,
        top: Curve,
        axis: Curve,
        wall: Curve,
        corner: Option<Curve>,
    }
    let ends: Vec<E> = [0.0, ang]
        .iter()
        .map(|tt| {
            let rr = rad(*tt);
            E {
                floor: line_c(o, at(o, &[(rho + a, rr)])),
                top: line_c(at(o, &[(h, Z)]), at(o, &[(rho + r, rr), (h, Z)])),
                axis: line_c(o, at(o, &[(h, Z)])),
                wall: line_c(at(o, &[(rho + r, rr), (c, Z)]), at(o, &[(rho + r, rr), (h, Z)])),
                corner: if c > 0.0 { Some(arc_c(at(o, &[(rho + a, rr), (c, Z)]), rr, Z, c, -PI / 2.0, 0.0)) } else { None },
            }
        })
        .collect();
    let mid_r = rad(ang / 2.0);
    s.face(
        &format!("{tag}.wall"),
        cyl(o, axis, rho + r, x),
        1.0,
        mid_r,
        &[ends[0].wall.clone(), circle(rho + r, h), ends[1].wall.clone(), circle(rho + r, c)],
        &[],
    )?;
    if c > 0.0 {
        let (Some(c0), Some(c1)) = (&ends[0].corner, &ends[1].corner) else { return refuse("shape") };
        s.face(
            &format!("{tag}.round"),
            tor(at(o, &[(c, Z)]), axis, rho + a, c, neg(mid_r)),
            1.0,
            add(mid_r, neg(Z)),
            &[c0.clone(), circle(rho + a, 0.0), c1.clone(), circle(rho + r, c)],
            &[],
        )?;
    }
    s.plane_face(&format!("{tag}.bottom"), o, neg(Z), &[ends[0].floor.clone(), circle(rho + a, 0.0), ends[1].floor.clone()], &[])?;
    s.plane_face(&format!("{tag}.lid"), at(o, &[(h, Z)]), Z, &[ends[0].top.clone(), circle(rho + r, h), ends[1].top.clone()], &[])?;
    for (i, e) in ends.iter().enumerate() {
        let tt = if i > 0 { ang } else { 0.0 };
        let n = mul(add(mul(x, -js::sin(tt)), mul(y, js::cos(tt))), if i > 0 { 1.0 } else { -1.0 });
        let mut cs = vec![e.floor.clone()];
        if let Some(cn) = &e.corner {
            cs.push(cn.clone());
        }
        cs.extend([e.wall.clone(), e.top.clone(), e.axis.clone()]);
        s.plane_face(&format!("{tag}.end:{i}"), o, n, &cs, &[])?;
    }
    Ok(s.topo())
}

/// Every piece of a path, in path order.
pub fn path_pieces(tool: &Tool, moves_in: &[Move], top: f64, tag: &str) -> R<Vec<Piece>> {
    let t = tool_shape(tool)?;
    let mut out: Vec<Piece> = vec![];
    let level_seg = |m: &Move| -> Option<Seg> {
        if t.kind == Kind::Sphere {
            return None;
        }
        match m {
            Move::Line { a, b } => {
                if (b[2] - a[2]).abs() > 1e-7 {
                    return None;
                }
                if js::hypot2(b[0] - a[0], b[1] - a[1]) > 1e-3 { seg_of(m) } else { None }
            }
            Move::Arc { a, b, c, sweep } => {
                if (b[2] - a[2]).abs() > 1e-7 {
                    return None;
                }
                if js::hypot2(a[0] - c[0], a[1] - c[1]) > t.r * 1.001 && sweep.abs() <= 2.0 * PI + 1e-9 { seg_of(m) } else { None }
            }
            _ => None,
        }
    };
    // an arc of more than a quarter turn is walked in quarters
    let quarters = |g: &Seg| -> Vec<Seg> {
        let Some(ar) = &g.arc else { return vec![g.clone()] };
        if ar.ang <= PI / 2.0 + 1e-9 {
            return vec![g.clone()];
        }
        let k = (ar.ang / (PI / 2.0) - 1e-9).ceil() as usize;
        let x = norm(sub(g.p, ar.o));
        let y = mul(cross(Z, x), ar.sg);
        let pt = |tt: f64| at(ar.o, &[(ar.rho * js::cos(tt), x), (ar.rho * js::sin(tt), y)]);
        let tg = |tt: f64| at([0.0, 0.0, 0.0], &[(-js::sin(tt), x), (js::cos(tt), y)]);
        (0..k)
            .map(|q| {
                let qf = q as f64;
                let kf = k as f64;
                Seg {
                    p: if q > 0 { pt(ar.ang * qf / kf) } else { g.p },
                    q: if q == k - 1 { g.q } else { pt(ar.ang * (qf + 1.0) / kf) },
                    t0: tg(ar.ang * qf / kf),
                    t1: tg(ar.ang * (qf + 1.0) / kf),
                    len: ar.rho * ar.ang / kf,
                    arc: Some(ArcInfo { o: ar.o, rho: ar.rho, sg: ar.sg, ang: ar.ang / kf }),
                }
            })
            .collect()
    };
    let covered = |m: &Move, p: Option<&Move>| -> bool {
        let (Move::Line { a: ma, b: mb }, Some(Move::Line { a: pa, b: pb })) = (m, p) else { return false };
        if [mb, pa, pb].iter().any(|q| (q[2] - ma[2]).abs() > 1e-7) {
            return false;
        }
        let d = sub(*pb, *pa);
        let l = len(d);
        let on = |q: V3| -> bool {
            let v = sub(q, *pa);
            let tt = dot(v, d) / (l * l);
            tt > -1e-9 && tt < 1.0 + 1e-9 && len(sub(v, mul(d, tt))) < 1e-7
        };
        l > 1e-7 && on(*ma) && on(*mb)
    };
    let mut kept: Vec<Move> = vec![];
    for m in moves_in {
        if !covered(m, kept.last()) {
            kept.push(m.clone());
        }
    }
    let moves = kept;
    let passes = if t.kind != Kind::Sphere { Some(flat_passes(&t, &moves, top, tag)?) } else { None };
    if let Some((b, _)) = &passes {
        out.extend(b.iter().cloned());
    }
    let taken = |i: usize| passes.as_ref().map_or(false, |(_, tk)| tk.contains(&i));
    let mut skip: i64 = -1;
    for (i, m0) in moves.iter().enumerate() {
        let mut m = m0.clone();
        let name = format!("{tag}.m{i}");
        if (i as i64) <= skip || taken(i) {
            continue;
        }
        if t.kind == Kind::Sphere {
            if let Move::Line { a, b } = &m {
                if len(sub(*b, *a)) > 1e-3 {
                    let mut pts = vec![*a, *b];
                    let mut end = i;
                    let mut j = i + 1;
                    while j < moves.len() && pts.len() < 200 {
                        let Move::Line { a: ga, b: gb } = &moves[j] else { break };
                        let l = |p: V3, q: V3| len(sub(q, p));
                        let p = pts[pts.len() - 2];
                        let q = pts[pts.len() - 1];
                        if l(*ga, *gb) <= 1e-3 || !ball_follows(t.r, [p, q], [*ga, *gb], l(p, q), l(*ga, *gb)) {
                            break;
                        }
                        let near = (0..pts.len().saturating_sub(2)).any(|k| {
                            let a0 = pts[k];
                            (0..41).map(|s| add(*ga, mul(sub(*gb, *ga), s as f64 / 40.0))).any(|x| {
                                let b0 = pts[k + 1];
                                let d = sub(b0, a0);
                                let f = js::max(0.0, js::min(1.0, dot(sub(x, a0), d) / dot(d, d)));
                                len(sub(x, add(a0, mul(d, f)))) < 2.0 * t.r + 1e-3
                            })
                        });
                        if near {
                            break;
                        }
                        pts.push(*gb);
                        end = j;
                        j += 1;
                    }
                    if end > i {
                        out.push(Piece { topo: ball_run(&t, &pts, &name)?, move_: Some(i), fit: false });
                        skip = end as i64;
                        continue;
                    }
                }
            }
        }
        if let Some(first) = level_seg(&m) {
            let mut segs = quarters(&first);
            let mut end = i;
            let mut j = i + 1;
            while j < moves.len() && segs.len() < 200 {
                let g = if taken(j) { None } else { level_seg(&moves[j]) };
                let Some(g) = g else { break };
                if !follows(&segs[segs.len() - 1], &g) {
                    break;
                }
                let mut more = segs.clone();
                more.extend(quarters(&g));
                let shut = follows(&more[more.len() - 1], &more[0]) && fits(&t, &more, true);
                if !fits(&t, &more, shut) || crowds(&t, &more, shut) {
                    break;
                }
                segs = more;
                end = j;
                j += 1;
            }
            let shut = segs.len() > 1 && follows(&segs[segs.len() - 1], &segs[0]) && fits(&t, &segs, true) && !crowds(&t, &segs, true);
            out.push(Piece { topo: placed_run(&t, &segs, shut, top, &name)?, move_: Some(i), fit: false });
            skip = end as i64;
            continue;
        }
        macro_rules! put {
            ($topo:expr) => {
                out.push(Piece { topo: $topo, move_: Some(i), fit: false })
            };
        }
        if let Move::Line { a, b } = &m {
            if len(sub(*b, *a)) < 1e-7 {
                continue;
            }
            put!(line_piece(tool, *a, *b, top, &name)?);
            continue;
        }
        if let Move::Curve { f } = &m {
            let fc = f.clone();
            for mut p in fitted_piece(tool, &*fc, top, &name)? {
                p.move_ = Some(i);
                out.push(p);
            }
            continue;
        }
        // the helix about the upright axis: only the lowest turn is swept
        let (ma, mb, msweep) = match &m {
            Move::Arc { a, b, sweep, .. } => (*a, *b, *sweep),
            Move::Arc3 { a, b, sweep, .. } => (*a, *b, *sweep),
            _ => continue,
        };
        let is_arc = matches!(m, Move::Arc { .. });
        let upright = is_arc || matches!(&m, Move::Arc3 { n, .. } if (norm(*n)[2].abs() - 1.0).abs() < 1e-9);
        let rise = mb[2] - ma[2];
        if t.kind != Kind::Sphere && upright && rise.abs() > 1e-7 && msweep.abs() > 2.0 * PI + 1e-9 {
            let (hub, axis) = match &m {
                Move::Arc { c, a, .. } => ([c[0], c[1], a[2]], Z),
                Move::Arc3 { c, n, .. } => (*c, norm(*n)),
                _ => continue,
            };
            let full = arc_path(ma, hub, axis, msweep, if is_arc { rise } else { dot(sub(mb, ma), axis) });
            let keep = 2.0 * PI / msweep.abs();
            let na = if rise < 0.0 { full(1.0 - keep).0 } else { ma };
            let nb = if rise < 0.0 { mb } else { full(keep).0 };
            let ns = js::sign(msweep) * 2.0 * PI;
            m = match &m {
                Move::Arc { c, .. } => Move::Arc { a: na, b: nb, c: *c, sweep: ns },
                Move::Arc3 { c, n, .. } => Move::Arc3 { a: na, b: nb, c: *c, n: *n, sweep: ns },
                _ => continue,
            };
        }
        let (ma, mb, msweep) = match &m {
            Move::Arc { a, b, sweep, .. } => (*a, *b, *sweep),
            Move::Arc3 { a, b, sweep, .. } => (*a, *b, *sweep),
            _ => continue,
        };
        let mut level = false;
        let c: V3;
        let mut sweep = msweep;
        let mut flat_centre: Option<P2> = None;
        match &m {
            Move::Arc { c: mc, .. } => {
                c = [mc[0], mc[1], ma[2]];
                level = (mb[2] - ma[2]).abs() < 1e-7;
                flat_centre = Some(*mc);
            }
            Move::Arc3 { c: mc, n, .. } => {
                c = *mc;
                let nn = norm(*n);
                if (nn[2].abs() - 1.0).abs() < 1e-9 && (ma[2] - mc[2]).abs() < 1e-6 {
                    level = true;
                    flat_centre = Some([mc[0], mc[1]]);
                    if nn[2] < 0.0 {
                        sweep = -sweep;
                    }
                }
            }
            _ => continue,
        }
        let normal = match &m {
            Move::Arc { .. } => Z,
            Move::Arc3 { n, .. } => norm(*n),
            _ => Z,
        };
        let sw = msweep;
        let path_fn: Box<dyn Fn(f64) -> (V3, V3)> =
            if is_arc { Box::new(arc_path(ma, c, Z, msweep, mb[2] - ma[2])) } else { Box::new(arc_path(ma, c, normal, sw, 0.0)) };
        let rho = len(sub(sub(ma, c), mul(normal, dot(sub(ma, c), normal))));
        let parts = js::max(1.0, (sw.abs() / (PI / 2.0) - 1e-9).ceil()) as usize;
        let exact = if t.kind == Kind::Sphere { (!is_arc || level) && rho > t.r * 1.001 } else { level && rho > t.r * 1.001 };
        if exact {
            for q in 0..parts {
                let p0 = if q > 0 { path_fn(q as f64 / parts as f64).0 } else { ma };
                let p1 = if q == parts - 1 { mb } else { path_fn((q + 1) as f64 / parts as f64).0 };
                if t.kind == Kind::Sphere && !level {
                    put!(ball_arc(&t, p0, c, normal, sw / parts as f64, &format!("{name}.{q}"))?);
                } else {
                    let Some(fc) = flat_centre else { return refuse("shape") };
                    put!(arc_piece(tool, p0, p1, fc, sweep / parts as f64, top, &format!("{name}.{q}"))?);
                }
            }
            continue;
        }
        if level && t.kind != Kind::Sphere && t.a >= rho - 1e-9 {
            let Some(fc) = flat_centre else { return refuse("shape") };
            for q in 0..parts {
                let p0 = if q > 0 { path_fn(q as f64 / parts as f64).0 } else { ma };
                put!(sector(&t, p0, fc, sweep / parts as f64, top, &format!("{name}.{q}"))?);
            }
            put!(upright_tool(&t, ma, top, &format!("{name}.from"))?);
            put!(upright_tool(&t, mb, top, &format!("{name}.to"))?);
            continue;
        }
        for mut p in fitted_piece(tool, &*path_fn, top, &name)? {
            p.move_ = Some(i);
            out.push(p);
        }
    }
    if out.is_empty() {
        return refuse("empty");
    }
    Ok(out)
}
