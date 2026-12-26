//! cam-paths.js — the parts of the toolpath generator that stand on their own (DOM-free): the move recorder
//! ([`Path`]), the depth levels and heights of an operation, the entry and lead helpers, the tab helpers, the program's
//! segments ([`segments`], [`seg_points`], [`seg_length`], [`frame_key`]) and the kinematics check ([`kin_problem`]).
//!
//! What is NOT here: the operations themselves (`opFace`, `opPocket`, `opContour`, `opAdaptive`, `opDrill`,
//! `opChamfer`, `contourOpen`, `contourCorners`, `clearLevel`, `rasterLevel`, `outlineSets`, `pocketRegions`,
//! `offsetTree`, `generateProgram`, …). They stand on the region half of cam-offset.js (`offsetRegion`, `offsetOpen`,
//! `startNearest`, `orientRegion`, …), on the JS `model` and `ctx` object graph and on modules this crate does not have
//! yet (cam-2d, cam-relief, cam-holes, cam-adaptive, cam-fixes, cam-finish, cam-blend, cam-rough3d, cam-multiaxis,
//! cam-turn, cam-probe). Where a ported function used `ctx` or a model query, that query is a closure argument and the
//! counter the JS kept in `ctx.info` is an `&mut` argument or part of the answer.
//!
//! `limitArcs`, `samplePrim`, `distToLoops` are cam-offset.js functions the paths need; they are private copies here
//! until cam_offset gets them.

use crate::cam_cycle::expand_cycle;
use crate::cam_kin::{kin_message, mul_mv, output_transform, solve_angles};
use crate::cam_lead::{LEAD_LENGTH, LeadClear, height_under, lead_clear, lead_prim};
use crate::cam_offset as o;
use crate::cam_tabs::{arc_of, tab_pieces, zones_of};
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;

/// `PECK_MIN`: the least peck of a shrinking peck when none is typed (mm).
pub const PECK_MIN: f64 = 1.0;

/// Why a path function refused (the JS threw).
#[derive(Debug, Clone, PartialEq)]
pub enum PathError {
    /// `P.feedZ` with no position yet (the JS throws a TypeError).
    NoPosition,
    /// A count that would make the JS build an array of impossible length.
    TooMany,
    /// A run or loop the JS indexes had no prims.
    Empty,
    /// A path with moves but no `op` (the JS reads `ph.op.id`).
    NoOp,
}

const MAX_COUNT: f64 = 5.0e6;

fn p3(v: Option<&Value>) -> [f64; 3] {
    let a = jv::arr(v);
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn p2(v: Option<&Value>) -> [f64; 2] {
    let a = jv::arr(v);
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1)]
}
fn pk(v: &Value, k: &str) -> [f64; 2] {
    p2(v.get(k))
}
fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
    js::hypot2(a[0] - b[0], a[1] - b[1])
}
/// `fmt(v) = String(+Number(v).toFixed(3))`.
fn fmt(v: f64) -> String {
    js::num_str(js::fixed_num(v, 3))
}
fn mv(k: &str, p: [f64; 3], f: Option<f64>) -> Value {
    let mut pairs = vec![("k", Value::String(k.to_string())), ("p", jv::pt3(p))];
    if let Some(f) = f {
        pairs.push(("f", jv::num(f)));
    }
    jv::obj(pairs)
}

// ---------------------------------------------------------------- copies of cam-offset.js functions

/// `O.limitArcs(loop, maxSweep)`: split arcs so none sweeps more than `max_sweep`.
fn limit_arcs(l: &[Value], max_sweep: f64) -> Vec<Value> {
    let mut out = Vec::new();
    for p in l {
        let sw = jv::n(p, "sw");
        if jv::s(p, "k") != "A" || sw.abs() <= max_sweep + 1e-12 {
            out.push(p.clone());
            continue;
        }
        let nf = js::max(0.0, (sw.abs() / max_sweep - 1e-12).ceil());
        let n = js::count(nf, 100_000);
        let c = pk(p, "c");
        let r = jv::n(p, "r");
        let a0 = jv::n(p, "a0");
        let mut s = pk(p, "s");
        for i in 0..n {
            let i_f = js::f(i);
            let n_f = js::f(n);
            let e = if i + 1 == n {
                pk(p, "e")
            } else {
                [c[0] + r * js::cos(a0 + sw * (i_f + 1.0) / n_f), c[1] + r * js::sin(a0 + sw * (i_f + 1.0) / n_f)]
            };
            out.push(o::arc(c, r, a0 + sw * i_f / n_f, sw / n_f, Some(s), Some(e)));
            s = e;
        }
    }
    out
}

/// `O.samplePrim(p, tol)`: points along a prim no farther than chord tolerance `tol` from it.
fn sample_prim(p: &Value, tol: f64) -> Vec<[f64; 2]> {
    let l = o::length_of(p);
    let n = if jv::s(p, "k") == "L" {
        1
    } else {
        let r = jv::n(p, "r");
        let da = if r > tol { 2.0 * js::acos(js::max(-1.0, 1.0 - tol / r)) } else { std::f64::consts::PI / 2.0 };
        let nf = js::max(2.0, js::max((jv::n(p, "sw").abs() / da).ceil(), (l / f64::INFINITY).ceil()));
        js::count(nf, 2_000_000)
    };
    (0..=n).map(|i| o::point_at(p, js::f(i) / js::f(n))).collect()
}

