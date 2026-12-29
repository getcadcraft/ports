//! cc-clashfix (`app/clashfix/`, 0.9 EG.42, MW.1501): the sandbox a clash proposal is judged in. `geom.js` (boxes, clashes, clearance),
//! `disciplines.js` (who owns what, the limits and cost proxies), `services.js` (which service gives way, jogs that merge) and
//! `sandbox.js` (`validate`, `applyActions`, `checks`, `evaluate`), the JavaScript 0.17.0. Pure: millimetres, z up.
//!
//! Where the JavaScript throws a `TypeError` on an element or action it was never meant to get (a run with no path, a leg that
//! is not there) the function returns `Err(Thrown)`; `validate` is written so the sandbox never reaches those.
//! `model.follow` (the host's `follow()` of mep/follow.js) is a closure the caller gives.

use std::collections::{HashMap, HashSet};

use cc_io_ifc::jsmath::{hypot2, hypot3, max as jmax, min as jmin};
use serde_json::{Value as J, json};

use crate::js::{num_str, round, sign_ord};

/// A JavaScript `TypeError` the port would otherwise have hit.
#[derive(Clone, Debug, PartialEq)]
pub struct Thrown;

pub type R<T> = Result<T, Thrown>;
pub type Box6 = [f64; 6];
pub type P3 = [f64; 3];

// ---------------------------------------------------------------------------------------------------- disciplines.js
pub const DISCIPLINE_IDS: [&str; 5] = ["structure", "mechanical", "plumbing", "electrical", "architecture"];

/// `DISCIPLINES[d].kinds`
pub fn kinds_of_discipline(d: &str) -> Option<&'static [&'static str]> {
    Some(match d {
        "structure" => &["beam", "column", "slab", "brace", "footing"],
        "mechanical" => &["duct", "hvac_pipe"],
        "plumbing" => &["pipe"],
        "electrical" => &["tray", "conduit"],
        "architecture" => &["wall", "ceiling", "door", "window", "covering"],
        _ => return None,
    })
}
/// `toolsOf(d)`
pub fn tools_of(d: &str) -> Vec<&'static str> {
    match d {
        "structure" => vec!["move_column", "opening"],
        "mechanical" => vec!["shift", "crossover", "resize"],
        "plumbing" | "electrical" => vec!["shift", "crossover"],
        "architecture" => vec!["move_wall", "opening"],
        _ => vec![],
    }
}
/// `scopeTags(d)`: the IFC classes of a discipline.
pub fn scope_tags(d: &str) -> Vec<&'static str> {
    match d {
        "structure" => vec![
            "IfcBeam",
            "IfcBeamStandardCase",
            "IfcColumn",
            "IfcColumnStandardCase",
            "IfcMember",
            "IfcMemberStandardCase",
            "IfcSlab",
            "IfcSlabStandardCase",
            "IfcFooting",
            "IfcPile",
            "IfcPlate",
        ],
        "mechanical" => vec!["IfcDuctSegment", "IfcDuctFitting", "IfcAirTerminal", "IfcFlowSegment", "IfcFlowFitting"],
        "plumbing" => vec!["IfcPipeSegment", "IfcPipeFitting", "IfcValve", "IfcSanitaryTerminal", "IfcFlowController"],
        "electrical" => {
            vec!["IfcCableCarrierSegment", "IfcCableCarrierFitting", "IfcCableSegment", "IfcLightFixture", "IfcElectricAppliance"]
        }
        "architecture" => vec![
            "IfcWall",
            "IfcWallStandardCase",
            "IfcCovering",
            "IfcDoor",
            "IfcWindow",
            "IfcCurtainWall",
            "IfcRailing",
            "IfcStair",
            "IfcRamp",
        ],
        _ => vec![],
    }
}
/// `kindOfIfc(cls)`
pub fn kind_of_ifc(cls: &str) -> &'static str {
    match cls {
        "IfcBeam" | "IfcBeamStandardCase" => "beam",
        "IfcMember" | "IfcMemberStandardCase" => "brace",
        "IfcColumn" | "IfcColumnStandardCase" => "column",
        "IfcSlab" | "IfcSlabStandardCase" | "IfcPlate" => "slab",
        "IfcFooting" | "IfcPile" => "footing",
        "IfcDuctSegment" | "IfcDuctFitting" | "IfcFlowSegment" | "IfcFlowFitting" => "duct",
        "IfcPipeSegment" | "IfcPipeFitting" | "IfcValve" => "pipe",
        "IfcCableCarrierSegment" | "IfcCableCarrierFitting" => "tray",
        "IfcCableSegment" => "conduit",
        "IfcWall" | "IfcWallStandardCase" | "IfcCurtainWall" => "wall",
        "IfcCovering" => "ceiling",
        "IfcDoor" => "door",
        "IfcWindow" => "window",
        _ => "other",
    }
}
/// `disciplineOfIfc(cls)`
pub fn discipline_of_ifc(cls: &str) -> Option<&'static str> {
    DISCIPLINE_IDS.iter().copied().find(|d| scope_tags(d).contains(&cls))
}
/// `disciplineOfRun(kind, system)`
pub fn discipline_of_run(kind: &str, system: Option<&str>) -> &'static str {
    if kind == "tray" || kind == "conduit" {
        return "electrical";
    }
    if kind == "duct" || kind == "hvac_pipe" {
        return "mechanical";
    }
    if matches!(system, Some("chw" | "hhw" | "refl" | "refg")) { "mechanical" } else { "plumbing" }
}
/// `runKind(kind, system)`
pub fn run_kind(kind: &str, system: Option<&str>) -> String {
    if kind == "pipe" && matches!(system, Some("chw" | "hhw" | "refl" | "refg")) { "hvac_pipe".into() } else { kind.to_string() }
}

