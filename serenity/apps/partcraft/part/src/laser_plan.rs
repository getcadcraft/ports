//! laser/laser-plan.js (0.17.0) — from a job's settings and the drawing's shapes and pictures to the head's moves. The G-code and the
//! preview both read this plan, so what is previewed is what is sent.
//!
//! `plan(job, input)` reads the job (a document `Value`, as `cleanJob` leaves it) and the input `{ shapes: [{ layer, loops, closed }],
//! pictures: [{ layer, x, y, w, h, pw, ph, gray }], register?, frame?, bigFill? }` and returns a [`Plan`]; [`Plan::to_json`] writes it
//! as the JS result object. A field a layer lacks reads as `undefined` does in the JS (NaN in arithmetic, false as a flag).
//!
//! Deviations: the JS caches the rings of an offset fill on the first loop's source array (`ringCache`); the rings are made again here,
//! which gives the same values (the cache is only a saving). `unplacer` and `placer` are structs with an `at` method.

use crate::js;
use crate::jv;
use crate::laser::{TAB_LENGTH, layer_ops, s_value};
use crate::laser_geom::{self as g, Box2, LLoop, Pt};
use crate::laser_image as im;
use crate::laser_register as reg;
use crate::laser_rotary as rot;
use serde_json::{Value, json};
use std::collections::HashMap;

/// mm of blank in a line crossed by a rapid instead of a feed move.
const RAPID_GAP: f64 = 5.0;
/// `START_TOL`: mm: how near a chosen start point must lie to an outline to belong to it (MW.34).
pub const START_TOL: f64 = 0.25;

/// A limit of an offset fill: rings, points, work.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limit {
    pub rings: f64,
    pub points: f64,
    pub work: f64,
}
/// `FILL_LIMIT`: when an offset fill asks before it is made.
pub const FILL_LIMIT: Limit = Limit { rings: 2000.0, points: 150_000.0, work: 150e6 };
/// `FILL_MAX`: when it is never made.
pub const FILL_MAX: Limit = Limit { rings: 20000.0, points: 1_500_000.0, work: 2000e6 };

static NULL: Value = Value::Null;

/// One move: `{ x, y, s, start?, link?, rapid?, dwell?, lead?, join?, pass?, tab?, note?, step?, z? }`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mv {
    pub x: f64,
    pub y: f64,
    pub s: f64,
    pub start: bool,
    pub link: bool,
    pub rapid: bool,
    pub dwell: Option<f64>,
    pub lead: bool,
    pub join: bool,
    pub pass: Option<&'static str>,
    pub tab: bool,
    pub note: Option<String>,
    pub step: Option<f64>,
    pub z: Option<f64>,
}
impl Mv {
    fn start(mut self) -> Self {
        self.start = true;
        self
    }
    fn link(mut self, on: bool) -> Self {
        self.link = on;
        self
    }
    fn rapid(mut self) -> Self {
        self.rapid = true;
        self
    }
    fn dwell(mut self, d: f64) -> Self {
        self.dwell = Some(d);
        self
    }
    fn lead(mut self) -> Self {
        self.lead = true;
        self
    }
    fn join(mut self) -> Self {
        self.join = true;
        self
    }
    fn pass(mut self, p: &'static str) -> Self {
        self.pass = Some(p);
        self
    }
    fn tab(mut self, on: bool) -> Self {
        self.tab = on;
        self
    }
    fn note(mut self, n: String) -> Self {
        self.note = Some(n);
        self
    }
    fn step(mut self, k: f64) -> Self {
        self.step = Some(k);
        self
    }
    /// The move as the JS object.
    pub fn to_json(&self) -> Value {
        let mut o = jv::Obj::new();
        o.insert("x".into(), jv::num(self.x));
        o.insert("y".into(), jv::num(self.y));
        o.insert("s".into(), jv::num(self.s));
        for (k, on) in [("start", self.start), ("link", self.link), ("rapid", self.rapid)] {
            if on {
                o.insert(k.into(), Value::Bool(true));
            }
        }
        if let Some(d) = self.dwell {
            o.insert("dwell".into(), jv::num(d));
        }
        for (k, on) in [("lead", self.lead), ("join", self.join)] {
            if on {
                o.insert(k.into(), Value::Bool(true));
            }
        }
        if let Some(p) = self.pass {
            o.insert("pass".into(), json!(p));
        }
        if self.tab {
            o.insert("tab".into(), Value::Bool(true));
        }
        if let Some(n) = &self.note {
            o.insert("note".into(), json!(n));
        }
        if let Some(k) = self.step {
            o.insert("step".into(), jv::num(k));
        }
        if let Some(z) = self.z {
            o.insert("z".into(), jv::num(z));
        }
        Value::Object(o)
    }
}

/// A tab of a cut operation: `{ x, y, s, a, b (gap ends), at: [drawing x, y], placed (index in job.tabAt or -1) }`.
#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    pub p: Mv,
    pub a: Mv,
    pub b: Mv,
    pub at: [f64; 2],
    pub placed: f64,
}

/// One operation: the moves of a layer (or one of its extras) in the order the laser runs them.
#[derive(Debug, Clone, PartialEq)]
pub struct Op {
    pub layer: String,
    pub mode: String,
    pub speed: f64,
    pub power: f64,
    pub passes: f64,
    pub moves: Vec<Mv>,
    pub zs: Option<Vec<f64>>,
    pub op_no: Option<f64>,
    pub op_count: Option<f64>,
    pub pause: bool,
    pub tabs: Option<Vec<Tab>>,
    pub drawn: Option<Vec<Vec<Mv>>>,
}

/// `stats`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stats {
    pub burn: f64,
    pub travel: f64,
    pub time: f64,
    pub paths: f64,
    pub moves: f64,
    pub passes: f64,
    pub rotary: Option<rot::RotaryStats>,
    pub z_low_high: Option<(f64, f64)>,
}

/// `place`: `{ dx, dy, turn, cx, cy }`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub dx: f64,
    pub dy: f64,
    pub turn: f64,
    pub cx: f64,
    pub cy: f64,
}

/// What `plan` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub ops: Vec<Op>,
    pub bounds: Option<Box2>,
    pub origin: Pt,
    pub stats: Stats,
    pub warnings: Vec<Value>,
    pub place: Option<Place>,
    pub register: Option<Value>,
}

fn box_json(b: &Box2) -> Value {
    jv::obj(vec![("x0", jv::num(b.x0)), ("y0", jv::num(b.y0)), ("x1", jv::num(b.x1)), ("y1", jv::num(b.y1))])
}
impl Plan {
    /// The JS result object.
    pub fn to_json(&self) -> Value {
        let ops: Vec<Value> = self.ops.iter().map(op_json).collect();
        let mut st = jv::Obj::new();
        for (k, v) in [
            ("burn", self.stats.burn),
            ("travel", self.stats.travel),
            ("time", self.stats.time),
            ("paths", self.stats.paths),
            ("moves", self.stats.moves),
            ("passes", self.stats.passes),
        ] {
            st.insert(k.into(), jv::num(v));
        }
        if let Some(r) = &self.stats.rotary {
            st.insert(
                "rotary".into(),
                jv::obj(vec![
                    ("k", jv::num(r.k)),
                    ("circumference", jv::num(r.circumference)),
                    ("covered", jv::num(r.covered)),
                    ("degrees", jv::num(r.degrees)),
                    ("wraps", Value::Bool(r.wraps)),
                ]),
            );
        }
        if let Some((lo, hi)) = self.stats.z_low_high {
            st.insert("zLow".into(), jv::num(lo));
            st.insert("zHigh".into(), jv::num(hi));
        }
        let mut o = jv::Obj::new();
        o.insert("ops".into(), Value::Array(ops));
        o.insert("bounds".into(), self.bounds.as_ref().map_or(Value::Null, box_json));
        o.insert("origin".into(), jv::obj(vec![("x", jv::num(self.origin.x)), ("y", jv::num(self.origin.y))]));
        o.insert("stats".into(), Value::Object(st));
        o.insert("warnings".into(), Value::Array(self.warnings.clone()));
        if let Some(p) = &self.place {
            o.insert(
                "place".into(),
                jv::obj(vec![
                    ("dx", jv::num(p.dx)),
                    ("dy", jv::num(p.dy)),
                    ("turn", jv::num(p.turn)),
                    ("cx", jv::num(p.cx)),
                    ("cy", jv::num(p.cy)),
                ]),
            );
        }
        if let Some(r) = &self.register {
            o.insert("register".into(), r.clone());
        }
        Value::Object(o)
    }
}
fn op_json(op: &Op) -> Value {
    let mut o = jv::Obj::new();
    o.insert("layer".into(), json!(op.layer));
    o.insert("mode".into(), json!(op.mode));
    o.insert("speed".into(), jv::num(op.speed));
    o.insert("power".into(), jv::num(op.power));
    o.insert("passes".into(), jv::num(op.passes));
    o.insert("moves".into(), Value::Array(op.moves.iter().map(Mv::to_json).collect()));
    if let Some(z) = &op.zs {
        o.insert("zs".into(), jv::nums(z));
    }
    if let (Some(n), Some(c)) = (op.op_no, op.op_count) {
        o.insert("opNo".into(), jv::num(n));
        o.insert("opCount".into(), jv::num(c));
    }
    if op.pause {
        o.insert("pause".into(), Value::Bool(true));
    }
    if let Some(t) = &op.tabs {
        let list: Vec<Value> = t
            .iter()
            .map(|t| {
                let mut v = t.p.to_json();
                jv::set(&mut v, "a", t.a.to_json());
                jv::set(&mut v, "b", t.b.to_json());
                jv::set(&mut v, "at", jv::nums(&t.at));
                jv::set(&mut v, "placed", jv::num(t.placed));
                v
            })
            .collect();
        o.insert("tabs".into(), Value::Array(list));
    }
    if let Some(d) = &op.drawn {
        o.insert("drawn".into(), Value::Array(d.iter().map(|q| Value::Array(q.iter().map(Mv::to_json).collect())).collect()));
    }
    Value::Object(o)
}