/// `O.distToLoops(q, loops)`: the shortest distance from q to any prim of the loops.
fn dist_to_loops(q: [f64; 2], loops: &[Vec<Value>]) -> f64 {
    let mut m = f64::INFINITY;
    for l in loops {
        for p in l {
            let d = o::dist_to_prim(q, p);
            if d < m {
                m = d;
            }
        }
    }
    m
}

// ---------------------------------------------------------------- the recorder

/// `class Path`: the moves of one operation and where the tool is. Moves are the JSON the posts read:
/// `{k:'rapid', p}`, `{k:'feed', p, f}`, `{k:'arc', p, c, sw, f}`.
#[derive(Debug, Clone, Default)]
pub struct Path {
    /// the moves so far
    pub moves: Vec<Value>,
    /// where the tool is (None before the first move)
    pub pos: Option<[f64; 3]>,
}

impl Path {
    /// `new Path()`.
    pub fn new() -> Self {
        Path { moves: Vec::new(), pos: None }
    }
    fn same(&self, p: [f64; 3]) -> bool {
        match self.pos {
            Some(q) => (q[0] - p[0]).abs() < 1e-9 && (q[1] - p[1]).abs() < 1e-9 && (q[2] - p[2]).abs() < 1e-9,
            None => false,
        }
    }
    /// `rapid(x, y, z)`.
    pub fn rapid(&mut self, x: f64, y: f64, z: f64) {
        let p = [x, y, z];
        if self.same(p) {
            return;
        }
        self.moves.push(mv("rapid", p, None));
        self.pos = Some(p);
    }
    /// `rapidZ(z)`: nothing before the first move.
    pub fn rapid_z(&mut self, z: f64) {
        if let Some(q) = self.pos {
            self.rapid(q[0], q[1], z);
        }
    }
    /// `feed(x, y, z, f)`.
    pub fn feed(&mut self, x: f64, y: f64, z: f64, f: f64) {
        let p = [x, y, z];
        if self.same(p) {
            return;
        }
        self.moves.push(mv("feed", p, Some(f)));
        self.pos = Some(p);
    }
    /// `feedZ(z, f)`: the JS throws before the first move.
    pub fn feed_z(&mut self, z: f64, f: f64) -> Result<(), PathError> {
        let q = self.pos.ok_or(PathError::NoPosition)?;
        self.feed(q[0], q[1], z, f);
        Ok(())
    }
    /// `prim(p, z0, z1, f)`: one prim going from z0 to z1 (lines become G1, arcs G2/G3 split to at most 180°).
    pub fn prim(&mut self, p: &Value, z0: f64, z1: f64, f: f64) {
        if jv::s(p, "k") == "L" {
            let e = pk(p, "e");
            self.feed(e[0], e[1], z1, f);
            return;
        }
        let parts = limit_arcs(std::slice::from_ref(p), std::f64::consts::PI);
        let mut z = z0;
        let l = o::length_of(p);
        let n = parts.len();
        for (i, q) in parts.iter().enumerate() {
            let zn = if n == 1 { z1 } else { z + (z1 - z0) * (o::length_of(q) / l) };
            let e = pk(q, "e");
            let end = [e[0], e[1], if i + 1 == n { z1 } else { zn }];
            if !self.same(end) {
                let c = pk(q, "c");
                self.moves.push(jv::obj(vec![
                    ("k", Value::String("arc".to_string())),
                    ("p", jv::pt3(end)),
                    ("c", jv::pt2(c)),
                    ("sw", jv::num(jv::n(q, "sw"))),
                    ("f", jv::num(f)),
                ]));
                self.pos = Some(end);
            }
            z = zn;
        }
    }
    /// `loop(loop, z, f)`: every prim at z.
    pub fn loop_(&mut self, l: &[Value], z: f64, f: f64) {
        for p in l {
            self.prim(p, z, z, f);
        }
    }
    /// `ramp(prims, z0, z1, f)`: follow the prims while z goes linearly from z0 to z1 over their length.
    pub fn ramp(&mut self, prims: &[Value], z0: f64, z1: f64, f: f64) {
        let l: f64 = prims.iter().fold(0.0, |s, p| s + o::length_of(p));
        let mut acc = 0.0;
        for p in prims {
            let a = z0 + (z1 - z0) * (acc / l);
            acc += o::length_of(p);
            self.prim(p, a, z0 + (z1 - z0) * (acc / l), f);
        }
    }
}

// ---------------------------------------------------------------- depths and heights

/// `levels(top, bottom, step)`: the depths of the cuts, the last one at `bottom`; none when top is not above bottom.
pub fn levels(top: f64, bottom: f64, step: f64) -> Result<Vec<f64>, PathError> {
    if !(top > bottom + 1e-9) {
        return Ok(Vec::new());
    }
    let nf = js::max(1.0, ((top - bottom) / step - 1e-9).ceil());
    if nf.is_nan() {
        return Ok(Vec::new());
    }
    if nf > MAX_COUNT {
        return Err(PathError::TooMany);
    }
    let n = js::count(nf, 5_000_000);
    Ok((0..n).map(|i| if i + 1 == n { bottom } else { top - ((top - bottom) * (js::f(i) + 1.0)) / js::f(n) }).collect())
}

