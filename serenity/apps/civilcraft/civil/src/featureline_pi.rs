//! featureline-pi.js (0.17.0): tangent curves in feature lines, placed and edited by their PI (0.12 SU.2168). A feature line keeps
//! its arcs as `featureline.rs` does (the vertex where an arc starts carries the bulge `b`); this module works on the same line
//! seen as its control polygon of nodes (plain vertices and PIs). A line is a feature `{ pts: [{x, y, z, b?, ...}], closed?, ... }`
//! as JSON, so what the page keeps on a vertex or on the line itself goes through untouched. An elevation that is missing on a
//! vertex is not supported (the JS works it out as NaN): feature lines always have one. A problem comes back as its key:
//! `overlap`, `reverse`, `compound`, `end` or `radius`.

use crate::featureline::{Arc, arc_of, ok_bulge, point_on_seg};
use crate::geo::P3;
use crate::js::{self, JsMath};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::f64::consts::PI;

/// radians (about 2 seconds of arc): closer than this is tangent
pub const TAN_TOL: f64 = 1e-5;
const EPS: f64 = 1e-6;
const TAU: f64 = PI * 2.0;

fn fin(v: f64) -> bool {
    v.is_finite()
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pt2 {
    pub x: f64,
    pub y: f64,
}
fn dist(a: Pt2, b: Pt2) -> f64 {
    js::hypot(b.x - a.x, b.y - a.y)
}
fn norm(a: f64) -> f64 {
    let mut a = a % TAU;
    if a <= -PI {
        a += TAU;
    }
    if a > PI {
        a -= TAU;
    }
    a
}

/// A vertex as the JS reads it.
#[derive(Clone, Debug)]
struct Vx {
    x: f64,
    y: f64,
    z: f64,
    b: Option<f64>,
    orig: Value,
}
fn nv(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(f64::NAN)
}
fn read_vx(v: &Value) -> Vx {
    Vx { x: nv(v.get("x")), y: nv(v.get("y")), z: nv(v.get("z")), b: v.get("b").and_then(Value::as_f64), orig: v.clone() }
}
struct Line {
    pts: Vec<Vx>,
    closed: bool,
}
fn read_line(f: &Value) -> Line {
    Line { pts: js::arr(f.get("pts")).iter().map(read_vx).collect(), closed: f.get("closed").is_some_and(|c| js::truthy(Some(c))) }
}
fn p3(v: &Vx) -> P3 {
    P3 { x: v.x, y: v.y, z: 0.0 }
}
/// `pointOnSeg(P[i], P[j], P[i].b, u).dir`.
fn dir_on(pts: &[Vx], i: usize, j: usize, u: f64) -> f64 {
    point_on_seg(p3(&pts[i]), p3(&pts[j]), pts[i].b.unwrap_or(0.0), u).dir
}
struct Sg {
    i: usize,
    j: usize,
    len: f64,
    arc: Option<Arc>,
}
/// `segments(f)` as this module uses it: the plan length (along the arc) and the arc.
fn segs_of(l: &Line) -> Vec<Sg> {
    let n = l.pts.len();
    let m = if l.closed { n } else { n.saturating_sub(1) };
    (0..m)
        .map(|i| {
            let j = (i + 1) % n;
            let (a, b) = (&l.pts[i], &l.pts[j]);
            let chord = js::hypot(b.x - a.x, b.y - a.y);
            let arc = arc_of(p3(a), p3(b), a.b.unwrap_or(0.0));
            Sg { i, j, len: arc.map_or(chord, |ar| ar.l), arc }
        })
        .collect()
}

/// The curve of radius r at PI P, coming from A and going on to B.
enum Solved {
    Straight,
    Curve { delta: f64, t: f64, left: bool, lin: f64, lout: f64, b: f64, pc: Pt2, pt: Pt2 },
}
fn solve(a: Pt2, p: Pt2, b: Pt2, r: f64) -> Option<Solved> {
    let (lin, lout) = (dist(a, p), dist(p, b));
    if !(lin > EPS) || !(lout > EPS) {
        return None;
    }
    let (ux, uy) = ((p.x - a.x) / lin, (p.y - a.y) / lin);
    let (vx, vy) = ((b.x - p.x) / lout, (b.y - p.y) / lout);
    let cr = ux * vy - uy * vx;
    let dt = ux * vx + uy * vy;
    let s = cr.abs();
    if s < 1e-12 && dt > 0.0 {
        return Some(Solved::Straight);
    }
    if 1.0 + dt < 1e-9 {
        return None;
    }
    let h = s / (1.0 + dt);
    let t = r * h;
    let q = h / (1.0 + (1.0 + h * h).sqrt());
    Some(Solved::Curve {
        delta: s.jatan2(dt),
        t,
        left: cr > 0.0,
        lin,
        lout,
        b: if cr > 0.0 { q } else { -q },
        pc: Pt2 { x: p.x - t * ux, y: p.y - t * uy },
        pt: Pt2 { x: p.x + t * vx, y: p.y + t * vy },
    })
}

/// A node of the control polygon: a plain vertex or a PI curve.
#[derive(Clone, Debug)]
struct Node {
    c: bool,
    // plain
    v: usize,
    stub: bool,
    z: f64,
    b: f64,
    orig: Option<Value>,
    // curve
    pc: usize,
    pt: usize,
    r: f64,
    left: bool,
    delta: f64,
    t: f64,
    zpc: f64,
    zpt: f64,
    raw_in: bool,
    raw_out: bool,
    o0: Option<Value>,
    o1: Option<Value>,
    // both
    x: f64,
    y: f64,
    zin: f64,
    zout: f64,
}
impl Node {
    fn blank() -> Node {
        Node {
            c: false,
            v: usize::MAX,
            stub: false,
            z: f64::NAN,
            b: 0.0,
            orig: None,
            pc: 0,
            pt: 0,
            r: f64::NAN,
            left: false,
            delta: f64::NAN,
            t: f64::NAN,
            zpc: f64::NAN,
            zpt: f64::NAN,
            raw_in: false,
            raw_out: false,
            o0: None,
            o1: None,
            x: f64::NAN,
            y: f64::NAN,
            zin: f64::NAN,
            zout: f64::NAN,
        }
    }
    fn at(&self) -> Pt2 {
        Pt2 { x: self.x, y: self.y }
    }
}
struct Cur {
    r: f64,
    left: bool,
    delta: f64,
    t: f64,
    x: f64,
    y: f64,
}

fn to_nodes(l: &Line) -> Vec<Node> {
    let pts = &l.pts;
    let n = pts.len();
    let closed = l.closed;
    let m: i64 = if closed { n as i64 } else { n as i64 - 1 };
    let segs = segs_of(l);
    let mu = m.max(0) as usize;
    let mut cur: Vec<Option<Cur>> = (0..mu).map(|_| None).collect();
    for i in 0..mu {
        let s = &segs[i];
        let Some(arc) = s.arc else { continue };
        if !(arc.sweep.abs() < PI - 1e-6) {
            continue;
        }
        let pi: i64 = if closed { (i as i64 - 1 + m) % m } else { i as i64 - 1 };
        let ni: i64 = if closed { (i as i64 + 1) % m } else { i as i64 + 1 };
        let (d0, d1) = (dir_on(pts, s.i, s.j, 0.0), dir_on(pts, s.i, s.j, 1.0));
        if pi >= 0 && pi != i as i64 {
            let ps = &segs[pi as usize];
            if ps.len > EPS && norm(d0 - dir_on(pts, ps.i, ps.j, 1.0)).abs() > TAN_TOL {
                continue;
            }
        }
        if ni < m && ni != i as i64 {
            let ns = &segs[ni as usize];
            if ns.len > EPS && norm(dir_on(pts, ns.i, ns.j, 0.0) - d1).abs() > TAN_TOL {
                continue;
            }
        }
        let delta = arc.sweep.abs();
        let t = arc.r * (delta / 2.0).jtan();
        let a = &pts[s.i];
        cur[i] = Some(Cur { r: arc.r, left: arc.sweep > 0.0, delta, t, x: a.x + t * d0.jcos(), y: a.y + t * d0.jsin() });
    }
    let is_pc = |k: usize| k < mu && cur[k].is_some();
    let prev_seg = |k: usize| -> i64 { if closed { (k as i64 - 1 + m) % m } else { k as i64 - 1 } };
    let is_pt = |k: usize| {
        let q = prev_seg(k);
        q >= 0 && q < m && cur[q as usize].is_some() && (m > 1 || !closed)
    };
    let raw = |i: i64| i >= 0 && i < m && segs[i as usize].arc.is_some() && cur[i as usize].is_none();
    let mut nodes: Vec<Node> = Vec::new();
    let plain = |k: usize, stub: bool| {
        let mut d = Node::blank();
        d.v = k;
        d.stub = stub;
        d.x = pts[k].x;
        d.y = pts[k].y;
        d.z = pts[k].z;
        d.b = if stub {
            0.0
        } else if raw(k as i64) {
            ok_bulge(pts[k].b)
        } else {
            0.0
        };
        d.orig = Some(pts[k].orig.clone());
        d
    };
    for k in 0..n {
        let (pc, pt) = (is_pc(k), is_pt(k));
        if !pc && !pt {
            nodes.push(plain(k, false));
            continue;
        }
        if pc && !pt && !closed && k == 0 {
            nodes.push(plain(k, true));
        }
        if pc {
            if let Some(c) = &cur[k] {
                let j = (k + 1) % n;
                let mut d = Node::blank();
                d.c = true;
                d.pc = k;
                d.pt = j;
                d.x = c.x;
                d.y = c.y;
                d.r = c.r;
                d.left = c.left;
                d.delta = c.delta;
                d.t = c.t;
                d.zpc = pts[k].z;
                d.zpt = pts[j].z;
                d.raw_in = raw(prev_seg(k));
                d.raw_out = raw(if closed { (k as i64 + 1) % m } else { k as i64 + 1 });
                d.o0 = Some(pts[k].orig.clone());
                d.o1 = Some(pts[j].orig.clone());
                nodes.push(d);
            }
        }
        if pt && !pc && !closed && k == n - 1 {
            nodes.push(plain(k, true));
        }
    }
    // the control elevations: each tangent's own 3D line carried to the nodes at its ends
    let nn = nodes.len();
    let legs = if closed { nn as i64 } else { nn as i64 - 1 };
    for d in nodes.iter_mut().filter(|d| !d.c) {
        d.zin = d.z;
        d.zout = d.z;
    }
    for a in 0..legs.max(0) as usize {
        let b = (a + 1) % nn;
        let (na, nb) = (nodes[a].clone(), nodes[b].clone());
        if !na.c && na.b != 0.0 {
            if nb.c {
                nodes[b].zin = nb.zpc;
            }
            continue;
        }
        let len = dist(na.at(), nb.at());
        let ta = if na.c { na.t } else { 0.0 };
        let tb = if nb.c { nb.t } else { 0.0 };
        let zd = if na.c { na.zpt } else { na.z };
        let ze = if nb.c { nb.zpc } else { nb.z };
        let mid = len - ta - tb;
        let g = if mid > EPS { (ze - zd) / mid } else { 0.0 };
        if na.c {
            nodes[a].zout = zd - g * ta;
        }
        if nb.c {
            nodes[b].zin = ze + g * tb;
        }
    }
    for d in nodes.iter_mut().filter(|d| d.c) {
        if !fin(d.zin) {
            d.zin = d.zpc;
        }
        if !fin(d.zout) {
            d.zout = d.zpt;
        }
    }
    nodes
}

struct Built {
    pts: Option<Vec<Value>>,
    problem: Option<&'static str>,
    at: i64,
}
fn fail(problem: &'static str, at: i64) -> Built {
    Built { pts: None, problem: Some(problem), at }
}
enum G {
    Clean { t: f64 },
    Straight,
    Curve { t: f64, lin: f64, lout: f64, b: f64, pc: Pt2, pt: Pt2 },
}
impl G {
    fn t(&self) -> f64 {
        match self {
            G::Clean { t } | G::Curve { t, .. } => *t,
            G::Straight => 0.0,
        }
    }
}
fn vtx(x: f64, y: f64, z: f64, b: Option<f64>) -> Value {
    let mut m = Map::new();
    m.insert("x".into(), json!(x));
    m.insert("y".into(), json!(y));
    m.insert("z".into(), json!(z));
    if let Some(b) = b.filter(|b| *b != 0.0) {
        m.insert("b".into(), json!(b));
    }
    Value::Object(m)
}
fn vxy(v: &Value) -> Pt2 {
    Pt2 { x: nv(v.get("x")), y: nv(v.get("y")) }
}
fn truthy_b(b: f64) -> bool {
    b != 0.0 && !b.is_nan()
}

/// Nodes → the line's vertices. `dirty` = the node indexes to work out again; the rest keep the vertices they had.
fn from_nodes(nodes: &[Node], closed: bool, dirty: &HashSet<usize>) -> Built {
    let nn = nodes.len();
    let at = |k: i64| -> Option<&Node> {
        if closed {
            nodes.get(((k + nn as i64).rem_euclid(nn.max(1) as i64)) as usize)
        } else if k >= 0 {
            nodes.get(k as usize)
        } else {
            None
        }
    };
    let mut gs: Vec<Option<G>> = (0..nn).map(|_| None).collect();
    for k in 0..nn {
        let d = &nodes[k];
        if !d.c {
            continue;
        }
        if !dirty.contains(&k) {
            gs[k] = Some(G::Clean { t: d.t });
            continue;
        }
        let (a, b) = (at(k as i64 - 1), at(k as i64 + 1));
        let (Some(a), Some(b)) = (a, b) else { return fail("end", k as i64) };
        if d.raw_in || d.raw_out || (!a.c && truthy_b(a.b)) || (a.c && a.raw_out) {
            return fail("compound", k as i64);
        }
        if !(d.r > 0.0) || !fin(d.r) {
            return fail("radius", k as i64);
        }
        match solve(a.at(), d.at(), b.at(), d.r) {
            None => return fail("reverse", k as i64),
            Some(Solved::Straight) => gs[k] = Some(G::Straight),
            Some(Solved::Curve { t, lin, lout, b, pc, pt, .. }) => gs[k] = Some(G::Curve { t, lin, lout, b, pc, pt }),
        }
    }
    // the curves at the two ends of a tangent must fit on it
    let legs = if closed { nn as i64 } else { nn as i64 - 1 };
    for a in 0..legs.max(0) as usize {
        let b = (a + 1) % nn;
        let (na, nb) = (&nodes[a], &nodes[b]);
        if !dirty.contains(&a) && !dirty.contains(&b) {
            continue;
        }
        if !na.c && truthy_b(na.b) {
            continue;
        }
        let len = dist(na.at(), nb.at());
        let ta = gs[a].as_ref().map_or(0.0, G::t);
        let tb = gs[b].as_ref().map_or(0.0, G::t);
        if ta + tb > len + EPS {
            let at_b = dirty.contains(&b) && gs[b].as_ref().is_some_and(|g| !matches!(g, G::Clean { .. }));
            return fail("overlap", if at_b { b as i64 } else { a as i64 });
        }
    }
    let mut out: Vec<Value> = Vec::new();
    let push = |out: &mut Vec<Value>, v: Value| {
        if let Some(last) = out.last_mut() {
            if dist(vxy(last), vxy(&v)) <= EPS {
                if let Some(m) = last.as_object_mut() {
                    match v.get("b").filter(|b| !b.is_null()).filter(|b| b.as_f64().is_some_and(truthy_b)) {
                        Some(b) => m.insert("b".into(), b.clone()),
                        None => m.remove("b"),
                    };
                }
                return;
            }
        }
        out.push(v);
    };
    for k in 0..nn {
        let d = &nodes[k];
        let Some(g) = gs[k].as_ref().filter(|_| d.c).or(None) else {
            // a plain node (no G)
            if d.c {
                continue;
            }
            let z = d.z;
            if !dirty.contains(&k) && !d.stub {
                push(&mut out, d.orig.clone().unwrap_or_else(|| json!({})));
            } else {
                push(&mut out, vtx(d.x, d.y, z, if truthy_b(d.b) { Some(d.b) } else { None }));
            }
            continue;
        };
        match g {
            G::Straight => {
                let z = (d.zin + d.zout) / 2.0;
                push(&mut out, vtx(d.x, d.y, z, None));
            }
            G::Clean { .. } => {
                push(&mut out, d.o0.clone().unwrap_or_else(|| json!({})));
                push(&mut out, d.o1.clone().unwrap_or_else(|| json!({})));
            }
            G::Curve { t, lin, lout, b, pc, pt } => {
                let (Some(a), Some(nb)) = (at(k as i64 - 1), at(k as i64 + 1)) else { return fail("end", k as i64) };
                let zi = a.zout + ((d.zin - a.zout) * (lin - t)) / lin;
                let zo = d.zout + ((nb.zin - d.zout) * t) / lout;
                push(&mut out, vtx(pc.x, pc.y, zi, Some(*b)));
                push(&mut out, vtx(pt.x, pt.y, zo, None));
            }
        }
    }
    if closed && out.len() > 1 && dist(vxy(&out[out.len() - 1]), vxy(&out[0])) <= EPS {
        out.pop();
    }
    if !closed {
        if let Some(Value::Object(m)) = out.last_mut() {
            m.remove("b");
        }
    }
    if out.len() < 2 {
        return fail("overlap", 0);
    }
    Built { pts: Some(out), problem: None, at: -1 }
}

/// One PI of `filletPis`: `r` > 0 = a tangent curve of that radius there.
#[derive(Clone, Copy, Debug)]
pub struct PiIn {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub r: Option<f64>,
}
/// What `filletPis` / the line editors make: the vertices, or the problem and the node it is at.
#[derive(Clone, Debug, PartialEq)]
pub struct Fillet {
    pub pts: Option<Vec<Value>>,
    pub problem: Option<&'static str>,
    pub at: i64,
}
impl From<Built> for Fillet {
    fn from(b: Built) -> Fillet {
        Fillet { pts: b.pts, problem: b.problem, at: b.at }
    }
}
/// `filletPis(pis, closed)`: a line from its PIs.
pub fn fillet_pis(pis: &[PiIn], closed: bool) -> Fillet {
    let list: Vec<&PiIn> = pis.iter().filter(|p| fin(p.x) && fin(p.y)).collect();
    let n = list.len();
    let nodes: Vec<Node> = list
        .iter()
        .enumerate()
        .map(|(k, p)| {
            let z = if fin(p.z) { p.z } else { 0.0 };
            let inner = if closed { n >= 3 } else { k > 0 && k + 1 < n };
            let c = inner && p.r.is_some_and(|r| fin(r) && r > 0.0);
            let mut d = Node::blank();
            d.x = p.x;
            d.y = p.y;
            d.zin = z;
            d.zout = z;
            if c {
                d.c = true;
                d.r = p.r.unwrap_or(f64::NAN);
                d.zpc = z;
                d.zpt = z;
            } else {
                d.z = z;
                d.b = 0.0;
            }
            d
        })
        .collect();
    let dirty: HashSet<usize> = (0..nodes.len()).collect();
    from_nodes(&nodes, closed, &dirty).into()
}

/// A node as the page sees it (`nodesOf`).
#[derive(Clone, Debug, PartialEq)]
pub struct NodeOut {
    pub k: usize,
    pub curve: bool,
    pub x: f64,
    pub y: f64,
    /// plain vertex: its index; curve: None
    pub v: Option<usize>,
    pub pc: Option<usize>,
    pub pt: Option<usize>,
    pub r: Option<f64>,
    pub left: Option<bool>,
    pub delta: Option<f64>,
    pub t: Option<f64>,
    pub l: Option<f64>,
    pub stub: bool,
    pub interior: bool,
    pub can_curve: bool,
}
impl NodeOut {
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("k".into(), json!(self.k));
        m.insert("curve".into(), json!(self.curve));
        m.insert("x".into(), js::jnum(self.x));
        m.insert("y".into(), js::jnum(self.y));
        let mut opt = |k: &str, v: Option<Value>| {
            if let Some(v) = v {
                m.insert(k.into(), v);
            }
        };
        opt("v", self.v.map(|v| json!(v)));
        opt("pc", self.pc.map(|v| json!(v)));
        opt("pt", self.pt.map(|v| json!(v)));
        opt("r", self.r.map(js::jnum));
        opt("left", self.left.map(|v| json!(v)));
        opt("delta", self.delta.map(js::jnum));
        opt("T", self.t.map(js::jnum));
        opt("L", self.l.map(js::jnum));
        m.insert("stub".into(), json!(self.stub));
        m.insert("interior".into(), json!(self.interior));
        m.insert("canCurve".into(), json!(self.can_curve));
        Value::Object(m)
    }
}
/// `nodesOf(f)`: the line's nodes for the page, in order.
pub fn nodes_of(f: &Value) -> Vec<NodeOut> {
    if js::arr(f.get("pts")).is_empty() {
        return Vec::new();
    }
    let l = read_line(f);
    let nodes = to_nodes(&l);
    let nn = nodes.len();
    let closed = l.closed;
    (0..nn)
        .map(|k| {
            let d = &nodes[k];
            let interior = if closed { nn >= 3 } else { k > 0 && k + 1 < nn };
            let a = if closed { nodes.get((k + nn - 1) % nn) } else { k.checked_sub(1).and_then(|q| nodes.get(q)) };
            if d.c {
                NodeOut {
                    k,
                    curve: true,
                    x: d.x,
                    y: d.y,
                    v: None,
                    pc: Some(d.pc),
                    pt: Some(d.pt),
                    r: Some(d.r),
                    left: Some(d.left),
                    delta: Some(d.delta),
                    t: Some(d.t),
                    l: Some(d.r * d.delta),
                    stub: false,
                    interior: true,
                    can_curve: !d.raw_in && !d.raw_out,
                }
            } else {
                let blocked = a.is_some_and(|a| (!a.c && truthy_b(a.b)) || (a.c && a.raw_out));
                NodeOut {
                    k,
                    curve: false,
                    x: d.x,
                    y: d.y,
                    v: Some(d.v),
                    pc: None,
                    pt: None,
                    r: None,
                    left: None,
                    delta: None,
                    t: None,
                    l: None,
                    stub: d.stub,
                    interior,
                    can_curve: interior && !d.stub && !truthy_b(d.b) && !blocked,
                }
            }
        })
        .collect()
}

