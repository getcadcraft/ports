//! brep-file/write.js and brep-file/from-topo.js (0.17.0): a B-rep to OpenCASCADE's text B-rep ("CASCADE Topology V3").
//!
//! `write_brep(model)` takes what step-exact.js builds with `{ model: true }` (vertices, edges, faces of plane / cylinder /
//! cone / sphere / torus bounded by lines, circles, ellipses and B-splines, solids) and writes every edge with its
//! pcurve on every face it bounds; a round face closed on itself gets its seam and pole edges. `model_from_topo(topo)` makes
//! that model from the Exact Solids kernel's plain topology. The JS keeps edges, loops and surfaces as shared objects; here
//! they are indices into tables.
//!
//! Not ported: the `topology: true` option (the tables handed to the .3dm writer, whose own rows are elsewhere); a model that
//! makes the JS fail with a TypeError (an index that is not there, a surface without its fields) is `BrepWriteError`
//! `edge_kind` here.

use crate::js;
use crate::vec::{add, cross, dot, len, mul, norm, sub};
use cc_m3d::nurbs_curve::{self as crv, Curve};
use cc_m3d::nurbs_fit;
use serde_json::{Map, Value, json};
use std::collections::HashMap;

const TAU: f64 = 2.0 * std::f64::consts::PI;

type V3 = [f64; 3];
type V2 = [f64; 2];

/// `BrepWriteError(code, detail)`.
#[derive(Debug, Clone, PartialEq)]
pub struct BrepWriteError {
    pub code: String,
    pub detail: String,
}

type R<T> = Result<T, BrepWriteError>;

fn fail<T>(code: &str, detail: &str) -> R<T> {
    Err(BrepWriteError { code: code.to_string(), detail: detail.to_string() })
}

// ---------------------------------------------------------------------------------------------- the model

/// An edge of the model (`kind` line, circle, ellipse or spline; the fields of the other kinds are unused).
#[derive(Debug, Clone, Default)]
pub struct EdgeIn {
    pub kind: String,
    pub v0: usize,
    pub v1: usize,
    pub p: V3,
    pub d: V3,
    pub len: Option<f64>,
    pub c: V3,
    pub x: V3,
    pub y: V3,
    pub a: f64,
    pub b: f64,
    pub deg: usize,
    pub cvs: Vec<V3>,
    pub knots: Vec<f64>,
    pub w: Option<Vec<f64>>,
    pub t0: Option<f64>,
    pub t1: Option<f64>,
    pub dev: f64,
}

/// A face's surface (`type` plane, cylinder, cone, sphere or torus).
#[derive(Debug, Clone, Default)]
pub struct SurfIn {
    pub ty: String,
    pub o: Option<V3>,
    pub n: Option<V3>,
    pub d: Option<V3>,
    pub r: f64,
    pub big_r: f64,
    pub k: f64,
    pub h0: f64,
}

#[derive(Debug, Clone)]
pub struct FaceIn {
    pub surf: SurfIn,
    pub same: bool,
    /// Loops of (edge id, forward).
    pub loops: Vec<Vec<(i64, bool)>>,
}

#[derive(Debug, Clone, Default)]
pub struct SolidIn {
    pub faces: Vec<usize>,
    pub voids: Vec<Vec<usize>>,
}

#[derive(Debug, Clone, Default)]
pub struct Model {
    pub vertices: Vec<V3>,
    /// The edge map in insertion order: id and the edge (`None` for a hole in the map, an unreadable edge).
    pub edges: Vec<(i64, Option<EdgeIn>)>,
    pub faces: Vec<FaceIn>,
    pub solids: Vec<SolidIn>,
}

/// What `writeBrep` returns besides the text.
#[derive(Debug, Clone, Default)]
pub struct Counts {
    pub solids: f64,
    pub faces: f64,
    pub edges: f64,
    pub vertices: f64,
    pub seams: f64,
    pub splits: f64,
    pub fitted: f64,
    pub unsealed: f64,
    pub fit_dev: Option<f64>,
    pub fit_n: Option<f64>,
    pub split_faces: Option<f64>,
}

impl Counts {
    pub fn to_json(&self) -> Value {
        let mut m = Map::new();
        for (k, v) in [
            ("solids", self.solids),
            ("faces", self.faces),
            ("edges", self.edges),
            ("vertices", self.vertices),
            ("seams", self.seams),
            ("splits", self.splits),
            ("fitted", self.fitted),
            ("unsealed", self.unsealed),
        ] {
            m.insert(k.to_string(), json!(v));
        }
        for (k, v) in [("fitDev", self.fit_dev), ("fitN", self.fit_n), ("splitFaces", self.split_faces)] {
            if let Some(v) = v {
                m.insert(k.to_string(), if v.is_finite() { json!(v) } else { Value::Null });
            }
        }
        Value::Object(m)
    }
}