/// The heights of an operation ([`heights`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Heights {
    /// `clearance`: stock top + the operation's clearance
    pub clearance: f64,
    /// `retract`
    pub retract: f64,
    /// `feed`: where the feed starts above the top
    pub feed: f64,
    /// `top`
    pub top: f64,
    /// `bottom`
    pub bottom: f64,
}

fn nullable(p: &Value, k: &str) -> Option<f64> {
    match p.get(k) {
        None | Some(Value::Null) => None,
        v => Some(jv::as_num(v).unwrap_or(f64::NAN)),
    }
}

/// `heights(op, ctx, geomTop, geomBottom)` for an operation's parameters and the stock's top. `geom_*` are the JS
/// `null` as None (a null added to a number is 0).
pub fn heights(params: &Value, stock_top: f64, geom_top: Option<f64>, geom_bottom: Option<f64>) -> Heights {
    let st = stock_top;
    let top = nullable(params, "top").or(geom_top).unwrap_or(st);
    let bottom_param = nullable(params, "bottom");
    // a null added to a number is 0
    let base = bottom_param.or(geom_bottom).unwrap_or(0.0);
    let off = if matches!(params.get("bottom"), Some(Value::Null)) { jv::n(params, "bottomOff") } else { 0.0 };
    let clearance = st + jv::n(params, "clearance");
    Heights {
        clearance,
        retract: js::min(clearance, st + jv::n(params, "retract")),
        feed: top + jv::n(params, "feedHeight"),
        top,
        bottom: base + off,
    }
}

// ---------------------------------------------------------------- program segments

/// `frameKey(ph)`: what keeps two paths' coordinates apart (a tilted frame or a lathe path has coordinates of its own).
pub fn frame_key(ph: &Value) -> String {
    if jv::s(ph, "kind") == "lathe" {
        return "lathe".to_string();
    }
    match ph.get("frame").and_then(|f| f.get("key")) {
        Some(Value::String(s)) => s.clone(),
        _ => String::new(),
    }
}

/// `segments(paths, start)`: straight and arc segments of a program, canned cycles expanded:
/// `[{k rapid|feed|arc, a, b, c?, sw?, f, op, fr?, copy?, ta?, was?}]`.
pub fn segments(paths: &[Value], start: Option<&Value>) -> Result<Vec<Value>, PathError> {
    let mut out = Vec::new();
    let mut pos: Option<Value> = start.filter(|v| !v.is_null()).cloned();
    let mut key: Option<String> = None;
    for ph in paths {
        let moves = jv::arr(ph.get("moves"));
        if moves.is_empty() {
            continue;
        }
        let fk = frame_key(ph);
        if (key.as_deref().is_some_and(|k| k != fk)) || jv::truthy(ph.get("turnStart")) {
            pos = None;
        }
        key = Some(fk);
        let fr = ph.get("frame").filter(|f| jv::truthy(Some(f)));
        for m0 in moves {
            if jv::s(m0, "k") == "probeset" {
                continue;
            }
            let list = if jv::s(m0, "k") == "cycle" { expand_cycle(m0) } else { vec![m0.clone()] };
            for m in &list {
                let mk = jv::s(m, "k");
                if mk == "dwell" {
                    continue;
                }
                let Some(a) = pos.clone() else {
                    pos = m.get("p").filter(|v| !v.is_null()).cloned();
                    continue;
                };
                let b = m.get("p").cloned().unwrap_or(Value::Null);
                let mut sg = if mk == "arc" {
                    jv::obj(vec![
                        ("k", Value::String("arc".to_string())),
                        ("a", a),
                        ("b", b.clone()),
                        ("c", m.get("c").cloned().unwrap_or(Value::Null)),
                        ("sw", m.get("sw").cloned().unwrap_or(Value::Null)),
                    ])
                } else {
                    jv::obj(vec![
                        ("k", Value::String(if mk == "rapid" { "rapid" } else { "feed" }.to_string())),
                        ("a", a),
                        ("b", b.clone()),
                    ])
                };
                // keys the JS sets to undefined are left out of its JSON
                if let Some(f) = m.get("f") {
                    jv::set(&mut sg, "f", f.clone());
                }
                let op = ph.get("op").filter(|v| !v.is_null()).ok_or(PathError::NoOp)?;
                if let Some(id) = op.get("id") {
                    jv::set(&mut sg, "op", id.clone());
                }
                if let Some(fr) = fr {
                    jv::set(&mut sg, "fr", fr.clone());
                }
                if jv::truthy(ph.get("copy")) {
                    jv::set(&mut sg, "copy", Value::Bool(true));
                }
                if let Some(ta) = m.get("a").filter(|v| jv::truthy(Some(v))) {
                    jv::set(&mut sg, "ta", ta.clone());
                }
                if mk == "probe" || mk == "thread" {
                    jv::set(&mut sg, "was", Value::String(mk.to_string()));
                }
                out.push(sg);
                pos = if b.is_null() { None } else { Some(b) };
            }
        }
    }
    Ok(out)
}