/// The limits (`LIMITS`), each tool's numbers and each check's.
#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    pub tolerance: f64,
    pub gap: f64,
    pub shift_dz: f64,
    pub shift_dxy: f64,
    pub crossover_rise: f64,
    pub crossover_min_leg: f64,
    pub crossover_per_run: f64,
    pub resize_aspect: f64,
    pub resize_min_side: f64,
    pub move_column_dxy: f64,
    pub move_column_span_grow: f64,
    pub move_wall_dxy: f64,
    pub opening_depth_ratio: f64,
    pub opening_end_ratio: f64,
    pub opening_centre_ratio: f64,
    pub headroom: f64,
    pub access_above: f64,
}
impl Default for Limits {
    fn default() -> Limits {
        Limits {
            tolerance: 10.0,
            gap: 25.0,
            shift_dz: 600.0,
            shift_dxy: 600.0,
            crossover_rise: 600.0,
            crossover_min_leg: 150.0,
            crossover_per_run: 2.0,
            resize_aspect: 4.0,
            resize_min_side: 100.0,
            move_column_dxy: 300.0,
            move_column_span_grow: 0.10,
            move_wall_dxy: 200.0,
            opening_depth_ratio: 0.4,
            opening_end_ratio: 1.0,
            opening_centre_ratio: 0.1,
            headroom: 2100.0,
            access_above: 150.0,
        }
    }
}
/// `mergeLimits(over)`: a host's numbers laid over the defaults, one level deep (a number or an object of numbers).
pub fn merge_limits(over: &J) -> Limits {
    let mut l = Limits::default();
    let Some(o) = over.as_object() else { return l };
    let n = |v: &J| v.as_f64();
    for (k, v) in o {
        match (k.as_str(), v) {
            ("tolerance", v) => l.tolerance = n(v).unwrap_or(l.tolerance),
            ("gap", v) => l.gap = n(v).unwrap_or(l.gap),
            ("headroom", v) => l.headroom = n(v).unwrap_or(l.headroom),
            ("access_above", v) => l.access_above = n(v).unwrap_or(l.access_above),
            (group, J::Object(m)) => {
                for (f, x) in m {
                    let Some(x) = n(x) else { continue };
                    match (group, f.as_str()) {
                        ("shift", "dz") => l.shift_dz = x,
                        ("shift", "dxy") => l.shift_dxy = x,
                        ("crossover", "rise") => l.crossover_rise = x,
                        ("crossover", "minLeg") => l.crossover_min_leg = x,
                        ("crossover", "perRun") => l.crossover_per_run = x,
                        ("resize", "aspect") => l.resize_aspect = x,
                        ("resize", "minSide") => l.resize_min_side = x,
                        ("move_column", "dxy") => l.move_column_dxy = x,
                        ("move_column", "spanGrow") => l.move_column_span_grow = x,
                        ("move_wall", "dxy") => l.move_wall_dxy = x,
                        ("opening", "depthRatio") => l.opening_depth_ratio = x,
                        ("opening", "endRatio") => l.opening_end_ratio = x,
                        ("opening", "centreRatio") => l.opening_centre_ratio = x,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
    l
}

/// `COSTS`: cost proxies (a way to rank proposals, never a price).
#[derive(Clone, Debug, PartialEq)]
pub struct Costs {
    pub per_metre: HashMap<String, f64>,
    pub per_fitting: HashMap<String, f64>,
    pub fixed: HashMap<String, f64>,
    pub per_metre_moved: HashMap<String, f64>,
}
impl Default for Costs {
    fn default() -> Costs {
        let m = |l: &[(&str, f64)]| l.iter().map(|(k, v)| ((*k).to_string(), *v)).collect::<HashMap<_, _>>();
        Costs {
            per_metre: m(&[("duct", 120.0), ("hvac_pipe", 70.0), ("pipe", 60.0), ("tray", 50.0), ("conduit", 25.0)]),
            per_fitting: m(&[("duct", 90.0), ("hvac_pipe", 40.0), ("pipe", 30.0), ("tray", 35.0), ("conduit", 10.0)]),
            fixed: m(&[
                ("shift", 40.0),
                ("crossover", 0.0),
                ("resize", 150.0),
                ("move_column", 2500.0),
                ("move_wall", 600.0),
                ("opening", 400.0),
            ]),
            per_metre_moved: m(&[
                ("duct", 20.0),
                ("hvac_pipe", 15.0),
                ("pipe", 15.0),
                ("tray", 10.0),
                ("conduit", 5.0),
                ("column", 0.0),
                ("wall", 300.0),
            ]),
        }
    }
}

// ------------------------------------------------------------------------------------------------------------ model
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub w: f64,
    pub h: f64,
    pub round: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Valve {
    pub s: f64,
    pub half: f64,
}
/// An element: a solid with a `box`, or a run with a `path`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Element {
    pub id: String,
    pub kind: String,
    pub discipline: Option<String>,
    pub system: Option<String>,
    pub box_: Option<Box6>,
    pub path: Option<Vec<P3>>,
    pub section: Option<Section>,
    pub insulation: f64,
    pub slope: f64,
    pub bend: f64,
    pub drain: bool,
    pub group: Option<String>,
    pub fixed_ends: Option<Vec<bool>>,
    pub level: Option<f64>,
    pub load_bearing: Option<bool>,
    pub fire_rated: bool,
    pub age: Option<f64>,
    pub valves: Vec<Valve>,
}

/// `ownerOf(e)`
pub fn owner_of(e: &Element) -> Option<String> {
    if let Some(d) = &e.discipline {
        if !d.is_empty() {
            return Some(d.clone());
        }
    }
    if e.path.is_some() {
        return Some(discipline_of_run(&e.kind, e.system.as_deref()).to_string());
    }
    DISCIPLINE_IDS.iter().find(|d| kinds_of_discipline(d).is_some_and(|k| k.contains(&e.kind.as_str()))).map(|d| (*d).to_string())
}
/// `isDrain(e)`
pub fn is_drain(e: &Element) -> bool {
    e.drain || e.slope > 0.0
}

// ------------------------------------------------------------------------------------------------------------ geom.js
/// `pairKey(a, b)`
pub fn pair_key(a: &str, b: &str) -> String {
    if a < b { format!("{a}|{b}") } else { format!("{b}|{a}") }
}

/// `runVertices(e)`: a run's corners with its slope applied.
pub fn run_vertices(e: &Element) -> Vec<P3> {
    let mut out = Vec::new();
    let mut fall = 0.0;
    let p: &[P3] = e.path.as_deref().unwrap_or(&[]);
    for (i, q) in p.iter().enumerate() {
        if i > 0 {
            let pr = p[i - 1];
            fall += e.slope * hypot2(q[0] - pr[0], q[1] - pr[1]);
        }
        out.push([q[0], q[1], q[2] - fall]);
    }
    out
}
/// `pathLength(e)`
pub fn path_length(e: &Element) -> f64 {
    let v = run_vertices(e);
    let mut l = 0.0;
    for i in 1..v.len() {
        l += hypot3(v[i][0] - v[i - 1][0], v[i][1] - v[i - 1][1], v[i][2] - v[i - 1][2]);
    }
    l
}
/// `halfSection(e)`: [across, up], insulation included.
pub fn half_section(e: &Element) -> [f64; 2] {
    let (w, h, round_) = match &e.section {
        Some(s) => (s.w, s.h, s.round),
        None => (100.0, 100.0, false),
    };
    [w / 2.0 + e.insulation, (if round_ { w } else { h }) / 2.0 + e.insulation]
}
/// `piecesOf(e)`: the boxes a run is swept as, or the solid's one box.
pub fn pieces_of(e: &Element) -> Vec<Box6> {
    let Some(_) = &e.path else { return e.box_.map(|b| vec![b]).unwrap_or_default() };
    let v = run_vertices(e);
    let [hw, hh] = half_section(e);
    let r = jmax(hw, hh);
    let mut out = Vec::new();
    for i in 1..v.len() {
        let (a, b) = (v[i - 1], v[i]);
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let l = hypot3(d[0], d[1], d[2]);
        if l < 1e-6 {
            continue;
        }
        let u = [d[0].abs() / l, d[1].abs() / l, d[2].abs() / l];
        let lo = [jmin(a[0], b[0]), jmin(a[1], b[1]), jmin(a[2], b[2])];
        let hi = [jmax(a[0], b[0]), jmax(a[1], b[1]), jmax(a[2], b[2])];
        if u[0] > 0.9999 || u[1] > 0.9999 {
            let ax = if u[0] > 0.9999 { 1 } else { 0 };
            let mut e3 = [0.0, 0.0, hh];
            e3[ax] = hw;
            out.push([lo[0] - e3[0], lo[1] - e3[1], lo[2] - e3[2], hi[0] + e3[0], hi[1] + e3[1], hi[2] + e3[2]]);
        } else if u[2] > 0.9999 {
            out.push([lo[0] - r, lo[1] - r, lo[2], hi[0] + r, hi[1] + r, hi[2]]);
        } else {
            let n = jmax(1.0, (l / jmax(r, 1.0)).ceil());
            let n_us = if n.is_finite() { n.min(10_000_000.0) as usize } else { 1 };
            for k in 0..n_us {
                let t0 = k as f64 / n;
                let t1 = (k as f64 + 1.0) / n;
                let p: Vec<f64> = (0..3).map(|j| a[j] + d[j] * t0).collect();
                let q: Vec<f64> = (0..3).map(|j| a[j] + d[j] * t1).collect();
                out.push([
                    jmin(p[0], q[0]) - r,
                    jmin(p[1], q[1]) - r,
                    jmin(p[2], q[2]) - r,
                    jmax(p[0], q[0]) + r,
                    jmax(p[1], q[1]) + r,
                    jmax(p[2], q[2]) + r,
                ]);
            }
        }
    }
    out
}
/// `boxOf(e)`
pub fn box_of(e: &Element) -> Option<Box6> {
    let pieces = pieces_of(e);
    if pieces.is_empty() {
        return None;
    }
    let mut b = [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for p in &pieces {
        for j in 0..3 {
            if p[j] < b[j] {
                b[j] = p[j];
            }
            if p[j + 3] > b[j + 3] {
                b[j + 3] = p[j + 3];
            }
        }
    }
    Some(b)
}
/// `overlapDepth(a, b)`
pub fn overlap_depth(a: &Box6, b: &Box6) -> f64 {
    let mut d = f64::INFINITY;
    for j in 0..3 {
        d = jmin(d, jmin(a[j + 3], b[j + 3]) - jmax(a[j], b[j]));
    }
    d
}
/// `boxGap(a, b)`
pub fn box_gap(a: &Box6, b: &Box6) -> f64 {
    let mut s = 0.0;
    for j in 0..3 {
        let g = jmax(0.0, jmax(a[j], b[j]) - jmin(a[j + 3], b[j + 3]));
        s += g * g;
    }
    s.sqrt()
}
fn contact(a: &[Box6], b: &[Box6]) -> (f64, Option<P3>) {
    let mut best = f64::NEG_INFINITY;
    let mut at = None;
    for p in a {
        for q in b {
            let d = overlap_depth(p, q);
            if d > best {
                best = d;
                at = Some([0, 1, 2].map(|j| (jmax(p[j], q[j]) + jmin(p[j + 3], q[j + 3])) / 2.0));
            }
        }
    }
    (best, at)
}
/// `gapBetween(a, b)`
pub fn gap_between(a: &Element, b: &Element) -> f64 {
    let (pa, pb) = (pieces_of(a), pieces_of(b));
    let mut g = f64::INFINITY;
    for p in &pa {
        for q in &pb {
            g = jmin(g, box_gap(p, q));
        }
    }
    g
}
/// A clash found by `findClashes`.
#[derive(Clone, Debug, PartialEq)]
pub struct Clash {
    pub id: String,
    pub a: String,
    pub b: String,
    pub depth: f64,
    pub point: Option<P3>,
}
/// `findClashes(elements, { tolerance, among, allowed })`: deepest first.
pub fn find_clashes(elements: &[Element], tolerance: f64, among: Option<&[String]>, allowed: Option<&HashSet<String>>) -> Vec<Clash> {
    let must: Option<HashSet<&str>> = among.map(|a| a.iter().map(String::as_str).collect());
    let mut items: Vec<(&Element, Box6)> = elements.iter().filter_map(|e| box_of(e).map(|b| (e, b))).collect();
    items.sort_by(|p, q| sign_ord(p.1[0] - q.1[0]));
    let mut active: Vec<(&Element, Box6)> = Vec::new();
    let mut out: Vec<Clash> = Vec::new();
    for it in &items {
        let mut i = active.len();
        while i > 0 {
            i -= 1;
            if active[i].1[3] < it.1[0] {
                active.remove(i);
            }
        }
        for o in &active {
            if o.0.id == it.0.id {
                continue;
            }
            if let Some(m) = &must {
                if !m.contains(o.0.id.as_str()) && !m.contains(it.0.id.as_str()) {
                    continue;
                }
            }
            if let (Some(g1), Some(g2)) = (&o.0.group, &it.0.group) {
                if !g1.is_empty() && g1 == g2 {
                    continue;
                }
            }
            if overlap_depth(&o.1, &it.1) <= tolerance {
                continue;
            }
            let id = pair_key(&o.0.id, &it.0.id);
            if allowed.is_some_and(|a| a.contains(&id)) {
                continue;
            }
            let (depth, point) = contact(&pieces_of(o.0), &pieces_of(it.0));
            if depth > tolerance {
                let (a, b) = if o.0.id < it.0.id { (&o.0.id, &it.0.id) } else { (&it.0.id, &o.0.id) };
                out.push(Clash { id, a: a.clone(), b: b.clone(), depth, point });
            }
        }
        active.push(*it);
    }
    out.sort_by(|x, y| {
        sign_ord(y.depth - x.depth).then_with(|| if x.id < y.id { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater })
    });
    out
}
/// `nearest(e, elements, { skip, within })`: the clear distance to every other element, nearest first.
pub fn nearest(e: &Element, elements: &[Element], within: f64, skip: &dyn Fn(&Element) -> bool) -> Vec<(String, f64)> {
    let mut out = Vec::new();
    let Some(bx) = box_of(e) else { return out };
    for o in elements {
        if o.id == e.id || skip(o) {
            continue;
        }
        let Some(ob) = box_of(o) else { continue };
        if box_gap(&bx, &ob) > within {
            continue;
        }
        out.push((o.id.clone(), gap_between(e, o)));
    }
    out.sort_by(|a, b| sign_ord(a.1 - b.1));
    out
}

// -------------------------------------------------------------------------------------------------------- services.js
pub const SERVICE_ORDER: [&str; 5] = ["drain", "duct", "pipe", "tray", "conduit"];
pub const DENSE_PER: f64 = 3000.0;
pub const FIXED_NEAR: f64 = 1500.0;

/// `serviceOrder(list)`: a saved list checked (unknown entries dropped, missing ones added in the default order).
pub fn service_order(list: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for k in list {
        if SERVICE_ORDER.contains(&k.as_str()) && !out.contains(k) {
            out.push(k.clone());
        }
    }
    for k in SERVICE_ORDER {
        if !out.iter().any(|x| x == k) {
            out.push(k.to_string());
        }
    }
    out
}
/// `serviceOf(e)`
pub fn service_of(e: &Element) -> &'static str {
    const PRESSURE: [&str; 11] = ["cw", "hw", "hwr", "chw", "hhw", "gas", "fire", "refl", "refg", "cdw", "vent"];
    if e.drain || e.slope > 0.0 {
        return "drain";
    }
    if e.kind == "tray" {
        return "tray";
    }
    if e.kind == "conduit" {
        return "conduit";
    }
    if e.kind == "duct" {
        return "duct";
    }
    if (e.kind == "pipe" || e.kind == "hvac_pipe") && e.system.as_deref().is_none_or(|s| s.is_empty() || PRESSURE.contains(&s)) {
        return "pipe";
    }
    "other"
}
/// `rankOf(e, order)`: 0 = highest.
pub fn rank_of(e: &Element, order: &[String]) -> usize {
    let s = service_of(e);
    order.iter().position(|x| x == s).unwrap_or(order.len())
}
fn area_of(e: &Element) -> f64 {
    let [hw, hh] = half_section(e);
    4.0 * hw * hh
}
fn held(e: &Element, at: Option<[f64; 2]>) -> Option<&'static str> {
    if e.drain || e.slope > 0.0 {
        return Some("slope");
    }
    if let (Some(at), Some(fe), Some(path)) = (at, &e.fixed_ends, &e.path) {
        if fe.first() == Some(&true) && fe.get(1) == Some(&true) {
            if let (Some(f), Some(l)) = (path.first(), path.last()) {
                if [f, l].iter().all(|p| hypot2(p[0] - at[0], p[1] - at[1]) <= FIXED_NEAR) {
                    return Some("fixed");
                }
            }
        }
    }
    None
}
/// Which of two runs gives way: `mv` and `stay` are 0 (a) or 1 (b).
#[derive(Clone, Debug, PartialEq)]
pub struct Which {
    pub mv: Option<usize>,
    pub stay: Option<usize>,
    pub why: &'static str,
}
/// `whichMoves(a, b, order, at)`
pub fn which_moves(a: &Element, b: &Element, order: &[String], at: Option<[f64; 2]>) -> Which {
    let (ha, hb) = (held(a, at), held(b, at));
    if ha.is_some() && hb.is_some() {
        return Which { mv: None, stay: None, why: "both" };
    }
    if let Some(h) = ha {
        return Which { mv: Some(1), stay: Some(0), why: h };
    }
    if let Some(h) = hb {
        return Which { mv: Some(0), stay: Some(1), why: h };
    }
    let (ra, rb) = (rank_of(a, order), rank_of(b, order));
    if ra != rb {
        return if ra > rb {
            Which { mv: Some(0), stay: Some(1), why: "order" }
        } else {
            Which { mv: Some(1), stay: Some(0), why: "order" }
        };
    }
    let (sa, sb) = (area_of(a), area_of(b));
    if (sa - sb).abs() > 1.0 {
        return if sa < sb {
            Which { mv: Some(0), stay: Some(1), why: "section" }
        } else {
            Which { mv: Some(1), stay: Some(0), why: "section" }
        };
    }
    let (aa, ab) = (a.age.unwrap_or(0.0), b.age.unwrap_or(0.0));
    let newer = if aa != ab { aa > ab } else { a.id > b.id };
    if newer { Which { mv: Some(0), stay: Some(1), why: "newer" } } else { Which { mv: Some(1), stay: Some(0), why: "newer" } }
}
/// A ceiling-void box.
#[derive(Clone, Debug, PartialEq)]
pub struct Void {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
    pub lo: f64,
    pub hi: f64,
}
/// `voidAt(voids, x, y, z)`
pub fn void_at(voids: &[Void], x: f64, y: f64, z: f64) -> Option<&Void> {
    let mut best: Option<&Void> = None;
    for v in voids {
        if x < v.x0 - 1.0 || x > v.x1 + 1.0 || y < v.y0 - 1.0 || y > v.y1 + 1.0 || z < v.lo - 50.0 || z > v.hi + 50.0 {
            continue;
        }
        if best.is_none_or(|b| v.hi - v.lo < b.hi - b.lo) {
            best = Some(v);
        }
    }
    best
}
fn dist3(a: &P3, b: &P3) -> f64 {
    hypot3(b[0] - a[0], b[1] - a[1], b[2] - a[2])
}
/// Distance along the run's points to the start of leg `seg` (Err where the JavaScript reads a point that is not there).
fn leg_start(pts: &[P3], seg: f64) -> R<f64> {
    let mut s = 0.0;
    let mut i = 0.0;
    while i < seg {
        let k = i as usize;
        let (Some(a), Some(b)) = (pts.get(k), pts.get(k + 1)) else { return Err(Thrown) };
        s += dist3(a, b);
        i += 1.0;
    }
    Ok(s)
}
fn point_at(pts: &[P3], mut s: f64) -> Option<P3> {
    for i in 0..pts.len().saturating_sub(1) {
        let l = dist3(&pts[i], &pts[i + 1]);
        if s <= l || i == pts.len() - 2 {
            let t = if l != 0.0 { s / l } else { 0.0 };
            return Some([0, 1, 2].map(|j| pts[i][j] + (pts[i + 1][j] - pts[i][j]) * t));
        }
        s -= l;
    }
    pts.first().copied()
}
/// `valveInJog(e, seg, from, to, room)`
pub fn valve_in_jog(e: &Element, seg: f64, from: f64, to: f64, room: f64) -> R<Option<Valve>> {
    if e.valves.is_empty() {
        return Ok(None);
    }
    let s0 = leg_start(e.path.as_deref().ok_or(Thrown)?, seg)?;
    Ok(e.valves.iter().find(|v| v.s + v.half + room > s0 + from && v.s - v.half - room < s0 + to).cloned())
}
/// `rebaseValves(oldPts, newPts, valves)`: each valve where it was on the new points; None when one is off the run now.
pub fn rebase_valves(old_pts: &[P3], new_pts: &[P3], valves: &[Valve]) -> Option<Vec<Valve>> {
    let mut out = Vec::new();
    for v in valves {
        let p = point_at(old_pts, v.s)?;
        let mut s = 0.0;
        let mut found: Option<f64> = None;
        let mut i = 0;
        while i + 1 < new_pts.len() && found.is_none() {
            let (a, b) = (new_pts[i], new_pts[i + 1]);
            let l = dist3(&a, &b);
            i += 1;
            if l < 1e-9 {
                continue;
            }
            let u = [0, 1, 2].map(|j| (b[j] - a[j]) / l);
            let t: f64 = (0..3).fold(0.0, |q, j| q + (p[j] - a[j]) * u[j]);
            let proj = [0, 1, 2].map(|j| a[j] + u[j] * t);
            if t >= -1.0 && t <= l + 1.0 && dist3(&p, &proj) < 1.0 && s + t >= v.s - 1.0 {
                found = Some(s + t);
            }
            s += l;
        }
        let f = found?;
        out.push(Valve { s: round(f * 1000.0) / 1000.0, half: v.half });
    }
    Some(out)
}

// -------------------------------------------------------------------------------------------------------- sandbox.js
/// A proposal's action (`op` and its numbers; a missing number is NaN, as `undefined` is in the JavaScript's arithmetic).
#[derive(Clone, Debug)]
pub struct Action {
    pub op: String,
    pub element: String,
    pub through: Option<String>,
    pub segment: f64,
    pub from: f64,
    pub to: f64,
    pub dx: f64,
    pub dy: f64,
    pub dz: f64,
    pub w: f64,
    pub h: f64,
}
impl Action {
    pub fn new(op: &str, element: &str) -> Action {
        Action {
            op: op.into(),
            element: element.into(),
            through: None,
            segment: f64::NAN,
            from: f64::NAN,
            to: f64::NAN,
            dx: f64::NAN,
            dy: f64::NAN,
            dz: f64::NAN,
            w: f64::NAN,
            h: f64::NAN,
        }
    }
    /// From the JSON an action has in a proposal (numbers; anything else is NaN).
    pub fn from_json(v: &J) -> Action {
        let s = |k: &str| v.get(k).and_then(J::as_str).unwrap_or("").to_string();
        let n = |k: &str| v.get(k).and_then(J::as_f64).unwrap_or(f64::NAN);
        Action {
            op: s("op"),
            element: s("element"),
            through: v.get("through").and_then(J::as_str).map(str::to_string),
            segment: n("segment"),
            from: n("from"),
            to: n("to"),
            dx: n("dx"),
            dy: n("dy"),
            dz: n("dz"),
            w: n("w"),
            h: n("h"),
        }
    }
}
fn num(x: f64) -> f64 {
    if x.is_finite() { x } else { 0.0 }
}
fn js_sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}

/// `legAt(e, i, s)`: the point `s` mm along leg `i` (Err where the leg is not there).
fn leg_at(e: &Element, i: f64, s: f64) -> R<P3> {
    let path = e.path.as_deref().ok_or(Thrown)?;
    let k = if i >= 0.0 && i.fract() == 0.0 { i as usize } else { return Err(Thrown) };
    let (Some(a), Some(b)) = (path.get(k), path.get(k + 1)) else { return Err(Thrown) };
    let l = hypot2(b[0] - a[0], b[1] - a[1]);
    let t = if l > 0.0 { s / l } else { 0.0 };
    Ok([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t])
}
/// `legLength(e, i)`
pub fn leg_length(e: &Element, i: usize) -> R<f64> {
    let path = e.path.as_deref().ok_or(Thrown)?;
    let (Some(a), Some(b)) = (path.get(i), path.get(i + 1)) else { return Err(Thrown) };
    Ok(hypot2(b[0] - a[0], b[1] - a[1]))
}

/// A refusal of `validate`: `{ code, element, vars }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub code: String,
    pub element: Option<String>,
    pub vars: J,
}
/// A proposal: `{ id, clash, discipline, actions }`.
#[derive(Clone, Debug)]
pub struct Proposal {
    pub clash: String,
    pub discipline: String,
    pub actions: Vec<Action>,
}

/// The follow() hook: `(run, end, to)` → whether the run could follow (it changes `run.points`).
pub struct FollowRun {
    pub guid: String,
    pub kind: String,
    pub slope: f64,
    pub points: Vec<P3>,
    pub ends: [bool; 2],
}
pub type Follow = dyn Fn(&mut FollowRun, usize, P3) -> bool;

/// `model`: `{ elements, allowed?, voids?, limits?, follow? }`.
pub struct Model<'a> {
    pub elements: Vec<Element>,
    pub allowed: HashSet<String>,
    pub voids: Vec<Void>,
    pub limits: Option<Limits>,
    pub follow: Option<&'a Follow>,
}
impl<'a> Model<'a> {
    pub fn new(elements: Vec<Element>) -> Model<'a> {
        Model { elements, allowed: HashSet::new(), voids: Vec::new(), limits: None, follow: None }
    }
    fn by(&self) -> HashMap<&str, &Element> {
        self.elements.iter().map(|e| (e.id.as_str(), e)).collect()
    }
}