// ---------------------------------------------------------------- reading the document

fn at_i<T: Copy + Default>(v: &[T], i: usize) -> T {
    v.get(i).copied().unwrap_or_default()
}
fn truthy(v: &Value, k: &str) -> bool {
    jv::truthy(v.get(k))
}
fn num_or0(v: Option<&Value>) -> f64 {
    let x = jv::as_num(v).unwrap_or(0.0);
    if x.is_nan() { 0.0 } else { x }
}
fn pt_of(v: &Value) -> Pt {
    Pt { x: jv::n(v, "x"), y: jv::n(v, "y"), b: num_or0(v.get("b")) }
}
fn path_of(v: &Value) -> Vec<Pt> {
    jv::arr(Some(v)).iter().map(pt_of).collect()
}
fn pt2_of(v: Option<&Value>) -> [f64; 2] {
    let a = jv::arr(v);
    [jv::as_num(a.first()).unwrap_or(f64::NAN), jv::as_num(a.get(1)).unwrap_or(f64::NAN)]
}
fn lp(pts: &[Pt], closed: bool) -> LLoop {
    LLoop { pts: pts.to_vec(), closed, fixed: false }
}
fn cmp_num(a: f64, b: f64) -> std::cmp::Ordering {
    a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
}

#[derive(Debug, Clone)]
struct PLoop {
    pts: Vec<Pt>,
    closed: bool,
    src: Vec<Pt>,
}
#[derive(Debug, Clone)]
struct Item {
    layer: String,
    loops: Vec<PLoop>,
}
#[derive(Debug, Clone)]
struct Pic {
    layer: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    pw: usize,
    ph: usize,
    gray: Vec<f64>,
}
#[derive(Debug, Clone)]
struct Hand {
    at: [f64; 2],
    off: bool,
    i: f64,
}
#[derive(Debug, Clone)]
struct PPath {
    pts: Vec<Pt>,
    closed: bool,
    depth: f64,
    drawn: Option<Vec<Pt>>,
    chosen: bool,
    fixed: bool,
    by_hand: Vec<Hand>,
}
impl PPath {
    fn plain(pts: Vec<Pt>, closed: bool) -> Self {
        PPath { pts, closed, depth: 0.0, drawn: None, chosen: false, fixed: false, by_hand: Vec::new() }
    }
    fn lloop(&self) -> LLoop {
        LLoop { pts: self.pts.clone(), closed: self.closed, fixed: self.fixed }
    }
}
struct KerfRes {
    key: String,
    paths: Vec<PPath>,
    drawn: Vec<Vec<Pt>>,
    gone: usize,
    open: usize,
}

/// `M(x, y, s, extra)`: a move in machine coordinates (the origin taken off).
#[derive(Clone, Copy)]
struct Mm {
    ox: f64,
    oy: f64,
}
impl Mm {
    fn m(&self, x: f64, y: f64, s: f64) -> Mv {
        Mv { x: x - self.ox, y: y - self.oy, s, ..Mv::default() }
    }
}

// ---------------------------------------------------------------- placer

/// `placer({ dx, dy, turn, cx, cy })`: the machine point of the job as drawn → where the placed job has it. Quarter turns are exact.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placer {
    dx: f64,
    dy: f64,
    t: f64,
    cx: f64,
    cy: f64,
    c: f64,
    s: f64,
}
/// `placer`.
pub fn placer(dx: f64, dy: f64, turn: f64, cx: f64, cy: f64) -> Placer {
    let t = ((turn % 360.0) + 360.0) % 360.0;
    let (c, s) = if t == 0.0 {
        (1.0, 0.0)
    } else if t == 90.0 {
        (0.0, 1.0)
    } else if t == 180.0 {
        (-1.0, 0.0)
    } else if t == 270.0 {
        (0.0, -1.0)
    } else {
        (js::cos(t * std::f64::consts::PI / 180.0), js::sin(t * std::f64::consts::PI / 180.0))
    };
    Placer { dx, dy, t, cx, cy, c, s }
}
impl Placer {
    /// The placed point.
    pub fn at(&self, x: f64, y: f64) -> Pt {
        if self.t == 0.0 {
            Pt::new(x + self.dx, y + self.dy)
        } else {
            Pt::new(
                self.cx + (x - self.cx) * self.c - (y - self.cy) * self.s + self.dx,
                self.cy + (x - self.cx) * self.s + (y - self.cy) * self.c + self.dy,
            )
        }
    }
}
/// `unplacer`: the way back: a placed machine point → the point of the job as drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Unplacer {
    dx: f64,
    dy: f64,
    back: Placer,
}
/// `unplacer({ dx, dy, turn, cx, cy })`.
pub fn unplacer(dx: f64, dy: f64, turn: f64, cx: f64, cy: f64) -> Unplacer {
    Unplacer { dx, dy, back: placer(0.0, 0.0, -turn, cx, cy) }
}
impl Unplacer {
    /// The point of the job as drawn.
    pub fn at(&self, x: f64, y: f64) -> Pt {
        self.back.at(x - self.dx, y - self.dy)
    }
}

// ---------------------------------------------------------------- the pieces

/// `lineUp(job, input, warnings)`: the two-mark fit of this job and these places, or None (with the reason pushed to `warnings`).
fn line_up(job: &Value, input: &Value, warnings: &mut Vec<Value>) -> Option<(reg::Fit, Value)> {
    let r = job.get("register").filter(|v| jv::truthy(Some(v)))?;
    let machine = job.get("machine").unwrap_or(&NULL);
    if truthy(machine, "rotary") {
        warnings.push(json!({"code": "register-rotary"}));
        return None;
    }
    let pair = |v: Option<&Value>| -> Option<[f64; 2]> {
        let a = v?.as_array()?;
        if a.len() != 2 {
            return None;
        }
        let (x, y) = (jv::finite(a.first())?, jv::finite(a.get(1))?);
        Some([x, y])
    };
    let q = input.get("register").filter(|v| jv::truthy(Some(v)));
    let places = q.and_then(|q| Some((pair(q.get("b1"))?, pair(q.get("b2"))?)));
    let given = places.is_some();
    let (a1, a2) = (pt2_of(r.get("a1")), pt2_of(r.get("a2")));
    let drawn = js::hypot2(a2[0] - a1[0], a2[1] - a1[1]);
    if !(drawn >= reg::MIN_DRAWN) {
        let mut w = json!({"code": "register-close", "n": (drawn * 100.0).floor() / 100.0});
        if given {
            jv::set(&mut w, "stop", Value::Bool(true));
        }
        warnings.push(w);
        return None;
    }
    let Some((b1, b2)) = places else {
        warnings.push(json!({"code": "register-off"}));
        return None;
    };
    let scale = truthy(r, "scale");
    match reg::register_fit(a1, a2, b1, b2, scale) {
        reg::FitResult::Ok(f) => {
            let v = jv::obj(vec![
                ("ok", Value::Bool(true)),
                ("angle", jv::num(f.angle)),
                ("drawn", jv::num(f.drawn)),
                ("measured", jv::num(f.measured)),
                ("percent", jv::num(f.percent)),
                ("s", jv::num(f.s)),
                ("a1", jv::nums(&f.a1)),
                ("a2", jv::nums(&f.a2)),
                ("b1", jv::nums(&f.b1)),
                ("b2", jv::nums(&f.b2)),
            ]);
            let mut v = v;
            if let Some(sc) = r.get("scale") {
                jv::set(&mut v, "scale", sc.clone());
            }
            Some((f, v))
        }
        reg::FitResult::No { .. } => {
            warnings.push(json!({"code": "register-same", "stop": true}));
            None
        }
    }
}

/// `runPath(moves, seq, gaps, S, M)`: the moves along a path from `seq[0]` (already reached), with the laser off inside the gaps.
fn run_path(moves: &mut Vec<Mv>, seq: &[Pt], gaps: Option<&[Gap]>, s: f64, mm: Mm) {
    let Some(gaps) = gaps else {
        for p in seq.iter().skip(1) {
            moves.push(mm.m(p.x, p.y, s));
        }
        return;
    };
    let (mut done, mut k, mut in_gap) = (0.0, 0usize, false);
    for i in 0..seq.len().saturating_sub(1) {
        let (a, b) = (at_i(seq, i), at_i(seq, i + 1));
        let len = js::hypot2(b.x - a.x, b.y - a.y);
        while k < gaps.len() {
            let gp = gaps.get(k).copied().unwrap_or(Gap { from: f64::NAN, to: f64::NAN, c: f64::NAN, placed: -1.0 });
            let mark = if in_gap { gp.to } else { gp.from };
            if mark > done + len + 1e-9 {
                break;
            }
            let f = if len > 0.0 { js::max(0.0, js::min(1.0, (mark - done) / len)) } else { 0.0 };
            moves.push(mm.m(a.x + (b.x - a.x) * f, a.y + (b.y - a.y) * f, if in_gap { 0.0 } else { s }).tab(in_gap));
            if in_gap {
                k += 1;
            }
            in_gap = !in_gap;
        }
        moves.push(mm.m(b.x, b.y, if in_gap { 0.0 } else { s }).tab(in_gap));
        done += len;
    }
}

#[derive(Debug, Clone, Copy)]
struct Gap {
    from: f64,
    to: f64,
    c: f64,
    placed: f64,
}