/// `segPoints(s, tol)`: points along one segment (arcs sampled at chord tolerance `tol`).
pub fn seg_points(s: &Value, tol: f64) -> Result<Vec<Value>, PathError> {
    let a = s.get("a").cloned().unwrap_or(Value::Null);
    let b = s.get("b").cloned().unwrap_or(Value::Null);
    if jv::s(s, "k") != "arc" {
        return Ok(vec![a, b]);
    }
    let pa = p3(Some(&a));
    let pb = p3(Some(&b));
    let c = pk(s, "c");
    let sw = jv::n(s, "sw");
    let r = js::hypot2(pa[0] - c[0], pa[1] - c[1]);
    let a0 = js::atan2(pa[1] - c[1], pa[0] - c[0]);
    let da = if r > tol { 2.0 * js::acos(js::max(-1.0, 1.0 - tol / r)) } else { std::f64::consts::PI / 4.0 };
    let nf = js::max(2.0, (sw.abs() / da).ceil());
    if nf > MAX_COUNT {
        return Err(PathError::TooMany);
    }
    let n = js::count(nf, 5_000_000);
    let mut out = Vec::with_capacity(n + 1);
    for i in 0..=n {
        if i == n {
            out.push(b.clone());
        } else {
            let ang = a0 + (sw * js::f(i)) / js::f(n);
            out.push(jv::pt3([c[0] + r * js::cos(ang), c[1] + r * js::sin(ang), pa[2] + ((pb[2] - pa[2]) * js::f(i)) / js::f(n)]));
        }
    }
    Ok(out)
}

/// `segLength(s)`: the length of a segment (an arc along its sweep, with the climb).
pub fn seg_length(s: &Value) -> f64 {
    let pa = p3(s.get("a"));
    let pb = p3(s.get("b"));
    if jv::s(s, "k") != "arc" {
        return js::hypot3(pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]);
    }
    let c = pk(s, "c");
    let r = js::hypot2(pa[0] - c[0], pa[1] - c[1]);
    js::hypot2(jv::n(s, "sw").abs() * r, pb[2] - pa[2])
}

// ---------------------------------------------------------------- kinematics

fn mat3(v: Option<&Value>) -> [[f64; 3]; 3] {
    let rows = jv::arr(v);
    let g = |i: usize| p3(rows.get(i));
    [g(0), g(1), g(2)]
}

/// `kinProblem(path, machine)`: can the machine in Setup hold the tool the way this path asks? → a message, or None.
pub fn kin_problem(path: &Value, machine: &Value) -> Option<String> {
    let run = || -> Result<(), crate::cam_kin::KinError> {
        if jv::s(path, "kind") == "multi" {
            let mut prev: Option<Value> = None;
            for m in jv::arr(path.get("moves")) {
                if let Some(a) = m.get("a").filter(|v| jv::truthy(Some(v))) {
                    prev = Some(solve_angles(machine, p3(Some(a)), prev.as_ref())?);
                }
            }
            output_transform(machine, &prev.unwrap_or_else(|| Value::Object(serde_json::Map::new())))?;
        } else if let Some(q) = path.get("frame").and_then(|f| f.get("Q")).filter(|q| jv::truthy(Some(q))) {
            let ang = solve_angles(machine, mul_mv(mat3(Some(q)), [0.0, 0.0, 1.0]), None)?;
            output_transform(machine, &ang)?;
        }
        Ok(())
    };
    run().err().map(|e| kin_message(&e))
}

// ---------------------------------------------------------------- small helpers

/// `reliefOpts(p, tool, d, outline)`: the corner-relief options of a contour or pocket (None = none).
pub fn relief_opts(p: &Value, tool_d: f64, d: f64, outline: &Value) -> Option<Value> {
    let style = jv::s(p, "reliefs");
    if style != "dogbone" && style != "tbone" {
        return None;
    }
    let side = if jv::truthy(p.get("tside")) { p.get("tside").cloned().unwrap_or(Value::Null) } else { Value::String("long".to_string()) };
    Some(jv::obj(vec![
        ("style", Value::String(style.to_string())),
        ("side", side),
        ("R", jv::num(tool_d / 2.0)),
        ("d", jv::num(d)),
        ("outline", outline.clone()),
    ]))
}

/// `loopStart(l)`: the start of a loop's first prim.
pub fn loop_start(l: &[Value]) -> Option<[f64; 2]> {
    l.first().map(|p| pk(p, "s"))
}

/// `sampleSide(loop, off, side)`: points `off` to one side of each prim at 1/4, 1/2 and 3/4.
pub fn sample_side(l: &[Value], off: f64, side: f64) -> Vec<[f64; 2]> {
    let mut out = Vec::new();
    for p in l {
        for t in [0.25, 0.5, 0.75] {
            let q = o::point_at(p, t);
            let tg = o::tangent_at(p, t);
            out.push([q[0] - tg[1] * off * side, q[1] + tg[0] * off * side]);
        }
    }
    out
}

/// `nearestPrimOf(loops, q)`: the prim of the loops nearest q.
pub fn nearest_prim_of<'a>(loops: &'a [Vec<Value>], q: [f64; 2]) -> Option<&'a Value> {
    let mut best = None;
    let mut bd = f64::INFINITY;
    for l in loops {
        for p in l {
            let d = o::dist_to_prim(q, p);
            if d < bd {
                bd = d;
                best = Some(p);
            }
        }
    }
    best
}

/// `firstPoint(tree)`: the start of the first loop of the first-child chain of an offset tree
/// (`[{loops, children}]`). None where the JS would throw (an empty node).
pub fn first_point(tree: &Value) -> Option<[f64; 2]> {
    let mut n = jv::arr(Some(tree)).first()?;
    while let Some(c) = jv::arr(n.get("children")).first() {
        n = c;
    }
    let l = jv::arr(n.get("loops")).first()?;
    jv::arr(Some(l)).first().map(|p| pk(p, "s"))
}