/// `mergeJogs(actions, byId, limits)` → (actions, clash, dense).
pub struct Merged {
    pub actions: Vec<Action>,
    pub clash: Option<Action>,
    pub dense: Option<(String, f64, f64)>,
}
pub fn merge_jogs(actions: &[Action], by: &HashMap<&str, &Element>, limits: &Limits) -> R<Merged> {
    let mut out: Vec<Action> = Vec::new();
    let mut legs: Vec<(String, Vec<Action>)> = Vec::new();
    for a in actions {
        if a.op != "crossover" {
            out.push(a.clone());
            continue;
        }
        let k = format!("{}\u{0}{}", a.element, num_str(a.segment.floor()));
        match legs.iter_mut().find(|(x, _)| *x == k) {
            Some((_, l)) => l.push(a.clone()),
            None => legs.push((k, vec![a.clone()])),
        }
    }
    let mut clash: Option<Action> = None;
    let mut per_run: Vec<(String, Vec<f64>)> = Vec::new();
    for (_, list) in &legs {
        let first = &list[0];
        let e = by.get(first.element.as_str()).copied();
        let bend = e.map_or(0.0, |e| if e.bend.is_nan() { 0.0 } else { e.bend });
        let need = jmax(limits.crossover_min_leg, 2.0 * bend);
        let mut sorted = list.clone();
        sorted.sort_by(|a, b| sign_ord(a.from - b.from));
        let mut merged: Vec<Action> = Vec::new();
        for a in &sorted {
            if let Some(last) = merged.last_mut() {
                if a.from - last.to < need - 0.5 {
                    if js_sign(a.dz) != js_sign(last.dz) {
                        clash = Some(a.clone());
                        continue;
                    }
                    last.to = jmax(last.to, a.to);
                    if a.dz.abs() > last.dz.abs() {
                        last.dz = a.dz;
                    }
                    continue;
                }
            }
            merged.push(a.clone());
        }
        out.extend(merged.iter().cloned());
        if let Some(e) = e {
            if let Some(path) = &e.path {
                let s0 = leg_start(path, sorted[0].segment.floor())?;
                let at: Vec<f64> = merged.iter().map(|a| s0 + (a.from + a.to) / 2.0).collect();
                match per_run.iter_mut().find(|(x, _)| *x == e.id) {
                    Some((_, l)) => l.extend(at),
                    None => per_run.push((e.id.clone(), at)),
                }
            }
        }
    }
    let mut dense = None;
    let max = limits.crossover_per_run;
    for (element, at) in &mut per_run {
        at.sort_by(|x, y| sign_ord(x - y));
        let mut i = max as usize;
        while i < at.len() {
            if at[i] - at[i - max as usize] < DENSE_PER {
                dense = Some((element.clone(), max, DENSE_PER));
            }
            i += 1;
        }
    }
    Ok(Merged { actions: out, clash, dense })
}

