//! mep-model.js's layout engine (`mepLayout`): what the runs of one level make — straight segments, elbows, tees and
//! wyes, reducers, in-line components and every part's ports — plus `runVertices` (corners with the slope applied),
//! the width sides (`legWds`), the bend radius (`bendR`) and the refusals `mep.err.points`, `mep.err.back`,
//! `mep.err.short` (with `detail`) and `mep.err.valve`. Pure geometry; the writer half (`bodyOf`/`writePart`,
//! `regenMep`) follows.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::too_many_arguments,
    clippy::collapsible_if
)]

use std::collections::{HashMap, HashSet};

use serde_json::{Value as J, json};

use crate::mep_inline::{inline_length, inline_of};
use crate::mep_model::{OEM_KIND, Run, RunValve, Section, section_of_fit, system_drain};
use crate::mep_model_pure::{has_fittings, reducer_fit, tee_fit};
use crate::mep_oem::{OemRegistry, inline_frame};
use crate::mep_pipes::pipe_size;
use crate::pipe_specs::SpecRegistry;
use crate::pipe_specs::spec_value;

const D2R: f64 = std::f64::consts::PI / 180.0;

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn vlen(a: [f64; 3]) -> f64 {
    a[0].hypot(a[1]).hypot(a[2])
}
fn dist(a: [f64; 3], b: [f64; 3]) -> f64 {
    vlen(sub(a, b))
}
/// `norm(a)`: a zero vector (or NaN) is divided by 1, as the JS helper does.
fn unit(a: [f64; 3]) -> [f64; 3] {
    let l = vlen(a);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    mul(a, 1.0 / l)
}

/// `runVertices(r)`: the run's corners with its slope applied (it falls from its first point along its horizontal
/// length); consecutive points on one spot within 0.5 mm compare as the JS filter does.
pub fn run_vertices(r: &Run) -> Vec<[f64; 3]> {
    let mut out: Vec<[f64; 3]> = Vec::new();
    let mut fall = 0.0;
    for (i, q) in r.points.iter().enumerate() {
        if i > 0 {
            let p = r.points[i - 1];
            fall += r.slope * (q[0] - p[0]).hypot(q[1] - p[1]);
        }
        out.push([q[0], q[1], q[2] - fall]);
    }
    let raw = out;
    raw.iter().enumerate().filter(|(i, q)| *i == 0 || dist(**q, raw[*i - 1]) > 0.5).map(|(_, q)| *q).collect()
}

/// A horizontal direction across a leg (its width side), carried over from a neighbour on a vertical leg.
fn across(d: [f64; 3], prev: Option<[f64; 3]>) -> [f64; 3] {
    if d[2].abs() < 0.9 { unit([-d[1], d[0], 0.0]) } else { prev.unwrap_or([1.0, 0.0, 0.0]) }
}

/// `legWds(legs)`: each leg's width side — a level leg its own; a vertical one its neighbour's before it, or the first
/// level leg after it when the run starts by rising or falling.
fn leg_wds(legs: &[Leg]) -> Vec<[f64; 3]> {
    let mut out: Vec<[f64; 3]> = Vec::new();
    let mut prev: Option<[f64; 3]> = None;
    for i in 0..legs.len() {
        let d = legs[i].d;
        if d[2].abs() < 0.9 {
            prev = Some(across(d, prev));
        } else if prev.is_none() {
            let lv = legs[i + 1..].iter().find(|l| l.d[2].abs() < 0.9);
            prev = Some(match lv {
                Some(l) => across(l.d, None),
                None => [1.0, 0.0, 0.0],
            });
        }
        out.push(prev.unwrap_or([1.0, 0.0, 0.0]));
    }
    out
}

/// `bendR(sec, d1, d2, wd)`: the bend's centre-line radius for a turn from d1 to d2 (mm); wd is the width side of the
/// section going into it.
pub fn bend_r(sec: &Section, d1: [f64; 3], d2: [f64; 3], wd: Option<[f64; 3]>) -> f64 {
    if sec.kind == "pipe" {
        return sec.r_bend.unwrap_or(sec.od.unwrap_or(sec.w));
    }
    if sec.flex {
        return sec.w;
    }
    if sec.round {
        return 1.5 * sec.w;
    }
    let m = unit(cross(d1, d2));
    match wd {
        None => {
            if m[2].abs() > 0.7 {
                sec.w
            } else {
                sec.h
            }
        }
        Some(w) => {
            if dot(m, w).abs() > 0.7 {
                sec.h
            } else {
                sec.w
            }
        }
    }
}

/// A bend at corner P from direction d1 to d2 with radius R: its two tangent points, centre and angle (`bendAt`).
#[derive(Debug, Clone, PartialEq)]
pub struct BendGeom {
    pub p0: [f64; 3],
    pub p1: [f64; 3],
    pub center: [f64; 3],
    pub n: [f64; 3],
    pub th: f64,
    pub t: f64,
    pub r: f64,
    pub d1: [f64; 3],
    pub d2: [f64; 3],
}

/// `bendAt(P, d1, d2, R)`.
pub fn bend_at(p: [f64; 3], d1: [f64; 3], d2: [f64; 3], r: f64) -> BendGeom {
    let c = dot(d1, d2).clamp(-1.0, 1.0);
    let th = c.acos();
    let t = r * (th / 2.0).tan();
    let n = unit(sub(d2, mul(d1, c)));
    let p0 = sub(p, mul(d1, t));
    let p1 = add(p, mul(d2, t));
    let center = add(p0, mul(n, r));
    BendGeom { p0, p1, center, n, th, t, r, d1, d2 }
}

/// A port of a part: where it is, its outward unit direction and whether it is the sink (upstream) or a source.
#[derive(Debug, Clone, PartialEq)]
pub struct PortPoint {
    pub p: [f64; 3],
    pub out: [f64; 3],
    pub flow: &'static str,
}

/// One part of a run's layout, as `mepLayout` emits it.
#[derive(Debug, Clone, PartialEq)]
pub enum LayoutPart {
    Segment {
        a: [f64; 3],
        b: [f64; 3],
        d: [f64; 3],
        wd: [f64; 3],
        ports: Vec<PortPoint>,
    },
    Bend {
        b: BendGeom,
        wd: [f64; 3],
        /// 0.17: `{ by: 'spec' | 'run' | 'catalogue', run: T }` for a pipe in a spec with a fittings table, or a catalogue steel run
        fit: Option<J>,
        ports: Vec<PortPoint>,
    },
    Tee {
        /// `wye`, or `fixture` (MW.1162: a double fixture fitting)
        form: Option<&'static str>,
        angle: Option<f64>,
        /// MW.1162: the fixture fitting's barrel is `ext` longer on its lower side (`down` > 0: the end, < 0: the start)
        ext: Option<f64>,
        down: Option<f64>,
        /// MW.1162: a fixture fitting was asked for and not made: the catalog key of why
        fix_why: Option<String>,
        /// MW.1052: a tap on the `top` or `bottom` face of a rectangular or oval duct
        face: Option<&'static str>,
        /// MW.1002: two branches from opposite sides in one fitting
        double: Option<DoubleTee>,
        /// 0.17: where the lengths came from: `{ by: 'spec' | 'catalogue' | 'run', run, branch }`
        fit: Option<J>,
        at: [f64; 3],
        d: [f64; 3],
        bd: [f64; 3],
        m: f64,
        mb: f64,
        wd: [f64; 3],
        branch_guid: String,
        branch_sec: Section,
        a: [f64; 3],
        b: [f64; 3],
        ports: Vec<PortPoint>,
    },
    Reducer {
        a: [f64; 3],
        b: [f64; 3],
        d: [f64; 3],
        wd: [f64; 3],
        from: Section,
        to: Section,
        /// 0.17: `{ by: 'spec' | 'catalogue' | 'run', length }`
        fit: Option<J>,
        ports: Vec<PortPoint>,
    },
    Valve {
        a: [f64; 3],
        b: [f64; 3],
        d: [f64; 3],
        wd: [f64; 3],
        valve: RunValve,
        ports: Vec<PortPoint>,
    },
}

/// MW.1002: the second branch of a double tee.
#[derive(Debug, Clone, PartialEq)]
pub struct DoubleTee {
    pub bd2: [f64; 3],
    pub at2: [f64; 3],
    pub mb2: f64,
    pub run2: String,
    pub branch_sec2: Section,
    pub angle2: Option<f64>,
}

/// `fixtureSweep` is in `mep_model_pure`; the two ends of a tee's run part (`runEnds(p)`): `m` each way and a fixture fitting's barrel
/// `ext` longer on its lower side.
pub fn tee_run_ends(at: [f64; 3], d: [f64; 3], m: f64, ext: Option<f64>, down: Option<f64>) -> [[f64; 3]; 2] {
    let e = ext.unwrap_or(0.0);
    let dn = down.unwrap_or(0.0);
    [sub(at, mul(d, m + if dn < 0.0 { e } else { 0.0 })), add(at, mul(d, m + if dn > 0.0 { e } else { 0.0 }))]
}