/// What `movePi` / `setPiRadius` make: the line, or the problem (and the node it is at, when it has one).
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub f: Option<Value>,
    pub problem: Option<&'static str>,
    pub at: Option<i64>,
}
impl Edit {
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("f".into(), self.f.clone().unwrap_or(Value::Null));
        m.insert("problem".into(), self.problem.map_or(Value::Null, |p| json!(p)));
        if let Some(a) = self.at {
            m.insert("at".into(), json!(a));
        }
        Value::Object(m)
    }
}
fn with_pts(f: &Value, pts: Vec<Value>) -> Value {
    let mut o = f.as_object().cloned().unwrap_or_default();
    o.insert("pts".into(), Value::Array(pts));
    Value::Object(o)
}
fn again(f: &Value, r: Built) -> Edit {
    match r.pts {
        Some(p) => Edit { f: Some(with_pts(f, p)), problem: None, at: None },
        None => Edit { f: None, problem: r.problem, at: Some(r.at) },
    }
}
fn bad(problem: &'static str) -> Edit {
    Edit { f: None, problem: Some(problem), at: None }
}

/// `movePi(f, k, x, y)`: node k moved in plan to (x, y); a PI takes its curve with it, a plain vertex beside a curve turns its tangent.
pub fn move_pi(f: &Value, k: usize, x: f64, y: f64) -> Edit {
    let l = read_line(f);
    let mut nodes = to_nodes(&l);
    let nn = nodes.len();
    if k >= nn || !fin(x) || !fin(y) {
        return bad("end");
    }
    nodes[k].x = x;
    nodes[k].y = y;
    let mut dirty: HashSet<usize> = HashSet::new();
    dirty.insert(k);
    for j in [k as i64 - 1, k as i64 + 1] {
        let q = if l.closed { (j + nn as i64) % nn as i64 } else { j };
        if q >= 0 && (q as usize) < nn && nodes[q as usize].c {
            dirty.insert(q as usize);
        }
    }
    if !nodes[k].c && !nodes[k].stub && dirty.len() == 1 {
        let v = nodes[k].v;
        let pts: Vec<Value> = js::arr(f.get("pts"))
            .iter()
            .enumerate()
            .map(|(i, p)| {
                if i != v {
                    return p.clone();
                }
                let mut o = p.as_object().cloned().unwrap_or_default();
                o.insert("x".into(), json!(x));
                o.insert("y".into(), json!(y));
                Value::Object(o)
            })
            .collect();
        return Edit { f: Some(with_pts(f, pts)), problem: None, at: None };
    }
    again(f, from_nodes(&nodes, l.closed, &dirty))
}