/// `countLoops(nodes)`: loops in an offset tree.
pub fn count_loops(nodes: &[Value]) -> usize {
    nodes.iter().map(|n| jv::arr(n.get("loops")).len() + count_loops(jv::arr(n.get("children")))).sum()
}

/// `safeAirLine(a, b, air)`: is every point of the straight move a → b (steps ≤ 0.25 mm) on the air side?
pub fn safe_air_line(a: [f64; 2], b: [f64; 2], air: &dyn Fn([f64; 2]) -> bool) -> bool {
    let nf = js::max(1.0, (dist2(a, b) / 0.25).ceil());
    let n = js::count(nf, 5_000_000);
    (0..=n).all(|i| {
        let u = js::f(i) / nf;
        air([a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u])
    })
}

/// `sweptTop(a, b, r, ctx)`: the highest part or stock under a tool of radius r moved from a to b (`height_at` is the
/// model's `heightAt`, `stock_at(x, y, r)` the stock's `maxIn`).
pub fn swept_top(a: [f64; 2], b: [f64; 2], r: f64, height_at: &dyn Fn(f64, f64) -> f64, stock_at: &dyn Fn(f64, f64, f64) -> f64) -> f64 {
    let nf = js::max(2.0, dist2(a, b).ceil());
    let n = js::count(nf, 5_000_000);
    let mut m = f64::NEG_INFINITY;
    let offs = [
        [0.0, 0.0],
        [r, 0.0],
        [-r, 0.0],
        [0.0, r],
        [0.0, -r],
        [0.7 * r, 0.7 * r],
        [-0.7 * r, 0.7 * r],
        [0.7 * r, -0.7 * r],
        [-0.7 * r, -0.7 * r],
    ];
    for i in 0..=n {
        let u = js::f(i) / nf;
        let q = [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u];
        for [dx, dy] in offs {
            m = js::max(m, js::max(height_at(q[0] + dx, q[1] + dy), stock_at(q[0] + dx, q[1] + dy, 0.0)));
        }
    }
    m
}

// ---------------------------------------------------------------- entries

/// `enterAlong(P, prims, z, zFrom, p, sp, ctx)`: down to z along a short run of prims, back and forth at the ramp angle,
/// ending where it began (or straight down). Adds one to `entries` (the JS's `ctx.info.entries`).
pub fn enter_along(pa: &mut Path, prims: &[Value], z: f64, z_from: f64, p: &Value, sp: &Value, entries: &mut f64) -> Result<(), PathError> {
    *entries += 1.0;
    let l = o::loop_length(prims);
    let need = (z_from - z) / js::tan((jv::n(p, "rampAngle") * std::f64::consts::PI) / 180.0);
    let mut n = (need / js::max(l, 1e-9)).ceil();
    n += n % 2.0;
    if jv::s(p, "entry") == "plunge" || !(n > 0.0) || n > 400.0 || l < 0.05 {
        return pa.feed_z(z, jv::n(sp, "plunge"));
    }
    pa.feed_z(z_from, jv::n(sp, "plunge"))?;
    let back = o::reverse_loop(prims);
    let count = js::count(n, 400);
    let mut run = Vec::new();
    for i in 0..count {
        run.extend(if i % 2 == 1 { back.iter().cloned() } else { prims.iter().cloned() }.collect::<Vec<_>>());
    }
    pa.ramp(&run, z_from, z, jv::n(sp, "ramp"));
    Ok(())
}

/// One run for [`cut_runs`]: its prims and the depth it must not go below (`run.z`).
#[derive(Debug, Clone)]
pub struct Run {
    /// the prims of the run
    pub prims: Vec<Value>,
    /// a depth of its own (the tab's top), or None
    pub z: Option<f64>,
}

/// `cutRuns(P, at, zs, h, p, sp, ctx)`: open runs and loops at every depth, one entry each; `at(z)` gives the runs to
/// cut at that depth.
pub fn cut_runs(
    pa: &mut Path,
    at: &dyn Fn(f64) -> Vec<Run>,
    zs: &[f64],
    h: &Heights,
    p: &Value,
    sp: &Value,
    entries: &mut f64,
) -> Result<(), PathError> {
    let mut z_from = h.top;
    for &z in zs {
        for run in at(z) {
            let first = run.prims.first().ok_or(PathError::Empty)?;
            let s = pk(first, "s");
            let zz = run.z.unwrap_or(z);
            if pa.pos.is_none() {
                pa.rapid(s[0], s[1], h.clearance);
            }
            pa.rapid_z(h.retract);
            pa.rapid(s[0], s[1], h.retract);
            let from = js::max(z_from, zz);
            pa.rapid_z(from + jv::n(p, "feedHeight"));
            enter_along(pa, &run.prims, zz, from, p, sp, entries)?;
            pa.loop_(&run.prims, zz, jv::n(sp, "feed"));
        }
        z_from = z;
    }
    if pa.pos.is_some() {
        pa.rapid_z(h.retract);
    }
    Ok(())
}

// ---------------------------------------------------------------- leads