/// `tabPlan(p, l)`: where the gaps of a closed path go. Even spacing from its start, moved off corners and the start; then the ones
/// placed by hand. → (gaps, short)
fn tab_plan(p: &PPath, l: &Value) -> (Vec<Gap>, bool) {
    let tabs = l.get("tabs").filter(|v| jv::truthy(Some(v)));
    let len = tabs.map(|t| jv::n(t, "length")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(TAB_LENGTH);
    let count = tabs.map(|t| jv::n(t, "count")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(0.0);
    let tl = g::length(&p.pts, true);
    let half = len / 2.0;
    let reach = len + half;
    let overcut = num_or0(l.get("overcut"));
    let kerf_n = jv::n(l, "kerf");
    let mut blocked = vec![g::Blocked { s: 0.0, before: reach, after: reach + overcut }];
    for c in g::corners(p.drawn.as_deref().unwrap_or(&p.pts), 30.0) {
        let slack = if kerf_n > 0.0 && jv::s(l, "kerfSide") != "none" { kerf_n / 2.0 * c.turn } else { 0.0 };
        blocked.push(g::Blocked { s: g::along_loop(&p.pts, Pt::new(c.x, c.y)), before: reach + slack, after: reach + slack });
    }
    let mut gaps: Vec<Gap> = Vec::new();
    let mut short = false;
    let mut put = |want: f64, placed: f64, blocked: &mut Vec<g::Blocked>, short: &mut bool| -> Option<Gap> {
        let c = g::free_place(want, tl, blocked);
        match c {
            Some(c) if !(c < half || c > tl - half) => {
                blocked.push(g::Blocked { s: c, before: 2.0 * len, after: 2.0 * len });
                Some(Gap { from: c - half, to: c + half, c, placed })
            }
            _ => {
                *short = true;
                None
            }
        }
    };
    let mut n = count;
    if n > 0.0 && tl < 4.0 * n * len {
        n = (tl / (4.0 * len)).floor();
        short = true;
    }
    let mut off: Vec<f64> = p.by_hand.iter().filter(|q| q.off).map(|q| g::along_loop(&p.pts, Pt::new(q.at[0], q.at[1]))).collect();
    let mut i = 0.0;
    while i < n {
        let gp = put((i + 0.5) * tl / n, -1.0, &mut blocked, &mut short);
        i += 1.0;
        let Some(gp) = gp else { continue };
        let kerf0 = num_or0(l.get("kerf"));
        let taken = off.iter().position(|s| js::min((s - gp.c).abs(), tl - (s - gp.c).abs()) <= len + kerf0);
        if let Some(t) = taken {
            off.remove(t);
        } else {
            gaps.push(gp);
        }
    }
    for q in p.by_hand.iter().filter(|q| !q.off) {
        if let Some(gp) = put(g::along_loop(&p.pts, Pt::new(q.at[0], q.at[1])), q.i, &mut blocked, &mut short) {
            gaps.push(gp);
        }
    }
    gaps.sort_by(|a, b| cmp_num(a.from, b.from));
    (gaps, short)
}

/// `offsetPaths(loops, o, tol)`: the cut paths of a layer's loops with a kerf: each closed loop moved half the kerf into the scrap.
fn offset_paths(loops: &[PLoop], o: &Value, tol: f64) -> (Vec<PPath>, Vec<Vec<Pt>>, usize, usize) {
    let closed: Vec<&PLoop> = loops.iter().filter(|l| l.closed).collect();
    let side = if truthy(o, "kerfSide") { jv::s(o, "kerfSide") } else { "auto" };
    let fine = js::min(tol, 0.002);
    let exact: Vec<Vec<Pt>> = closed
        .iter()
        .map(|l| if l.src.iter().any(|q| q.b != 0.0 && !q.b.is_nan()) { g::flatten(&l.src, true, fine) } else { l.pts.clone() })
        .collect();
    let d = g::depths(&exact);
    let mut paths: Vec<PPath> = Vec::new();
    let (mut gone, mut open) = (0usize, 0usize);
    let kerf = jv::n(o, "kerf");
    for (i, pts) in exact.iter().enumerate() {
        let di = at_i(&d, i);
        let outward = side == "outside" || (side == "auto" && di % 2 == 0);
        let sign = nz_sign(g::area(pts));
        let ccw: Vec<Pt> = if sign > 0.0 { pts.clone() } else { pts.iter().rev().copied().collect() };
        let both = g::loops_cross(std::slice::from_ref(pts));
        let got = g::offset_loops(&[ccw], (if outward { -1.0 } else { 1.0 }) * kerf / 2.0, fine, both, None);
        if got.is_empty() {
            gone += 1;
            continue;
        }
        for q in got {
            let keep = nz_sign(g::area(&q)) == sign;
            let qp: Vec<Pt> = if keep { q } else { q.into_iter().rev().collect() };
            let mut p = PPath::plain(qp, true);
            p.depth = di as f64;
            p.drawn = Some(pts.clone());
            paths.push(p);
        }
    }
    for l in loops.iter().filter(|l| !l.closed) {
        open += 1;
        paths.push(PPath::plain(l.pts.clone(), false));
    }
    let drawn: Vec<Vec<Pt>> = exact
        .iter()
        .map(|p| {
            let mut v = p.clone();
            if let Some(f) = p.first() {
                v.push(*f);
            }
            v
        })
        .collect();
    (paths, drawn, gone, open)
}
/// `Math.sign(x) || 1`.
fn nz_sign(x: f64) -> f64 {
    let s = js::sign(x);
    if s == 0.0 || s.is_nan() { 1.0 } else { s }
}

/// `kerfOf(name, o)`: the memoised offset paths of a layer's cut operation with a kerf (an index into the cache), or None.
fn kerf_of(cache: &mut Vec<KerfRes>, items: &[Item], name: &str, o: &Value, tol: f64) -> Option<usize> {
    let kerf = jv::n(o, "kerf");
    if !(jv::s(o, "mode") == "cut" && kerf > 0.0 && jv::s(o, "kerfSide") != "none") {
        return None;
    }
    let side = if truthy(o, "kerfSide") { jv::s(o, "kerfSide") } else { "auto" };
    let key = format!("{name}\n{} {side}", js::num_str(kerf));
    if let Some(i) = cache.iter().position(|k| k.key == key) {
        return Some(i);
    }
    let loops: Vec<PLoop> = items.iter().filter(|it| it.layer == name).flat_map(|it| it.loops.iter().cloned()).collect();
    let (paths, drawn, gone, open) = offset_paths(&loops, o, tol);
    cache.push(KerfRes { key, paths, drawn, gone, open });
    Some(cache.len().saturating_sub(1))
}

/// A ring of an offset fill.
#[derive(Debug, Clone)]
struct Ring {
    pts: Vec<Pt>,
    level: i64,
}
/// `fillRings(loops, interval, tol, limit, used)`: the rings of one closed shape, one list per part; None when `limit` is passed
/// (`used` adds up over a layer).
fn fill_rings(loops: &[PLoop], interval: f64, tol: f64, limit: Limit, used: &mut Limit) -> Option<Vec<Vec<Ring>>> {
    let mut meter = 0.0;
    let mut parts: Vec<Vec<Ring>> = Vec::new();
    let (mut rings, mut points) = (0.0, 0.0);
    let polys: Vec<Vec<Pt>> = loops.iter().map(|l| l.pts.clone()).collect();
    for part in g::region_parts(&polys) {
        let mut list: Vec<Ring> = Vec::new();
        let mut k = 0i64;
        loop {
            let got =
                g::offset_loops(&part.loops, (k as f64 + 0.5) * interval, js::min(tol, interval / 4.0), part.both_sides, Some(&mut meter));
            if got.is_empty() {
                break;
            }
            for pts in got {
                rings += 1.0;
                points += pts.len() as f64;
                list.push(Ring { pts, level: k });
            }
            if used.rings + rings > limit.rings || used.points + points > limit.points || used.work + meter > limit.work {
                return None;
            }
            k += 1;
        }
        if !list.is_empty() {
            parts.push(list);
        }
    }
    used.rings += rings;
    used.points += points;
    used.work += meter;
    if used.rings > limit.rings || used.points > limit.points || used.work > limit.work { None } else { Some(parts) }
}

/// `ringMoves(moves, parts, S, M, head)`: rings → moves: the nearest part next; within a part the deepest rings first. Returns the new head.
fn ring_moves(moves: &mut Vec<Mv>, parts: &[Vec<Ring>], s: f64, mm: Mm, head: Pt) -> Pt {
    let mut head = head;
    let mut left: Vec<&Vec<Ring>> = parts.iter().collect();
    while !left.is_empty() {
        let (mut bi, mut bd) = (0usize, f64::INFINITY);
        for (i, list) in left.iter().enumerate() {
            let q = list.first().and_then(|r| r.pts.first()).copied().unwrap_or_default();
            let d = js::hypot2(q.x - head.x, q.y - head.y);
            if d < bd {
                bd = d;
                bi = i;
            }
        }
        let list = left.remove(bi);
        let mut k = list.last().map_or(0, |r| r.level);
        while k >= 0 {
            let at_level: Vec<LLoop> = list.iter().filter(|r| r.level == k).map(|r| lp(&r.pts, true)).collect();
            for p in g::order_paths(&at_level, head) {
                let p0 = at_i(&p.pts, 0);
                moves.push(mm.m(p0.x, p0.y, 0.0).start());
                let mut seq = p.pts.clone();
                seq.push(p0);
                run_path(moves, &seq, None, s, mm);
                head = p0;
            }
            k -= 1;
        }
    }
    head
}

/// `orderShapes(items, head)`: shapes of a fill layer in nearest-neighbour order of their bounding boxes' lower left corners.
fn order_shapes<'a>(items: &[&'a Item], head: Pt) -> Vec<&'a Item> {
    let mut left: Vec<&Item> = items.to_vec();
    let mut out = Vec::new();
    let mut h = head;
    let corner = |it: &Item| g::bounds(it.loops.first().map(|l| l.pts.as_slice()).unwrap_or(&[]));
    while !left.is_empty() {
        let (mut bi, mut bd) = (0usize, f64::INFINITY);
        for (i, it) in left.iter().enumerate() {
            let b = corner(it);
            let d = js::hypot2(b.x0 - h.x, b.y0 - h.y);
            if d < bd {
                bd = d;
                bi = i;
            }
        }
        let it = left.remove(bi);
        out.push(it);
        let b = corner(it);
        h = Pt::new(b.x0, b.y0);
    }
    out
}