/// `setPiRadius(f, k, r)`: r > 0 makes the curve at node k (or changes its radius); r = 0 takes it out, back to the corner at its PI.
pub fn set_pi_radius(f: &Value, k: usize, r: f64) -> Edit {
    let l = read_line(f);
    let mut nodes = to_nodes(&l);
    let nn = nodes.len();
    if k >= nn || !fin(r) || r < 0.0 {
        return bad("radius");
    }
    let d = nodes[k].clone();
    let interior = if l.closed { nn >= 3 } else { k > 0 && k + 1 < nn };
    if !interior || d.stub {
        return bad("end");
    }
    if r == 0.0 {
        if !d.c {
            return Edit { f: Some(f.clone()), problem: None, at: None };
        }
        if d.raw_in || d.raw_out {
            return bad("compound");
        }
        let mut n = Node::blank();
        n.x = d.x;
        n.y = d.y;
        n.z = (d.zin + d.zout) / 2.0;
        n.zin = d.zin;
        n.zout = d.zout;
        n.b = 0.0;
        nodes[k] = n;
    } else if d.c {
        nodes[k].r = r;
    } else {
        if truthy_b(d.b) {
            return bad("compound");
        }
        let mut n = Node::blank();
        n.c = true;
        n.x = d.x;
        n.y = d.y;
        n.r = r;
        n.zin = d.z;
        n.zout = d.z;
        n.zpc = d.z;
        n.zpt = d.z;
        nodes[k] = n;
    }
    let mut dirty = HashSet::new();
    dirty.insert(k);
    again(f, from_nodes(&nodes, l.closed, &dirty))
}