impl LayoutPart {
    pub fn kind(&self) -> &'static str {
        match self {
            LayoutPart::Segment { .. } => "segment",
            LayoutPart::Bend { .. } => "bend",
            LayoutPart::Tee { .. } => "tee",
            LayoutPart::Reducer { .. } => "reducer",
            LayoutPart::Valve { .. } => "valve",
        }
    }
    pub fn ports(&self) -> &[PortPoint] {
        match self {
            LayoutPart::Segment { ports, .. }
            | LayoutPart::Bend { ports, .. }
            | LayoutPart::Tee { ports, .. }
            | LayoutPart::Reducer { ports, .. }
            | LayoutPart::Valve { ports, .. } => ports,
        }
    }
}

/// `mepLayout`'s input run: the definition's geometry (`verts` with slope applied and `sec` from `sectionOf`),
/// valves, wye mark, fixed ends and spool weld cuts.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayRun {
    pub guid: String,
    pub kind: String,
    pub sec: Option<Section>,
    pub verts: Vec<[f64; 3]>,
    pub valves: Vec<RunValve>,
    pub junction: Option<String>,
    pub ends: [bool; 2],
    pub weld_cuts: Vec<f64>,
    /// the service (`san`, `vent`...): a double fixture fitting is made on a drain, waste or vent stack only
    pub system: String,
    pub mat: String,
    pub size: String,
    /// FX.1357: a steel run marked to draw its fittings at the catalogue's lengths
    pub catalogue: bool,
    /// 0.17: the run fell back from its fittings table (no room: see `layout_fit`)
    pub no_fit: bool,
    /// the pipe spec of `spec:<id>` material, as its JSON (what the fittings tables read)
    pub table: Option<J>,
    /// `sec.p.spec` and `sec.p.size` of the JS section
    pub p_spec: Option<String>,
    pub p_size: Option<String>,
}

impl LayRun {
    /// `planLayout`'s preparation of one run: `{ ...r, sec: sectionOf(r), verts: runVertices(r) }`.
    pub fn from_run(r: &Run, reg: Option<&SpecRegistry>) -> LayRun {
        LayRun::from_run_fit(r, reg, r.catalogue == Some(true), r.no_fit)
    }
    /// The same with the run's `catalogue` mark and its `noFit` fallback (the bend of a run that fell back is the spec's factor again).
    pub fn from_run_fit(r: &Run, reg: Option<&SpecRegistry>, catalogue: bool, no_fit: bool) -> LayRun {
        let p = if r.kind == "pipe" { pipe_size(&r.mat, &r.cls, &r.size, reg) } else { None };
        let table = if r.kind == "pipe" { reg.and_then(|g| g.spec_of_material(&r.mat)).map(spec_value) } else { None };
        LayRun {
            system: r.system.clone(),
            mat: r.mat.clone(),
            size: r.size.clone(),
            catalogue,
            no_fit,
            table,
            p_spec: p.as_ref().and_then(|x| x.spec.clone()),
            p_size: p.as_ref().map(|x| x.size.clone()),
            guid: r.guid.clone(),
            kind: r.kind.clone(),
            sec: section_of_fit(r, reg, no_fit),
            verts: run_vertices(r),
            valves: r.valves.clone(),
            junction: r.junction.clone(),
            ends: [r.ends[0].is_some(), r.ends[1].is_some()],
            weld_cuts: Vec::new(),
        }
    }
    /// `tableOf(r)`: the run is a pipe in a spec that has a fittings table.
    pub fn has_table(&self) -> bool {
        self.kind == "pipe" && self.table.as_ref().is_some_and(|t| has_fittings(Some(t)))
    }
    /// The run as the fittings-table functions of `mep_model_pure` read it (`{ kind, mat, size, catalogue, noFit, sec: { p } }`).
    fn fit_json(&self) -> J {
        let mut p = serde_json::Map::new();
        if let Some(s) = &self.p_spec {
            p.insert("spec".into(), json!(s));
        }
        if let Some(s) = &self.p_size {
            p.insert("size".into(), json!(s));
        }
        json!({ "kind": self.kind, "mat": self.mat, "size": self.size, "catalogue": self.catalogue, "noFit": self.no_fit, "sec": { "p": p } })
    }
}

/// A fitting that trims a leg (what takes the length): its kind, where, the other run, the valve kind, its length.
#[derive(Debug, Clone, PartialEq)]
pub struct FitWhat {
    pub kind: &'static str,
    pub at: [f64; 3],
    pub other: Option<String>,
    pub other2: Option<String>,
    pub valve: Option<String>,
    pub len: f64,
}

/// One fitting of a refused `mep.err.short`'s detail.
#[derive(Debug, Clone, PartialEq)]
pub struct FitFit {
    pub kind: &'static str,
    pub at: [f64; 3],
    pub other: Option<String>,
    pub other2: Option<String>,
    pub valve: Option<String>,
}

/// `mep.err.short`'s `detail`: the run, the leg, the piece left, what the fittings need and where they are.
#[derive(Debug, Clone, PartialEq)]
pub struct ShortDetail {
    pub run: String,
    pub kind: String,
    pub leg: usize,
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub length: f64,
    pub have: f64,
    pub need: f64,
    pub fits: Vec<FitFit>,
}

/// `mepLayout(runs)`: `{ runs: Map(guid → { parts }), error, detail }`.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutResult {
    pub runs: Vec<(String, Vec<LayoutPart>)>,
    /// MW.1162: for each run that asked for a fixture fitting: why none was made (None: made)
    pub fix_why: Vec<(String, Option<String>)>,
    pub error: Option<&'static str>,
    pub detail: Option<ShortDetail>,
}

impl LayoutResult {
    pub fn ok(&self) -> bool {
        self.error.is_none()
    }
    pub fn parts_of(&self, guid: &str) -> &[LayoutPart] {
        self.runs.iter().find(|(g, _)| g == guid).map(|(_, p)| p.as_slice()).unwrap_or(&[])
    }
}

#[derive(Debug, Clone)]
struct Leg {
    a: [f64; 3],
    b: [f64; 3],
    l: f64,
    d: [f64; 3],
}

#[derive(Debug, Clone)]
enum EndFit {
    Bend(BendGeom),
    Reducer { a: [f64; 3], b: [f64; 3], d: [f64; 3], from: Section, to: Section, fit: Option<J> },
}

#[derive(Debug, Clone)]
enum CutKind {
    Tee(usize),
    Valve(RunValve),
    Weld,
}

#[derive(Debug, Clone)]
struct Cut {
    s: f64,
    half: f64,
    half_a: Option<f64>,
    half_b: Option<f64>,
    kind: CutKind,
    fix: Option<(f64, f64)>,
    fix_why: Option<String>,
    m: f64,
    mb: f64,
    mb2: f64,
    fit: Option<J>,
}

impl Cut {
    fn plain(s: f64, half: f64, kind: CutKind) -> Cut {
        Cut { s, half, half_a: None, half_b: None, kind, fix: None, fix_why: None, m: 0.0, mb: 0.0, mb2: 0.0, fit: None }
    }
}

#[derive(Debug, Clone)]
struct BendAt {
    i: usize,
    b: BendGeom,
}

#[derive(Debug, Clone)]
struct TeeWork {
    host: usize,
    leg: usize,
    leg_b: usize,
    s: f64,
    at: [f64; 3],
    branch: usize,
    e: usize,
    bd: [f64; 3],
    /// a branch marked wye that leans with the flow: its angle (`t.th`); `wye` is kept only when the fitting is a wye
    th: f64,
    wye: Option<f64>,
    face: Option<&'static str>,
    other: Option<usize>,
    skip: bool,
}

#[derive(Debug, Clone, Copy)]
struct Join {
    a_r: usize,
    a_e: usize,
    b_r: usize,
    b_e: usize,
}

#[derive(Debug, Clone)]
struct WRun {
    run: LayRun,
    sec: Section,
    legs: Vec<Leg>,
    wds: Vec<[f64; 3]>,
    trim: Vec<[f64; 2]>,
    by: Vec<[Vec<FitWhat>; 2]>,
    cuts: Vec<Vec<Cut>>,
    bends: Vec<BendAt>,
    end_fit: [Option<EndFit>; 2],
}

/// MW.1002: how far apart along the pipe two branches may meet it and still be one fitting (mm).
pub const DOUBLE_TOL: f64 = 5.0;

fn end_at(w: &WRun, e: usize) -> [f64; 3] {
    let v = &w.run.verts;
    if e == 0 { v[0] } else { v[v.len() - 1] }
}

fn same_size(a: &Section, b: &Section) -> bool {
    a.shape == b.shape && (a.w - b.w).abs() < 0.5 && (a.h - b.h).abs() < 0.5
}

fn touches(o: &WRun, i: usize, p: [f64; 3], foot: [f64; 3], tol: f64) -> bool {
    let off = sub(p, foot);
    if vlen(off) <= tol {
        return true;
    }
    let wd = o.wds[i];
    let up = cross(o.legs[i].d, wd);
    let x = dot(off, wd).abs();
    let y = dot(off, up).abs();
    let sec = &o.sec;
    if sec.round {
        return x.hypot(y) <= sec.w / 2.0 + 1.0;
    }
    x <= sec.w / 2.0 + 1.0 && y <= sec.h / 2.0 + 1.0
}

fn trim_by(w: &mut WRun, i: usize, k: usize, lt: f64, what: FitWhat) {
    w.trim[i][k] += lt;
    let mut f = what;
    f.len = lt;
    w.by[i][k].push(f);
}