/// `leadArcs(loop, rho, air)`: quarter-circle lead-in/out arcs on the air side (the tool's left); halves rho up to
/// three times until all their points are in the air. → `(inn, out)`.
pub fn lead_arcs(l: &[Value], rho: f64, air: &dyn Fn([f64; 2]) -> bool) -> Option<(Value, Value)> {
    let first = l.first()?;
    let last = l.last()?;
    let mut rho = rho;
    let mut k = 0;
    while k < 4 && rho > 0.01 {
        let p0 = pk(first, "s");
        let t0 = o::tangent_at(first, 0.0);
        let t1 = o::tangent_at(last, 1.0);
        let na0 = [-t0[1], t0[0]];
        let na1 = [-t1[1], t1[0]];
        let c0 = [p0[0] + rho * na0[0], p0[1] + rho * na0[1]];
        let a0 = js::atan2(p0[1] - c0[1], p0[0] - c0[0]);
        let half = std::f64::consts::PI / 2.0;
        let inn = o::arc(c0, rho, a0 - half, half, None, Some(p0));
        let c1 = [p0[0] + rho * na1[0], p0[1] + rho * na1[1]];
        let a1 = js::atan2(p0[1] - c1[1], p0[0] - c1[0]);
        let out = o::arc(c1, rho, a1, half, Some(p0), None);
        let mut pts = sample_prim(&inn, 0.01);
        pts.pop();
        pts.extend(sample_prim(&out, 0.01).into_iter().skip(1));
        if pts.iter().all(|q| air(*q)) {
            return Some((inn, out));
        }
        k += 1;
        rho /= 2.0;
    }
    None
}

/// `leadOpen(path, rho, away, ctx)`: quarter-circle lead-in and lead-out at the two ends of an open path, on the `away`
/// side of its travel (+1 left, −1 right). `Some` adds one to the JS's `ctx.info.leads`.
pub fn lead_open(path: &[Value], rho: f64, away: f64) -> Option<(Value, Value)> {
    if !(rho > 0.01) {
        return None;
    }
    let first = path.first()?;
    let last = path.last()?;
    let p0 = pk(first, "s");
    let t0 = o::tangent_at(first, 0.0);
    let p1 = pk(last, "e");
    let t1 = o::tangent_at(last, 1.0);
    let c0 = [p0[0] - t0[1] * rho * away, p0[1] + t0[0] * rho * away];
    let c1 = [p1[0] - t1[1] * rho * away, p1[1] + t1[0] * rho * away];
    let a0 = js::atan2(p0[1] - c0[1], p0[0] - c0[0]);
    let a1 = js::atan2(p1[1] - c1[1], p1[0] - c1[0]);
    let q = (std::f64::consts::PI / 2.0) * away;
    Some((o::arc(c0, rho, a0 - q, q, None, Some(p0)), o::arc(c1, rho, a1, q, Some(p1), None)))
}

/// `leadKeeper(ctx, set, from, d, insideIs, bottom)`: the air-side check of a lead or of the move back to it: at least
/// `d` from the outline, on the `inside_is` side of it (None = an open line: distance only), and nothing of the part
/// under the tool higher than the cut (or than where the path itself starts, at `from`). `loops` are the set's loops
/// (or its open chain), `inside(q)` the region test (`O.inside(loops, q)`), `height` the model's `heightAt`.
#[allow(clippy::too_many_arguments)]
pub fn lead_keeper<'a>(
    loops: &'a [Vec<Value>],
    inside: &'a dyn Fn([f64; 2]) -> bool,
    height: &'a dyn Fn(f64, f64) -> f64,
    tool_d: f64,
    from: [f64; 2],
    d: f64,
    inside_is: Option<bool>,
    bottom: f64,
) -> Box<dyn Fn(&Value) -> bool + 'a> {
    let r = tool_d / 2.0;
    let wall = move |q: [f64; 2]| {
        let v = dist_to_loops(q, loops);
        if inside_is.is_none() || Some(inside(q)) == inside_is { v } else { -v }
    };
    let floor = js::max(bottom, height_under(height, from, r)) + 1e-3;
    Box::new(move |prim: &Value| lead_clear(prim, &LeadClear::new(&wall, d, height, r, floor)))
}

/// `tryLeads(path, ctx, p, keep, sides, keepOut)`: the two leads of a path as they would be made → `[in, out]`
/// (`{prim, size, short, kind}`; None = that end has none by choice).
pub fn try_leads(
    path: &[Value],
    tool_d: f64,
    p: &Value,
    keep: &dyn Fn(&Value) -> bool,
    sides: &[f64],
    keep_out: &dyn Fn(&Value) -> bool,
) -> [Option<Value>; 2] {
    let one = |end: &str, kind_key: &str, len_key: &str, pt: [f64; 2], dir: [f64; 2], clear: &dyn Fn(&Value) -> bool| -> Option<Value> {
        let kind = if jv::truthy(p.get(kind_key)) { jv::s(p, kind_key).to_string() } else { "arc".to_string() };
        let len = match p.get(len_key) {
            None | Some(Value::Null) => LEAD_LENGTH,
            v => jv::as_num(v).unwrap_or(f64::NAN),
        };
        let size = if kind == "arc" { jv::n(p, "lead") * tool_d } else { len };
        let mut r = lead_prim(end, &kind, pt, dir, size, sides, clear)?;
        jv::set(&mut r, "kind", Value::String(kind));
        Some(r)
    };
    let (Some(first), Some(last)) = (path.first(), path.last()) else {
        return [None, None];
    };
    [
        one("in", "leadIn", "leadInLen", pk(first, "s"), o::tangent_at(first, 0.0), keep),
        one("out", "leadOut", "leadOutLen", pk(last, "e"), o::tangent_at(last, 1.0), keep_out),
    ]
}