/// `radiusThrough(A, P, B, pt)`: the radius of the curve at PI P (from A, on to B) that passes through `pt`; None when it is not between the tangents.
pub fn radius_through(a: Pt2, p: Pt2, b: Pt2, pt: Pt2) -> Option<f64> {
    let (lin, lout) = (dist(a, p), dist(p, b));
    if !(lin > EPS) || !(lout > EPS) {
        return None;
    }
    let (ux, uy) = ((p.x - a.x) / lin, (p.y - a.y) / lin);
    let (vx, vy) = ((b.x - p.x) / lout, (b.y - p.y) / lout);
    let (mut mx, mut my) = (vx - ux, vy - uy);
    let ml = js::hypot(mx, my);
    if ml < 1e-9 || (ux * vy - uy * vx).abs() < 1e-12 {
        return None;
    }
    mx /= ml;
    my /= ml;
    let ca = vx * mx + vy * my;
    let c2 = ca * ca;
    let (qx, qy) = (pt.x - p.x, pt.y - p.y);
    let pa = qx * mx + qy * my;
    let q2 = qx * qx + qy * qy;
    let disc = pa * pa - q2 * c2;
    if !(pa > 0.0) || disc < 0.0 || !(c2 > 1e-18) {
        return None;
    }
    let d = (pa + disc.sqrt()) / c2;
    let r = d * js::max(0.0, 1.0 - c2).sqrt();
    if r > EPS && fin(r) { Some(r) } else { None }
}
/// `radiusThroughNode(f, k, pt)`.
pub fn radius_through_node(f: &Value, k: i64, pt: Option<Pt2>) -> Option<f64> {
    let l = read_line(f);
    let nodes = to_nodes(&l);
    let nn = nodes.len() as i64;
    let get = |i: i64| if i >= 0 && i < nn { nodes.get(i as usize) } else { None };
    let d = get(k)?;
    let (a, b) = if l.closed { (get((k - 1 + nn) % nn), get((k + 1) % nn)) } else { (get(k - 1), get(k + 1)) };
    let (a, b, pt) = (a?, b?, pt?);
    radius_through(a.at(), d.at(), b.at(), pt)
}