/// `scanMoves(moves, lines, angle, l, S, M, head)`: scan lines (rotated frame) → moves in drawing coordinates, boustrophedon when
/// bidirectional. Returns the new head position.
fn scan_moves(moves: &mut Vec<Mv>, lines: &[g::Scan], angle: f64, l: &Value, s: f64, mm: Mm, head: Pt) -> Pt {
    let mut head = head;
    let (mut dir, mut prev): (f64, Option<Pt>) = (1.0, None);
    let os = jv::n(l, "overscan");
    let bidir = truthy(l, "bidirectional");
    for line in lines {
        let spans: Vec<[f64; 2]> = if dir > 0.0 { line.spans.clone() } else { line.spans.iter().rev().map(|[a, b]| [*b, *a]).collect() };
        let first = spans.first().map_or(f64::NAN, |s| s[0]);
        let last = spans.last().map_or(f64::NAN, |s| s[1]);
        let pp = |x: f64| g::unrotate(Pt::new(x, line.y), angle);
        let (a, a2) = (pp(first - dir * os), pp(first));
        let link = bidir && prev.is_some_and(|p| js::hypot2(a.x - p.x, a.y - p.y) <= RAPID_GAP);
        moves.push(mm.m(a.x, a.y, 0.0).start().link(link));
        if os > 0.0 {
            moves.push(mm.m(a2.x, a2.y, 0.0));
        }
        for (i, sp) in spans.iter().enumerate() {
            let (pa, pb) = (pp(sp[0]), pp(sp[1]));
            if i > 0 {
                let pg = pp(spans.get(i - 1).map_or(f64::NAN, |q| q[1]));
                if js::hypot2(pa.x - pg.x, pa.y - pg.y) >= RAPID_GAP {
                    moves.push(mm.m(pa.x, pa.y, 0.0).rapid());
                } else {
                    moves.push(mm.m(pa.x, pa.y, 0.0));
                }
            }
            moves.push(mm.m(pb.x, pb.y, s));
        }
        let e = pp(last + dir * os);
        if os > 0.0 {
            moves.push(mm.m(e.x, e.y, 0.0));
        }
        let pv = if os > 0.0 { e } else { pp(last) };
        prev = Some(pv);
        head = pv;
        if bidir {
            dir = -dir;
        }
    }
    head
}

/// `burnLevels(...)`: the rows of burn levels as moves (boustrophedon when bidirectional); `step` > 0 tags each move with its depth
/// step (MW.50, for the preview).
#[allow(clippy::too_many_arguments)]
fn burn_levels(
    moves: &mut Vec<Mv>,
    pic: &Pic,
    l: &Value,
    lev: &[u8],
    cols: usize,
    rows: usize,
    dx: f64,
    dy: f64,
    s_of: &dyn Fn(u8) -> f64,
    mm: Mm,
    head: Pt,
    step: f64,
) -> Pt {
    let mut head = head;
    let tagged = step != 0.0;
    let st = |m: Mv| if tagged { m.step(step) } else { m };
    let (mut dir, mut prev): (f64, Option<Pt>) = (1.0, None);
    let os = jv::n(l, "overscan");
    let bidir = truthy(l, "bidirectional");
    let skip_gap = jv::n(l, "skipGap");
    for r in 0..rows {
        let burn: Vec<(usize, usize, u8)> = im::runs(lev, cols, rows, r).into_iter().filter(|q| q.2 > 0).collect();
        if burn.is_empty() {
            continue;
        }
        let y = pic.y + pic.h - (r as f64 + 0.5) * dy;
        let list: Vec<(usize, usize, u8)> = if dir > 0.0 { burn } else { burn.into_iter().rev().collect() };
        let seg = |q: &(usize, usize, u8)| {
            if dir > 0.0 { (pic.x + q.0 as f64 * dx, pic.x + q.1 as f64 * dx) } else { (pic.x + q.1 as f64 * dx, pic.x + q.0 as f64 * dx) }
        };
        let f0 = list.first().map_or(f64::NAN, |q| seg(q).0);
        let l1 = list.last().map_or(f64::NAN, |q| seg(q).1);
        let link = bidir && prev.is_some_and(|p| js::hypot2(f0 - dir * os - p.x, y - p.y) <= RAPID_GAP);
        moves.push(st(mm.m(f0 - dir * os, y, 0.0).start().link(link)));
        if os > 0.0 {
            moves.push(st(mm.m(f0, y, 0.0)));
        }
        let mut at = f0;
        for q in &list {
            let (xa, xb) = seg(q);
            if (xa - at).abs() > 1e-9 {
                let m = mm.m(xa, y, 0.0);
                moves.push(st(if (xa - at).abs() >= skip_gap && skip_gap > 0.0 { m.rapid() } else { m }));
            }
            moves.push(st(mm.m(xb, y, s_of(q.2))));
            at = xb;
        }
        if os > 0.0 {
            moves.push(st(mm.m(l1 + dir * os, y, 0.0)));
        }
        let pv = Pt::new(l1 + dir * os, y);
        prev = Some(pv);
        head = pv;
        if bidir {
            dir = -dir;
        }
    }
    head
}

struct MaskArg<'a> {
    loops: &'a [Vec<Pt>],
    side: &'a str,
    feather: f64,
}

/// `imageMoves(moves, pic, l, machine, M, head, mask, warnings)`.
#[allow(clippy::too_many_arguments)]
fn image_moves(
    moves: &mut Vec<Mv>,
    pic: &Pic,
    l: &Value,
    machine: &Value,
    mm: Mm,
    head: Pt,
    mask: Option<MaskArg>,
    warnings: &mut Vec<Value>,
) -> Pt {
    let mut head = head;
    let interval = jv::n(l, "interval");
    let cols = js::max(1.0, js::round(pic.w / interval)) as usize;
    let rows = js::max(1.0, js::round(pic.h / interval)) as usize;
    let mut vals: Vec<f32> = im::resample(&pic.gray, pic.pw, pic.ph, cols, rows);
    let mut cov: Option<Vec<f32>> = None;
    if let Some(m) = &mask {
        let pts: Vec<Vec<(f64, f64)>> = m.loops.iter().map(|p| p.iter().map(|q| (q.x, q.y)).collect()).collect();
        cov = Some(im::coverage(
            &pts,
            im::Box4 { x0: pic.x, y0: pic.y, x1: pic.x + pic.w, y1: pic.y + pic.h },
            cols,
            rows,
            m.side,
            m.feather,
        ));
    }
    let feather = mask.as_ref().map_or(0.0, |m| m.feather);
    if let (Some(c), true) = (&cov, feather > 0.0) {
        let nb: f64 = if truthy(l, "invert") { 0.0 } else { 255.0 };
        for (i, v) in vals.iter_mut().enumerate() {
            *v = (nb + (f64::from(*v) - nb) * f64::from(c.get(i).copied().unwrap_or(f32::NAN))) as f32;
        }
    }
    let (dx, dy) = (pic.w / cols as f64, pic.h / rows as f64);
    let edge: Option<Vec<f32>> =
        cov.as_ref().map(|c| if feather > 0.0 { c.iter().map(|v| if *v > 0.0 { 1.0 } else { 0.0 }).collect() } else { c.clone() });
    let vals64: Vec<f64> = vals.iter().map(|v| f64::from(*v)).collect();
    let passes = jv::n(l, "passes");
    if truthy(l, "depth") {
        let depth = l.get("depth").unwrap_or(&NULL);
        let n = jv::n(depth, "steps");
        let masks = im::depth_steps(&vals64, cols, rows, n, jv::s(depth, "deep"), jv::n(l, "gamma"), truthy(l, "invert"));
        let (mut skipped, mut burnt) = (0.0, 0.0);
        let mut k = 1.0;
        while k <= n {
            let mut lev: Vec<u8> =
                masks.get(k as usize - 1).map(|m| m.iter().map(|v| if *v != 0 { 255 } else { 0 }).collect()).unwrap_or_default();
            if let Some(e) = &edge {
                lev = im::mask_levels(&lev, cols, rows, e);
            }
            if !lev.iter().any(|v| *v > 0) {
                skipped += 1.0;
                moves.push(
                    mm.m(head.x, head.y, 0.0)
                        .note(format!("depth step {} of {} skipped: nothing to burn", js::num_str(k), js::num_str(n)))
                        .step(k),
                );
                k += 1.0;
                continue;
            }
            let (p0, p1) = (jv::n(depth, "power0"), jv::n(depth, "power1"));
            let pct = if n > 1.0 { p0 + (p1 - p0) * (k - 1.0) / (n - 1.0) } else { p0 };
            let mut pass = 0.0;
            while pass < passes {
                if burnt > 0.0 && pass == 0.0 && jv::n(depth, "pause") > 0.0 {
                    moves.push(mm.m(head.x, head.y, 0.0).dwell(jv::n(depth, "pause")).step(k));
                }
                let more = if passes > 1.0 { format!(", pass {}", js::num_str(pass + 1.0)) } else { String::new() };
                moves.push(mm.m(head.x, head.y, 0.0).note(format!("depth step {} of {}{more}", js::num_str(k), js::num_str(n))).step(k));
                let sv = s_value(machine, pct);
                head = burn_levels(moves, pic, l, &lev, cols, rows, dx, dy, &|_| sv, mm, head, k);
                pass += 1.0;
            }
            burnt += 1.0;
            k += 1.0;
        }
        if skipped > 0.0 {
            warnings.push(json!({"code": "depth-step-empty", "layer": jv::s(l, "name"), "n": skipped}));
        }
        return head;
    }
    let o = im::DitherOpts {
        method: jv::s(l, "dither").to_string(),
        threshold: jv::n(l, "threshold"),
        gamma: jv::n(l, "gamma"),
        invert: truthy(l, "invert"),
        levels: jv::n(l, "levels"),
        dx,
        dy,
        lpi: jv::as_num(l.get("lpi")),
        screen_angle: jv::as_num(l.get("screenAngle")).unwrap_or(im::SCREEN_ANGLE),
        spot: if l.get("spot").is_some() { jv::s(l, "spot").to_string() } else { "dot".into() },
    };
    let mut lev = im::dither(&vals64, cols, rows, &o);
    if let Some(e) = &edge {
        lev = im::mask_levels(&lev, cols, rows, e);
    }
    let (minp, power) = (jv::n(l, "minPower"), jv::n(l, "power"));
    burn_levels(
        moves,
        pic,
        l,
        &lev,
        cols,
        rows,
        dx,
        dy,
        &|level| s_value(machine, minp + (power - minp) * f64::from(level) / 255.0),
        mm,
        head,
        0.0,
    )
}