#[derive(Debug, Clone)]
pub struct Note {
    pub key: String,
    pub n: f64,
    pub why: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Written {
    pub text: String,
    pub counts: Counts,
    pub notes: Vec<Note>,
}

impl Written {
    pub fn notes_json(&self) -> Value {
        Value::Array(
            self.notes
                .iter()
                .map(|n| {
                    let mut vars = Map::new();
                    vars.insert("n".to_string(), json!(n.n));
                    if let Some(w) = &n.why {
                        vars.insert("why".to_string(), json!(w));
                    }
                    json!({ "key": n.key, "vars": Value::Object(vars) })
                })
                .collect(),
        )
    }
}

// ---------------------------------------------------------------------------------------------- numbers

fn real(v: f64) -> R<String> {
    if !v.is_finite() {
        return fail("number", "");
    }
    if v == 0.0 {
        return Ok("0".to_string());
    }
    Ok(js::num_str(v))
}

fn rs(a: &[f64]) -> R<String> {
    let mut out = Vec::with_capacity(a.len());
    for v in a {
        out.push(real(*v)?);
    }
    Ok(out.join(" "))
}

fn wrap_near(a: f64, near: f64) -> f64 {
    a + js::round((near - a) / TAU) * TAU
}

fn perp_to(n: V3) -> V3 {
    let x = if n[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let x = sub(x, mul(n, dot(x, n)));
    norm(x)
}

fn frame_of(z: V3, x_hint: Option<V3>) -> (V3, V3) {
    let x = x_hint.map(|h| sub(h, mul(z, dot(h, z))));
    let x = match x {
        Some(x) if !(len(x) < 1e-9) => norm(x),
        _ => perp_to(z),
    };
    (x, cross(z, x))
}

fn nonzero(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}

// ---------------------------------------------------------------------------------------------- surfaces

/// A writer surface with a chosen frame (z the axis or normal, x the u = 0 direction).
#[derive(Debug, Clone)]
struct Surf {
    ty: String,
    x: V3,
    y: V3,
    z: V3,
    o: V3,
    r: f64,
    big_r: f64,
    apex: V3,
    semi: f64,
    cs: f64,
    periodic: bool,
}

fn mk_surf(spec: &SurfIn, z: V3, x_hint: Option<V3>) -> R<Surf> {
    let (x, y) = frame_of(z, x_hint);
    let need = |v: Option<V3>| match v {
        Some(v) => Ok(v),
        None => fail("edge_kind", &format!("surface {} without its fields", spec.ty)),
    };
    let mut s = Surf {
        ty: spec.ty.clone(),
        x,
        y,
        z,
        o: [0.0; 3],
        r: 0.0,
        big_r: 0.0,
        apex: [0.0; 3],
        semi: 0.0,
        cs: 1.0,
        periodic: spec.ty != "plane",
    };
    match spec.ty.as_str() {
        "plane" => s.o = need(spec.o)?,
        "cylinder" | "sphere" => {
            s.o = need(spec.o)?;
            s.r = spec.r;
        }
        "cone" => {
            let o = need(spec.o)?;
            s.apex = o;
            s.semi = js::atan(spec.k);
            let h0 = if spec.h0 > 0.0 { spec.h0 } else { 1.0 };
            s.o = add(o, mul(z, h0));
            s.r = h0 * spec.k;
            s.cs = js::cos(s.semi);
        }
        "torus" => {
            s.o = need(spec.o)?;
            s.big_r = spec.big_r;
            s.r = spec.r;
        }
        other => return fail("edge_kind", &format!("surface {other}")),
    }
    Ok(s)
}

impl Surf {
    fn record(&self) -> R<String> {
        let f: Vec<f64> = [self.o, self.z, self.x, self.y].concat();
        let with = |tag: &str, extra: &[f64]| -> R<String> {
            let mut v = f.clone();
            v.extend_from_slice(extra);
            Ok(format!("{tag} {}", rs(&v)?))
        };
        match self.ty.as_str() {
            "plane" => with("1", &[]),
            "cylinder" => with("2", &[self.r]),
            "cone" => with("3", &[self.r, self.semi]),
            "sphere" => with("4", &[self.r]),
            _ => with("5", &[self.big_r, self.r]),
        }
    }

    /// (u, v) of a point (u within a period of `near` when given).
    fn uv(&self, p: V3, near: Option<V2>) -> V2 {
        let d = sub(p, self.o);
        let (a, b, c) = (dot(d, self.x), dot(d, self.y), dot(d, self.z));
        if self.ty == "plane" {
            return [a, b];
        }
        let mut u = js::atan2(b, a);
        let mut v = match self.ty.as_str() {
            "cylinder" => c,
            "cone" => c / self.cs,
            "sphere" => js::atan2(c, js::hypot2(a, b)),
            _ => js::atan2(c, js::hypot2(a, b) - self.big_r),
        };
        if let Some(n) = near {
            u = wrap_near(u, n[0]);
            if self.ty == "torus" {
                v = wrap_near(v, n[1]);
            }
        }
        [u, v]
    }

    fn point_on(&self, q: V2) -> V3 {
        let [u, v] = q;
        let (cu, su) = (js::cos(u), js::sin(u));
        if self.ty == "plane" {
            return add(self.o, add(mul(self.x, u), mul(self.y, v)));
        }
        let radial = add(mul(self.x, cu), mul(self.y, su));
        match self.ty.as_str() {
            "cylinder" => add(self.o, add(mul(radial, self.r), mul(self.z, v))),
            "cone" => add(self.o, add(mul(radial, self.r + v * js::sin(self.semi)), mul(self.z, v * self.cs))),
            "sphere" => add(self.o, add(mul(radial, self.r * js::cos(v)), mul(self.z, self.r * js::sin(v)))),
            _ => add(self.o, add(mul(radial, self.big_r + self.r * js::cos(v)), mul(self.z, self.r * js::sin(v)))),
        }
    }
}

// ---------------------------------------------------------------------------------------------- edges, pcurves

#[derive(Debug, Clone)]
enum Geom {
    Line { p: V3, d: V3 },
    Circle { c: V3, x: V3, y: V3, a: f64 },
    Ellipse { c: V3, x: V3, y: V3, a: f64, b: f64 },
    Spline(Curve),
}

#[derive(Debug, Clone, PartialEq)]
enum EKind {
    Line,
    Circle,
    Ellipse,
    Spline,
    Degenerate,
}

#[derive(Debug, Clone)]
struct Edge {
    kind: EKind,
    v0: usize,
    v1: usize,
    t0: f64,
    t1: f64,
    dev: f64,
    geom: Option<usize>,
}

/// A pcurve record (in the surface's (u, v), the edge's own parameter).
#[derive(Debug, Clone)]
enum Pc {
    Line { p: V2, d: V2 },
    Circle { c: V2, x: V2, y: V2, r: f64 },
    Ellipse { c: V2, x: V2, y: V2, a: f64, b: f64 },
    Bspline { deg: usize, poles: Vec<V2>, w: Option<Vec<f64>>, knots: Vec<f64> },
}

#[derive(Debug, Clone)]
struct PcRec {
    rec: Pc,
    uv_a: V2,
    uv_b: V2,
}

#[derive(Debug, Clone)]
struct Item {
    e: usize,
    fwd: bool,
    pc: Option<PcRec>,
}

#[derive(Debug, Clone)]
enum Explicit {
    Torus,
    Sphere,
    Seam { kind: &'static str, se: usize, pole: Option<usize>, low_n: usize, up_n: usize },
}

#[derive(Debug, Clone)]
struct Wire {
    items: Vec<Item>,
    explicit: Option<Explicit>,
}

#[derive(Debug, Clone)]
enum Plan {
    Plain,
    Torus,
    Sphere,
    Seam { kind: &'static str, low_v: usize, up_v: Option<usize> },
}

#[derive(Debug, Clone)]
struct MFace {
    spec: SurfIn,
    same: bool,
    loops: Vec<Vec<Item>>,
    wires: Vec<Wire>,
    surf: Option<Surf>,
    plan: Plan,
    extra: Vec<usize>,
    surf_idx: usize,
    fref: usize,
}

struct Trace {
    uv: Vec<V2>,
    wu: f64,
    wv: f64,
}

fn item_start(edges: &[Edge], it: &Item) -> usize {
    match edges.get(it.e) {
        Some(e) => {
            if it.fwd {
                e.v0
            } else {
                e.v1
            }
        }
        None => 0,
    }
}

fn reverse_loop(l: &[Item]) -> Vec<Item> {
    l.iter().rev().map(|it| Item { e: it.e, fwd: !it.fwd, pc: None }).collect()
}

fn area_of(uv: &[V2]) -> f64 {
    let mut a = 0.0;
    for i in 0..uv.len() {
        let (Some(p), Some(q)) = (uv.get(i), uv.get((i + 1) % uv.len())) else { continue };
        a += p[0] * q[1] - q[0] * p[1];
    }
    a / 2.0
}

fn norm2(v: V2) -> V2 {
    let l = js::hypot2(v[0], v[1]);
    let l = if nonzero(l) { l } else { 1.0 };
    [v[0] / l, v[1] / l]
}

fn crv_point(c: &Curve, t: f64) -> V3 {
    if c.cvs.is_empty() || c.knots.len() != c.cvs.len() + c.deg + 1 || c.cvs.len() <= c.deg {
        return [f64::NAN; 3];
    }
    crv::point(c, t)
}

fn group_knots(u: &[f64]) -> (Vec<f64>, Vec<usize>) {
    let mut k: Vec<f64> = Vec::new();
    let mut m: Vec<usize> = Vec::new();
    for x in u {
        if k.last() == Some(x)
            && let Some(l) = m.last_mut()
        {
            *l += 1;
        } else {
            k.push(*x);
            m.push(1);
        }
    }
    (k, m)
}

/// The text of a B-spline record (3D curve, or a pcurve with 2D poles).
fn spline_text(deg: usize, cvs: &[Vec<f64>], w: &Option<Vec<f64>>, knots: &[f64]) -> R<String> {
    let rat = w.is_some();
    let (k, m) = group_knots(knots);
    let mut s = format!("7 {} 0 {} {} {}", if rat { 1 } else { 0 }, deg, cvs.len(), k.len());
    for (i, p) in cvs.iter().enumerate() {
        s.push(' ');
        s.push_str(&rs(p)?);
        if let Some(w) = w {
            s.push(' ');
            s.push_str(&real(w.get(i).copied().unwrap_or(f64::NAN))?);
        }
    }
    s.push('\n');
    let mut parts = Vec::new();
    for (i, u) in k.iter().enumerate() {
        parts.push(format!("{} {}", real(*u)?, m.get(i).copied().unwrap_or(0)));
    }
    s.push_str(&parts.join(" "));
    Ok(s)
}

fn pc2_string(rec: &Pc) -> R<String> {
    match rec {
        Pc::Line { p, d } => {
            let l = js::hypot2(d[0], d[1]);
            Ok(format!("1 {}", rs(&[p[0], p[1], d[0] / l, d[1] / l])?))
        }
        Pc::Circle { c, x, y, r } => {
            let (x, y) = (norm2(*x), norm2(*y));
            Ok(format!("2 {}", rs(&[c[0], c[1], x[0], x[1], y[0], y[1], *r])?))
        }
        Pc::Ellipse { c, x, y, a, b } => {
            let (x, y) = (norm2(*x), norm2(*y));
            Ok(format!("3 {}", rs(&[c[0], c[1], x[0], x[1], y[0], y[1], *a, *b])?))
        }
        Pc::Bspline { deg, poles, w, knots } => spline_text(*deg, &poles.iter().map(|p| p.to_vec()).collect::<Vec<_>>(), w, knots),
    }
}

fn pc_point(rec: &Pc, t: f64) -> V2 {
    match rec {
        Pc::Line { p, d } => [p[0] + d[0] * t, p[1] + d[1] * t],
        Pc::Circle { c, x, y, r } => {
            [c[0] + r * (js::cos(t) * x[0] + js::sin(t) * y[0]), c[1] + r * (js::cos(t) * x[1] + js::sin(t) * y[1])]
        }
        Pc::Ellipse { c, x, y, a, b } => {
            [c[0] + a * js::cos(t) * x[0] + b * js::sin(t) * y[0], c[1] + a * js::cos(t) * x[1] + b * js::sin(t) * y[1]]
        }
        Pc::Bspline { deg, poles, w, knots } => {
            let p = crv_point(
                &Curve { deg: *deg, knots: knots.clone(), cvs: poles.iter().map(|q| [q[0], q[1], 0.0]).collect(), w: w.clone() },
                t,
            );
            [p[0], p[1]]
        }
    }
}

fn shift_pc(rec: &mut Pc, du: f64, dv: f64) {
    match rec {
        Pc::Line { p, .. } => *p = [p[0] + du, p[1] + dv],
        Pc::Circle { c, .. } | Pc::Ellipse { c, .. } => *c = [c[0] + du, c[1] + dv],
        Pc::Bspline { poles, .. } => {
            for q in poles.iter_mut() {
                *q = [q[0] + du, q[1] + dv];
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------- the writer

enum Shape {
    Ve { p: V3 },
    Ed { tol: f64, degen: bool, reps: Vec<String>, kids: [(char, usize); 2] },
    Wi { kids: Vec<(char, usize)> },
    Fa { surf: usize, kids: Vec<(char, usize)> },
    Sh { kids: Vec<(char, usize)> },
    So { kids: Vec<(char, usize)> },
    Co { kids: Vec<(char, usize)> },
}

struct W {
    verts: Vec<V3>,
    geoms: Vec<Geom>,
    edges: Vec<Edge>,
    faces: Vec<MFace>,
    counts: Counts,
    notes: Vec<Note>,
    pcs: Vec<String>,
}

impl W {
    fn vert(&self, v: usize) -> R<V3> {
        match self.verts.get(v) {
            Some(p) => Ok(*p),
            None => fail("edge_kind", "a vertex is missing"),
        }
    }
    fn edge(&self, e: usize) -> R<&Edge> {
        match self.edges.get(e) {
            Some(x) => Ok(x),
            None => fail("edge_kind", "an edge is missing"),
        }
    }
    fn note(&mut self, key: &str, why: Option<&str>) {
        if let Some(n) = self.notes.iter_mut().find(|n| n.key == key) {
            n.n += 1.0;
        } else {
            self.notes.push(Note { key: key.to_string(), n: 1.0, why: why.map(str::to_string) });
        }
    }
    fn unseal(&mut self, fi: usize, why: &str) {
        self.note("brep.note.unsealed", Some(why));
        self.counts.unsealed += 1.0;
        if let Some(f) = self.faces.get_mut(fi) {
            f.plan = Plan::Plain;
        }
    }
    fn edge_at(&self, e: &Edge, t: f64) -> R<V3> {
        let g = match e.geom.and_then(|g| self.geoms.get(g)) {
            Some(g) => g,
            None => return fail("edge_kind", "a degenerate edge has no curve"),
        };
        Ok(match g {
            Geom::Line { p, d } => add(*p, mul(*d, t)),
            Geom::Circle { c, x, y, a } => add(*c, add(mul(*x, a * js::cos(t)), mul(*y, a * js::sin(t)))),
            Geom::Ellipse { c, x, y, a, b } => add(*c, add(mul(*x, a * js::cos(t)), mul(*y, b * js::sin(t)))),
            Geom::Spline(cv) => crv_point(cv, t),
        })
    }
    /// Points along an item in its traversal direction.
    fn item_points(&self, it: &Item, n: Option<usize>) -> R<Vec<V3>> {
        let e = self.edge(it.e)?;
        let g = e.geom.and_then(|g| self.geoms.get(g));
        let k: f64 = match n {
            Some(n) if n > 0 => n as f64,
            _ => match g {
                Some(Geom::Line { .. }) => 2.0,
                Some(Geom::Spline(_)) => 28.0,
                _ => js::max(5.0, ((e.t1 - e.t0).abs() / (std::f64::consts::PI / 8.0)).ceil() + 1.0),
            },
        };
        let mut out = Vec::new();
        let mut i = 0.0;
        while i < k {
            out.push(self.edge_at(e, e.t0 + (e.t1 - e.t0) * i / (k - 1.0))?);
            i += 1.0;
        }
        if !it.fwd {
            out.reverse();
        }
        Ok(out)
    }

    fn trace_loop(&self, s: &Surf, l: &[Item]) -> R<Trace> {
        let mut uv: Vec<V2> = Vec::new();
        let mut prev: Option<V2> = None;
        for (li, it) in l.iter().enumerate() {
            let pts = self.item_points(it, None)?;
            for p in pts.iter().skip(if li == 0 { 0 } else { 1 }) {
                let q = s.uv(*p, prev);
                uv.push(q);
                prev = Some(q);
            }
        }
        let (first, last) = (uv.first().copied(), uv.last().copied());
        let wu = if s.periodic {
            match (first, last) {
                (Some(f), Some(l)) => js::round((l[0] - f[0]) / TAU),
                _ => return fail("edge_kind", "a loop without points"),
            }
        } else {
            0.0
        };
        let wv = if s.ty == "torus" {
            match (first, last) {
                (Some(f), Some(l)) => js::round((l[1] - f[1]) / TAU),
                _ => return fail("edge_kind", "a loop without points"),
            }
        } else {
            0.0
        };
        Ok(Trace { uv, wu, wv })
    }

    fn add_vert(&mut self, p: V3) -> usize {
        self.verts.push(p);
        self.verts.len() - 1
    }
    fn new_edge(&mut self, kind: EKind, v0: usize, v1: usize, t0: f64, t1: f64, geom: Geom) -> usize {
        self.geoms.push(geom);
        self.edges.push(Edge { kind, v0, v1, t0, t1, dev: 0.0, geom: Some(self.geoms.len() - 1) });
        self.edges.len() - 1
    }
    fn degen_edge(&mut self, vp: usize) -> usize {
        self.edges.push(Edge { kind: EKind::Degenerate, v0: vp, v1: vp, t0: 0.0, t1: TAU, dev: 0.0, geom: None });
        self.edges.len() - 1
    }

    /// The seam edge from vertex a to vertex b (same u): a line, or for the sphere a meridian arc.
    fn seam_edge(&mut self, s: &Surf, a: usize, b: usize) -> R<usize> {
        let (pa, pb) = (self.vert(a)?, self.vert(b)?);
        if s.ty != "sphere" {
            let d = sub(pb, pa);
            let l = len(d);
            return Ok(self.new_edge(EKind::Line, a, b, 0.0, l, Geom::Line { p: pa, d: mul(d, 1.0 / l) }));
        }
        let x = norm(sub(pa, s.o));
        let mut yy = sub(sub(pb, s.o), mul(x, dot(sub(pb, s.o), x)));
        yy = if len(yy) < 1e-9 * s.r { sub(s.z, mul(x, dot(s.z, x))) } else { norm(yy) };
        let tb = js::atan2(dot(sub(pb, s.o), yy), dot(sub(pb, s.o), x));
        let t1 = if tb > 1e-12 { tb } else { tb + TAU };
        Ok(self.new_edge(EKind::Circle, a, b, 0.0, t1, Geom::Circle { c: s.o, x, y: yy, a: s.r }))
    }

    fn replace_edge(&mut self, e: usize, e1: usize, e2: usize) {
        for f in self.faces.iter_mut() {
            f.loops = f
                .loops
                .iter()
                .map(|l| {
                    l.iter()
                        .flat_map(|it| {
                            if it.e != e {
                                vec![it.clone()]
                            } else if it.fwd {
                                vec![Item { e: e1, fwd: true, pc: None }, Item { e: e2, fwd: true, pc: None }]
                            } else {
                                vec![Item { e: e2, fwd: false, pc: None }, Item { e: e1, fwd: false, pc: None }]
                            }
                        })
                        .collect()
                })
                .collect();
        }
    }

    /// Splitting an edge in two (every loop that uses it is told).
    fn split_edge(&mut self, e: usize, ts: f64) -> R<(usize, usize)> {
        let old = self.edge(e)?.clone();
        let mid = self.edge_at(&old, ts)?;
        let vm = self.add_vert(mid);
        let mut e1 = Edge { v1: vm, ..old.clone() };
        let mut e2 = Edge { v0: vm, ..old.clone() };
        let is_spline = matches!(old.geom.and_then(|g| self.geoms.get(g)), Some(Geom::Spline(_)));
        if is_spline {
            let Some(Geom::Spline(cv)) = old.geom.and_then(|g| self.geoms.get(g)).cloned() else {
                return fail("edge_kind", "not a spline");
            };
            if cv.cvs.is_empty() {
                return fail("fit", "a spline without poles");
            }
            let Ok((a, b)) = crv::split(&cv, ts) else { return fail("fit", "a spline could not be split") };
            self.geoms.push(Geom::Spline(a.clone()));
            e1.geom = Some(self.geoms.len() - 1);
            self.geoms.push(Geom::Spline(b.clone()));
            e2.geom = Some(self.geoms.len() - 1);
            let (da, db) = (crv::domain(&a), crv::domain(&b));
            e1.t0 = da.0;
            e1.t1 = da.1;
            e2.t0 = db.0;
            e2.t1 = db.1;
        } else {
            e1.t1 = ts;
            e2.t0 = ts;
        }
        self.edges.push(e1);
        let i1 = self.edges.len() - 1;
        self.edges.push(e2);
        let i2 = self.edges.len() - 1;
        self.replace_edge(e, i1, i2);
        self.counts.splits += 1.0;
        Ok((i1, i2))
    }

    /// A vertex of the loop at u = 0 (a multiple of a period), splitting the edge that crosses it when there is none.
    fn vertex_at_seam(&mut self, s: &Surf, l: &[Item]) -> R<Option<usize>> {
        let near = |p: V3| {
            let q = s.uv(p, None);
            let d = ((q[0] % TAU) + TAU) % TAU;
            js::min(d, TAU - d)
        };
        for it in l {
            let v = item_start(&self.edges, it);
            if near(self.vert(v)?) < 1e-9 {
                return Ok(Some(v));
            }
        }
        for it in l {
            let e = self.edge(it.e)?.clone();
            let g = e.geom.and_then(|g| self.geoms.get(g));
            if matches!(g, Some(Geom::Line { .. })) {
                continue;
            }
            let n = 128;
            let mut prev: Option<(f64, f64)> = None;
            let (mut lo, mut hi, mut target, mut side) = (None::<f64>, 0.0, 0.0, 0.0);
            for i in 0..=n {
                let t = e.t0 + (e.t1 - e.t0) * f64::from(i) / f64::from(n);
                let u = s.uv(self.edge_at(&e, t)?, prev.map(|p| [p.1, 0.0]))[0];
                if let Some((pt, pu)) = prev
                    && (pu / TAU).floor() != (u / TAU).floor()
                {
                    target = js::max((pu / TAU).floor(), (u / TAU).floor()) * TAU;
                    lo = Some(pt);
                    hi = t;
                    let sg = js::sign(pu - target);
                    side = if nonzero(sg) { sg } else { -1.0 };
                    break;
                }
                prev = Some((t, u));
            }
            let Some(mut lo) = lo else { continue };
            let u0 = prev.map(|p| p.1).unwrap_or(f64::NAN);
            let mut i = 0;
            while i < 80 && hi - lo > 1e-15 * (1.0 + hi.abs()) {
                let m = (lo + hi) / 2.0;
                let um = s.uv(self.edge_at(&e, m)?, Some([u0, 0.0]))[0];
                if js::sign(um - target) == side {
                    lo = m;
                } else {
                    hi = m;
                }
                i += 1;
            }
            let ts = (lo + hi) / 2.0;
            if !(ts > e.t0 + 1e-9 * (e.t1 - e.t0) && ts < e.t1 - 1e-9 * (e.t1 - e.t0)) {
                continue;
            }
            let (e1, _) = self.split_edge(it.e, ts)?;
            return Ok(Some(self.edge(e1)?.v1));
        }
        Ok(None)
    }

    /// A 2D B-spline through the edge's points on the surface, in the edge's own parameter.
    #[allow(clippy::type_complexity)]
    fn fit_pcurve(&self, s: &Surf, e: &Edge, uv_a0: V2) -> R<(Pc, V2, V2, f64, f64)> {
        let mut n: usize = 40;
        let mut best: Option<(Pc, V2, V2, f64, f64)> = None;
        let mut prev_dev: Option<f64> = None;
        let mut keep: Option<(Pc, V2, V2, f64, f64)> = None;
        for _round in 0..5 {
            let mut ts: Vec<f64> = Vec::new();
            let mut q3: Vec<V3> = Vec::new();
            let mut prev = uv_a0;
            for i in 0..n {
                let t = e.t0 + (e.t1 - e.t0) * (i as f64) / ((n - 1) as f64);
                let q = s.uv(self.edge_at(e, t)?, Some(prev));
                prev = q;
                ts.push(t);
                q3.push([q[0], q[1], 0.0]);
            }
            let params: Vec<f64> = ts.iter().map(|t| (t - e.t0) / (e.t1 - e.t0)).collect();
            let step = |n: &mut usize| *n *= 2;
            let Ok(cv) = nurbs_fit::interpolate(&q3, 3, "chord", Some(&params), None, None) else {
                step(&mut n);
                continue;
            };
            let knots: Vec<f64> = cv.knots.iter().map(|k| e.t0 + k * (e.t1 - e.t0)).collect();
            let mut dev = 0.0;
            for i in 0..n - 1 {
                let t = (ts[i] + ts[i + 1]) / 2.0;
                let q = crv_point(&Curve { deg: cv.deg, knots: knots.clone(), cvs: cv.cvs.clone(), w: None }, t);
                let p3 = s.point_on([q[0], q[1]]);
                dev = js::max(dev, len(sub(p3, self.edge_at(e, t)?)));
            }
            let first = q3.first().copied().unwrap_or([0.0; 3]);
            let last = q3.last().copied().unwrap_or([0.0; 3]);
            best = Some((
                Pc::Bspline { deg: cv.deg, poles: cv.cvs.iter().map(|q| [q[0], q[1]]).collect(), w: None, knots },
                [first[0], first[1]],
                [last[0], last[1]],
                dev,
                n as f64,
            ));
            if dev <= 2e-8 || n >= 640 || prev_dev.is_some_and(|p| dev > 0.7 * p) {
                if prev_dev.is_some_and(|p| dev > p)
                    && let Some(k) = keep.clone()
                {
                    best = Some(k);
                }
                break;
            }
            prev_dev = Some(dev);
            keep = best.clone();
            step(&mut n);
        }
        match best {
            Some(b) => Ok(b),
            None => fail("fit", "a pcurve could not be fitted"),
        }
    }

    /// A pcurve record for edge item (e, fwd) on surface s, with the start of the traversal (u, v) near `cur`.
    fn pcurve_for(&mut self, s: &Surf, e_idx: usize, fwd: bool, cur: Option<V2>) -> R<PcRec> {
        let e = self.edge(e_idx)?.clone();
        let g = match e.geom.and_then(|g| self.geoms.get(g)) {
            Some(g) => g.clone(),
            None => return fail("edge_kind", "a degenerate edge has no pcurve"),
        };
        let (a, b) = (e.t0, e.t1);
        let p_a = self.edge_at(&e, a)?;
        let mut uv_a = s.uv(p_a, if fwd { cur } else { None });
        let mut shift_u = 0.0;
        let mut shift_v = 0.0;
        let mut rec: Option<Pc> = None;
        let mut from_uva = false;
        let mut uv_b: Option<V2> = None;
        let line_rec = |p: V2, d: V2| Pc::Line { p, d };
        let on_axis = |gc: V3, gx: V3, gy: V3, ga: f64, ax: V3, o: V3| -> Option<f64> {
            let c = dot(cross(gx, gy), ax);
            if (c.abs() - 1.0).abs() < 1e-9 && len(sub(sub(gc, o), mul(ax, dot(sub(gc, o), ax)))) < 1e-7 * (1.0 + ga) {
                Some(if c > 0.0 { 1.0 } else { -1.0 })
            } else {
                None
            }
        };
        match s.ty.as_str() {
            "plane" => {
                let to2 = |p: V3| [dot(sub(p, s.o), s.x), dot(sub(p, s.o), s.y)];
                let dir2 = |d: V3| [dot(d, s.x), dot(d, s.y)];
                match &g {
                    Geom::Line { p, d } => rec = Some(line_rec(to2(*p), dir2(*d))),
                    Geom::Circle { c, x, y, a: ga } => {
                        if !(dot(*x, s.z).abs() > 1e-6 || dot(*y, s.z).abs() > 1e-6) {
                            rec = Some(Pc::Circle { c: to2(*c), x: dir2(*x), y: dir2(*y), r: *ga });
                        }
                    }
                    Geom::Ellipse { c, x, y, a: ga, b: gb } => {
                        if !(dot(*x, s.z).abs() > 1e-6 || dot(*y, s.z).abs() > 1e-6) {
                            rec = Some(Pc::Ellipse { c: to2(*c), x: dir2(*x), y: dir2(*y), a: *ga, b: *gb });
                        }
                    }
                    Geom::Spline(cv) => {
                        rec = Some(Pc::Bspline {
                            deg: cv.deg,
                            poles: cv.cvs.iter().map(|q| to2(*q)).collect(),
                            w: cv.w.clone(),
                            knots: cv.knots.clone(),
                        })
                    }
                }
            }
            "cylinder" | "cone" => {
                let ax = s.z;
                if let Geom::Circle { c, x, y, a: ga } = &g
                    && let Some(sg) = on_axis(*c, *x, *y, *ga, ax, s.o)
                {
                    rec = Some(line_rec([0.0, uv_a[1]], [sg, 0.0]));
                    from_uva = true;
                } else if let Geom::Line { p, d } = &g {
                    if (dot(*d, ax).abs() - 1.0).abs() < 1e-9 && s.ty == "cylinder" {
                        let sg = if dot(*d, ax) > 0.0 { 1.0 } else { -1.0 };
                        rec = Some(line_rec([uv_a[0], 0.0], [0.0, sg]));
                        from_uva = true;
                    } else if s.ty == "cone" {
                        let dd = sub(s.apex, *p);
                        let cr = len(cross(norm(*d), sub(s.apex, *p)));
                        if cr < 1e-7 * (1.0 + len(dd)) {
                            let sg = if dot(*d, s.z) > 0.0 { 1.0 } else { -1.0 };
                            rec = Some(line_rec([uv_a[0], 0.0], [0.0, sg]));
                            from_uva = true;
                        }
                    }
                }
            }
            "sphere" | "torus" => {
                if let Geom::Circle { c, x, y, a: ga } = &g
                    && let Some(sg) = on_axis(*c, *x, *y, *ga, s.z, s.o)
                {
                    rec = Some(line_rec([0.0, uv_a[1]], [sg, 0.0]));
                    from_uva = true;
                }
            }
            _ => {}
        }
        match (&mut rec, from_uva) {
            (Some(Pc::Line { p, d }), true) => {
                *p = [uv_a[0] - d[0] * a, uv_a[1] - d[1] * a];
                uv_b = Some([p[0] + d[0] * b, p[1] + d[1] * b]);
            }
            (Some(Pc::Line { p, d }), false) => {
                uv_b = Some([p[0] + d[0] * b, p[1] + d[1] * b]);
                uv_a = [p[0] + d[0] * a, p[1] + d[1] * a];
            }
            (Some(r), _) => {
                uv_a = pc_point(r, a);
                uv_b = Some(pc_point(r, b));
            }
            (None, _) => {}
        }
        let (mut rec, mut uv_b) = match (rec, uv_b) {
            (Some(r), Some(b)) => (r, b),
            _ => {
                // fitted: the edge's points projected onto the surface, unwrapped one after the other, interpolated by a cubic
                let (r, ua, ub, dev, n) = self.fit_pcurve(s, &e, uv_a)?;
                uv_a = ua;
                self.counts.fitted += 1.0;
                self.counts.fit_dev = Some(js::max(self.counts.fit_dev.unwrap_or(0.0), dev));
                self.counts.fit_n = Some(js::max(self.counts.fit_n.unwrap_or(0.0), n));
                if let Some(ed) = self.edges.get_mut(e_idx) {
                    ed.dev = js::max(ed.dev, dev);
                }
                (r, ub)
            }
        };
        if s.periodic
            && let Some(c) = cur
        {
            let at = if fwd { uv_a } else { uv_b };
            shift_u = js::round((c[0] - at[0]) / TAU) * TAU;
            if s.ty == "torus" {
                shift_v = js::round((c[1] - at[1]) / TAU) * TAU;
            }
        }
        if nonzero(shift_u) || nonzero(shift_v) {
            shift_pc(&mut rec, shift_u, shift_v);
            uv_a = [uv_a[0] + shift_u, uv_a[1] + shift_v];
            uv_b = [uv_b[0] + shift_u, uv_b[1] + shift_v];
        }
        Ok(PcRec { rec, uv_a, uv_b })
    }

    /// The wires with a seam or poles: the loops' pcurves chained from their first corner, the seam, pole edges and torus
    /// edges explicit.
    fn explicit_pcurves(&mut self, s: &Surf, fi: usize, wi: usize) -> R<()> {
        let (ex, mut items) = {
            let w = self.faces.get(fi).and_then(|f| f.wires.get(wi));
            match w {
                Some(w) => (w.explicit.clone(), w.items.clone()),
                None => return fail("edge_kind", "a wire is missing"),
            }
        };
        let Some(ex) = ex else { return Ok(()) };
        let line = |p: V2, d: V2| Pc::Line { p, d };
        let give = |items: &mut Vec<Item>, i: usize, rec: Pc, uv_a: V2, uv_b: V2| {
            if let Some(it) = items.get_mut(i) {
                it.pc = Some(PcRec { rec, uv_a, uv_b });
            }
        };
        match ex {
            Explicit::Torus => {
                give(&mut items, 0, line([0.0, 0.0], [1.0, 0.0]), [0.0, 0.0], [TAU, 0.0]);
                give(&mut items, 1, line([TAU, 0.0], [0.0, 1.0]), [TAU, 0.0], [TAU, TAU]);
                give(&mut items, 2, line([0.0, TAU], [1.0, 0.0]), [0.0, TAU], [TAU, TAU]);
                give(&mut items, 3, line([0.0, 0.0], [0.0, 1.0]), [0.0, 0.0], [0.0, TAU]);
            }
            Explicit::Sphere => {
                let h = std::f64::consts::PI / 2.0;
                give(&mut items, 0, line([0.0, -h], [1.0, 0.0]), [0.0, -h], [TAU, -h]);
                give(&mut items, 1, line([TAU, -h], [0.0, 1.0]), [TAU, -h], [TAU, h]);
                give(&mut items, 2, line([0.0, h], [1.0, 0.0]), [0.0, h], [TAU, h]);
                give(&mut items, 3, line([0.0, -h], [0.0, 1.0]), [0.0, -h], [0.0, h]);
            }
            Explicit::Seam { kind, se, pole, low_n, up_n } => {
                let sed = self.edge(se)?.clone();
                let l = sed.t1 - sed.t0;
                let v_of = |w: &W, v: usize| -> R<f64> { Ok(s.uv(w.vert(v)?, None)[1]) };
                let first = match items.first() {
                    Some(it) => item_start(&self.edges, it),
                    None => return fail("edge_kind", "an empty wire"),
                };
                let v1 = v_of(self, first)?;
                let mut cur: V2 = [if kind == "A-" { TAU } else { 0.0 }, v1];
                for k in 0..low_n {
                    let (e, f) = match items.get(k) {
                        Some(it) => (it.e, it.fwd),
                        None => return fail("edge_kind", "a wire is short"),
                    };
                    let pc = self.pcurve_for(s, e, f, Some(cur))?;
                    cur = if f { pc.uv_b } else { pc.uv_a };
                    if let Some(it) = items.get_mut(k) {
                        it.pc = Some(pc);
                    }
                }
                let (t0, t1) = (sed.t0, sed.t1);
                let _ = (t0, t1);
                if kind == "B" {
                    give(&mut items, low_n, line([TAU, v1], [0.0, 1.0]), [TAU, v1], [TAU, v1 + l]);
                    give(&mut items, low_n + up_n + 1, line([0.0, v1], [0.0, 1.0]), [0.0, v1], [0.0, v1 + l]);
                    let mut c2: V2 = [TAU, v1 + l];
                    for k in 0..up_n {
                        let (e, f) = match items.get(low_n + 1 + k) {
                            Some(it) => (it.e, it.fwd),
                            None => return fail("edge_kind", "a wire is short"),
                        };
                        let pc = self.pcurve_for(s, e, f, Some(c2))?;
                        c2 = if f { pc.uv_b } else { pc.uv_a };
                        if let Some(it) = items.get_mut(low_n + 1 + k) {
                            it.pc = Some(pc);
                        }
                    }
                } else if kind == "A-" {
                    let vp = v_of(self, pole.unwrap_or(0))?;
                    give(&mut items, low_n, line([0.0, vp], [0.0, 1.0]), [0.0, vp], [0.0, vp + l]);
                    give(&mut items, low_n + 1, line([0.0, vp], [1.0, 0.0]), [0.0, vp], [TAU, vp]);
                    give(&mut items, low_n + 2, line([TAU, vp], [0.0, 1.0]), [TAU, vp], [TAU, vp + l]);
                } else {
                    let v_top = v1 + l;
                    give(&mut items, low_n, line([TAU, v1], [0.0, 1.0]), [TAU, v1], [TAU, v_top]);
                    give(&mut items, low_n + 1, line([0.0, v_top], [1.0, 0.0]), [0.0, v_top], [TAU, v_top]);
                    give(&mut items, low_n + 2, line([0.0, v1], [0.0, 1.0]), [0.0, v1], [0.0, v_top]);
                }
            }
        }
        if let Some(w) = self.faces.get_mut(fi).and_then(|f| f.wires.get_mut(wi)) {
            w.items = items;
        }
        Ok(())
    }

    fn rotate_to(&self, l: &[Item], v: usize) -> Option<Vec<Item>> {
        let k = l.iter().position(|it| item_start(&self.edges, it) == v)?;
        let mut out: Vec<Item> = l.iter().skip(k).cloned().collect();
        out.extend(l.iter().take(k).cloned());
        Some(out)
    }
}

fn inside(poly: &[V2], p: V2) -> bool {
    let mut c = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        if let (Some(pi), Some(pj)) = (poly.get(i), poly.get(j))
            && ((pi[1] > p[1]) != (pj[1] > p[1]))
            && p[0] < (pj[0] - pi[0]) * (p[1] - pi[1]) / (pj[1] - pi[1]) + pi[0]
        {
            c = !c;
        }
        j = i;
    }
    c
}

/// `writeBrep(model, { name })` without the `topology` option: the text, the counts and the notes.
pub fn write_brep(model: &Model) -> R<Written> {
    if model.solids.is_empty() {
        return fail("no_solid", "");
    }
    let mut w = W {
        verts: model.vertices.clone(),
        geoms: Vec::new(),
        edges: Vec::new(),
        faces: Vec::new(),
        counts: Counts::default(),
        notes: Vec::new(),
        pcs: Vec::new(),
    };
    let mut emap: HashMap<i64, usize> = HashMap::new();
    for (ci, m) in &model.edges {
        let Some(m) = m else { return fail("edge_kind", "unreadable edge") };
        let t0 = m.t0.unwrap_or(0.0);
        let t1 = m.t1.or(m.len).unwrap_or(f64::NAN);
        let (kind, geom) = match m.kind.as_str() {
            "line" => (EKind::Line, Geom::Line { p: m.p, d: m.d }),
            "circle" => (EKind::Circle, Geom::Circle { c: m.c, x: m.x, y: m.y, a: m.a }),
            "ellipse" => (EKind::Ellipse, Geom::Ellipse { c: m.c, x: m.x, y: m.y, a: m.a, b: m.b }),
            "spline" => (EKind::Spline, Geom::Spline(Curve { deg: m.deg, knots: m.knots.clone(), cvs: m.cvs.clone(), w: m.w.clone() })),
            other => return fail("edge_kind", other),
        };
        w.geoms.push(Geom::Line { p: [0.0; 3], d: [0.0; 3] });
        let gi = w.geoms.len() - 1;
        if let Some(slot) = w.geoms.get_mut(gi) {
            *slot = geom;
        }
        // a Map keeps the last edge written under an id, in the place of the first
        w.edges.push(Edge { kind, v0: m.v0, v1: m.v1, t0, t1, dev: m.dev, geom: Some(gi) });
        emap.insert(*ci, w.edges.len() - 1);
    }
    for f in &model.faces {
        let mut loops: Vec<Vec<Item>> = Vec::new();
        for l in &f.loops {
            let mut items = Vec::new();
            for (ci, fwd) in l {
                match emap.get(ci) {
                    Some(e) => items.push(Item { e: *e, fwd: *fwd, pc: None }),
                    None => return fail("edge_kind", "a face edge is missing"),
                }
            }
            loops.push(items);
        }
        if !f.same {
            loops = loops.iter().map(|l| reverse_loop(l)).collect();
        }
        w.faces.push(MFace {
            spec: f.surf.clone(),
            same: f.same,
            loops,
            wires: Vec::new(),
            surf: None,
            plan: Plan::Plain,
            extra: Vec::new(),
            surf_idx: 0,
            fref: 0,
        });
    }

    let mut surfaces: Vec<Surf> = Vec::new();

    // ---- pass 1: each face's surface, how it is closed, and where the seam goes
    let mut fi = 0;
    while fi < w.faces.len() {
        let (spec, loops) = match w.faces.get(fi) {
            Some(f) => (f.spec.clone(), f.loops.clone()),
            None => break,
        };
        let need_d = || match spec.d {
            Some(d) => Ok(d),
            None => fail("edge_kind", &format!("surface {} without its fields", spec.ty)),
        };
        let mut z: V3 = match spec.ty.as_str() {
            "plane" => match spec.n {
                Some(n) => n,
                None => return fail("edge_kind", "a plane without its normal"),
            },
            "sphere" => [0.0, 0.0, 0.0],
            _ => need_d()?,
        };
        if spec.ty == "sphere" {
            if loops.is_empty() {
                z = [0.0, 0.0, 1.0];
            } else {
                let o = match spec.o {
                    Some(o) => o,
                    None => return fail("edge_kind", "a sphere without its centre"),
                };
                let mut pts: Vec<Vec<V3>> = Vec::new();
                for l in &loops {
                    let mut all = Vec::new();
                    for it in l {
                        all.extend(w.item_points(it, Some(6))?);
                    }
                    pts.push(all);
                }
                let p0 = pts.first().cloned().unwrap_or_default();
                let newell = |p: &[V3]| {
                    let mut n = [0.0, 0.0, 0.0];
                    for i in 0..p.len() {
                        let (Some(a), Some(b)) = (p.get(i), p.get((i + 1) % p.len())) else { continue };
                        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
                        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
                        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
                    }
                    norm(n)
                };
                let m = norm(p0.iter().fold([0.0, 0.0, 0.0], |s, p| add(s, sub(*p, o))));
                let nw = newell(&p0);
                let max_ang = p0
                    .iter()
                    .fold(f64::NEG_INFINITY, |acc, p| js::max(acc, js::acos(js::max(-1.0, js::min(1.0, dot(norm(sub(*p, o)), m))))));
                z = if loops.len() == 1 && dot(nw, m) > 0.0 && max_ang < 1.4 { perp_to(m) } else { nw };
            }
        }
        let mut s = mk_surf(&spec, z, None)?;
        let mut traces: Vec<Trace> = Vec::new();
        for l in &loops {
            traces.push(w.trace_loop(&s, l)?);
        }
        let wrap_idx: Vec<usize> = traces.iter().enumerate().filter(|(_, t)| nonzero(t.wu) || nonzero(t.wv)).map(|(i, _)| i).collect();
        if spec.ty == "plane" || (wrap_idx.is_empty() && !(loops.is_empty() && (spec.ty == "sphere" || spec.ty == "torus"))) {
            if let Some(f) = w.faces.get_mut(fi) {
                f.surf = Some(s.clone());
                f.plan = Plan::Plain;
            }
            if loops.len() >= 2 && wrap_idx.is_empty() {
                // a face of the mesh kernel can be several patches on one surface: each outer loop takes the holes inside it
                let areas: Vec<f64> = traces.iter().map(|t| if t.uv.len() > 2 { area_of(&t.uv) } else { 0.0 }).collect();
                let outers: Vec<usize> = areas.iter().enumerate().filter(|(_, a)| **a > 0.0).map(|(i, _)| i).collect();
                if outers.len() >= 2 {
                    struct Group {
                        i: usize,
                        area: f64,
                        loops: Vec<Vec<Item>>,
                    }
                    let mut groups: Vec<Group> =
                        outers.iter().map(|i| Group { i: *i, area: areas[*i], loops: vec![loops[*i].clone()] }).collect();
                    for (h, l) in loops.iter().enumerate() {
                        if areas[h] > 0.0 {
                            continue;
                        }
                        let p0 = traces[h].uv.first().copied().unwrap_or([f64::NAN, f64::NAN]);
                        let mut own: Vec<usize> = (0..groups.len()).filter(|g| inside(&traces[groups[*g].i].uv, p0)).collect();
                        own.sort_by(|a, b| (groups[*a].area - groups[*b].area).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
                        let target = own.first().copied().unwrap_or(0);
                        if let Some(g) = groups.get_mut(target) {
                            g.loops.push(l.clone());
                        }
                    }
                    let mut it = groups.into_iter();
                    let first = it.next();
                    let mut extra_idx = Vec::new();
                    let (same, spec2) = (w.faces[fi].same, spec.clone());
                    for g in it {
                        w.faces.push(MFace {
                            spec: spec2.clone(),
                            same,
                            loops: g.loops,
                            wires: Vec::new(),
                            surf: None,
                            plan: Plan::Plain,
                            extra: Vec::new(),
                            surf_idx: 0,
                            fref: 0,
                        });
                        extra_idx.push(w.faces.len() - 1);
                    }
                    if let Some(f) = w.faces.get_mut(fi) {
                        if let Some(g) = first {
                            f.loops = g.loops;
                        }
                        f.extra = extra_idx.clone();
                    }
                    w.counts.split_faces = Some(w.counts.split_faces.unwrap_or(0.0) + extra_idx.len() as f64);
                }
            }
            fi += 1;
            continue;
        }
        if spec.ty == "torus" {
            if !loops.is_empty() {
                if let Some(f) = w.faces.get_mut(fi) {
                    f.surf = Some(s.clone());
                }
                w.unseal(fi, "torus");
            } else {
                s = mk_surf(&spec, need_d()?, None)?;
                if let Some(f) = w.faces.get_mut(fi) {
                    f.surf = Some(s);
                    f.plan = Plan::Torus;
                }
            }
            fi += 1;
            continue;
        }
        if spec.ty == "sphere" && loops.is_empty() {
            s = mk_surf(&spec, [0.0, 0.0, 1.0], None)?;
            if let Some(f) = w.faces.get_mut(fi) {
                f.surf = Some(s);
                f.plan = Plan::Sphere;
            }
            fi += 1;
            continue;
        }
        let ws: Vec<(f64, usize)> = wrap_idx.iter().map(|i| (traces[*i].wu, *i)).collect();
        if let Some(f) = w.faces.get_mut(fi) {
            f.surf = Some(s.clone());
        }
        if traces.iter().any(|t| nonzero(t.wv))
            || ws.iter().any(|x| x.0.abs() != 1.0)
            || ws.len() > 2
            || (ws.len() == 2 && ws[0].0 == ws[1].0)
            || ws.is_empty()
        {
            w.unseal(fi, &format!("{} wrap", spec.ty));
            fi += 1;
            continue;
        }
        let low = if ws.len() == 2 { ws.iter().find(|x| x.0 == 1.0).copied() } else { ws.first().copied() };
        let up = if ws.len() == 2 { ws.iter().find(|x| x.0 == -1.0).copied() } else { None };
        let kind: Option<&'static str> = if ws.len() == 2 {
            Some("B")
        } else if spec.ty == "cone" && ws[0].0 == -1.0 {
            Some("A-")
        } else if spec.ty == "sphere" && ws[0].0 == 1.0 {
            Some("A+")
        } else {
            None
        };
        let (Some(kind), Some(low)) = (kind, low) else {
            w.unseal(fi, &format!("{} one loop", spec.ty));
            fi += 1;
            continue;
        };
        let o = match spec.o {
            Some(o) => o,
            None => return fail("edge_kind", "a surface without its origin"),
        };
        let first_loop = &loops[ws[0].1];
        let Some(first_it) = first_loop.first() else { return fail("edge_kind", "an empty loop") };
        let v1 = item_start(&w.edges, first_it);
        let p1 = w.vert(v1)?;
        let axis_foot = if spec.ty == "sphere" { o } else { add(o, mul(s.z, dot(sub(p1, o), s.z))) };
        s = mk_surf(&spec, s.z, Some(sub(p1, axis_foot)))?;
        if let Some(f) = w.faces.get_mut(fi) {
            f.surf = Some(s.clone());
        }
        let low_v = w.vertex_at_seam(&s, &loops[low.1])?;
        let up_v = match up {
            Some(u) => w.vertex_at_seam(&s, &loops[u.1])?,
            None => None,
        };
        let Some(low_v) = low_v else {
            w.unseal(fi, "no seam vertex");
            fi += 1;
            continue;
        };
        if up.is_some() && up_v.is_none() {
            w.unseal(fi, "no seam vertex");
            fi += 1;
            continue;
        }
        if let Some(f) = w.faces.get_mut(fi) {
            f.plan = Plan::Seam { kind, low_v, up_v };
        }
        fi += 1;
    }

    // ---- pass 2: the wires (the loops as they are now, after every split)
    for fi in 0..w.faces.len() {
        let (s, plan, spec, cl) = {
            let f = &w.faces[fi];
            match &f.surf {
                Some(s) => (s.clone(), f.plan.clone(), f.spec.clone(), f.loops.clone()),
                None => return fail("edge_kind", "a face without its surface"),
            }
        };
        let wire_of = |l: &[Item]| Wire { items: l.to_vec(), explicit: None };
        let mut wires: Vec<Wire> = Vec::new();
        match plan {
            Plan::Plain => {
                let mut tr: Vec<(Vec<Item>, f64)> = Vec::new();
                for l in &cl {
                    let t = w.trace_loop(&s, l)?;
                    tr.push((l.clone(), if t.uv.len() > 2 { area_of(&t.uv) } else { 0.0 }));
                }
                tr.sort_by(|a, b| (b.1 - a.1).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
                wires = tr.iter().map(|o| wire_of(&o.0)).collect();
            }
            Plan::Torus => {
                let x = s.x;
                let v = w.add_vert(add(s.o, mul(x, s.big_r + s.r)));
                let e_a = w.new_edge(EKind::Circle, v, v, 0.0, TAU, Geom::Circle { c: s.o, x, y: s.y, a: s.big_r + s.r });
                let e_b = w.new_edge(EKind::Circle, v, v, 0.0, TAU, Geom::Circle { c: add(s.o, mul(x, s.big_r)), x, y: s.z, a: s.r });
                let it = |e: usize, fwd: bool| Item { e, fwd, pc: None };
                wires.push(Wire {
                    items: vec![it(e_a, true), it(e_b, true), it(e_a, false), it(e_b, false)],
                    explicit: Some(Explicit::Torus),
                });
                w.counts.seams += 2.0;
            }
            Plan::Sphere => {
                let south = w.add_vert(sub(s.o, mul(s.z, s.r)));
                let north = w.add_vert(add(s.o, mul(s.z, s.r)));
                let seam_e = w.new_edge(
                    EKind::Circle,
                    south,
                    north,
                    0.0,
                    std::f64::consts::PI,
                    Geom::Circle { c: s.o, x: mul(s.z, -1.0), y: s.x, a: s.r },
                );
                let d_s = w.degen_edge(south);
                let d_n = w.degen_edge(north);
                let it = |e: usize, fwd: bool| Item { e, fwd, pc: None };
                wires.push(Wire {
                    items: vec![it(d_s, true), it(seam_e, true), it(d_n, false), it(seam_e, false)],
                    explicit: Some(Explicit::Sphere),
                });
                w.counts.seams += 1.0;
            }
            Plan::Seam { kind, low_v, up_v } => {
                let find_loop = |v: usize| cl.iter().position(|l| l.iter().any(|it| item_start(&w.edges, it) == v));
                let ia = find_loop(low_v);
                let ib = match up_v {
                    Some(v) => find_loop(v),
                    None => None,
                };
                let l1 = ia.and_then(|i| w.rotate_to(&cl[i], low_v));
                let l2 = match (ib, up_v) {
                    (Some(i), Some(v)) => w.rotate_to(&cl[i], v),
                    _ => None,
                };
                let broken = l1.is_none() || (up_v.is_some() && l2.is_none());
                if broken {
                    w.unseal(fi, "seam loop");
                    if let Some(f) = w.faces.get_mut(fi) {
                        f.wires = cl.iter().map(|l| wire_of(l)).collect();
                    }
                    continue;
                }
                let l1 = l1.unwrap_or_default();
                let l2 = l2.unwrap_or_default();
                let it = |e: usize, fwd: bool| Item { e, fwd, pc: None };
                let (items, explicit) = if kind == "B" {
                    let se = w.seam_edge(&s, low_v, up_v.unwrap_or(0))?;
                    let mut items = l1.clone();
                    items.push(it(se, true));
                    items.extend(l2.iter().cloned());
                    items.push(it(se, false));
                    (items, Explicit::Seam { kind: "B", se, pole: None, low_n: l1.len(), up_n: l2.len() })
                } else if kind == "A-" {
                    let o = spec.o.unwrap_or([0.0; 3]);
                    let ap = w.add_vert(o);
                    let se = w.seam_edge(&s, ap, low_v)?;
                    let de = w.degen_edge(ap);
                    let mut items = l1.clone();
                    items.extend([it(se, false), it(de, true), it(se, true)]);
                    (items, Explicit::Seam { kind: "A-", se, pole: Some(ap), low_n: l1.len(), up_n: 0 })
                } else {
                    let pv = w.add_vert(add(s.o, mul(s.z, s.r)));
                    let se = w.seam_edge(&s, low_v, pv)?;
                    let de = w.degen_edge(pv);
                    let mut items = l1.clone();
                    items.extend([it(se, true), it(de, false), it(se, false)]);
                    (items, Explicit::Seam { kind: "A+", se, pole: Some(pv), low_n: l1.len(), up_n: 0 })
                };
                w.counts.seams += 1.0;
                wires.push(Wire { items, explicit: Some(explicit) });
                for (i, l) in cl.iter().enumerate() {
                    if Some(i) != ia && Some(i) != ib {
                        wires.push(wire_of(l));
                    }
                }
            }
        }
        if let Some(f) = w.faces.get_mut(fi) {
            f.wires = wires;
        }
    }

    // ---- pcurves along every wire
    for fi in 0..w.faces.len() {
        let s = match w.faces[fi].surf.clone() {
            Some(s) => s,
            None => return fail("edge_kind", "a face without its surface"),
        };
        surfaces.push(s.clone());
        w.faces[fi].surf_idx = surfaces.len();
        let nw = w.faces[fi].wires.len();
        for wi in 0..nw {
            if w.faces[fi].wires[wi].explicit.is_some() {
                w.explicit_pcurves(&s, fi, wi)?;
                continue;
            }
            let mut cur: Option<V2> = None;
            let n_items = w.faces[fi].wires[wi].items.len();
            for ii in 0..n_items {
                let (e, f) = {
                    let it = &w.faces[fi].wires[wi].items[ii];
                    (it.e, it.fwd)
                };
                let pc = w.pcurve_for(&s, e, f, cur)?;
                cur = Some(if f { pc.uv_b } else { pc.uv_a });
                w.faces[fi].wires[wi].items[ii].pc = Some(pc);
            }
            if s.periodic && w.faces[fi].wires[0].explicit.is_some() && s.ty != "torus" {
                // a hole in a face that has a seam sits inside the strip [0, 2 pi]
                let items = &w.faces[fi].wires[wi].items;
                let sum: f64 = items.iter().map(|it| it.pc.as_ref().map(|p| (p.uv_a[0] + p.uv_b[0]) / 2.0).unwrap_or(f64::NAN)).sum();
                let mean = sum / items.len() as f64;
                let k = -(mean / TAU).floor() * TAU;
                if nonzero(k) {
                    for it in w.faces[fi].wires[wi].items.iter_mut() {
                        if let Some(p) = it.pc.as_mut() {
                            shift_pc(&mut p.rec, k, 0.0);
                            p.uv_a = [p.uv_a[0] + k, p.uv_a[1]];
                            p.uv_b = [p.uv_b[0] + k, p.uv_b[1]];
                        }
                    }
                }
            }
        }
    }

    // ---- the records
    let mut curves3: Vec<String> = Vec::new();
    let mut curve_of: HashMap<usize, usize> = HashMap::new();
    let mut shapes: Vec<Shape> = Vec::new();
    let mut vref: HashMap<usize, usize> = HashMap::new();
    let mut eref: HashMap<usize, usize> = HashMap::new();
    // the uses of each edge by faces
    let mut uses: HashMap<usize, Vec<(usize, usize, usize)>> = HashMap::new();
    for (fi, f) in w.faces.iter().enumerate() {
        for (wi, wr) in f.wires.iter().enumerate() {
            for (ii, it) in wr.items.iter().enumerate() {
                uses.entry(it.e).or_default().push((fi, wi, ii));
            }
        }
    }
    fn vertex_rec(w: &mut W, shapes: &mut Vec<Shape>, vref: &mut HashMap<usize, usize>, i: usize) -> R<usize> {
        if let Some(r) = vref.get(&i) {
            return Ok(*r);
        }
        let p = w.vert(i)?;
        shapes.push(Shape::Ve { p });
        let r = shapes.len();
        vref.insert(i, r);
        w.counts.vertices += 1.0;
        Ok(r)
    }
    #[allow(clippy::too_many_arguments)]
    fn edge_rec(
        w: &mut W,
        shapes: &mut Vec<Shape>,
        vref: &mut HashMap<usize, usize>,
        eref: &mut HashMap<usize, usize>,
        curves3: &mut Vec<String>,
        curve_of: &mut HashMap<usize, usize>,
        uses: &HashMap<usize, Vec<(usize, usize, usize)>>,
        ei: usize,
    ) -> R<usize> {
        if let Some(r) = eref.get(&ei) {
            return Ok(*r);
        }
        let e = w.edge(ei)?.clone();
        let mut reps: Vec<String> = Vec::new();
        if e.kind != EKind::Degenerate {
            let gi = match e.geom {
                Some(g) => g,
                None => return fail("edge_kind", "an edge without a curve"),
            };
            let idx = if let Some(i) = curve_of.get(&gi) {
                *i
            } else {
                let s = match w.geoms.get(gi) {
                    Some(Geom::Line { p, d }) => format!("1 {}", rs(&[p[0], p[1], p[2], d[0], d[1], d[2]])?),
                    Some(Geom::Circle { c, x, y, a }) => {
                        let cr = cross(*x, *y);
                        format!("2 {}", rs(&[c[0], c[1], c[2], cr[0], cr[1], cr[2], x[0], x[1], x[2], y[0], y[1], y[2], *a])?)
                    }
                    Some(Geom::Ellipse { c, x, y, a, b }) => {
                        let cr = cross(*x, *y);
                        format!("3 {}", rs(&[c[0], c[1], c[2], cr[0], cr[1], cr[2], x[0], x[1], x[2], y[0], y[1], y[2], *a, *b])?)
                    }
                    Some(Geom::Spline(c)) => spline_text(c.deg, &c.cvs.iter().map(|p| p.to_vec()).collect::<Vec<_>>(), &c.w, &c.knots)?,
                    None => return fail("edge_kind", "an edge without a curve"),
                };
                curves3.push(s);
                curve_of.insert(gi, curves3.len());
                curves3.len()
            };
            reps.push(format!("1 {} 0 {} {}", idx, real(e.t0)?, real(e.t1)?));
        }
        let mut by_face: Vec<(usize, Vec<(usize, usize, usize)>)> = Vec::new();
        for u in uses.get(&ei).map(Vec::as_slice).unwrap_or(&[]) {
            if let Some(g) = by_face.iter_mut().find(|g| g.0 == u.0) {
                g.1.push(*u);
            } else {
                by_face.push((u.0, vec![*u]));
            }
        }
        let tol = js::max(1e-7, e.dev * 1.5);
        for (fi, us) in &by_face {
            let item =
                |u: &(usize, usize, usize)| w.faces.get(u.0).and_then(|f| f.wires.get(u.1)).and_then(|wr| wr.items.get(u.2)).cloned();
            let fwd_use = us.iter().find(|u| item(u).is_some_and(|it| it.fwd));
            let rev_use = us.iter().find(|u| item(u).is_some_and(|it| !it.fwd));
            let surf_idx = w.faces.get(*fi).map(|f| f.surf_idx).unwrap_or(0);
            let pc_of = |u: &(usize, usize, usize)| -> R<String> {
                match item(u).and_then(|it| it.pc) {
                    Some(p) => pc2_string(&p.rec),
                    None => fail("edge_kind", "an edge use without its pcurve"),
                }
            };
            if us.len() >= 2
                && let (Some(fu), Some(ru)) = (fwd_use, rev_use)
            {
                let s1 = pc_of(fu)?;
                w.pcs.push(s1);
                let i1 = w.pcs.len();
                let s2 = pc_of(ru)?;
                w.pcs.push(s2);
                let i2 = w.pcs.len();
                reps.push(format!("3 {} {}CN {} 0 {} {}", i1, i2, surf_idx, real(e.t0)?, real(e.t1)?));
            } else if let Some(u) = us.first() {
                let s1 = pc_of(u)?;
                w.pcs.push(s1);
                let i1 = w.pcs.len();
                reps.push(format!("2 {} {} 0 {} {}", i1, surf_idx, real(e.t0)?, real(e.t1)?));
            }
        }
        let ve = vertex_rec(w, shapes, vref, e.v0)?;
        let vf = vertex_rec(w, shapes, vref, e.v1)?;
        shapes.push(Shape::Ed { tol, degen: e.kind == EKind::Degenerate, reps, kids: [('+', ve), ('-', vf)] });
        let r = shapes.len();
        eref.insert(ei, r);
        w.counts.edges += 1.0;
        Ok(r)
    }
    // surfaces are numbered in the order faces were planned; their records are written below
    for fi in 0..w.faces.len() {
        let mut wire_refs: Vec<(char, usize)> = Vec::new();
        let n_wires = w.faces[fi].wires.len();
        for wi in 0..n_wires {
            let items: Vec<Item> = w.faces[fi].wires[wi].items.clone();
            let mut kids: Vec<(char, usize)> = Vec::new();
            for it in &items {
                let r = edge_rec(&mut w, &mut shapes, &mut vref, &mut eref, &mut curves3, &mut curve_of, &uses, it.e)?;
                kids.push((if it.fwd { '+' } else { '-' }, r));
            }
            shapes.push(Shape::Wi { kids });
            wire_refs.push(('+', shapes.len()));
        }
        let surf = w.faces[fi].surf_idx;
        shapes.push(Shape::Fa { surf, kids: wire_refs });
        w.faces[fi].fref = shapes.len();
        w.counts.faces += 1.0;
    }
    let mut solid_refs: Vec<usize> = Vec::new();
    for so in &model.solids {
        let shell_of = |list: &[usize], faces: &[MFace]| -> R<Shape> {
            let mut kids = Vec::new();
            for fi in list {
                let Some(f) = faces.get(*fi) else { return fail("edge_kind", "a solid names a face that is not there") };
                for g in std::iter::once(f).chain(f.extra.iter().filter_map(|x| faces.get(*x))) {
                    kids.push((if g.same { '+' } else { '-' }, g.fref));
                }
            }
            Ok(Shape::Sh { kids })
        };
        let outer = shell_of(&so.faces, &w.faces)?;
        shapes.push(outer);
        let outer_ref = shapes.len();
        let mut kids = vec![('+', outer_ref)];
        for v in &so.voids {
            let inner = shell_of(v, &w.faces)?;
            shapes.push(inner);
            kids.push(('+', shapes.len()));
        }
        shapes.push(Shape::So { kids });
        solid_refs.push(shapes.len());
        w.counts.solids += 1.0;
    }
    let top = if solid_refs.len() == 1 {
        solid_refs[0]
    } else {
        shapes.push(Shape::Co { kids: solid_refs.iter().map(|r| ('+', *r)).collect() });
        shapes.len()
    };

    // ---- text
    let n = shapes.len();
    let num = |r: usize| n - r + 1;
    let kid_text =
        |kids: &[(char, usize)]| format!("{} *", kids.iter().map(|(o, r)| format!("{}{} 0", o, num(*r))).collect::<Vec<_>>().join(" "));
    let mut out: Vec<String> =
        vec!["DBRep_DrawableShape\n".to_string(), "CASCADE Topology V3, (c) Open Cascade".to_string(), "Locations 0".to_string()];
    out.push(format!("Curve2ds {}", w.pcs.len()));
    out.extend(w.pcs.iter().cloned());
    out.push(format!("Curves {}", curves3.len()));
    out.extend(curves3.iter().cloned());
    out.push("Polygon3D 0".to_string());
    out.push("PolygonOnTriangulations 0".to_string());
    out.push(format!("Surfaces {}", surfaces.len()));
    for s in &surfaces {
        out.push(s.record()?);
    }
    out.push("Triangulations 0".to_string());
    out.push(String::new());
    out.push(format!("TShapes {n}"));
    for s in &shapes {
        match s {
            Shape::Ve { p } => out.extend([
                "Ve".to_string(),
                real(1e-7)?,
                rs(p)?,
                "0 0".to_string(),
                String::new(),
                "0101101".to_string(),
                "*".to_string(),
            ]),
            Shape::Ed { tol, degen, reps, kids } => {
                out.push("Ed".to_string());
                out.push(format!(" {} 1 1 {}", real(*tol)?, if *degen { 1 } else { 0 }));
                out.extend(reps.iter().cloned());
                out.extend(["0".to_string(), String::new(), "0101000".to_string(), kid_text(kids)]);
            }
            Shape::Wi { kids } => out.extend(["Wi".to_string(), String::new(), "0101100".to_string(), kid_text(kids)]),
            Shape::Fa { surf, kids } => out.extend([
                "Fa".to_string(),
                format!("0  {} {} 0", real(1e-7)?, surf),
                String::new(),
                "0111000".to_string(),
                kid_text(kids),
            ]),
            Shape::Sh { kids } => out.extend(["Sh".to_string(), String::new(), "0101100".to_string(), kid_text(kids)]),
            Shape::So { kids } => out.extend(["So".to_string(), String::new(), "0100000".to_string(), kid_text(kids)]),
            Shape::Co { kids } => out.extend(["Co".to_string(), String::new(), "1100000".to_string(), kid_text(kids)]),
        }
    }
    out.push(String::new());
    out.push(format!("+{} 0 ", num(top)));
    out.push(String::new());
    Ok(Written { text: out.join("\n"), counts: w.counts, notes: w.notes })
}

// ---------------------------------------------------------------------------------------------- from-topo

fn v3_of(v: &Value) -> Option<V3> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}

/// `modelFromTopo(topo)`: the Exact Solids kernel's plain topology (`krn.topo`) as the model `write_brep` writes. `topo` is
/// the JSON of `{ vertices, edges: [{ v, t, c }], faces: [{ s, loops, out }] }`.
pub fn model_from_topo(topo: &Value) -> R<Model> {
    let (Some(faces_in), Some(edges_in), Some(verts_in)) = (
        topo.get("faces").and_then(Value::as_array),
        topo.get("edges").and_then(Value::as_array),
        topo.get("vertices").and_then(Value::as_array),
    ) else {
        return fail("no_solid", "");
    };
    let bad = || -> BrepWriteError { BrepWriteError { code: "edge_kind".into(), detail: "a malformed topology".into() } };
    let mut edges: Vec<(i64, Option<EdgeIn>)> = Vec::new();
    for (i, e) in edges_in.iter().enumerate() {
        let c = e.get("c").ok_or_else(bad)?;
        let t0 = e.get("t").and_then(|t| t.get(0)).and_then(Value::as_f64).ok_or_else(bad)?;
        let mut t1 = e.get("t").and_then(|t| t.get(1)).and_then(Value::as_f64).ok_or_else(bad)?;
        let vs = e.get("v").and_then(Value::as_array).ok_or_else(bad)?;
        let v0 = vs.first().and_then(Value::as_u64).ok_or_else(bad)? as usize;
        let v1 = vs.get(1).and_then(Value::as_u64).ok_or_else(bad)? as usize;
        let kind = c.get("kind").and_then(Value::as_str).unwrap_or("");
        let mut m = EdgeIn { v0, v1, ..Default::default() };
        if kind == "line" {
            let d = norm(v3_of(c.get("d").unwrap_or(&Value::Null)).ok_or_else(bad)?);
            let p = v3_of(c.get("p").unwrap_or(&Value::Null)).ok_or_else(bad)?;
            m.kind = "line".into();
            m.p = add(p, mul(d, t0));
            m.d = d;
            m.len = Some(t1 - t0);
        } else if kind == "circle" || kind == "ellipse" {
            if !(t1 > t0) {
                t1 += TAU;
            }
            m.kind = kind.to_string();
            m.c = v3_of(c.get("c").unwrap_or(&Value::Null)).ok_or_else(bad)?;
            m.x = norm(v3_of(c.get("x").unwrap_or(&Value::Null)).ok_or_else(bad)?);
            m.y = norm(v3_of(c.get("y").unwrap_or(&Value::Null)).ok_or_else(bad)?);
            m.a = c.get("a").and_then(Value::as_f64).ok_or_else(bad)?;
            m.b = c.get("b").and_then(Value::as_f64).unwrap_or(m.a);
            m.t0 = Some(t0);
            m.t1 = Some(t1);
        } else {
            return fail("edge_kind", kind);
        }
        edges.push((i as i64, Some(m)));
    }
    let mut faces: Vec<FaceIn> = Vec::new();
    for f in faces_in {
        let s = f.get("s").ok_or_else(bad)?;
        let loops_raw = f.get("loops").and_then(Value::as_array).ok_or_else(bad)?;
        let mut loops: Vec<Vec<(i64, bool)>> = Vec::new();
        for l in loops_raw {
            let mut one = Vec::new();
            for code in l.as_array().ok_or_else(bad)? {
                let code = code.as_f64().ok_or_else(bad)?;
                one.push((code.abs() as i64 - 1, code > 0.0));
            }
            loops.push(one);
        }
        let kind = s.get("kind").and_then(Value::as_str).unwrap_or("");
        let get3 = |k: &str| s.get(k).and_then(v3_of);
        let getf = |k: &str| s.get(k).and_then(Value::as_f64).unwrap_or(f64::NAN);
        let mut surf = SurfIn { ty: kind.to_string(), o: get3("o"), ..Default::default() };
        match kind {
            "plane" => {
                surf.n = Some(norm(get3("n").ok_or_else(bad)?));
            }
            "cylinder" => {
                surf.d = Some(norm(get3("z").ok_or_else(bad)?));
                surf.r = getf("r");
            }
            "sphere" => surf.r = getf("r"),
            "torus" => {
                surf.d = Some(norm(get3("z").ok_or_else(bad)?));
                surf.big_r = getf("R");
                surf.r = getf("r");
            }
            "cone" => {
                // the apex is `o`; the axis points into the cone (towards the wide end); h0 = the mean height of the face's corners
                let mut z = norm(get3("z").ok_or_else(bad)?);
                let o = surf.o.ok_or_else(bad)?;
                let (mut sum, mut n) = (0.0, 0usize);
                for l in &loops {
                    for (ei, fwd) in l {
                        let e = edges_in.get(*ei as usize).ok_or_else(bad)?;
                        let vi = e.get("v").and_then(|v| v.get(if *fwd { 0 } else { 1 })).and_then(Value::as_u64).ok_or_else(bad)? as usize;
                        let p = verts_in.get(vi).and_then(v3_of).ok_or_else(bad)?;
                        sum += dot(sub(p, o), z);
                        n += 1;
                    }
                }
                if n > 0 && sum < 0.0 {
                    z = mul(z, -1.0);
                    sum = -sum;
                }
                surf.d = Some(z);
                surf.k = js::tan(getf("a").abs());
                surf.h0 = if n > 0 && sum > 0.0 { sum / n as f64 } else { 1.0 };
            }
            _ => return fail("edge_kind", &format!("surface {kind}")),
        }
        faces.push(FaceIn { surf, same: f.get("out").and_then(Value::as_f64) == Some(1.0), loops });
    }
    // the solids: faces joined through their edges
    let mut up: Vec<usize> = (0..faces.len()).collect();
    fn find(up: &mut [usize], mut x: usize) -> usize {
        while up.get(x).copied() != Some(x) {
            let px = up.get(x).copied().unwrap_or(x);
            let ppx = up.get(px).copied().unwrap_or(px);
            if let Some(s) = up.get_mut(x) {
                *s = ppx;
            }
            x = ppx;
        }
        x
    }
    let mut owner: HashMap<i64, usize> = HashMap::new();
    for (i, f) in faces.iter().enumerate() {
        for l in &f.loops {
            for (ei, _) in l {
                match owner.get(ei).copied() {
                    None => {
                        owner.insert(*ei, i);
                    }
                    Some(o) => {
                        let (a, b) = (find(&mut up, o), find(&mut up, i));
                        if a != b
                            && let Some(s) = up.get_mut(b)
                        {
                            *s = a;
                        }
                    }
                }
            }
        }
    }
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    for i in 0..faces.len() {
        let r = find(&mut up, i);
        if let Some(g) = groups.iter_mut().find(|g| g.0 == r) {
            g.1.push(i);
        } else {
            groups.push((r, vec![i]));
        }
    }
    let vertices: Vec<V3> = verts_in.iter().filter_map(v3_of).collect();
    Ok(Model { vertices, edges, faces, solids: groups.into_iter().map(|g| SolidIn { faces: g.1, voids: Vec::new() }).collect() })
}