fn what(kind: &'static str, at: [f64; 3], other: Option<String>) -> FitWhat {
    FitWhat { kind, at, other, other2: None, valve: None, len: 0.0 }
}

fn end_part(f: &EndFit, wd: [f64; 3], e: usize) -> LayoutPart {
    match f {
        EndFit::Bend(b) => LayoutPart::Bend { b: b.clone(), wd, fit: None, ports: Vec::new() },
        EndFit::Reducer { a, b, d, from, to, fit } => {
            // a reducer at the run's start points into the run: turn it round so it runs from the other run to this one
            if e == 1 {
                LayoutPart::Reducer { a: *a, b: *b, d: *d, wd, from: from.clone(), to: to.clone(), fit: fit.clone(), ports: Vec::new() }
            } else {
                LayoutPart::Reducer {
                    a: *b,
                    b: *a,
                    d: mul(*d, -1.0),
                    wd,
                    from: to.clone(),
                    to: from.clone(),
                    fit: fit.clone(),
                    ports: Vec::new(),
                }
            }
        }
    }
}

fn ports_of(p: &LayoutPart) -> Vec<PortPoint> {
    match p {
        LayoutPart::Segment { a, b, d, .. } | LayoutPart::Reducer { a, b, d, .. } | LayoutPart::Valve { a, b, d, .. } => {
            vec![PortPoint { p: *a, out: mul(*d, -1.0), flow: "SINK" }, PortPoint { p: *b, out: *d, flow: "SOURCE" }]
        }
        LayoutPart::Bend { b, .. } => {
            vec![PortPoint { p: b.p0, out: mul(b.d1, -1.0), flow: "SINK" }, PortPoint { p: b.p1, out: b.d2, flow: "SOURCE" }]
        }
        LayoutPart::Tee { at, d, bd, m, mb, ext, down, double, .. } => {
            let [e0, e1] = tee_run_ends(*at, *d, *m, *ext, *down);
            let mut v = vec![
                PortPoint { p: e0, out: mul(*d, -1.0), flow: "SINK" },
                PortPoint { p: e1, out: *d, flow: "SOURCE" },
                PortPoint { p: add(*at, mul(*bd, *mb)), out: *bd, flow: "SOURCE" },
            ];
            if let Some(x) = double {
                v.push(PortPoint { p: add(x.at2, mul(x.bd2, x.mb2)), out: x.bd2, flow: "SOURCE" });
            }
            v
        }
    }
}

fn cut_what(c: &Cut, l: &Leg, tees: &[TeeWork], wr: &[WRun]) -> FitWhat {
    match &c.kind {
        CutKind::Tee(ti) => {
            let t = &tees[*ti];
            FitWhat {
                kind: "tee",
                at: t.at,
                other: Some(wr[t.branch].run.guid.clone()),
                other2: t.other.map(|u| wr[tees[u].branch].run.guid.clone()),
                valve: None,
                len: c.half_a.unwrap_or(c.half),
            }
        }
        CutKind::Valve(v) => {
            FitWhat { kind: "valve", at: add(l.a, mul(l.d, c.s)), other: None, other2: None, valve: Some(v.kind.clone()), len: c.half }
        }
        CutKind::Weld => FitWhat { kind: "weld", at: add(l.a, mul(l.d, c.s)), other: None, other2: None, valve: None, len: c.half },
    }
}

fn parts_so_far(wr: &[WRun], out_parts: &[Vec<LayoutPart>]) -> Vec<(String, Vec<LayoutPart>)> {
    wr.iter().enumerate().map(|(i, w)| (w.run.guid.clone(), out_parts[i].clone())).collect()
}

fn short_result(
    wr: &[WRun],
    out_parts: &[Vec<LayoutPart>],
    ri: usize,
    leg_i: usize,
    l: &Leg,
    have: f64,
    left: &[FitWhat],
    right: &[FitWhat],
) -> LayoutResult {
    let fits: Vec<FitFit> = left
        .iter()
        .chain(right.iter())
        .map(|f| FitFit { kind: f.kind, at: f.at, other: f.other.clone(), other2: f.other2.clone(), valve: f.valve.clone() })
        .collect();
    let need: f64 = left.iter().chain(right.iter()).map(|f| f.len).sum();
    LayoutResult {
        runs: parts_so_far(wr, out_parts),
        fix_why: Vec::new(),
        error: Some("mep.err.short"),
        detail: Some(ShortDetail {
            run: wr[ri].run.guid.clone(),
            kind: wr[ri].run.kind.clone(),
            leg: leg_i,
            a: l.a,
            b: l.b,
            length: l.l,
            have,
            need,
            fits,
        }),
    }
}

fn refuse(wr: &[WRun], key: &'static str) -> LayoutResult {
    LayoutResult {
        runs: wr.iter().map(|w| (w.run.guid.clone(), Vec::new())).collect(),
        fix_why: Vec::new(),
        error: Some(key),
        detail: None,
    }
}

fn jlen(v: &J, k: &str) -> f64 {
    v.get(k).and_then(J::as_f64).unwrap_or(0.0)
}
fn fit_by(v: &Option<J>) -> Option<&str> {
    v.as_ref().and_then(|f| f.get("by")).and_then(J::as_str)
}

/// The size of a tee's arms (`dims` of the JS): the run part's half length `m`, the arm `mb` and where they came from.
fn tee_dims(wr: &[WRun], tees: &[TeeWork], ti: usize, wye: bool, tables: &HashMap<String, J>) -> (f64, f64, Option<J>) {
    let t = &tees[ti];
    let (host, branch) = (&wr[t.host], &wr[t.branch]);
    let (h, b) = (&host.sec, &branch.sec);
    let sn = if wye { t.th.sin() } else { 1.0 };
    let mut m = 25.0_f64.max(0.5 * b.w.max(b.h) / sn + 0.25 * h.w.max(h.h));
    let mut mb = 25.0_f64.max(0.5 * h.w.max(h.h) / sn + 0.25 * b.w.max(b.h));
    let spec_of = |mat: &str| tables.get(mat).cloned();
    let fit = tee_fit(&host.run.fit_json(), &branch.run.fit_json(), wye, &spec_of);
    // MW.1052: a tap on the top or bottom face: the arm is sized from the host's height, the run part from the branch's size across the run
    if t.face.is_some() {
        let hd = host.legs[t.leg].d;
        let bwd = branch.wds[t.leg_b];
        let bup = cross(t.bd, bwd);
        let ext = if b.round { b.w } else { dot(hd, bwd).abs() * b.w + dot(hd, bup).abs() * b.h };
        m = 25.0_f64.max(0.5 * ext + 0.25 * h.w.max(h.h));
        mb = 25.0_f64.max(0.5 * h.h + 0.25 * b.w.max(b.h));
    }
    if matches!(fit_by(&fit), Some("spec" | "catalogue")) {
        if let Some(f) = &fit {
            m = jlen(f, "run");
            mb = jlen(f, "branch");
        }
    }
    (m, mb, fit)
}