/// `fancyPath(p, l, S, M, tol, everyLoop, gaps)`: one cut or score path with the layer's starts and ends: rapid to the lead start,
/// pierce dwell, lead-in, the outline (perforated when perf is set), overcut, lead-out. → (moves, head, skipped)
#[allow(clippy::too_many_arguments)]
fn fancy_path(p: &PPath, l: &Value, s: f64, mm: Mm, tol: f64, every: &[LLoop], gaps: Option<&[Gap]>) -> (Vec<Mv>, Pt, bool) {
    let pts = &p.pts;
    let mut moves: Vec<Mv> = Vec::new();
    let multi = jv::n(l, "passes") > 1.0;
    let p0 = at_i(pts, 0);
    let mut seq = pts.clone();
    if p.closed {
        seq.push(p0);
    }
    let mut skipped = false;
    let (mut lin, mut lout, mut over): (Vec<Pt>, Vec<Pt>, Vec<Pt>) = (Vec::new(), Vec::new(), Vec::new());
    let perf = l.get("perf").filter(|v| jv::truthy(Some(v)));
    if p.closed && perf.is_none() {
        let t0 = g::smooth_start_tangent(pts);
        let sgn = nz_sign(g::area(pts));
        let depth = p.depth;
        let n0 = g::scrap_normal(t0, sgn, depth);
        let overcut = jv::n(l, "overcut");
        let oc = if overcut > 0.0 { Some(g::walk_loop(pts, overcut)) } else { None };
        if let Some(w) = &oc {
            over = w.pts.clone();
        }
        let end_at = match &oc {
            Some(w) if !w.pts.is_empty() => at_i(&w.pts, w.pts.len() - 1),
            _ => p0,
        };
        let t1 = oc.as_ref().and_then(|w| w.tangent).unwrap_or(t0);
        let n1 = g::scrap_normal(t1, sgn, depth);
        let graze = |kind: &str, length: f64| (if kind == "arc" { 4.0 * (tol * length).sqrt() } else { 0.0 }) + 1e-6;
        let region_ok = |c: &[Pt], at: Pt, nn: Pt| {
            let base = g::holders(Pt::new(at.x + nn.x * 1e-3, at.y + nn.y * 1e-3), every);
            c.iter().all(|q| g::holders(*q, every) == base)
        };
        if let Some(li) = l.get("leadIn").filter(|v| jv::truthy(Some(v))) {
            let (kind, length) = (jv::s(li, "kind"), jv::n(li, "length"));
            let c = g::lead_points(p0, t0, n0, kind, length, false, tol);
            let mut cc = c.clone();
            cc.push(p0);
            if !c.is_empty() && (!region_ok(&c, p0, n0) || g::crosses_loops(&cc, every, p0, graze(kind, length), kind == "arc")) {
                skipped = true;
            } else {
                lin = c;
            }
        }
        if let Some(lo) = l.get("leadOut").filter(|v| jv::truthy(Some(v))) {
            let (kind, length) = (jv::s(lo, "kind"), jv::n(lo, "length"));
            let c = g::lead_points(end_at, t1, n1, kind, length, true, tol);
            let mut cc = vec![end_at];
            cc.extend(c.iter().copied());
            if !c.is_empty() && (!region_ok(&c, end_at, n1) || g::crosses_loops(&cc, every, end_at, graze(kind, length), kind == "arc")) {
                skipped = true;
            } else {
                lout = c;
            }
        }
    }
    let tag = |m: Mv, kind: &'static str| if multi { m.pass(kind) } else { m };
    let first = lin.first().copied().unwrap_or(p0);
    if lin.is_empty() {
        moves.push(mm.m(first.x, first.y, 0.0).start().join());
    } else {
        moves.push(tag(mm.m(first.x, first.y, 0.0).start(), "first"));
    }
    if multi && !lin.is_empty() {
        moves.push(mm.m(p0.x, p0.y, 0.0).start().pass("rest"));
    }
    let pierce = jv::n(l, "pierce");
    if pierce > 0.0 {
        moves.push(tag(mm.m(first.x, first.y, s).dwell(pierce), "first"));
    }
    for q in lin.iter().skip(1) {
        moves.push(tag(mm.m(q.x, q.y, s).lead(), "first"));
    }
    if !lin.is_empty() {
        moves.push(tag(mm.m(p0.x, p0.y, s).lead().join(), "first"));
    }
    if let Some(pf) = perf {
        let (pcut, pskip) = (jv::n(pf, "cut"), jv::n(pf, "skip"));
        let (mut on, mut left) = (true, pcut);
        for i in 0..seq.len().saturating_sub(1) {
            let (a, b) = (at_i(&seq, i), at_i(&seq, i + 1));
            let len = js::hypot2(b.x - a.x, b.y - a.y);
            let mut at = 0.0;
            while len - at > 1e-9 {
                let step = js::min(left, len - at);
                at += step;
                left -= step;
                let f = at / len;
                moves.push(mm.m(a.x + (b.x - a.x) * f, a.y + (b.y - a.y) * f, if on { s } else { 0.0 }));
                if left <= 1e-9 {
                    on = !on;
                    left = if on { pcut } else { pskip };
                }
            }
        }
    } else {
        run_path(&mut moves, &seq, gaps, s, mm);
        for q in &over {
            moves.push(mm.m(q.x, q.y, s));
        }
    }
    for q in &lout {
        moves.push(tag(mm.m(q.x, q.y, s).lead(), "first"));
    }
    let end_pt = if let Some(q) = lout.last() {
        *q
    } else if let Some(q) = over.last() {
        *q
    } else if p.closed {
        p0
    } else {
        at_i(pts, pts.len().wrapping_sub(1))
    };
    (moves, Pt::new(end_pt.x, end_pt.y), skipped)
}

fn zero_or_nan(x: f64) -> bool {
    x == 0.0 || x.is_nan()
}

/// `zPlan(l, moves)`: the Z of each pass, or None (a picture with depth steps puts `z` on its step notes instead).
fn z_plan(l: &Value, moves: &mut [Mv]) -> Option<Vec<f64>> {
    let zo = num_or0(l.get("zOffset"));
    let zs = num_or0(l.get("zStep"));
    if jv::s(l, "mode") == "image" && truthy(l, "depth") {
        let mut k = 0.0;
        for mv in moves.iter_mut() {
            if let (Some(n), Some(st)) = (&mv.note, mv.step) {
                if !n.is_empty() && !zero_or_nan(st) && !n.contains("skipped") {
                    mv.z = Some(zo - k * zs);
                    k += 1.0;
                }
            }
        }
        return None;
    }
    let n = jv::n(l, "passes");
    let n = if n.is_nan() || n < 0.0 { 0 } else { js::min(n.floor(), 1e6) as usize };
    Some((0..n).map(|k| zo - k as f64 * zs).collect())
}

fn rank_of(order: &str) -> f64 {
    match order {
        "image" => 1.0,
        "fill" | "offsetfill" => 2.0,
        "engrave" => 3.0,
        "score" => 4.0,
        "cut" => 5.0,
        "off" => 99.0,
        _ => f64::NAN,
    }
}

fn grow(b: &mut Option<Box2>, n: Box2) {
    *b = Some(match b {
        Some(o) => Box2 { x0: js::min(o.x0, n.x0), y0: js::min(o.y0, n.y0), x1: js::max(o.x1, n.x1), y1: js::max(o.y1, n.y1) },
        None => n,
    });
}

fn name_of(v: &Value) -> String {
    jv::s(v, "name").to_string()
}

/// One Hand list entry of `job.tabAt`.
fn hands_of(job: &Value, name: &str) -> Vec<Hand> {
    jv::arr(job.get("tabAt"))
        .iter()
        .enumerate()
        .filter(|(_, q)| jv::s(q, "layer") == name)
        .map(|(i, q)| Hand { at: pt2_of(q.get("at")), off: truthy(q, "off"), i: i as f64 })
        .collect()
}