/// `validate(model, proposal, limits)`: the refusals (empty = allowed).
pub fn validate(model: &Model<'_>, p: &Proposal, limits: &Limits) -> R<Vec<Refusal>> {
    let mut out: Vec<Refusal> = Vec::new();
    let by = model.by();
    let d = p.discipline.as_str();
    let mut no =
        |code: &str, element: Option<&str>, vars: J| out.push(Refusal { code: code.into(), element: element.map(str::to_string), vars });
    if kinds_of_discipline(d).is_none() {
        no("not_a_tool", None, json!({"discipline": d}));
        return Ok(out);
    }
    if p.actions.is_empty() {
        no("bad_op", None, json!({}));
        return Ok(out);
    }
    let tools = tools_of(d);
    for a in &p.actions {
        let Some(e) = by.get(a.element.as_str()).copied() else {
            no("unknown_element", Some(&a.element), json!({}));
            continue;
        };
        if !tools.contains(&a.op.as_str()) {
            no("not_a_tool", Some(&e.id), json!({"op": a.op}));
            continue;
        }
        if owner_of(e).as_deref() != Some(d) {
            no("not_yours", Some(&e.id), json!({"owner": owner_of(e).unwrap_or_else(|| "?".into())}));
            continue;
        }
        let fixed = e.fixed_ends.as_ref().is_some_and(|f| f.iter().any(|x| *x));
        match a.op.as_str() {
            "shift" => {
                if e.path.is_none() {
                    no("bad_op", Some(&e.id), json!({}));
                    continue;
                }
                if num(a.dz).abs() > limits.shift_dz || hypot2(num(a.dx), num(a.dy)) > limits.shift_dxy {
                    no("too_far", Some(&e.id), json!({"max": limits.shift_dz}));
                }
                if fixed {
                    no("fixed_end", Some(&e.id), json!({}));
                }
            }
            "crossover" => {
                let Some(path) = &e.path else {
                    no("bad_op", Some(&e.id), json!({}));
                    continue;
                };
                if is_drain(e) {
                    no("drain_detour", Some(&e.id), json!({}));
                    continue;
                }
                let i = num(a.segment).floor();
                let (from, to) = (num(a.from), num(a.to));
                let leg_len = if i >= 0.0 && ((i as usize) + 1) < path.len() { leg_length(e, i as usize)? } else { f64::NAN };
                if !(i >= 0.0 && i < path.len() as f64 - 1.0)
                    || !(from >= 0.0 && to > from + limits.crossover_min_leg / 2.0 && to <= leg_len + 0.5)
                {
                    no("bad_leg", Some(&e.id), json!({}));
                    continue;
                }
                if num(a.dz).abs() > limits.crossover_rise || num(a.dz).abs() < 1.0 {
                    no("too_far", Some(&e.id), json!({"max": limits.crossover_rise}));
                }
                let b = num(e.bend);
                let l = leg_len;
                if b != 0.0
                    && (num(a.dz).abs() < 2.0 * b - 0.5
                        || to - from < 2.0 * b - 0.5
                        || (from > 0.5 && from < 2.0 * b - 0.5)
                        || (l - to > 0.5 && l - to < 2.0 * b - 0.5))
                {
                    no("too_tight", Some(&e.id), json!({"need": round(2.0 * b)}));
                }
            }
            "resize" => {
                let Some(s) = e.section.as_ref().filter(|s| e.kind == "duct" && !s.round) else {
                    no("not_rect", Some(&e.id), json!({}));
                    continue;
                };
                let (w, h, a0) = (num(a.w), num(a.h), s.w * s.h);
                if !(w * h >= a0 * 0.95) {
                    no("area", Some(&e.id), json!({}));
                }
                if jmax(w / h, h / w) > limits.resize_aspect {
                    no("aspect", Some(&e.id), json!({"max": limits.resize_aspect}));
                }
                if jmin(w, h) < limits.resize_min_side {
                    no("small", Some(&e.id), json!({"min": limits.resize_min_side}));
                }
            }
            "move_column" => {
                if e.kind != "column" {
                    no("bad_op", Some(&e.id), json!({}));
                    continue;
                }
                if hypot2(num(a.dx), num(a.dy)) > limits.move_column_dxy {
                    no("too_far", Some(&e.id), json!({"max": limits.move_column_dxy}));
                }
            }
            "move_wall" => {
                if e.kind != "wall" {
                    no("bad_op", Some(&e.id), json!({}));
                    continue;
                }
                if e.load_bearing != Some(false) {
                    no("load_bearing", Some(&e.id), json!({}));
                }
                if hypot2(num(a.dx), num(a.dy)) > limits.move_wall_dxy {
                    no("too_far", Some(&e.id), json!({"max": limits.move_wall_dxy}));
                }
            }
            "opening" => {
                let t = a.through.as_deref().and_then(|t| by.get(t).copied());
                if !["beam", "slab", "wall"].contains(&e.kind.as_str()) || t.is_none_or(|t| t.path.is_none()) {
                    no("not_through", Some(&e.id), json!({}));
                    continue;
                }
            }
            _ => no("bad_op", Some(&e.id), json!({})),
        }
    }
    if out.is_empty() {
        let m = merge_jogs(&p.actions, &by, limits)?;
        if let Some((element, max, per)) = m.dense {
            out.push(Refusal { code: "too_dense".into(), element: Some(element), vars: json!({"max": max, "per": per}) });
        }
    }
    Ok(out)
}