/// `leadsFit(path, ctx, p, keep, sides)`: both leads made at their full size (or none by choice).
pub fn leads_fit(path: &[Value], tool_d: f64, p: &Value, keep: &dyn Fn(&Value) -> bool, sides: &[f64]) -> bool {
    try_leads(path, tool_d, p, keep, sides, keep).iter().all(|r| r.as_ref().is_none_or(|r| !jv::is_true(r.get("short"))))
}

/// What [`lead_ends`] decided.
#[derive(Debug, Clone)]
pub struct LeadEnds {
    /// `{inn, out}` (either may be null), or None when neither end has a lead
    pub ends: Option<Value>,
    /// the warnings the JS gave through `warnOnce`, in order (the caller says each message once)
    pub warnings: Vec<String>,
    /// the entry the JS pushed to `ctx.info.leadView` (None when `pi` was null)
    pub view: Option<Value>,
}

/// `leadEnds(path, ctx, p, keep, sides, pi, keepOut)`: the lead-in and lead-out of one path by the operation's own
/// kinds. `pi` = the path to note, or None.
pub fn lead_ends(
    path: &[Value],
    tool_d: f64,
    p: &Value,
    keep: &dyn Fn(&Value) -> bool,
    sides: &[f64],
    pi: Option<f64>,
    keep_out: &dyn Fn(&Value) -> bool,
) -> LeadEnds {
    let rs = try_leads(path, tool_d, p, keep, sides, keep_out);
    let mut warnings = Vec::new();
    let mut got: Vec<Option<Value>> = Vec::new();
    for (i, r) in rs.iter().enumerate() {
        match r {
            Some(r) if jv::is_true(r.get("short")) => {
                let has_prim = r.get("prim").is_some_and(|v| !v.is_null());
                let key = if has_prim {
                    if i == 1 { "mfg.lead.short_out" } else { "mfg.lead.short_in" }
                } else if i == 1 {
                    "mfg.lead.none_out"
                } else {
                    "mfg.lead.none_in"
                };
                warnings.push(t(key, &[("len", F::S(fmt(jv::n(r, "size"))))]));
                got.push(if has_prim { Some(r.clone()) } else { None });
            }
            Some(r) => got.push(if r.get("prim").is_some_and(|v| !v.is_null()) { Some(r.clone()) } else { None }),
            None => got.push(None),
        }
    }
    let a = got.first().cloned().flatten();
    let b = got.get(1).cloned().flatten();
    let view = pi.map(|pi| {
        let one = |r: &Option<Value>| match r {
            Some(r) => jv::obj(vec![
                ("kind", r.get("kind").cloned().unwrap_or(Value::Null)),
                ("size", jv::num(js::fixed_num(jv::n(r, "size"), 3))),
            ]),
            None => Value::Null,
        };
        jv::obj(vec![("i", jv::num(pi)), ("in", one(&a)), ("out", one(&b))])
    });
    let ends = if a.is_some() || b.is_some() {
        let prim = |r: &Option<Value>| r.as_ref().and_then(|r| r.get("prim").cloned()).unwrap_or(Value::Null);
        Some(jv::obj(vec![("inn", prim(&a)), ("out", prim(&b))]))
    } else {
        None
    };
    LeadEnds { ends, warnings, view }
}

// ---------------------------------------------------------------- tabs

/// The tabs a person placed: their centres and the width (`spec = {pts, w}`).
#[derive(Debug, Clone)]
pub struct TabSpec {
    /// tab centres
    pub pts: Vec<[f64; 2]>,
    /// tab width along the path
    pub w: f64,
}

fn zones_for(lp: &[Value], spec: &TabSpec, l: f64) -> Vec<Value> {
    let c: Vec<f64> = spec.pts.iter().map(|q| arc_of(lp, *q)).collect();
    zones_of(&c, spec.w, l)
}

/// `rampTabs(P, lp, spec, zFrom, z, need, tabTop, sp)`: down the loop from zFrom to z over `need` of path (laps of it),
/// lifting over each tab: never below the tab's top inside one.
#[allow(clippy::too_many_arguments)]
pub fn ramp_tabs(
    pa: &mut Path,
    lp: &[Value],
    spec: &TabSpec,
    z_from: f64,
    z: f64,
    need: f64,
    tab_top: f64,
    sp: &Value,
) -> Result<(), PathError> {
    let l = o::loop_length(lp);
    let zones = zones_for(lp, spec, l);
    let z_at = |u: f64| z_from + (z - z_from) * (u / need);
    let whole = (need / l).floor();
    if whole.is_nan() || whole > MAX_COUNT {
        return Err(PathError::TooMany);
    }
    let mut laps: Vec<f64> = (0..js::count(whole, 5_000_000)).map(|_| l).collect();
    let rest = need - js::f(laps.len()) * l;
    if rest > 1e-9 {
        laps.push(rest);
    }
    pa.feed_z(z_from, jv::n(sp, "plunge"))?;
    let mut acc = 0.0;
    for len in laps {
        let lap: Vec<Value> =
            if len >= l - 1e-9 { lp.to_vec() } else { o::split_at_lengths(lp, &[len]).into_iter().next().ok_or(PathError::Empty)? };
        for pc in tab_pieces(&lap, &zones) {
            let prims: Vec<Value> = jv::arr(pc.get("prims")).to_vec();
            let on_tab = jv::is_true(pc.get("onTab"));
            let pl = o::loop_length(&prims);
            let za = z_at(acc);
            let zb = z_at(acc + pl);
            acc += pl;
            if !on_tab || zb >= tab_top - 1e-9 {
                pa.ramp(&prims, za, zb, jv::n(sp, "ramp"));
                continue;
            }
            if za >= tab_top - 1e-9 {
                pa.ramp(&prims, za, tab_top, jv::n(sp, "ramp"));
            } else {
                pa.feed_z(tab_top, jv::n(sp, "plunge"))?;
                pa.loop_(&prims, tab_top, jv::n(sp, "feed"));
            }
            pa.feed_z(zb, jv::n(sp, "plunge"))?;
        }
    }
    Ok(())
}