/// `mepLayout(runs)`: what the runs make (parts with their ports), or the refusal (`mep.err.points`,
/// `mep.err.back`, `mep.err.short` with `detail`, `mep.err.valve`). `reg` is the in-force family registry for
/// manufacturers' in-line families (a family that is gone cuts nothing).
pub fn mep_layout(runs: &[LayRun], reg: Option<&OemRegistry>) -> LayoutResult {
    let keep: Vec<&LayRun> = runs.iter().filter(|r| r.sec.is_some() && r.verts.len() >= 2).collect();
    let mut wr: Vec<WRun> = Vec::new();
    for r in keep {
        let Some(sec) = r.sec.clone() else { continue };
        wr.push(WRun {
            run: r.clone(),
            sec,
            legs: Vec::new(),
            wds: Vec::new(),
            trim: Vec::new(),
            by: Vec::new(),
            cuts: Vec::new(),
            bends: Vec::new(),
            end_fit: [None, None],
        });
    }
    let n = wr.len();
    let tables: HashMap<String, J> = wr.iter().filter_map(|w| w.run.table.clone().map(|t| (w.run.mat.clone(), t))).collect();
    let reducer_of =
        |wr: &[WRun], a: usize, b: usize| reducer_fit(&wr[a].run.fit_json(), &wr[b].run.fit_json(), &|mat: &str| tables.get(mat).cloned());
    for w in &mut wr {
        w.legs = w
            .run
            .verts
            .windows(2)
            .map(|p| {
                let a = p[0];
                let b = p[1];
                let l = dist(a, b);
                Leg { a, b, l, d: unit(sub(b, a)) }
            })
            .collect();
        if w.legs.iter().any(|l| l.l < 1.0) {
            return refuse(&wr, "mep.err.points");
        }
        w.wds = leg_wds(&w.legs);
    }
    let tol_of = |w: &WRun| -> f64 { 5.0_f64.max(w.sec.w.min(w.sec.h) * 0.3) };
    // where runs meet: end to end (joins), or an end on another run's line (tees)
    let mut joins: Vec<Join> = Vec::new();
    let mut tees: Vec<TeeWork> = Vec::new();
    let mut used: HashSet<String> = HashSet::new();
    // MW.1002: two pipe ends that meet ON a third pipe's line, coming from opposite sides of it, are two branches into it (one double
    // fitting), not a pipe running end to end through it. Only exactly two: with a third end there, all is joined as before.
    let back_to_back = |wr: &[WRun], r: usize, e: usize, o: usize, f: usize| -> bool {
        if wr[r].run.kind != "pipe" || o == r {
            return false;
        }
        let p = end_at(&wr[r], e);
        let q = end_at(&wr[o], f);
        let tol = tol_of(&wr[r]).max(tol_of(&wr[o]));
        let crowded = (0..n).any(|x| {
            wr[x].run.kind == wr[r].run.kind
                && [0usize, 1].iter().any(|&g| !(x == r && g == e) && !(x == o && g == f) && dist(end_at(&wr[x], g), p) <= tol)
        });
        if crowded {
            return false;
        }
        let out_of = |x: usize, g: usize| -> [f64; 3] {
            let v = &wr[x].run.verts;
            unit(sub(v[if g == 1 { v.len() - 2 } else { 1 }], end_at(&wr[x], g)))
        };
        (0..n).any(|hi| {
            if hi == r || hi == o || wr[hi].run.kind != wr[r].run.kind {
                return false;
            }
            wr[hi].legs.iter().enumerate().any(|(i, l)| {
                let sp = dot(sub(p, l.a), l.d);
                let sq = dot(sub(q, l.a), l.d);
                if sp <= 1.0 || sp >= l.l - 1.0 || (sp - sq).abs() > DOUBLE_TOL {
                    return false;
                }
                if !touches(&wr[hi], i, p, add(l.a, mul(l.d, sp)), tol) || !touches(&wr[hi], i, q, add(l.a, mul(l.d, sq)), tol) {
                    return false;
                }
                let side = |v: [f64; 3]| unit(sub(v, mul(l.d, dot(v, l.d))));
                dot(side(out_of(r, e)), side(out_of(o, f))) < -0.5
            })
        })
    };
    for ri in 0..n {
        for e in [0usize, 1] {
            let p = end_at(&wr[ri], e);
            let key = format!("{}:{}", wr[ri].run.guid, e);
            if used.contains(&key) {
                continue;
            }
            // FX.813: an end fixed to a port belongs to that port
            if wr[ri].run.ends[e] {
                continue;
            }
            let mut done = false;
            for oi in 0..n {
                if oi == ri || wr[oi].run.kind != wr[ri].run.kind {
                    continue;
                }
                for f in [0usize, 1] {
                    let okey = format!("{}:{}", wr[oi].run.guid, f);
                    if used.contains(&okey) || wr[oi].run.ends[f] {
                        continue;
                    }
                    if dist(p, end_at(&wr[oi], f)) <= tol_of(&wr[ri]).max(tol_of(&wr[oi])) && !back_to_back(&wr, ri, e, oi, f) {
                        joins.push(Join { a_r: ri, a_e: e, b_r: oi, b_e: f });
                        used.insert(key.clone());
                        used.insert(okey);
                        done = true;
                        break;
                    }
                }
                if done {
                    break;
                }
            }
            if done {
                continue;
            }
            for oi in 0..n {
                if oi == ri || wr[oi].run.kind != wr[ri].run.kind {
                    continue;
                }
                for i in 0..wr[oi].legs.len() {
                    let l = &wr[oi].legs[i];
                    let s = dot(sub(p, l.a), l.d);
                    if s <= 1.0 || s >= l.l - 1.0 {
                        continue;
                    }
                    let foot = add(l.a, mul(l.d, s));
                    if touches(&wr[oi], i, p, foot, tol_of(&wr[ri]).max(tol_of(&wr[oi]))) {
                        tees.push(TeeWork {
                            host: oi,
                            leg: i,
                            leg_b: 0,
                            s,
                            at: foot,
                            branch: ri,
                            e,
                            bd: [0.0; 3],
                            th: 0.0,
                            wye: None,
                            face: None,
                            other: None,
                            skip: false,
                        });
                        used.insert(key.clone());
                        done = true;
                        break;
                    }
                }
                if done {
                    break;
                }
            }
        }
    }
    for w in &mut wr {
        w.trim = vec![[0.0, 0.0]; w.legs.len()];
        w.by = vec![[Vec::new(), Vec::new()]; w.legs.len()];
        w.cuts = vec![Vec::new(); w.legs.len()];
        w.bends = Vec::new();
        w.end_fit = [None, None];
    }
    // elbows at a run's own corners
    for ri in 0..n {
        let corners = wr[ri].run.verts.len();
        for i in 1..corners.saturating_sub(1) {
            let d1 = wr[ri].legs[i - 1].d;
            let d2 = wr[ri].legs[i].d;
            let c = dot(d1, d2);
            if c > (0.5 * D2R).cos() {
                continue;
            }
            if c < (179.0 * D2R).cos() {
                return refuse(&wr, "mep.err.back");
            }
            let sec = wr[ri].sec.clone();
            let wd = wr[ri].wds[i - 1];
            let at = wr[ri].run.verts[i];
            let b = bend_at(at, d1, d2, bend_r(&sec, d1, d2, Some(wd)));
            trim_by(&mut wr[ri], i - 1, 1, b.t, what("bend", at, None));
            trim_by(&mut wr[ri], i, 0, b.t, what("bend", at, None));
            wr[ri].bends.push(BendAt { i, b });
        }
    }
    // end to end: an elbow (one size, turning), a reducer (two sizes) or nothing (one size, straight on)
    for j in joins {
        let mut a_r = j.a_r;
        let mut a_e = j.a_e;
        let mut b_r = j.b_r;
        let mut b_e = j.b_e;
        let swap = !(a_e == 1 && b_e == 0) && ((b_e == 1 && a_e == 0) || wr[b_r].run.guid < wr[a_r].run.guid);
        if swap {
            std::mem::swap(&mut a_r, &mut b_r);
            std::mem::swap(&mut a_e, &mut b_e);
        }
        let leg_a = if a_e == 1 { wr[a_r].legs.len() - 1 } else { 0 };
        let leg_b = if b_e == 1 { wr[b_r].legs.len() - 1 } else { 0 };
        let d_a = if a_e == 1 { wr[a_r].legs[leg_a].d } else { mul(wr[a_r].legs[leg_a].d, -1.0) };
        let d_b = if b_e == 0 { wr[b_r].legs[leg_b].d } else { mul(wr[b_r].legs[leg_b].d, -1.0) };
        let p_end = end_at(&wr[a_r], a_e);
        let k_a = if a_e == 1 { 1 } else { 0 };
        let k_b = if b_e == 0 { 0 } else { 1 };
        let turns = dot(d_a, d_b) <= (0.5 * D2R).cos();
        if turns && dot(d_a, d_b) < (179.0 * D2R).cos() {
            return refuse(&wr, "mep.err.back");
        }
        let sec_a = wr[a_r].sec.clone();
        let sec_b = wr[b_r].sec.clone();
        let guid_a = wr[a_r].run.guid.clone();
        let guid_b = wr[b_r].run.guid.clone();
        let kind_a = wr[a_r].run.kind.clone();
        if !same_size(&sec_a, &sec_b) {
            let big = sec_a.w.max(sec_a.h).max(sec_b.w.max(sec_b.h));
            let rf = reducer_of(&wr, a_r, b_r);
            let from_table = rf.as_ref().map(|f| jlen(f, "length")).filter(|x| *x != 0.0 && !x.is_nan());
            let l_r = from_table.unwrap_or_else(|| {
                if kind_a == "pipe" {
                    38.0_f64.max(big)
                } else {
                    150.0_f64.max((sec_a.w - sec_b.w).abs().max((sec_a.h - sec_b.h).abs()) / 2.0 / (15.0 * D2R).tan())
                }
            });
            if !turns {
                trim_by(&mut wr[a_r], leg_a, k_a, l_r, what("reducer", p_end, Some(guid_b.clone())));
                wr[a_r].end_fit[a_e] = Some(EndFit::Reducer {
                    a: sub(p_end, mul(d_a, l_r)),
                    b: p_end,
                    d: d_a,
                    from: sec_a.clone(),
                    to: sec_b.clone(),
                    fit: rf,
                });
                continue;
            }
            // #1988: sizes change AT a corner: an elbow of A's size, then the reducer on B's line, B's pipe trimmed to its small end
            let wd_a = wr[a_r].wds[leg_a];
            let b = bend_at(p_end, d_a, d_b, bend_r(&sec_a, d_a, d_b, Some(wd_a)));
            trim_by(&mut wr[a_r], leg_a, k_a, b.t, what("bend", p_end, Some(guid_b.clone())));
            trim_by(&mut wr[b_r], leg_b, k_b, b.t + l_r, what("reducer", p_end, Some(guid_a.clone())));
            wr[a_r].end_fit[a_e] = Some(EndFit::Bend(b.clone()));
            wr[b_r].end_fit[b_e] = Some(EndFit::Reducer {
                a: add(b.p1, mul(d_b, l_r)),
                b: b.p1,
                d: mul(d_b, -1.0),
                from: sec_b.clone(),
                to: sec_a.clone(),
                fit: rf,
            });
            continue;
        }
        if !turns {
            continue;
        }
        let wd_a = wr[a_r].wds[leg_a];
        let b = bend_at(p_end, d_a, d_b, bend_r(&sec_a, d_a, d_b, Some(wd_a)));
        trim_by(&mut wr[a_r], leg_a, k_a, b.t, what("bend", p_end, Some(guid_b.clone())));
        trim_by(&mut wr[b_r], leg_b, k_b, b.t, what("bend", p_end, Some(guid_a.clone())));
        wr[a_r].end_fit[a_e] = Some(EndFit::Bend(b));
    }
    // tees: the host is split round the joint, the branch stops short of it
    let mut tee_work = tees;
    for ti in 0..tee_work.len() {
        let (host, branch, leg, e, at) = (tee_work[ti].host, tee_work[ti].branch, tee_work[ti].leg, tee_work[ti].e, tee_work[ti].at);
        let leg_b = if e == 1 { wr[branch].legs.len() - 1 } else { 0 };
        let v = &wr[branch].run.verts;
        let from_v = if e == 1 { v[v.len() - 2] } else { v[1] };
        let bd = unit(sub(from_v, at));
        tee_work[ti].leg_b = leg_b;
        tee_work[ti].bd = bd;
        // 0.13 MEP.2: a branch marked as a wye that comes in leaning with the flow (at most 60 degrees from the drain's direction) is a WYE
        let hd = wr[host].legs[leg].d;
        let lean = dot(hd, mul(bd, -1.0));
        if wr[branch].run.junction.as_deref() == Some("wye") && lean >= 0.5 && lean < 0.9998 {
            let th = lean.min(1.0).acos();
            tee_work[ti].th = th;
            tee_work[ti].wye = Some(th);
        } else if wr[host].run.kind == "duct" && !wr[host].sec.round && hd[2].abs() < 0.9 {
            // MW.1052: a branch of a duct that meets a rectangular or oval duct from above or below (host leg not vertical) is a tap on that face
            let hwd = wr[host].wds[leg];
            let up = cross(hd, hwd);
            let u = dot(bd, up);
            if u.abs() > dot(bd, hwd).abs() {
                tee_work[ti].face = Some(if u > 0.0 { "top" } else { "bottom" });
            }
        }
    }
    // MW.1002: two branches of PIPE meeting one leg at one point (5 mm) from opposite sides are ONE double fitting. Three or more there, or
    // two on the same side, stay separate tees (and are refused for want of room, as before).
    let across2 = |tw: &[TeeWork], wr: &[WRun], t: usize| -> [f64; 3] {
        let hd = wr[tw[t].host].legs[tw[t].leg].d;
        unit(sub(tw[t].bd, mul(hd, dot(tw[t].bd, hd))))
    };
    let near = |tw: &[TeeWork], t: usize| -> Vec<usize> {
        (0..tw.len())
            .filter(|&u| u != t && tw[u].host == tw[t].host && tw[u].leg == tw[t].leg && (tw[u].s - tw[t].s).abs() <= DOUBLE_TOL)
            .collect()
    };
    let mut merged: HashSet<usize> = HashSet::new();
    for t in 0..tee_work.len() {
        if merged.contains(&t) || wr[tee_work[t].host].run.kind != "pipe" {
            continue;
        }
        let nb = near(&tee_work, t);
        if nb.len() != 1 || near(&tee_work, nb[0]).len() != 1 || dot(across2(&tee_work, &wr, t), across2(&tee_work, &wr, nb[0])) >= -0.5 {
            continue;
        }
        // the first arm is the larger branch (then the first by GlobalId): "host x branch x branch" reads large to small
        let size = |x: usize| wr[tee_work[x].branch].sec.w.max(wr[tee_work[x].branch].sec.h);
        let u = nb[0];
        let t_first = size(t) > size(u) + 0.5
            || ((size(t) - size(u)).abs() <= 0.5 && wr[tee_work[t].branch].run.guid <= wr[tee_work[u].branch].run.guid);
        let (a, b) = if t_first { (t, u) } else { (u, t) };
        merged.insert(a);
        merged.insert(b);
        tee_work[a].other = Some(b);
        tee_work[b].skip = true;
    }
    let mut fix_why_out: Vec<(String, Option<String>)> = Vec::new();
    for ti in 0..tee_work.len() {
        if tee_work[ti].skip {
            continue;
        }
        let u = tee_work[ti].other;
        let wye = match u {
            Some(u) => tee_work[ti].wye.is_some() && tee_work[u].wye.is_some(),
            None => tee_work[ti].wye.is_some(),
        };
        if !wye {
            tee_work[ti].wye = None;
        }
        let (mut m, mb, mut fit) = tee_dims(&wr, &tee_work, ti, wye, &tables);
        let mut mb2 = 0.0;
        if let Some(u) = u {
            if !wye {
                tee_work[u].wye = None;
            }
            let (m2, mbu, fit2) = tee_dims(&wr, &tee_work, u, wye, &tables);
            m = m.max(m2);
            mb2 = mbu;
            if fit.is_some() && fit_by(&fit) != fit_by(&fit2) {
                fit = Some(json!({ "by": "run" }));
            }
        }
        // MW.1162: the double fixture fitting, when both branches ask for it, on a drain, waste or vent stack
        let (host, leg, branch) = (tee_work[ti].host, tee_work[ti].leg, tee_work[ti].branch);
        let mut fix: Option<(f64, f64)> = None;
        let mut fix_why: Option<String> = None;
        let asks: Vec<usize> = [Some(ti), u]
            .iter()
            .flatten()
            .copied()
            .filter(|x| wr[tee_work[*x].branch].run.junction.as_deref() == Some("fixture"))
            .collect();
        if !asks.is_empty() {
            let hd = wr[host].legs[leg].d;
            let steep = (20.0 * D2R).cos();
            fix_why = if u.is_none() || asks.len() < 2 {
                Some("mep.join.why.one".into())
            } else if !(system_drain(&wr[host].run.system) || wr[host].run.system == "vent") {
                Some("mep.join.why.system".into())
            } else if hd[2].abs() < steep {
                Some("mep.join.why.flat".into())
            } else {
                None
            };
            if fix_why.is_none() {
                if let Some(u) = u {
                    let ext = crate::mep_model_pure::fixture_sweep(wr[branch].sec.w, mb)
                        .max(crate::mep_model_pure::fixture_sweep(wr[tee_work[u].branch].sec.w, mb2));
                    fix = Some((ext, if hd[2] < 0.0 { 1.0 } else { -1.0 }));
                }
            }
            for x in &asks {
                fix_why_out.push((wr[tee_work[*x].branch].run.guid.clone(), fix_why.clone()));
            }
        }
        let s = tee_work[ti].s;
        let mut cut = Cut::plain(s, m, CutKind::Tee(ti));
        if let Some((ext, down)) = fix {
            if down > 0.0 {
                cut.half_b = Some(m + ext);
            } else {
                cut.half_a = Some(m + ext);
            }
        }
        cut.fix = fix;
        cut.fix_why = fix_why;
        cut.m = m;
        cut.mb = mb;
        cut.mb2 = mb2;
        cut.fit = fit;
        wr[host].cuts[leg].push(cut);
        // a tap: the branch may end anywhere from the center line to the face; it is cut where the arm ends (center line + mb)
        let (at, bd, e, leg_b) = (tee_work[ti].at, tee_work[ti].bd, tee_work[ti].e, tee_work[ti].leg_b);
        let tb = if tee_work[ti].face.is_some() { 0.0_f64.max(mb - dot(sub(end_at(&wr[branch], e), at), bd)) } else { mb };
        let host_guid = wr[host].run.guid.clone();
        trim_by(&mut wr[branch], leg_b, if e == 1 { 1 } else { 0 }, tb, what("tee", at, Some(host_guid.clone())));
        if let Some(u) = u {
            let (ub, ue, uleg_b, uat) = (tee_work[u].branch, tee_work[u].e, tee_work[u].leg_b, tee_work[u].at);
            trim_by(&mut wr[ub], uleg_b, if ue == 1 { 1 } else { 0 }, mb2, what("tee", uat, Some(host_guid)));
        }
    }
    // welds that cut straight pipe (spools), by distance along the run
    for ri in 0..n {
        let welds = wr[ri].run.weld_cuts.clone();
        for s0 in welds {
            let mut x = s0;
            let mut i = 0usize;
            while i < wr[ri].legs.len() && x > wr[ri].legs[i].l {
                x -= wr[ri].legs[i].l;
                i += 1;
            }
            if i < wr[ri].legs.len() {
                wr[ri].cuts[i].push(Cut::plain(x, 0.0, CutKind::Weld));
            }
        }
    }
    // valves on pipes and ducts, by distance along the run
    for ri in 0..n {
        let valves = wr[ri].run.valves.clone();
        let kind = wr[ri].run.kind.clone();
        let sec = wr[ri].sec.clone();
        for v in valves {
            let lv: f64;
            if v.kind == OEM_KIND {
                let Some(f) = reg.and_then(|g| v.fam.as_deref().and_then(|id| g.family_by_id(id))) else { continue };
                let Ok(frame) = inline_frame(f) else { continue };
                if f.ports.first().is_none_or(|p| p.kind != kind.as_str()) {
                    continue;
                }
                lv = frame.l;
            } else {
                if !inline_of(&v.kind).is_some_and(|i| i.on == kind.as_str()) {
                    return refuse(&wr, "mep.err.valve");
                }
                let od_or_w = sec.od.filter(|x| *x != 0.0).unwrap_or(sec.w);
                lv = inline_length(&v.kind, od_or_w);
            }
            let mut s = v.s;
            let mut i = 0usize;
            while i < wr[ri].legs.len() && s > wr[ri].legs[i].l {
                s -= wr[ri].legs[i].l;
                i += 1;
            }
            if i >= wr[ri].legs.len() {
                return refuse(&wr, "mep.err.valve");
            }
            wr[ri].cuts[i].push(Cut::plain(s, lv / 2.0, CutKind::Valve(v.clone())));
        }
    }
    // the parts, in order along each run
    let mut out_parts: Vec<Vec<LayoutPart>> = vec![Vec::new(); n];
    for ri in 0..n {
        if let Some(f) = &wr[ri].end_fit[0] {
            out_parts[ri].push(end_part(f, wr[ri].wds[0], 0));
        }
        for i in 0..wr[ri].legs.len() {
            let l = wr[ri].legs[i].clone();
            let wd = wr[ri].wds[i];
            if let Some(bend) = wr[ri].bends.iter().find(|x| x.i == i) {
                let bwd = if i > 0 { wr[ri].wds[i - 1] } else { wd };
                out_parts[ri].push(LayoutPart::Bend { b: bend.b.clone(), wd: bwd, fit: None, ports: Vec::new() });
            }
            let mut cuts = wr[ri].cuts[i].clone();
            cuts.sort_by(|a, b| a.s.partial_cmp(&b.s).unwrap_or(std::cmp::Ordering::Equal));
            let mut s0 = wr[ri].trim[i][0];
            let mut before: Vec<FitWhat> = wr[ri].by[i][0].clone();
            for c in &cuts {
                let h_a = c.half_a.unwrap_or(c.half);
                let h_b = c.half_b.unwrap_or(c.half);
                let s1 = c.s - h_a;
                let cw = cut_what(c, &l, &tee_work, &wr);
                if s1 - s0 < 1.0 {
                    let have = s1 - s0 + before.iter().map(|f| f.len).sum::<f64>() + h_a;
                    let left = before.clone();
                    let right = vec![cw];
                    return short_result(&wr, &out_parts, ri, i, &l, have, &left, &right);
                }
                let mut after = cw.clone();
                after.len = h_b;
                before = vec![after];
                out_parts[ri].push(LayoutPart::Segment {
                    a: add(l.a, mul(l.d, s0)),
                    b: add(l.a, mul(l.d, s1)),
                    d: l.d,
                    wd,
                    ports: Vec::new(),
                });
                if matches!(c.kind, CutKind::Weld) {
                    s0 = c.s;
                    continue;
                }
                let a = add(l.a, mul(l.d, c.s - h_a));
                let b = add(l.a, mul(l.d, c.s + h_b));
                match &c.kind {
                    CutKind::Tee(ti) => {
                        let t = &tee_work[*ti];
                        let bsec = wr[t.branch].sec.clone();
                        let bguid = wr[t.branch].run.guid.clone();
                        let double = t.other.map(|u| {
                            let o = &tee_work[u];
                            DoubleTee {
                                bd2: o.bd,
                                at2: o.at,
                                mb2: c.mb2,
                                run2: wr[o.branch].run.guid.clone(),
                                branch_sec2: wr[o.branch].sec.clone(),
                                angle2: if t.wye.is_some() { o.wye } else { None },
                            }
                        });
                        let (form, ext, down) = match c.fix {
                            Some((ext, down)) => (Some("fixture"), Some(ext), Some(down)),
                            None if t.wye.is_some() => (Some("wye"), None, None),
                            None => (None, None, None),
                        };
                        out_parts[ri].push(LayoutPart::Tee {
                            form,
                            angle: t.wye,
                            ext,
                            down,
                            fix_why: c.fix_why.clone(),
                            face: t.face,
                            double,
                            fit: c.fit.clone(),
                            at: t.at,
                            d: l.d,
                            bd: t.bd,
                            m: c.m,
                            mb: c.mb,
                            wd,
                            branch_guid: bguid,
                            branch_sec: bsec,
                            a,
                            b,
                            ports: Vec::new(),
                        });
                    }
                    CutKind::Valve(v) => out_parts[ri].push(LayoutPart::Valve { a, b, d: l.d, wd, valve: v.clone(), ports: Vec::new() }),
                    CutKind::Weld => {}
                }
                s0 = c.s + h_b;
            }
            let s1 = l.l - wr[ri].trim[i][1];
            if s1 - s0 < 1.0 {
                let right = wr[ri].by[i][1].clone();
                let have = s1 - s0 + before.iter().map(|f| f.len).sum::<f64>() + right.iter().map(|f| f.len).sum::<f64>();
                return short_result(&wr, &out_parts, ri, i, &l, have, &before, &right);
            }
            out_parts[ri].push(LayoutPart::Segment { a: add(l.a, mul(l.d, s0)), b: add(l.a, mul(l.d, s1)), d: l.d, wd, ports: Vec::new() });
        }
        if let Some(f) = &wr[ri].end_fit[1] {
            out_parts[ri].push(end_part(f, wr[ri].wds[wr[ri].wds.len() - 1], 1));
        }
        // the ports, and where a bend's length came from (a pipe in a spec with a fittings table, or a catalogue steel run)
        let w = &wr[ri];
        let spec_elbow_ok = w.run.table.as_ref().is_some_and(|t| has_fittings(Some(t))) && w.run.kind == "pipe";
        let elbow_in_table = w.run.table.as_ref().zip(w.run.p_size.as_deref()).is_some_and(|(t, s)| {
            t.get("sizes").and_then(J::as_array).is_some_and(|a| {
                a.iter().any(|x| x.get("name").and_then(J::as_str) == Some(s) && x.get("e90").and_then(J::as_f64).is_some_and(|e| e != 0.0))
            })
        });
        let catalogued = crate::mep_model_pure::catalog_size(&w.run.fit_json()).is_some();
        for p in out_parts[ri].iter_mut() {
            let ports = ports_of(p);
            match p {
                LayoutPart::Segment { ports: slot, .. }
                | LayoutPart::Reducer { ports: slot, .. }
                | LayoutPart::Valve { ports: slot, .. }
                | LayoutPart::Tee { ports: slot, .. } => *slot = ports,
                LayoutPart::Bend { b, fit, ports: slot, .. } => {
                    *slot = ports;
                    if spec_elbow_ok {
                        *fit = Some(json!({ "by": if !w.run.no_fit && elbow_in_table { "spec" } else { "run" }, "run": b.t }));
                    } else if w.run.catalogue && !w.run.no_fit && w.run.kind == "pipe" && catalogued {
                        *fit = Some(json!({ "by": "catalogue", "run": b.t }));
                    }
                }
            }
        }
    }
    LayoutResult { runs: parts_so_far(&wr, &out_parts), fix_why: fix_why_out, error: None, detail: None }
}