/// What `applyActions` returns.
#[derive(Clone, Debug)]
pub struct Applied {
    pub elements: Vec<Element>,
    pub allowed: HashSet<String>,
    pub changed: Vec<String>,
    pub moved: f64,
    pub added: f64,
    pub fittings: f64,
    pub by_op: Vec<(String, f64)>,
    pub stuck: Option<String>,
}

fn carry_branches(model: &Model<'_>, main: &Element, a: &Action, copies: &mut Vec<Element>) -> R<bool> {
    let path = main.path.as_deref().ok_or(Thrown)?;
    let seg = a.segment;
    let k = if seg >= 0.0 && seg.fract() == 0.0 { seg as usize } else { return Err(Thrown) };
    let (Some(p0), Some(p1)) = (path.get(k), path.get(k + 1)) else { return Err(Thrown) };
    let l = hypot2(p1[0] - p0[0], p1[1] - p0[1]);
    if l == 0.0 {
        return Ok(true);
    }
    let u = [(p1[0] - p0[0]) / l, (p1[1] - p0[1]) / l];
    for o in &model.elements {
        let Some(opath) = &o.path else { continue };
        if o.id == main.id {
            continue;
        }
        for end in [0usize, 1] {
            if o.fixed_ends.as_ref().is_some_and(|f| f.get(end) == Some(&true)) {
                continue;
            }
            let Some(q) = (if end == 1 { opath.last() } else { opath.first() }) else { return Err(Thrown) };
            let (dx, dy) = (q[0] - p0[0], q[1] - p0[1]);
            let s = dx * u[0] + dy * u[1];
            if (dx * u[1] - dy * u[0]).abs() > 2.0
                || s < a.from - 1.0
                || s > a.to + 1.0
                || (q[2] - (p0[2] + (p1[2] - p0[2]) * s / l)).abs() > 2.0
            {
                continue;
            }
            let bi = match copies.iter().position(|c| c.id == o.id) {
                Some(i) => i,
                None => {
                    copies.push(o.clone());
                    copies.len() - 1
                }
            };
            let bpath = copies[bi].path.clone().ok_or(Thrown)?;
            let mut run = FollowRun {
                guid: copies[bi].id.clone(),
                kind: copies[bi].kind.clone(),
                slope: copies[bi].slope,
                points: bpath.clone(),
                ends: if end == 1 { [true, false] } else { [false, true] },
            };
            let Some(f) = model.follow else { return Ok(false) };
            if !f(&mut run, end, [q[0], q[1], q[2] + a.dz]) {
                return Ok(false);
            }
            // too short for a square arrival, follow() slants a leg instead: not good enough for a jog
            let slanted = |pts: &[P3]| {
                pts.iter()
                    .enumerate()
                    .any(|(i, x)| i > 0 && (x[2] - pts[i - 1][2]).abs() > 0.5 && hypot2(x[0] - pts[i - 1][0], x[1] - pts[i - 1][1]) > 0.5)
            };
            if slanted(&run.points) && !slanted(&bpath) {
                return Ok(false);
            }
            copies[bi].path = Some(run.points);
        }
    }
    Ok(true)
}