/// `plan(job, input)`: from a job's settings and the drawing's shapes and pictures to the head's moves.
pub fn plan(job: &Value, input: &Value) -> Plan {
    let mut warnings: Vec<Value> = Vec::new();
    let machine = job.get("machine").unwrap_or(&NULL);
    let tol = jv::n(machine, "tol");
    let plasma = jv::s(machine, "kind") == "plasma";
    let shapes: Vec<&Value> =
        jv::arr(input.get("shapes")).iter().filter(|s| s.is_object() && s.get("loops").is_some_and(Value::is_array)).collect();
    let pictures: Vec<Pic> = jv::arr(input.get("pictures"))
        .iter()
        .filter(|p| {
            p.is_object() && jv::n(p, "w") > 0.0 && jv::n(p, "h") > 0.0 && jv::n(p, "pw") > 0.0 && jv::n(p, "ph") > 0.0 && truthy(p, "gray")
        })
        .map(|p| Pic {
            layer: jv::s(p, "layer").to_string(),
            x: jv::n(p, "x"),
            y: jv::n(p, "y"),
            w: jv::n(p, "w"),
            h: jv::n(p, "h"),
            pw: jv::n(p, "pw") as usize,
            ph: jv::n(p, "ph") as usize,
            gray: jv::arr(p.get("gray")).iter().map(|v| jv::as_num(Some(v)).unwrap_or(f64::NAN)).collect(),
        })
        .collect();
    let mut layer_of: Vec<(String, Value)> = Vec::new();
    for (i, l) in jv::arr(job.get("layers")).iter().enumerate() {
        let mut lv = l.clone();
        jv::set(&mut lv, "index", jv::num(i as f64));
        let name = name_of(l);
        if let Some(e) = layer_of.iter_mut().find(|(n, _)| *n == name) {
            e.1 = lv;
        } else {
            layer_of.push((name, lv));
        }
    }
    let active = |name: &str| layer_of.iter().find(|(n, _)| n == name).map(|(_, l)| l).filter(|l| jv::s(l, "mode") != "off");

    let mut items: Vec<Item> = Vec::new();
    let mut bx: Option<Box2> = None;
    for s in &shapes {
        let Some(l) = active(jv::s(s, "layer")) else { continue };
        let mode = jv::s(l, "mode");
        let lname = name_of(l);
        if mode == "image" {
            warnings.push(json!({"code": "shape-skipped", "layer": lname}));
            continue;
        }
        let closed = s.get("closed") != Some(&Value::Bool(false));
        if (mode == "fill" || mode == "offsetfill") && !closed && !truthy(l, "more") {
            warnings.push(json!({"code": "open-fill", "layer": lname}));
            continue;
        }
        let loops: Vec<PLoop> = jv::arr(s.get("loops"))
            .iter()
            .filter(|p| p.as_array().is_some_and(|a| a.len() >= 2))
            .map(|p| {
                let src = path_of(p);
                PLoop { pts: g::flatten(&src, closed, tol), closed, src }
            })
            .collect();
        if loops.is_empty() {
            continue;
        }
        for l2 in &loops {
            grow(&mut bx, g::bounds(&l2.pts));
        }
        items.push(Item { layer: lname, loops });
    }
    // MW.186: the paths of cut operations with a kerf are worked out first, so the job's box (and X0 Y0) is the box of what is cut
    let mut kerf_cache: Vec<KerfRes> = Vec::new();
    for (_, l) in &layer_of {
        if jv::s(l, "mode") == "off" {
            continue;
        }
        for o in layer_ops(l) {
            if let Some(ki) = kerf_of(&mut kerf_cache, &items, &name_of(l), &o, tol) {
                for p in kerf_cache.get(ki).map(|k| k.paths.as_slice()).unwrap_or(&[]) {
                    grow(&mut bx, g::bounds(&p.pts));
                }
            }
        }
    }
    let mut pics: Vec<(String, Pic)> = Vec::new();
    struct MaskInfo {
        closed: Vec<Vec<Pt>>,
    }
    let mut mask_loops: HashMap<String, MaskInfo> = HashMap::new();
    for p in &pictures {
        let Some(l) = active(&p.layer) else { continue };
        let lname = name_of(l);
        if jv::s(l, "mode") != "image" {
            warnings.push(json!({"code": "picture-skipped", "layer": lname}));
            continue;
        }
        let mk = l.get("mask").filter(|m| jv::truthy(Some(m))).map(|m| jv::s(m, "layer").to_string()).filter(|s| !s.is_empty());
        if let Some(mk) = mk {
            if !mask_loops.contains_key(&mk) {
                let mut closed_l: Vec<Vec<Pt>> = Vec::new();
                let mut open = 0.0;
                for s in &shapes {
                    if jv::s(s, "layer") != mk {
                        continue;
                    }
                    let closed = s.get("closed") != Some(&Value::Bool(false));
                    for q in jv::arr(s.get("loops")) {
                        if q.as_array().is_some_and(|a| a.len() >= 2) {
                            if closed {
                                closed_l.push(g::flatten(&path_of(q), true, tol));
                            } else {
                                open += 1.0;
                            }
                        }
                    }
                }
                mask_loops.insert(mk.clone(), MaskInfo { closed: closed_l });
                if open > 0.0 {
                    warnings.push(json!({"code": "mask-open", "layer": mk, "n": open}));
                }
            }
        }
        grow(&mut bx, Box2 { x0: p.x, y0: p.y, x1: p.x + p.w, y1: p.y + p.h });
        pics.push((lname, p.clone()));
    }
    if let (Some(fr), true) = (input.get("frame").filter(|v| jv::truthy(Some(v))), bx.is_some()) {
        grow(&mut bx, Box2 { x0: jv::n(fr, "x0"), y0: jv::n(fr, "y0"), x1: jv::n(fr, "x1"), y1: jv::n(fr, "y1") });
    }
    let Some(boxx) = bx else {
        warnings.push(json!({"code": "no-geometry"}));
        return Plan {
            ops: Vec::new(),
            bounds: None,
            origin: Pt::new(0.0, 0.0),
            stats: Stats::default(),
            warnings,
            place: None,
            register: None,
        };
    };

    let fit = line_up(job, input, &mut warnings);
    let origin = if fit.is_some() || jv::s(job, "origin") == "drawing" { Pt::new(0.0, 0.0) } else { Pt::new(boxx.x0, boxx.y0) };
    let mm = Mm { ox: origin.x, oy: origin.y };
    let head0 = Pt::new(boxx.x0, boxx.y0);

    let mut ops: Vec<Op> = Vec::new();
    // one unit per operation: a layer's own, then each extra (MW.38)
    let mut units: Vec<Value> = Vec::new();
    let mut group_rank: HashMap<String, f64> = HashMap::new();
    for (_, l) in &layer_of {
        if jv::s(l, "mode") == "off" {
            continue;
        }
        let list = layer_ops(l);
        let tg = l.get("together") == Some(&Value::Bool(true)) && list.len() > 1;
        for (k, o) in list.iter().enumerate() {
            let mut u = if k == 0 {
                l.clone()
            } else {
                let mut u = o.clone();
                jv::set(&mut u, "name", json!(name_of(l)));
                jv::set(&mut u, "index", l.get("index").cloned().unwrap_or(Value::Null));
                u
            };
            if list.len() > 1 {
                jv::set(&mut u, "opNo", jv::num(k as f64 + 1.0));
                jv::set(&mut u, "opCount", jv::num(list.len() as f64));
            }
            jv::set(&mut u, "tg", Value::Bool(tg));
            units.push(u);
            if tg {
                let r = rank_of(jv::s(o, "mode"));
                let e = group_rank.entry(name_of(l)).or_insert(99.0);
                *e = js::min(*e, r);
            }
        }
    }
    let rank_u =
        |u: &Value| if truthy(u, "tg") { group_rank.get(jv::s(u, "name")).copied().unwrap_or(f64::NAN) } else { rank_of(jv::s(u, "mode")) };
    let mut listed: HashMap<String, f64> = HashMap::new();
    for (i, n) in jv::arr(job.get("order")).iter().enumerate() {
        if let Some(s) = n.as_str() {
            listed.insert(s.to_string(), i as f64);
        }
    }
    let place_of = |u: &Value| listed.get(jv::s(u, "name")).copied().unwrap_or(f64::INFINITY);
    let op_or1 = |u: &Value| {
        let x = jv::n(u, "opNo");
        if zero_or_nan(x) { 1.0 } else { x }
    };
    let falsy_or = |a: f64, b: f64| if zero_or_nan(a) { b } else { a };
    units.sort_by(|a, b| {
        let c = falsy_or(place_of(a) - place_of(b), 0.0);
        let c = falsy_or(c, if listed.contains_key(jv::s(a, "name")) { 0.0 } else { rank_u(a) - rank_u(b) });
        let c = falsy_or(c, jv::n(a, "index") - jv::n(b, "index"));
        let c = falsy_or(c, op_or1(a) - op_or1(b));
        cmp_num(c, 0.0)
    });
    let mut head = head0;
    for l in &units {
        let lname = name_of(l);
        let s_val = if plasma { 1.0 } else { s_value(machine, jv::n(l, "power")) };
        let mode = jv::s(l, "mode");
        if !plasma && jv::n(l, "power") <= 0.0 && mode != "off" {
            warnings.push(json!({"code": "zero-power", "layer": lname}));
        }
        let mut moves: Vec<Mv> = Vec::new();
        let mut extra_tabs: Option<Vec<Tab>> = None;
        let mut extra_drawn: Option<Vec<Vec<Mv>>> = None;
        let mine: Vec<&Item> = items.iter().filter(|it| it.layer == lname).collect();
        let my_pics: Vec<&Pic> = pics.iter().filter(|(n, _)| *n == lname).map(|(_, p)| p).collect();
        if mine.is_empty() && my_pics.is_empty() {
            if !(jv::n(l, "opNo") > 1.0) {
                warnings.push(json!({"code": "empty-layer", "layer": lname}));
            }
            continue;
        }
        if mode == "cut" || mode == "score" || mode == "engrave" {
            let kerfed = kerf_of(&mut kerf_cache, &items, &lname, l, tol);
            let mut paths: Vec<PPath> = Vec::new();
            if let Some(kr) = kerfed.and_then(|i| kerf_cache.get(i)) {
                paths = kr.paths.clone();
                if kr.gone > 0 {
                    warnings.push(json!({"code": "kerf-gone", "layer": lname, "n": kr.gone}));
                }
                if kr.open > 0 {
                    warnings.push(json!({"code": "kerf-open", "layer": lname, "n": kr.open}));
                }
            } else {
                for it in &mine {
                    for l2 in &it.loops {
                        paths.push(PPath::plain(l2.pts.clone(), l2.closed));
                    }
                }
                let closed_idx: Vec<usize> = paths.iter().enumerate().filter(|(_, p)| p.closed).map(|(i, _)| i).collect();
                let polys: Vec<Vec<Pt>> = closed_idx.iter().map(|i| paths.get(*i).map(|p| p.pts.clone()).unwrap_or_default()).collect();
                let d = g::depths(&polys);
                for (k, i) in closed_idx.iter().enumerate() {
                    if let Some(p) = paths.get_mut(*i) {
                        p.depth = at_i(&d, k) as f64;
                    }
                }
            }
            let perf = l.get("perf").filter(|v| jv::truthy(Some(v)));
            let perf_on = !plasma && perf.is_some_and(|p| jv::n(p, "cut") > 0.0 && jv::n(p, "skip") > 0.0);
            let fancy = mode != "engrave"
                && (truthy(l, "leadIn") || truthy(l, "leadOut") || truthy(l, "pierce") || truthy(l, "overcut") || perf_on);
            // MW.34: chosen starts and directions
            let mine_s: Vec<&Value> = if mode == "engrave" {
                Vec::new()
            } else {
                jv::arr(job.get("starts")).iter().filter(|q| jv::s(q, "layer") == lname).collect()
            };
            let mut dropped = 0.0;
            for st in mine_s {
                let sat = pt2_of(st.get("at"));
                let at = Pt::new(sat[0], sat[1]);
                let mut best: Option<(usize, g::Near)> = None;
                for (pi, p) in paths.iter().enumerate() {
                    if !p.closed {
                        continue;
                    }
                    let Some(nr) = g::nearest_on_loop(p.drawn.as_deref().unwrap_or(&p.pts), at) else { continue };
                    if best.as_ref().is_none_or(|b| nr.dist < b.1.dist) {
                        best = Some((pi, nr));
                    }
                }
                let Some((pi, nr)) = best.filter(|b| !(b.1.dist > START_TOL)) else {
                    dropped += 1.0;
                    continue;
                };
                let Some(p) = paths.get_mut(pi) else { continue };
                if p.chosen {
                    continue;
                }
                p.chosen = true;
                if !truthy(st, "free") {
                    let n2 = if p.drawn.is_some() { g::nearest_on_loop(&p.pts, at).unwrap_or(nr) } else { nr };
                    p.pts = g::rotate_to(&p.pts, &n2);
                    p.fixed = true;
                }
                p.pts = g::orient(&p.pts, jv::s(st, "dir"));
            }
            if dropped > 0.0 {
                warnings.push(json!({"code": "start-dropped", "layer": lname, "n": dropped}));
            }
            // inside first: deepest group first; open paths run with the outermost
            let mut levels: Vec<f64> = Vec::new();
            for p in &paths {
                if !levels.contains(&p.depth) {
                    levels.push(p.depth);
                }
            }
            levels.sort_by(|a, b| cmp_num(*b, *a));
            // MW.186: leads keep clear of what is cut
            let every: Vec<LLoop> = if !fancy {
                Vec::new()
            } else if kerfed.is_some() {
                items
                    .iter()
                    .filter(|it| it.layer != lname)
                    .flat_map(|it| it.loops.iter().map(|x| lp(&x.pts, x.closed)))
                    .chain(paths.iter().map(|p| lp(&p.pts, p.closed)))
                    .collect()
            } else {
                items.iter().flat_map(|it| it.loops.iter().map(|x| lp(&x.pts, x.closed))).collect()
            };
            // MW.186: tabs
            let mine_t: Vec<Hand> = if mode == "cut" && !plasma { hands_of(job, &lname) } else { Vec::new() };
            let l_tabs = l.get("tabs").filter(|v| jv::truthy(Some(v)));
            let mut tabbing =
                mode == "cut" && !plasma && (l_tabs.is_some_and(|t| jv::n(t, "count") > 0.0) || mine_t.iter().any(|q| !q.off));
            if tabbing && perf_on {
                warnings.push(json!({"code": "tabs-perf", "layer": lname}));
                tabbing = false;
            }
            let mut tab_marks: Vec<Tab> = Vec::new();
            let mut tabs_short = 0.0;
            if tabbing {
                for q in &mine_t {
                    let at = Pt::new(q.at[0], q.at[1]);
                    let mut best: Option<(usize, f64, f64)> = None;
                    for (pi, p) in paths.iter().enumerate() {
                        if !p.closed {
                            continue;
                        }
                        let dist = g::nearest_on_loop(p.drawn.as_deref().unwrap_or(&p.pts), at).map_or(f64::NAN, |n| n.dist);
                        let near = g::nearest_on_loop(&p.pts, at).map_or(f64::NAN, |n| n.dist);
                        if best.is_none_or(|b| dist < b.1 - 1e-9 || (dist < b.1 + 1e-9 && near < b.2)) {
                            best = Some((pi, dist, near));
                        }
                    }
                    if let Some((pi, dist, _)) = best {
                        if dist <= START_TOL {
                            if let Some(p) = paths.get_mut(pi) {
                                p.by_hand.push(q.clone());
                            }
                        }
                    }
                }
            }
            let mut leads_off = 0.0;
            let l_fancy = {
                let mut v = l.clone();
                jv::set(&mut v, "perf", if perf_on { l.get("perf").cloned().unwrap_or(Value::Null) } else { Value::Null });
                v
            };
            for dep in &levels {
                let at_dep: Vec<usize> = paths.iter().enumerate().filter(|(_, p)| p.depth == *dep).map(|(i, _)| i).collect();
                let lls: Vec<LLoop> = at_dep.iter().filter_map(|i| paths.get(*i)).map(PPath::lloop).collect();
                for (oi, ll) in g::order_paths_idx(&lls, head) {
                    let Some(src_p) = at_dep.get(oi).and_then(|i| paths.get(*i)) else { continue };
                    let mut p = src_p.clone();
                    p.pts = ll.pts;
                    let pts = p.pts.clone();
                    // gapsFor(p)
                    let mut gaps: Option<Vec<Gap>> = None;
                    if tabbing && p.closed {
                        let (gs, short) = tab_plan(&p, l);
                        if short {
                            tabs_short += 1.0;
                        }
                        for gp in &gs {
                            let (c, a, b) = (g::point_along(&p.pts, gp.c), g::point_along(&p.pts, gp.from), g::point_along(&p.pts, gp.to));
                            if let Some(on) = g::nearest_on_loop(p.drawn.as_deref().unwrap_or(&p.pts), c) {
                                tab_marks.push(Tab {
                                    p: mm.m(c.x, c.y, 0.0),
                                    a: mm.m(a.x, a.y, 0.0),
                                    b: mm.m(b.x, b.y, 0.0),
                                    at: [on.x, on.y],
                                    placed: gp.placed,
                                });
                            }
                        }
                        if !gs.is_empty() {
                            gaps = Some(gs);
                        }
                    }
                    if !fancy {
                        let p0 = at_i(&pts, 0);
                        moves.push(mm.m(p0.x, p0.y, 0.0).start());
                        let mut seq = pts.clone();
                        if p.closed {
                            seq.push(p0);
                        }
                        run_path(&mut moves, &seq, gaps.as_deref(), s_val, mm);
                        head = if p.closed { p0 } else { at_i(&pts, pts.len().wrapping_sub(1)) };
                        continue;
                    }
                    let (mv, h, skipped) = fancy_path(&p, &l_fancy, s_val, mm, tol, &every, gaps.as_deref());
                    if skipped {
                        leads_off += 1.0;
                    }
                    moves.extend(mv);
                    head = h;
                }
            }
            if leads_off > 0.0 {
                warnings.push(json!({"code": "lead-skipped", "layer": lname, "n": leads_off}));
            }
            if tabs_short > 0.0 {
                warnings.push(json!({"code": "tabs-fewer", "layer": lname, "n": tabs_short}));
            }
            if !tab_marks.is_empty() {
                extra_tabs = Some(tab_marks);
            }
            if let Some(kr) = kerfed.and_then(|i| kerf_cache.get(i)) {
                extra_drawn = Some(kr.drawn.iter().map(|q| q.iter().map(|v| mm.m(v.x, v.y, 0.0)).collect()).collect());
            }
        } else if mode == "fill" {
            let bidir_angle = jv::n(l, "angle");
            let angles = if truthy(l, "crosshatch") { vec![bidir_angle, bidir_angle + 90.0] } else { vec![bidir_angle] };
            let closed_ones: Vec<&Item> = if truthy(l, "more") || jv::n(l, "opNo") > 1.0 {
                mine.iter().copied().filter(|it| it.loops.first().is_some_and(|x| x.closed)).collect()
            } else {
                mine.clone()
            };
            if closed_ones.len() < mine.len() {
                warnings.push(json!({"code": "open-fill", "layer": lname}));
            }
            for ang in angles {
                for it in order_shapes(&closed_ones, head) {
                    let loops: Vec<Vec<Pt>> = it.loops.iter().map(|x| x.pts.clone()).collect();
                    let interval = jv::as_num(l.get("interval")).unwrap_or(0.1);
                    let lines = g::hatch(&loops, interval, ang, 0.0);
                    head = scan_moves(&mut moves, &lines, ang, l, s_val, mm, head);
                }
            }
        } else if mode == "offsetfill" {
            let closed_ones: Vec<&Item> = if truthy(l, "more") || jv::n(l, "opNo") > 1.0 {
                mine.iter().copied().filter(|it| it.loops.first().is_some_and(|x| x.closed)).collect()
            } else {
                mine.clone()
            };
            if closed_ones.len() < mine.len() {
                warnings.push(json!({"code": "open-fill", "layer": lname}));
            }
            let big = jv::arr(input.get("bigFill")).iter().any(|v| v.as_str() == Some(lname.as_str()));
            let (limit, is_max) = if big { (FILL_MAX, true) } else { (FILL_LIMIT, false) };
            let mut used = Limit { rings: 0.0, points: 0.0, work: 0.0 };
            let mut shapes_out: Vec<Vec<Ring>> = Vec::new();
            let mut over = false;
            for it in &closed_ones {
                match fill_rings(&it.loops, jv::n(l, "interval"), tol, limit, &mut used) {
                    Some(r) => shapes_out.extend(r),
                    None => {
                        over = true;
                        break;
                    }
                }
            }
            if over {
                warnings.push(json!({"code": if is_max { "offsetfill-max" } else { "offsetfill-big" }, "layer": lname, "stop": true}));
            } else {
                head = ring_moves(&mut moves, &shapes_out, s_val, mm, head);
            }
        } else if mode == "image" {
            for pic in &my_pics {
                let mut mask: Option<MaskArg> = None;
                if let Some(mk) = l.get("mask").filter(|v| jv::truthy(Some(v))) {
                    let m = mask_loops.get(jv::s(mk, "layer"));
                    match m.filter(|m| !m.closed.is_empty()) {
                        Some(m) => mask = Some(MaskArg { loops: &m.closed, side: jv::s(mk, "side"), feather: jv::n(mk, "feather") }),
                        None => warnings.push(json!({"code": "mask-missing", "layer": lname, "name": jv::s(mk, "layer")})),
                    }
                }
                head = image_moves(&mut moves, pic, l, machine, mm, head, mask, &mut warnings);
            }
        }
        let z_op = if truthy(machine, "zAxis") && !plasma { z_plan(l, &mut moves) } else { None };
        if !moves.is_empty() {
            let has_depth = mode == "image" && truthy(l, "depth");
            ops.push(Op {
                layer: lname.clone(),
                mode: mode.to_string(),
                speed: jv::n(l, "speed"),
                power: jv::n(l, "power"),
                passes: if has_depth { 1.0 } else { jv::n(l, "passes") },
                moves,
                zs: z_op,
                op_no: if truthy(l, "opNo") { Some(jv::n(l, "opNo")) } else { None },
                op_count: if truthy(l, "opNo") { Some(jv::n(l, "opCount")) } else { None },
                pause: truthy(l, "pause"),
                tabs: extra_tabs,
                drawn: extra_drawn,
            });
        }
    }

    let listed_any = !listed.is_empty();
    if listed_any {
        if let Some(fc) = ops.iter().position(|o| o.mode == "cut") {
            if ops.iter().skip(fc + 1).any(|o| o.mode != "cut") {
                warnings.push(json!({"code": "cut-first"}));
            }
        }
    }

    // machine-coordinate bounds, the bed, and the time
    let mut bounds = Box2 { x0: boxx.x0 - origin.x, y0: boxx.y0 - origin.y, x1: boxx.x1 - origin.x, y1: boxx.y1 - origin.y };
    let mut place: Option<Place> = None;
    let box_points = || -> Vec<Pt> {
        let mut pts: Vec<Pt> = items.iter().flat_map(|it| it.loops.iter().flat_map(|x| x.pts.iter().copied())).collect();
        for k in &kerf_cache {
            for p in &k.paths {
                pts.extend(p.pts.iter().copied());
            }
        }
        for (_, pic) in &pics {
            pts.extend([
                Pt::new(pic.x, pic.y),
                Pt::new(pic.x + pic.w, pic.y),
                Pt::new(pic.x + pic.w, pic.y + pic.h),
                Pt::new(pic.x, pic.y + pic.h),
            ]);
        }
        pts
    };
    fn for_spots(op: &mut Op, f: &mut dyn FnMut(&mut f64, &mut f64)) {
        for m in op.moves.iter_mut() {
            f(&mut m.x, &mut m.y);
        }
        for t in op.tabs.iter_mut().flatten() {
            f(&mut t.p.x, &mut t.p.y);
            f(&mut t.a.x, &mut t.a.y);
            f(&mut t.b.x, &mut t.b.y);
        }
        for m in op.drawn.iter_mut().flatten().flatten() {
            f(&mut m.x, &mut m.y);
        }
    }
    let mut warn_after: Vec<Value> = Vec::new();
    let mut register_out: Option<Value> = None;
    if let Some((f, fv)) = &fit {
        for op in ops.iter_mut() {
            for_spots(op, &mut |x, y| {
                let q = f.map(reg::Pt { x: *x, y: *y });
                *x = q.x;
                *y = q.y;
            });
        }
        let mapped: Vec<Pt> = box_points()
            .iter()
            .map(|p| {
                let q = f.map(reg::Pt { x: p.x, y: p.y });
                Pt::new(q.x, q.y)
            })
            .collect();
        bounds = g::bounds(&mapped);
        if !truthy(fv, "scale") && f.percent.abs() >= 1.0 - 1e-6 {
            warn_after.push(json!({"code": if f.percent > 0.0 { "register-scale" } else { "register-closer" }, "n": js::round((f.measured - f.drawn).abs() * 100.0) / 100.0}));
        }
        if f.angle.abs() > 0.5 && ops.iter().any(|o| o.mode == "fill" || o.mode == "image") {
            warn_after.push(json!({"code": "register-scan"}));
        }
        register_out = Some(fv.clone());
    } else if let Some(jp) = job.get("place").filter(|v| jv::truthy(Some(v))) {
        let pl = Place {
            dx: num_or0(jp.get("dx")),
            dy: num_or0(jp.get("dy")),
            turn: num_or0(jp.get("turn")),
            cx: (bounds.x0 + bounds.x1) / 2.0,
            cy: (bounds.y0 + bounds.y1) / 2.0,
        };
        let at = placer(pl.dx, pl.dy, pl.turn, pl.cx, pl.cy);
        for op in ops.iter_mut() {
            for_spots(op, &mut |x, y| {
                let q = at.at(*x, *y);
                *x = q.x;
                *y = q.y;
            });
        }
        if pl.turn == 0.0 {
            bounds = Box2 { x0: bounds.x0 + pl.dx, y0: bounds.y0 + pl.dy, x1: bounds.x1 + pl.dx, y1: bounds.y1 + pl.dy };
        } else {
            let turned: Vec<Pt> = box_points().iter().map(|q| at.at(q.x - origin.x, q.y - origin.y)).collect();
            bounds = g::bounds(&turned);
        }
        place = Some(pl);
    }
    warnings.extend(warn_after);
    let rot_axis = if truthy(machine, "rotary") { machine.get("rotary").map(|r| jv::s(r, "axis").to_string()) } else { None };
    let (bed_w, bed_h) = (jv::n(machine, "bedW"), jv::n(machine, "bedH"));
    let out_x = rot_axis.as_deref() != Some("x") && ((bed_w > 0.0 && bounds.x1 > bed_w + 1e-6) || bounds.x0 < -1e-6);
    let out_y = rot_axis.as_deref() != Some("y") && ((bed_h > 0.0 && bounds.y1 > bed_h + 1e-6) || bounds.y0 < -1e-6);
    if (out_x || out_y) && (bed_w > 0.0 || bed_h > 0.0) {
        let mut w = json!({"code": "out-of-bed", "w": jv::num(bounds.x1 - js::min(0.0, bounds.x0)), "h": jv::num(bounds.y1 - js::min(0.0, bounds.y0))});
        if place.is_some() {
            jv::set(&mut w, "w", jv::num(bounds.x1 - bounds.x0));
            jv::set(&mut w, "h", jv::num(bounds.y1 - bounds.y0));
            jv::set(&mut w, "placed", Value::Bool(true));
        }
        warnings.push(w);
    }
    let mut stats = Stats::default();
    if truthy(machine, "rotary") {
        let rs = rot::rotary_stats(machine, Some((bounds.x0, bounds.y0, bounds.x1, bounds.y1)));
        if rs.wraps {
            warnings.push(json!({"code": "rotary-wraps", "w": jv::num(rs.covered), "h": jv::num(rs.circumference)}));
        }
        stats.rotary = Some(rs);
        let turn = place.map_or(0.0, |p| p.turn);
        let along_turn = |ang: Option<&Value>| {
            let a = (((num_or0(ang) + turn) % 180.0) + 180.0) % 180.0;
            if rot_axis.as_deref() == Some("y") { (a - 90.0).abs() < 1e-9 } else { a < 1e-9 || (a - 180.0).abs() < 1e-9 }
        };
        for (_, l) in &layer_of {
            if jv::s(l, "mode") == "off" {
                continue;
            }
            let hit = layer_ops(l).iter().any(|o| {
                let m = jv::s(o, "mode");
                (m == "fill" || m == "image")
                    && (along_turn(o.get("angle"))
                        || (truthy(o, "crosshatch") && along_turn(Some(&jv::num(num_or0(o.get("angle")) + 90.0)))))
            });
            let lname = name_of(l);
            if hit && (items.iter().any(|it| it.layer == lname) || pics.iter().any(|(n, _)| *n == lname)) {
                warnings.push(json!({"code": "rotary-scan", "layer": lname}));
            }
        }
    }
    if truthy(machine, "zAxis") && !plasma {
        let (mut lo, mut hi) = (0.0, 0.0);
        let (zmin, zmax) = (jv::n(machine, "zMin"), jv::n(machine, "zMax"));
        for op in &ops {
            let zs: Vec<(f64, f64)> = match &op.zs {
                Some(z) => z.iter().enumerate().map(|(k, z)| (*z, k as f64 + 1.0)).collect(),
                None => op.moves.iter().filter_map(|m| m.z).enumerate().map(|(k, z)| (z, k as f64 + 1.0)).collect(),
            };
            for (z, k) in zs {
                lo = js::min(lo, z);
                hi = js::max(hi, z);
                if z < zmin - 1e-9 || z > zmax + 1e-9 {
                    warnings.push(json!({"code": "z-limit", "layer": op.layer, "pass": k, "z": jv::num(z), "n": jv::num(z)}));
                }
            }
        }
        stats.z_low_high = Some((lo, hi));
    }
    let rapid = jv::n(machine, "rapid");
    for op in &ops {
        let tagged = op.moves.iter().any(|m| m.pass.is_some());
        let reps = if tagged { op.passes } else { 1.0 };
        let mut pass = 0.0;
        while pass < reps {
            let k = if tagged { 1.0 } else { op.passes };
            let (mut px, mut py) = (0.0, 0.0);
            for m in &op.moves {
                if m.pass == Some("first") && pass > 0.0 {
                    continue;
                }
                if m.pass == Some("rest") && pass == 0.0 {
                    continue;
                }
                if m.note.as_ref().is_some_and(|n| !n.is_empty()) {
                    continue;
                }
                let d = js::hypot2(m.x - px, m.y - py);
                let fast = (m.start && !m.link) || m.rapid;
                if let Some(dw) = m.dwell.filter(|d| !zero_or_nan(*d)) {
                    stats.time += dw * k;
                } else if m.s > 0.0 {
                    stats.burn += d * k;
                    stats.time += d / op.speed * 60.0 * k;
                } else if fast {
                    stats.travel += d * k;
                    stats.time += d / rapid * 60.0 * k;
                } else {
                    stats.travel += d * k;
                    stats.time += d / op.speed * 60.0 * k;
                }
                if m.start {
                    stats.paths += k;
                }
                stats.moves += k;
                px = m.x;
                py = m.y;
            }
            pass += 1.0;
        }
        stats.passes += op.passes;
    }
    Plan { ops, bounds: Some(bounds), origin, stats, warnings, place, register: register_out }
}