/// `nonTangent(f)`: joints where an arc meets the line before or after it at an angle: the vertex and the deflection (radians).
pub fn non_tangent(f: &Value) -> Vec<(usize, f64)> {
    let mut out = Vec::new();
    if js::arr(f.get("pts")).is_empty() {
        return out;
    }
    let l = read_line(f);
    let n = l.pts.len();
    let segs = segs_of(&l);
    let m = segs.len();
    for i in 0..m {
        let q = if l.closed { (i + 1) % m } else { i + 1 };
        if q >= m || q == i {
            continue;
        }
        let (a, b) = (&segs[i], &segs[q]);
        if (a.arc.is_none() && b.arc.is_none()) || !(a.len > EPS) || !(b.len > EPS) {
            continue;
        }
        let defl = norm(dir_on(&l.pts, b.i, b.j, 0.0) - dir_on(&l.pts, a.i, a.j, 1.0)).abs();
        if defl > TAN_TOL {
            out.push((b.i % n, defl));
        }
    }
    out
}

fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}
fn set_xy(v: &Value, x: f64, y: f64) -> Value {
    let mut o = v.as_object().cloned().unwrap_or_default();
    o.insert("x".into(), json!(x));
    o.insert("y".into(), json!(y));
    Value::Object(o)
}

/// What `makeTangent` makes: the line, how many joints it fixed, and how many are left.
#[derive(Clone, Debug, PartialEq)]
pub struct Tangent {
    pub f: Value,
    pub fixed: usize,
    pub left: usize,
}
/// `makeTangent(f)`: curves that are not tangent, made tangent where there is one right answer (an arc between two straight lines
/// → the curve of the same radius at the PI where they meet; an arc at an end → swung to leave the neighbouring line tangentially).
pub fn make_tangent(f: &Value) -> Tangent {
    let mut cur = f.clone();
    let mut fixed = 0usize;
    let mut start = 0usize;
    for _guard in 0..2000 {
        let bad_v: HashSet<usize> = non_tangent(&cur).iter().map(|j| j.0).collect();
        let l = read_line(&cur);
        let pts = &l.pts;
        let segs = segs_of(&l);
        let m = segs.len();
        let mut did = false;
        let mut idx = start;
        while idx < m && !did {
            let i = idx;
            idx += 1;
            let s = &segs[i];
            let Some(arc) = s.arc else { continue };
            if !bad_v.contains(&s.i) && !bad_v.contains(&s.j) {
                continue;
            }
            let pi: i64 = if l.closed { (i as i64 - 1 + m as i64) % m as i64 } else { i as i64 - 1 };
            let ni: i64 = if l.closed { (i as i64 + 1) % m as i64 } else { i as i64 + 1 };
            let ps = if pi >= 0 && pi != i as i64 { Some(&segs[pi as usize]) } else { None };
            let ns = if ni < m as i64 && ni != i as i64 { Some(&segs[ni as usize]) } else { None };
            let (a, b) = (&pts[s.i], &pts[s.j]);
            let sg = sign(arc.sweep);
            start = i + 1;
            if let (Some(ps), Some(ns)) = (ps, ns)
                && ps.arc.is_none()
                && ns.arc.is_none()
                && ps.len > EPS
                && ns.len > EPS
            {
                let (pa, pb) = (&pts[ps.i], &pts[ns.j]);
                let (ux, uy) = ((a.x - pa.x) / ps.len, (a.y - pa.y) / ps.len);
                let (vx, vy) = ((pb.x - b.x) / ns.len, (pb.y - b.y) / ns.len);
                let den = ux * vy - uy * vx;
                if den.abs() < 1e-12 || sign(den) != sg {
                    continue;
                }
                let (wx, wy) = (b.x - a.x, b.y - a.y);
                let sa = (wx * vy - wy * vx) / den;
                let tb = (wx * uy - wy * ux) / den;
                let (pix, piy) = (a.x + sa * ux, a.y + sa * uy);
                if !(sa > -ps.len + EPS) || !(-tb > -ns.len + EPS) {
                    continue;
                }
                let mut out: Vec<Value> = js::arr(cur.get("pts")).to_vec();
                out[s.i] = vtx(pix, piy, (a.z + b.z) / 2.0, None);
                let drop = s.j;
                let keep_b = ok_bulge(pts[drop].b);
                if truthy_b(keep_b) {
                    continue;
                }
                out.remove(drop);
                let at = if drop < s.i { s.i - 1 } else { s.i };
                let g = with_pts(&cur, out);
                let gl = read_line(&g);
                let k = to_nodes(&gl).iter().position(|d| !d.c && d.v == at);
                let r = match k {
                    Some(k) => set_pi_radius(&g, k, arc.r),
                    None => bad("end"),
                };
                let Some(nf) = r.f else { continue };
                cur = nf;
                fixed += 1;
                did = true;
                start = 0;
            } else if (ps.is_some_and(|p| p.arc.is_none()) && ns.is_none() && !l.closed)
                || (ns.is_some_and(|n| n.arc.is_none()) && ps.is_none() && !l.closed)
            {
                let (r, sw) = (arc.r, arc.sweep);
                let mut out: Vec<Value> = js::arr(cur.get("pts")).to_vec();
                if let Some(ps) = ps {
                    let d = (a.y - pts[ps.i].y).jatan2(a.x - pts[ps.i].x);
                    let (cx, cy) = (a.x - sg * r * d.jsin(), a.y + sg * r * d.jcos());
                    let a0 = (a.y - cy).jatan2(a.x - cx);
                    out[s.j] = set_xy(&out[s.j], cx + r * (a0 + sw).jcos(), cy + r * (a0 + sw).jsin());
                } else if let Some(ns) = ns {
                    let d = (pts[ns.j].y - b.y).jatan2(pts[ns.j].x - b.x);
                    let (cx, cy) = (b.x - sg * r * d.jsin(), b.y + sg * r * d.jcos());
                    let a1 = (b.y - cy).jatan2(b.x - cx);
                    out[s.i] = set_xy(&out[s.i], cx + r * (a1 - sw).jcos(), cy + r * (a1 - sw).jsin());
                }
                cur = with_pts(&cur, out);
                fixed += 1;
                did = true;
                start = 0;
            }
        }
        if !did {
            break;
        }
    }
    let left = non_tangent(&cur).len();
    Tangent { f: cur, fixed, left }
}