/// `applyActions(model, actions)`.
pub fn apply_actions(model: &Model<'_>, actions: &[Action]) -> R<Applied> {
    let by = model.by();
    let mut copies: Vec<Element> = Vec::new();
    let mut allowed: HashSet<String> = model.allowed.clone();
    let (mut moved, mut added, mut fittings) = (0.0, 0.0, 0.0);
    let mut by_op: Vec<(String, f64)> = Vec::new();
    let limits = model.limits.clone().unwrap_or_default();
    let mut stuck: Option<String> = None;
    let actions = merge_jogs(actions, &by, &limits)?.actions;
    // crossovers on one leg are applied from the far end back
    let mut order: Vec<(usize, &Action)> = Vec::new();
    // the comparator is not a total order (index order mixed with leg order): V8's binary insertion, never a panic
    let cmp = |x: &(usize, &Action), y: &(usize, &Action)| {
        if x.1.op == "crossover" && y.1.op == "crossover" && x.1.element == y.1.element {
            let d = (num(y.1.segment) - num(x.1.segment), num(y.1.from) - num(x.1.from));
            let v = if d.0 != 0.0 { d.0 } else { d.1 };
            sign_ord(v)
        } else {
            x.0.cmp(&y.0)
        }
    };
    for item in actions.iter().enumerate() {
        let (mut lo, mut hi) = (0usize, order.len());
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if cmp(&item, &order[mid]) == std::cmp::Ordering::Less {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        order.insert(lo, item);
    }
    let idx_of = |copies: &Vec<Element>, id: &str| copies.iter().position(|c| c.id == id);
    for (_, a) in order {
        if !by.contains_key(a.element.as_str()) {
            continue;
        }
        match by_op.iter_mut().find(|(k, _)| *k == a.op) {
            Some((_, n)) => *n += 1.0,
            None => by_op.push((a.op.clone(), 1.0)),
        }
        if a.op == "opening" {
            allowed.insert(pair_key(&a.element, a.through.as_deref().unwrap_or("undefined")));
            continue;
        }
        if idx_of(&copies, &a.element).is_none() {
            copies.push((*by.get(a.element.as_str()).ok_or(Thrown)?).clone());
        }
        let ei = idx_of(&copies, &a.element).ok_or(Thrown)?;
        let l0 = if copies[ei].path.is_some() { path_length(&copies[ei]) } else { 0.0 };
        match a.op.as_str() {
            "shift" => {
                let d = [num(a.dx), num(a.dy), num(a.dz)];
                let e = &mut copies[ei];
                e.path = Some(e.path.as_ref().ok_or(Thrown)?.iter().map(|p| [p[0] + d[0], p[1] + d[1], p[2] + d[2]]).collect());
                moved += hypot3(d[0], d[1], d[2]);
                fittings += 2.0;
            }
            "crossover" => {
                let i = num(a.segment).floor();
                let dz = num(a.dz);
                let e0 = *by.get(a.element.as_str()).ok_or(Thrown)?;
                let act = Action { segment: i, from: num(a.from), to: num(a.to), dz, ..a.clone() };
                if !carry_branches(model, e0, &act, &mut copies)? {
                    stuck = Some(a.element.clone());
                }
                let ei = idx_of(&copies, &a.element).ok_or(Thrown)?;
                let a_pt = leg_at(&copies[ei], i, num(a.from))?;
                let b_pt = leg_at(&copies[ei], i, num(a.to))?;
                let pts = [a_pt, [a_pt[0], a_pt[1], a_pt[2] + dz], [b_pt[0], b_pt[1], b_pt[2] + dz], b_pt];
                let e = &mut copies[ei];
                let path = e.path.as_mut().ok_or(Thrown)?;
                let at = (i as usize) + 1;
                if at > path.len() {
                    return Err(Thrown);
                }
                for (n, p) in pts.iter().enumerate() {
                    path.insert(at + n, *p);
                }
                let src = path.clone();
                *path = src
                    .iter()
                    .enumerate()
                    .filter(|(k, p)| *k == 0 || hypot3(p[0] - src[k - 1][0], p[1] - src[k - 1][1], p[2] - src[k - 1][2]) > 0.5)
                    .map(|(_, p)| *p)
                    .collect();
                fittings += 4.0;
            }
            "resize" => {
                let e = &mut copies[ei];
                let s = e.section.clone().unwrap_or(Section { w: f64::NAN, h: f64::NAN, round: false });
                e.section = Some(Section { w: num(a.w), h: num(a.h), round: s.round });
                fittings += 2.0;
            }
            "move_column" | "move_wall" => {
                let (dx, dy) = (num(a.dx), num(a.dy));
                let e = &mut copies[ei];
                let b = e.box_.ok_or(Thrown)?;
                e.box_ = Some([b[0] + dx, b[1] + dy, b[2], b[3] + dx, b[4] + dy, b[5]]);
                moved += hypot2(dx, dy);
            }
            _ => {}
        }
        let e = &copies[ei];
        if e.path.is_some() {
            added += path_length(e) - l0;
        }
    }
    let changed: Vec<String> = copies.iter().map(|c| c.id.clone()).collect();
    let elements: Vec<Element> =
        model.elements.iter().map(|e| copies.iter().find(|c| c.id == e.id).cloned().unwrap_or_else(|| e.clone())).collect();
    Ok(Applied { elements, allowed, changed, moved, added, fittings, by_op, stuck })
}

fn plan_overlap(a: &Box6, b: &Box6) -> bool {
    jmin(a[3], b[3]) > jmax(a[0], b[0]) && jmin(a[4], b[4]) > jmax(a[1], b[1])
}

/// A rule a change breaks.
#[derive(Clone, Debug, PartialEq)]
pub struct Break {
    pub rule: String,
    pub element: String,
    pub vars: J,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub key: String,
    pub element: String,
}
/// `checks(before, after, changed, actions, limits)`.
pub fn checks(before: &Model<'_>, after: &Applied, changed: &[String], actions: &[Action], limits: &Limits) -> R<(Vec<Break>, Vec<Note>)> {
    let mut breaks: Vec<Break> = Vec::new();
    let mut notes: Vec<Note> = Vec::new();
    let b_by = before.by();
    let a_by: HashMap<&str, &Element> = after.elements.iter().map(|e| (e.id.as_str(), e)).collect();
    let allowed = &after.allowed;
    let low = |x: &Element| pieces_of(x).iter().fold(f64::INFINITY, |m, p| jmin(m, p[2]));
    for id in changed {
        let e = *a_by.get(id.as_str()).ok_or(Thrown)?;
        let e0 = *b_by.get(id.as_str()).ok_or(Thrown)?;
        if e.path.is_none() {
            continue;
        }
        let skip = |o: &Element| {
            e.group.as_ref().is_some_and(|g| !g.is_empty() && o.group.as_ref() == Some(g)) || allowed.contains(&pair_key(&e.id, &o.id))
        };
        for (oid, gap) in nearest(e, &after.elements, limits.gap, &skip) {
            if gap > 0.5 && gap < limits.gap - 0.5 {
                breaks.push(Break {
                    rule: "clearance".into(),
                    element: id.clone(),
                    vars: json!({"other": oid, "gap": round(gap), "need": limits.gap}),
                });
            }
        }
        if let Some(level) = e.level.filter(|l| l.is_finite()) {
            let floor = jmin(low(e0), level + limits.headroom);
            if low(e) < floor - 1.0 {
                breaks.push(Break {
                    rule: "headroom".into(),
                    element: id.clone(),
                    vars: json!({"need": limits.headroom, "now": round(low(e) - level)}),
                });
            }
        }
        if is_drain(e) {
            let v = run_vertices(e);
            for i in 1..v.len() {
                if v[i][2] > v[i - 1][2] + 1.0 {
                    breaks.push(Break { rule: "drain_slope".into(), element: id.clone(), vars: json!({}) });
                    break;
                }
            }
        }
        if e.kind == "tray" {
            let top = box_of(e);
            for o in &after.elements {
                if o.id == *id || e.group.as_ref().is_some_and(|g| !g.is_empty() && o.group.as_ref() == Some(g)) {
                    continue;
                }
                let Some(ob) = box_of(o) else { continue };
                let top = top.ok_or(Thrown)?;
                if !plan_overlap(&top, &ob) {
                    continue;
                }
                let clear = ob[2] - top[5];
                if clear >= 0.0 && clear < limits.access_above {
                    breaks.push(Break {
                        rule: "access_above".into(),
                        element: id.clone(),
                        vars: json!({"other": o.id, "gap": round(clear), "need": limits.access_above}),
                    });
                    break;
                }
            }
        }
    }
    for a in actions {
        let Some(e) = b_by.get(a.element.as_str()).copied() else { continue };
        if a.op == "crossover" && e.path.is_some() && !before.voids.is_empty() {
            let i = num(a.segment).floor();
            let p0 = leg_at(e, i, num(a.from))?;
            let p1 = leg_at(e, i, num(a.to))?;
            let space = void_at(&before.voids, (p0[0] + p1[0]) / 2.0, (p0[1] + p1[1]) / 2.0, p0[2]);
            let hh = half_section(e)[1];
            let z = p0[2] + num(a.dz);
            if let Some(sp) = space {
                if z + hh + limits.gap > sp.hi + 0.5 || z - hh - limits.gap < sp.lo - 0.5 {
                    breaks.push(Break { rule: "void".into(), element: e.id.clone(), vars: json!({}) });
                }
            }
        }
        if a.op == "opening" && e.kind == "beam" {
            let t = a.through.as_deref().and_then(|t| a_by.get(t).copied()).ok_or(Thrown)?;
            let bx = e.box_.ok_or(Thrown)?;
            let d = bx[5] - bx[2];
            let ax = if bx[3] - bx[0] >= bx[4] - bx[1] { 0 } else { 1 };
            let tb: Vec<Box6> = pieces_of(t)
                .into_iter()
                .filter(|p| p[0] < bx[3] && p[3] > bx[0] && p[1] < bx[4] && p[4] > bx[1] && p[2] < bx[5] && p[5] > bx[2])
                .collect();
            let hole = {
                let n = num(a.h);
                if n != 0.0 {
                    n
                } else {
                    match &t.section {
                        Some(s) => (if s.round { s.w } else { s.h }) + 2.0 * limits.gap,
                        None => 0.0,
                    }
                }
            };
            if hole > limits.opening_depth_ratio * d + 0.5 {
                breaks.push(Break {
                    rule: "web_opening".into(),
                    element: e.id.clone(),
                    vars: json!({"what": "depth", "hole": round(hole), "max": round(limits.opening_depth_ratio * d)}),
                });
            }
            if !tb.is_empty() {
                let mx = tb.iter().fold(f64::NEG_INFINITY, |m, p| jmax(m, p[ax]));
                let mn = tb.iter().fold(f64::INFINITY, |m, p| jmin(m, p[ax + 3]));
                let c = (mx + mn) / 2.0;
                let zlo = tb.iter().fold(f64::INFINITY, |m, p| jmin(m, p[2]));
                let zhi = tb.iter().fold(f64::NEG_INFINITY, |m, p| jmax(m, p[5]));
                let zc = (jmax(bx[2], zlo) + jmin(bx[5], zhi)) / 2.0;
                let from_end = jmin(c - bx[ax], bx[ax + 3] - c);
                if from_end < limits.opening_end_ratio * d - 0.5 {
                    breaks.push(Break {
                        rule: "web_opening".into(),
                        element: e.id.clone(),
                        vars: json!({"what": "end", "at": round(from_end), "min": round(limits.opening_end_ratio * d)}),
                    });
                }
                if (zc - (bx[2] + bx[5]) / 2.0).abs() > limits.opening_centre_ratio * d + 0.5 {
                    breaks.push(Break { rule: "web_opening".into(), element: e.id.clone(), vars: json!({"what": "centre"}) });
                }
            }
        }
        if a.op == "opening" && e.kind == "wall" && e.fire_rated {
            notes.push(Note { key: "note.fire_stop".into(), element: e.id.clone() });
        }
        if a.op == "move_column" {
            let cb = e.box_.ok_or(Thrown)?;
            let c = [(cb[0] + cb[3]) / 2.0, (cb[1] + cb[4]) / 2.0];
            let d = [num(a.dx), num(a.dy)];
            for o in &before.elements {
                if o.kind != "beam" {
                    continue;
                }
                let Some(ob) = o.box_ else { continue };
                let ax = if ob[3] - ob[0] >= ob[4] - ob[1] { 0 } else { 1 };
                let ac = 1 - ax;
                let near = ob[0] <= cb[3] + 50.0
                    && ob[3] >= cb[0] - 50.0
                    && ob[1] <= cb[4] + 50.0
                    && ob[4] >= cb[1] - 50.0
                    && ob[2] <= cb[5] + 50.0
                    && ob[5] >= cb[5] - 50.0;
                if !near {
                    continue;
                }
                let span = ob[ax + 3] - ob[ax];
                let at_max = (c[ax] - ob[ax + 3]).abs() < (c[ax] - ob[ax]).abs();
                let grow = if at_max { d[ax] } else { -d[ax] };
                if grow > limits.move_column_span_grow * span + 0.5 {
                    breaks.push(Break {
                        rule: "span".into(),
                        element: e.id.clone(),
                        vars: json!({"beam": o.id, "grow": round(grow), "max": round(limits.move_column_span_grow * span)}),
                    });
                }
                if d[ac].abs() > 50.0 {
                    breaks.push(Break {
                        rule: "span".into(),
                        element: e.id.clone(),
                        vars: json!({"beam": o.id, "off": round(d[ac].abs())}),
                    });
                }
            }
        }
        if tools_of("structure").contains(&a.op.as_str()) && owner_of(e).as_deref() == Some("structure") {
            notes.push(Note { key: "note.engineer".into(), element: e.id.clone() });
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    notes.retain(|n| seen.insert(format!("{}{}", n.key, n.element)));
    Ok((breaks, notes))
}

/// A proposal judged in the sandbox (`evaluate`).
#[derive(Clone, Debug)]
pub enum Evaluation {
    Refused(Vec<Refusal>),
    Scored(Box<Scored>),
}
#[derive(Clone, Debug)]
pub struct Scored {
    pub resolved: bool,
    pub also_resolved: Vec<String>,
    pub new_clashes: Vec<Clash>,
    pub breaks: Vec<Break>,
    pub notes: Vec<Note>,
    pub moved: f64,
    pub added: f64,
    pub fittings: f64,
    pub cost: f64,
    pub score: f64,
    pub changed: Vec<String>,
}
fn or_default(v: Option<&f64>, d: f64) -> f64 {
    match v {
        Some(x) if *x != 0.0 && !x.is_nan() => *x,
        _ => d,
    }
}
/// `evaluate(model, proposal, { limits, costs, baseline })`.
pub fn evaluate(model: &Model<'_>, p: &Proposal, limits: &Limits, costs: &Costs, baseline: &[Clash]) -> R<Evaluation> {
    let refused = validate(model, p, limits)?;
    if !refused.is_empty() {
        return Ok(Evaluation::Refused(refused));
    }
    let after = apply_actions(model, &p.actions)?;
    if let Some(s) = &after.stuck {
        return Ok(Evaluation::Refused(vec![Refusal { code: "branch".into(), element: Some(s.clone()), vars: json!({}) }]));
    }
    let tol = limits.tolerance;
    let base: HashSet<&str> = baseline.iter().map(|c| c.id.as_str()).collect();
    let mut touched: Vec<String> = after.changed.clone();
    let mut touch = |t: &mut Vec<String>, id: &str| {
        if !t.iter().any(|x| x == id) {
            t.push(id.to_string());
        }
    };
    for a in &p.actions {
        if a.op == "opening" {
            touch(&mut touched, &a.element);
            touch(&mut touched, a.through.as_deref().unwrap_or("undefined"));
        }
    }
    let now = find_clashes(&after.elements, tol, Some(&touched), Some(&after.allowed));
    let now_ids: HashSet<&str> = now.iter().map(|c| c.id.as_str()).collect();
    let (ta, tb) = {
        let mut sp = p.clash.split('|');
        (sp.next().unwrap_or(""), sp.next())
    };
    let tset: HashSet<&str> = touched.iter().map(String::as_str).collect();
    let target = !p.clash.is_empty() && (tset.contains(ta) || tb.is_some_and(|b| tset.contains(b))) && !now_ids.contains(p.clash.as_str());
    let before_ids: HashSet<String> =
        find_clashes(&model.elements, tol, Some(&touched), Some(&model.allowed)).into_iter().map(|c| c.id).collect();
    let new_clashes: Vec<Clash> = now.iter().filter(|c| !base.contains(c.id.as_str()) && !before_ids.contains(&c.id)).cloned().collect();
    let also_resolved: Vec<String> = baseline
        .iter()
        .filter(|c| c.id != p.clash && (tset.contains(c.a.as_str()) || tset.contains(c.b.as_str())) && !now_ids.contains(c.id.as_str()))
        .map(|c| c.id.clone())
        .collect();
    let (breaks, notes) = checks(model, &after, &after.changed, &p.actions, limits)?;
    let by = model.by();
    let mut cost = 0.0;
    for a in &p.actions {
        if by.get(a.element.as_str()).is_none() {
            continue;
        }
        cost += costs.fixed.get(&a.op).copied().unwrap_or(0.0);
    }
    for id in &after.changed {
        let e0 = *by.get(id.as_str()).ok_or(Thrown)?;
        let e1 = after.elements.iter().find(|x| x.id == *id).ok_or(Thrown)?;
        if e0.path.is_some() {
            cost += jmax(0.0, path_length(e1) - path_length(e0)) / 1000.0 * or_default(costs.per_metre.get(&e0.kind), 50.0);
        }
    }
    let first = p.actions.first().ok_or(Thrown)?;
    let k0 = &by.get(first.element.as_str()).ok_or(Thrown)?.kind;
    cost += after.fittings * or_default(costs.per_fitting.get(k0), 30.0)
        + after.moved / 1000.0 * or_default(costs.per_metre_moved.get(k0), 10.0);
    cost = round(cost);
    let score = (if target { 0.0 } else { 100000.0 }) + new_clashes.len() as f64 * 10000.0 + breaks.len() as f64 * 1000.0 + cost
        - also_resolved.len() as f64 * 500.0;
    Ok(Evaluation::Scored(Box::new(Scored {
        resolved: target,
        also_resolved,
        new_clashes,
        breaks,
        notes,
        moved: round(after.moved),
        added: round(after.added),
        fittings: after.fittings,
        cost,
        score,
        changed: after.changed.clone(),
    })))
}