/// What [`cut_with_tabs`] needs from the set and the operation.
#[derive(Debug, Clone)]
pub struct TabCut<'a> {
    /// the operation's `bottom` height (`h.bottom`)
    pub bottom: f64,
    /// the operation's parameters (`tabs`, `tabHeight`, `tabWidth`)
    pub params: &'a Value,
    /// `set.tabs` (None = not stated)
    pub set_tabs: Option<bool>,
    /// `set.side === 'outside'`
    pub set_outside: bool,
    /// the tool's diameter
    pub tool_d: f64,
}

/// `cutWithTabs(P, loop, z, set, h, p, tool, sp, ro, ctx, spec)`: one loop at depth z with the tabs left standing.
/// `relieved(prims, closed)` is the JS `relieved(.., ro, ctx, closed)` (the corner reliefs; identity when there are
/// none). `record` gets the tab centres the JS stored in `ctx.shared.tabs` (new ones only, 1e-6 apart).
#[allow(clippy::too_many_arguments)]
pub fn cut_with_tabs(
    pa: &mut Path,
    l: &[Value],
    z: f64,
    cut: &TabCut,
    sp: &Value,
    relieved: &dyn Fn(&[Value], bool) -> Vec<Value>,
    mut record: Option<&mut Vec<[f64; 2]>>,
    spec: Option<&TabSpec>,
) -> Result<(), PathError> {
    let p = cut.params;
    let tab_top = cut.bottom + jv::n(p, "tabHeight");
    let feed = jv::n(sp, "feed");
    let plunge = jv::n(sp, "plunge");
    let none = match spec {
        Some(s) => s.pts.is_empty(),
        None => !(jv::n(p, "tabs") > 0.0),
    };
    if none || z >= tab_top - 1e-9 || !cut.set_tabs.unwrap_or(cut.set_outside) {
        pa.loop_(&relieved(l, true), z, feed);
        return Ok(());
    }
    let mut note = |c: [f64; 2], record: &mut Option<&mut Vec<[f64; 2]>>| {
        if let Some(r) = record.as_deref_mut() {
            if !r.iter().any(|q| dist2(*q, c) < 1e-6) {
                r.push(c);
            }
        }
    };
    if let Some(spec) = spec {
        let zones = zones_for(l, spec, o::loop_length(l));
        for c in &spec.pts {
            note(*c, &mut record);
        }
        for pc in tab_pieces(l, &zones) {
            let prims: Vec<Value> = jv::arr(pc.get("prims")).to_vec();
            if jv::is_true(pc.get("onTab")) {
                pa.feed_z(tab_top, plunge)?;
                pa.loop_(&relieved(&prims, false), tab_top, feed);
                pa.feed_z(z, plunge)?;
            } else {
                pa.loop_(&relieved(&prims, false), z, feed);
            }
        }
        return Ok(());
    }
    let ll = o::loop_length(l);
    let w = jv::n(p, "tabWidth") + cut.tool_d;
    let tabs = jv::n(p, "tabs");
    if w * tabs >= ll {
        pa.loop_(&relieved(l, true), z, feed);
        return Ok(());
    }
    if tabs > MAX_COUNT {
        return Err(PathError::TooMany);
    }
    let mut cuts = Vec::new();
    let mut k = 0.0;
    while k < tabs {
        let c = ((k + 0.5) * ll) / tabs;
        cuts.push(c - w / 2.0);
        cuts.push(c + w / 2.0);
        k += 1.0;
    }
    let pieces = o::split_at_lengths(l, &cuts);
    if record.is_some() {
        let mut k = 0.0;
        while k < tabs {
            let run = o::split_at_lengths(l, &[((k + 0.5) * ll) / tabs]).into_iter().next().ok_or(PathError::Empty)?;
            let c = pk(run.last().ok_or(PathError::Empty)?, "e");
            note(c, &mut record);
            k += 1.0;
        }
    }
    for (i, pc) in pieces.iter().enumerate() {
        if pc.is_empty() {
            continue;
        }
        if i % 2 == 1 {
            pa.feed_z(tab_top, plunge)?;
            pa.loop_(&relieved(pc, false), tab_top, feed);
            pa.feed_z(z, plunge)?;
        } else {
            pa.loop_(&relieved(pc, false), z, feed);
        }
    }
    Ok(())
}