/// `layoutFit(runs)`: `mepLayout`, with the fallback for a fittings table: where a leg is too short for the table's lengths, the runs that
/// meet there are sized from the run again (marked so), rather than the whole level refused. `catalogue` holds the GlobalIds of the runs
/// marked to draw their fittings at the catalogue's lengths. → the layout and the GlobalIds of the runs that fell back (`noFit`).
pub fn layout_fit(
    runs: &[Run],
    catalogue: &HashSet<String>,
    spec_reg: Option<&SpecRegistry>,
    oem: Option<&OemRegistry>,
) -> (LayoutResult, HashSet<String>) {
    let mut no_fit: HashSet<String> = HashSet::new();
    loop {
        let lr: Vec<LayRun> =
            runs.iter().map(|r| LayRun::from_run_fit(r, spec_reg, catalogue.contains(&r.guid), no_fit.contains(&r.guid))).collect();
        let l = mep_layout(&lr, oem);
        let Some(d) = l.detail.as_ref().filter(|_| l.error == Some("mep.err.short")) else { return (l, no_fit) };
        let mut near: HashSet<String> = HashSet::new();
        near.insert(d.run.clone());
        for f in &d.fits {
            near.extend(f.other.iter().cloned());
            near.extend(f.other2.iter().cloned());
        }
        let again: Vec<String> = lr
            .iter()
            .filter(|r| near.contains(&r.guid) && !no_fit.contains(&r.guid) && (r.has_table() || r.catalogue))
            .map(|r| r.guid.clone())
            .collect();
        if again.is_empty() {
            return (l, no_fit);
        }
        no_fit.extend(again);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mep_model::{Run, RunEnd, RunValve};

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} vs {b}");
    }
    fn near(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() < tol, "{a} vs {b}");
    }
    fn vclose(a: [f64; 3], b: [f64; 3]) {
        for i in 0..3 {
            assert!((a[i] - b[i]).abs() < 1e-6, "{} vs {} at {i}", a[i], b[i]);
        }
    }

    fn run(
        guid: &str,
        kind: &str,
        system: &str,
        mat: &str,
        cls: &str,
        size: &str,
        shape: &str,
        w: f64,
        h: f64,
        points: &[[f64; 3]],
    ) -> Run {
        Run {
            id: 0.0,
            guid: guid.into(),
            storey: None,
            kind: kind.into(),
            system: system.into(),
            points: points.to_vec(),
            mat: mat.into(),
            cls: cls.into(),
            size: size.into(),
            shape: shape.into(),
            flex: false,
            w,
            h,
            slope: 0.0,
            flow: 0.0,
            role: "branch".into(),
            junction: None,
            valves: Vec::new(),
            ends: [None, None],
            instruments: Vec::new(),
            instruments_set: false,
            insulation: 0.0,
            spool_max: 0.0,
            line: String::new(),
            open_why: String::new(),
            open_why_set: false,
            field_welds: Vec::new(),
            catalogue: None,
            junction_set: false,
            no_fit: false,
            parts: Vec::new(),
        }
    }

    fn lay(runs: &[Run]) -> LayoutResult {
        let lr: Vec<LayRun> = runs.iter().map(|r| LayRun::from_run(r, None)).collect();
        mep_layout(&lr, None)
    }

    #[test]
    fn mep_layout_parts_as_the_js() {
        // A. pipe L with a gate valve at 1000 mm
        let mut a =
            run("A", "pipe", "cw", "copper", "L", "3/4", "round", 0.0, 0.0, &[[0.0, 0.0, 0.0], [2000.0, 0.0, 0.0], [2000.0, 1500.0, 0.0]]);
        a.valves = vec![RunValve { s: 1000.0, kind: "gate".into(), fam: None, kpa: None }];
        let out = lay(&[a]);
        assert!(out.ok());
        let p = out.parts_of("A");
        assert_eq!(p.iter().map(LayoutPart::kind).collect::<Vec<_>>(), ["segment", "valve", "segment", "bend", "segment"]);
        match &p[0] {
            LayoutPart::Segment { a, b, d, wd, ports } => {
                vclose(*a, [0.0, 0.0, 0.0]);
                close(b[0], 962.5);
                vclose(*d, [1.0, 0.0, 0.0]);
                vclose(*wd, [0.0, 1.0, 0.0]);
                assert_eq!(ports.len(), 2);
                assert_eq!(ports[0].flow, "SINK");
                vclose(ports[0].out, [-1.0, 0.0, 0.0]);
                close(ports[1].p[0], 962.5);
                assert_eq!(ports[1].flow, "SOURCE");
            }
            _ => panic!("segment expected"),
        }
        match &p[1] {
            LayoutPart::Valve { a, b, valve, .. } => {
                close(a[0], 962.5);
                close(b[0], 1037.5);
                assert_eq!((valve.s, valve.kind.as_str()), (1000.0, "gate"));
            }
            _ => panic!("valve expected"),
        }
        match &p[2] {
            LayoutPart::Segment { a, b, .. } => {
                close(a[0], 1037.5);
                close(b[0], 1977.775);
            }
            _ => panic!("segment expected"),
        }
        match &p[3] {
            LayoutPart::Bend { b, wd, ports, .. } => {
                vclose(b.p0, [1977.775, 0.0, 0.0]);
                vclose(b.p1, [2000.0, 22.225, 0.0]);
                vclose(b.center, [1977.775, 22.225, 0.0]);
                vclose(b.n, [0.0, 1.0, 0.0]);
                close(b.th, std::f64::consts::FRAC_PI_2);
                close(b.t, 22.225);
                close(b.r, 22.225);
                vclose(b.d1, [1.0, 0.0, 0.0]);
                vclose(b.d2, [0.0, 1.0, 0.0]);
                vclose(*wd, [0.0, 1.0, 0.0]);
                assert_eq!((ports[0].flow, ports[1].flow), ("SINK", "SOURCE"));
                vclose(ports[1].out, [0.0, 1.0, 0.0]);
            }
            _ => panic!("bend expected"),
        }
        match &p[4] {
            LayoutPart::Segment { a, b, d, wd, .. } => {
                close(a[1], 22.225);
                close(b[1], 1500.0);
                vclose(*d, [0.0, 1.0, 0.0]);
                vclose(*wd, [-1.0, 0.0, 0.0]);
            }
            _ => panic!("segment expected"),
        }

        // B. a branch duct ending on a host duct's line: tee at 2500, m = max(25, 0.5*300 + 0.25*600) = 300, mb = max(25, 0.5*600 + 0.25*300) = 375
        let host = run("H", "duct", "supply", "", "", "", "rect", 600.0, 400.0, &[[0.0, 0.0, 0.0], [5000.0, 0.0, 0.0]]);
        let br = run("B", "duct", "supply", "", "", "", "rect", 300.0, 200.0, &[[2500.0, 2000.0, 0.0], [2500.0, 0.0, 0.0]]);
        let out = lay(&[host, br]);
        assert!(out.ok());
        let h = out.parts_of("H");
        assert_eq!(h.iter().map(LayoutPart::kind).collect::<Vec<_>>(), ["segment", "tee", "segment"]);
        match &h[1] {
            LayoutPart::Tee { form, angle, at, d, bd, m, mb, branch_guid, branch_sec, a, b, ports, .. } => {
                assert_eq!((*form, *angle), (None, None));
                vclose(*at, [2500.0, 0.0, 0.0]);
                vclose(*d, [1.0, 0.0, 0.0]);
                vclose(*bd, [0.0, 1.0, 0.0]);
                close(*m, 300.0);
                close(*mb, 375.0);
                assert_eq!(branch_guid.as_str(), "B");
                assert_eq!((branch_sec.w, branch_sec.h, branch_sec.label.as_str()), (300.0, 200.0, "300×200"));
                vclose(*a, [2200.0, 0.0, 0.0]);
                vclose(*b, [2800.0, 0.0, 0.0]);
                assert_eq!(ports.len(), 3);
                vclose(ports[0].p, [2200.0, 0.0, 0.0]);
                vclose(ports[1].p, [2800.0, 0.0, 0.0]);
                vclose(ports[2].p, [2500.0, 375.0, 0.0]);
                vclose(ports[2].out, [0.0, 1.0, 0.0]);
                assert_eq!(ports[2].flow, "SOURCE");
            }
            _ => panic!("tee expected"),
        }
        let bparts = out.parts_of("B");
        assert_eq!(bparts.len(), 1);
        match &bparts[0] {
            LayoutPart::Segment { a, b, d, wd, .. } => {
                vclose(*a, [2500.0, 2000.0, 0.0]);
                vclose(*b, [2500.0, 375.0, 0.0]);
                vclose(*d, [0.0, -1.0, 0.0]);
                vclose(*wd, [1.0, 0.0, 0.0]);
            }
            _ => panic!("segment expected"),
        }

        // C. a reducer between two pipe runs end to end: Lr = max(38, 60.325) = 60.325 on the first run
        let c1 = run("C1", "pipe", "chw", "steel", "40", "2", "round", 0.0, 0.0, &[[0.0, 0.0, 0.0], [2000.0, 0.0, 0.0]]);
        let c2 = run("C2", "pipe", "chw", "steel", "40", "1-1/2", "round", 0.0, 0.0, &[[2000.0, 0.0, 0.0], [4000.0, 0.0, 0.0]]);
        let out = lay(&[c1, c2]);
        assert!(out.ok());
        let c1p = out.parts_of("C1");
        assert_eq!(c1p.iter().map(LayoutPart::kind).collect::<Vec<_>>(), ["segment", "reducer"]);
        match &c1p[0] {
            LayoutPart::Segment { a, b, .. } => {
                vclose(*a, [0.0, 0.0, 0.0]);
                close(b[0], 1939.675);
            }
            _ => panic!("segment"),
        }
        match &c1p[1] {
            LayoutPart::Reducer { a, b, d, from, to, ports, .. } => {
                close(a[0], 1939.675);
                vclose(*b, [2000.0, 0.0, 0.0]);
                vclose(*d, [1.0, 0.0, 0.0]);
                assert_eq!((from.label.as_str(), to.label.as_str()), ("2\"", "1-1/2\""));
                close(from.od.unwrap(), 60.325);
                close(to.od.unwrap(), 48.26);
                assert_eq!(ports.len(), 2);
            }
            _ => panic!("reducer"),
        }
        let c2p = out.parts_of("C2");
        assert_eq!(c2p.len(), 1);
        match &c2p[0] {
            LayoutPart::Segment { a, b, .. } => {
                vclose(*a, [2000.0, 0.0, 0.0]);
                vclose(*b, [4000.0, 0.0, 0.0]);
            }
            _ => panic!("segment"),
        }

        // D. an elbow between two same-size runs turning at a shared end
        let d1 = run("D1", "pipe", "cw", "copper", "L", "3/4", "round", 0.0, 0.0, &[[0.0, 0.0, 0.0], [2000.0, 0.0, 0.0]]);
        let d2 = run("D2", "pipe", "cw", "copper", "L", "3/4", "round", 0.0, 0.0, &[[2000.0, 0.0, 0.0], [2000.0, 1000.0, 0.0]]);
        let out = lay(&[d1, d2]);
        assert!(out.ok());
        assert_eq!(out.parts_of("D1").iter().map(LayoutPart::kind).collect::<Vec<_>>(), ["segment", "bend"]);
        match &out.parts_of("D1")[1] {
            LayoutPart::Bend { b, .. } => {
                vclose(b.p0, [1977.775, 0.0, 0.0]);
                vclose(b.p1, [2000.0, 22.225, 0.0]);
            }
            _ => panic!("bend"),
        }
        match &out.parts_of("D2")[0] {
            LayoutPart::Segment { a, .. } => vclose(*a, [2000.0, 22.225, 0.0]),
            _ => panic!("segment"),
        }

        // E. rectangular duct L-turn: the bend radius is the width in the bend plane (400), not the height
        let e = run("E", "duct", "supply", "", "", "", "rect", 400.0, 200.0, &[[0.0, 0.0, 0.0], [2000.0, 0.0, 0.0], [2000.0, 2000.0, 0.0]]);
        let out = lay(&[e]);
        assert!(out.ok());
        let ep = out.parts_of("E");
        assert_eq!(ep.iter().map(LayoutPart::kind).collect::<Vec<_>>(), ["segment", "bend", "segment"]);
        match &ep[1] {
            LayoutPart::Bend { b, .. } => {
                close(b.r, 400.0);
                close(b.t, 400.0);
                vclose(b.p0, [1600.0, 0.0, 0.0]);
                vclose(b.p1, [2000.0, 400.0, 0.0]);
            }
            _ => panic!("bend"),
        }
        match &ep[2] {
            LayoutPart::Segment { a, b, .. } => {
                vclose(*a, [2000.0, 400.0, 0.0]);
                vclose(*b, [2000.0, 2000.0, 0.0]);
            }
            _ => panic!("segment"),
        }

        // F. a wye branch leaning downstream (45 degrees): form wye, angle pi/4, m and mb from sin(angle)
        let fh = run("FH", "pipe", "san", "pvc", "40", "4", "round", 0.0, 0.0, &[[0.0, 0.0, 0.0], [6000.0, 0.0, 0.0]]);
        let mut fb = run("FB", "pipe", "san", "pvc", "40", "2", "round", 0.0, 0.0, &[[1500.0, 1500.0, 0.0], [3000.0, 0.0, 0.0]]);
        fb.junction = Some("wye".into());
        let out = lay(&[fh.clone(), fb]);
        assert!(out.ok());
        let fh_parts = out.parts_of("FH");
        match &fh_parts[1] {
            LayoutPart::Tee { form, angle, at, bd, m, mb, a, b, .. } => {
                assert_eq!(*form, Some("wye"));
                close(angle.unwrap(), std::f64::consts::FRAC_PI_4);
                vclose(*at, [3000.0, 0.0, 0.0]);
                close(bd[0], -0.7071067811865476);
                close(bd[1], 0.7071067811865476);
                near(*m, 71.231217, 1e-4);
                near(*mb, 95.903555, 1e-4);
                near(a[0], 2928.768783, 1e-4);
                near(b[0], 3071.231217, 1e-4);
            }
            _ => panic!("wye tee expected"),
        }
        // the same branch without the wye mark is a square tee: m = 0.5*60.325 + 0.25*114.3 = 58.7375
        let fb_plain = run("FB2", "pipe", "san", "pvc", "40", "2", "round", 0.0, 0.0, &[[4500.0, 1500.0, 0.0], [3000.0, 0.0, 0.0]]);
        let out = lay(&[fh.clone(), fb_plain]);
        assert!(out.ok());
        match &out.parts_of("FH")[1] {
            LayoutPart::Tee { form, angle, m, mb, .. } => {
                assert_eq!((*form, *angle), (None, None));
                close(*m, 58.7375);
                close(*mb, 72.23125);
            }
            _ => panic!("tee expected"),
        }

        // G. weld cuts on a straight pipe: three segments at the two weld stations
        let mut g = run("G", "pipe", "hw", "steel", "40", "2", "round", 0.0, 0.0, &[[0.0, 0.0, 0.0], [3000.0, 0.0, 0.0]]);
        g.field_welds = vec![1000.0, 2000.0];
        let mut lr = LayRun::from_run(&g, None);
        lr.weld_cuts = vec![1000.0, 2000.0];
        let out = mep_layout(&[lr], None);
        assert!(out.ok());
        let gp = out.parts_of("G");
        assert_eq!(gp.len(), 3);
        let starts: Vec<f64> = gp
            .iter()
            .map(|p| match p {
                LayoutPart::Segment { a, .. } => a[0],
                _ => panic!("segment"),
            })
            .collect();
        let ends: Vec<f64> = gp
            .iter()
            .map(|p| match p {
                LayoutPart::Segment { b, .. } => b[0],
                _ => panic!("segment"),
            })
            .collect();
        assert_eq!((starts, ends), (vec![0.0, 1000.0, 2000.0], vec![1000.0, 2000.0, 3000.0]));

        // H. ends fixed to ports are not joined to each other: two plain segments
        let mut h1 = run("H1", "pipe", "cw", "copper", "L", "3/4", "round", 0.0, 0.0, &[[0.0, 0.0, 0.0], [2000.0, 0.0, 0.0]]);
        h1.ends = [None, Some(RunEnd { eq: "E".into(), port: "p".into() })];
        let mut h2 = run("H2", "pipe", "cw", "copper", "L", "3/4", "round", 0.0, 0.0, &[[2000.0, 0.0, 0.0], [4000.0, 0.0, 0.0]]);
        h2.ends = [Some(RunEnd { eq: "F".into(), port: "q".into() }), None];
        let out = lay(&[h1, h2]);
        assert!(out.ok());
        assert_eq!(out.parts_of("H1").len(), 1);
        assert_eq!(out.parts_of("H2").len(), 1);

        // I. runVertices applies the slope from the first point along the horizontal length
        let mut ir =
            run("I", "pipe", "san", "pvc", "40", "3", "round", 0.0, 0.0, &[[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], [1000.0, 1000.0, 0.0]]);
        ir.slope = 0.02;
        let v = run_vertices(&ir);
        assert_eq!(v.len(), 3);
        vclose(v[0], [0.0, 0.0, 0.0]);
        vclose(v[1], [1000.0, 0.0, -20.0]);
        vclose(v[2], [1000.0, 1000.0, -40.0]);
    }

    #[test]
    fn mep_layout_refusals_as_the_js() {
        // a zero-length run is filtered out (fewer than two corners after the 0.5 mm dedupe): no error, no entry
        let x1 = run("X1", "pipe", "cw", "copper", "L", "3/4", "round", 0.0, 0.0, &[[0.0, 0.0, 0.0], [0.0, 0.0, 0.0]]);
        let out = lay(&[x1]);
        assert!(out.ok());
        assert!(out.runs.is_empty());

        // a run doubling back on itself
        let x2 = run("X2", "pipe", "cw", "copper", "L", "3/4", "round", 0.0, 0.0, &[[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0], [0.0, 0.0, 0.0]]);
        let out = lay(&[x2]);
        assert_eq!(out.error, Some("mep.err.back"));
        assert_eq!(out.parts_of("X2").len(), 0);

        // a leg too short for its valve: detail names the leg, the piece left and what the fitting needs
        let mut x3 = run("X3", "pipe", "cw", "copper", "L", "3/4", "round", 0.0, 0.0, &[[0.0, 0.0, 0.0], [500.0, 0.0, 0.0]]);
        x3.valves = vec![RunValve { s: 10.0, kind: "gate".into(), fam: None, kpa: None }];
        let out = lay(&[x3]);
        assert_eq!(out.error, Some("mep.err.short"));
        let d = out.detail.expect("short detail");
        assert_eq!((d.run.as_str(), d.kind.as_str(), d.leg), ("X3", "pipe", 0));
        vclose(d.a, [0.0, 0.0, 0.0]);
        vclose(d.b, [500.0, 0.0, 0.0]);
        close(d.length, 500.0);
        close(d.have, 10.0);
        close(d.need, 37.5);
        assert_eq!(d.fits.len(), 1);
        assert_eq!(
            (d.fits[0].kind, d.fits[0].at, d.fits[0].other.clone(), d.fits[0].valve.clone()),
            ("valve", [10.0, 0.0, 0.0], None, Some("gate".into()))
        );

        // a valve past the end of the run
        let mut x4 = run("X4", "pipe", "cw", "copper", "L", "3/4", "round", 0.0, 0.0, &[[0.0, 0.0, 0.0], [500.0, 0.0, 0.0]]);
        x4.valves = vec![RunValve { s: 600.0, kind: "gate".into(), fam: None, kpa: None }];
        assert_eq!(lay(&[x4]).error, Some("mep.err.valve"));

        // a gate valve on a duct is refused
        let mut x5 = run("X5", "duct", "supply", "", "", "", "rect", 400.0, 200.0, &[[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0]]);
        x5.valves = vec![RunValve { s: 500.0, kind: "gate".into(), fam: None, kpa: None }];
        assert_eq!(lay(&[x5]).error, Some("mep.err.valve"));

        // a gate valve mid-segment cuts the straight pipe round it (half its length each way)
        let mut x6 = run("X6", "pipe", "cw", "copper", "L", "3/4", "round", 0.0, 0.0, &[[0.0, 0.0, 0.0], [1000.0, 0.0, 0.0]]);
        x6.valves = vec![RunValve { s: 500.0, kind: "gate".into(), fam: None, kpa: None }];
        let out = lay(&[x6]);
        assert!(out.ok());
        let p = out.parts_of("X6");
        assert_eq!(p.iter().map(LayoutPart::kind).collect::<Vec<_>>(), ["segment", "valve", "segment"]);
        match &p[1] {
            LayoutPart::Valve { a, b, .. } => {
                close(a[0], 462.5);
                close(b[0], 537.5);
            }
            _ => panic!("valve"),
        }
    }
}
