//! rc/barlaps.js — laps of a bar placed by hand, straight or bent (cc-rc, MW.1514). No DOM, millimetres.
//!
//! A bar is cut where its centre line is longer than the stock length. A lap lies wholly on a straight, clear of every bend by
//! `lapClear` bar diameters (rc setting, default 5). The fewest laps that keep every piece within the stock length are found exactly
//! (the places a lap centre may stand are intervals; the places reachable with j laps are intervals too).

use super::anchorage::{lap as lap_len, round_up};
use super::bars::{Rc, Seg, cut_length, segments};
use super::laps::{LAP_DRAWS, MAX_AT, TOL, lap_share_at, lap_shift};
use super::v3::{V3, add, cross, dot, len, mul, norm, r1, r3, sub};
use crate::js::{cos, max, min, round, sin, to_number};
use crate::rebar::Bar;
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;

pub const LAP_CLEAR_DIAMETERS: f64 = 5.0;
/// MW.1645: a bend of this radius (bar diameters) or more can take a lap (rc setting lapArc).
pub const LAP_ARC_DIAMETERS: f64 = 20.0;
pub const BAR_LAP_MODES: [&str; 3] = ["none", "equal", "at"];
pub const LAP_SIDES: [&str; 2] = ["plane", "square"];
/// Cover to the lap when the bar was not placed on a face and none is typed: a beam's 40 mm cover plus a 10 mm stirrup.
pub const DEFAULT_LAP_COVER: f64 = 50.0;

/// A bar's lap plan, cleaned.
#[derive(Clone, Debug, PartialEq)]
pub struct BarLap {
    pub mode: String,
    pub draw: String,
    pub side: String,
    pub half: bool,
    pub top: bool,
    pub at: Vec<f64>,
    pub bars: Option<BTreeMap<usize, Vec<f64>>>,
    pub cover: Option<f64>,
    pub clear: Option<f64>,
    pub odd: bool,
    pub share: Option<f64>,
}
impl BarLap {
    /// The plan as the JS object (keys the JS leaves out are left out).
    pub fn to_json(&self) -> Value {
        let mut o = Map::new();
        o.insert("mode".into(), json!(self.mode));
        o.insert("draw".into(), json!(self.draw));
        o.insert("side".into(), json!(self.side));
        o.insert("half".into(), json!(self.half));
        o.insert("top".into(), json!(self.top));
        o.insert("at".into(), json!(self.at));
        if let Some(b) = &self.bars {
            o.insert("bars".into(), Value::Object(b.iter().map(|(k, v)| (k.to_string(), json!(v))).collect()));
        }
        if let Some(c) = self.cover {
            o.insert("cover".into(), json!(c));
        }
        if let Some(c) = self.clear {
            o.insert("clear".into(), json!(c));
        }
        if self.odd {
            o.insert("odd".into(), json!(true));
        }
        if let Some(s) = self.share {
            o.insert("share".into(), json!(s));
        }
        Value::Object(o)
    }
}
fn in_range(v: Option<&Value>, lo: f64, hi: f64) -> Option<f64> {
    let x = v?.as_f64()?;
    (x.is_finite() && x >= lo && x <= hi).then_some(x)
}
fn places(v: Option<&Value>) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for q in v.and_then(Value::as_array).into_iter().flatten() {
        if let Some(x) = in_range(Some(q), 0.0, 1e6) {
            let r = r1(x);
            if !out.contains(&r) {
                out.push(r);
            }
        }
    }
    out.sort_by(|a, b| a.total_cmp(b));
    out.truncate(MAX_AT);
    out
}
/// `cleanBarLap(x)`.
pub fn clean_bar_lap(x: &Value) -> BarLap {
    let mut o = BarLap {
        mode: "none".into(),
        draw: "side".into(),
        side: "plane".into(),
        half: false,
        top: false,
        at: vec![],
        bars: None,
        cover: None,
        clear: None,
        odd: false,
        share: None,
    };
    if !x.is_object() {
        return o;
    }
    if let Some(m) = x.get("mode").and_then(Value::as_str).filter(|m| BAR_LAP_MODES.contains(m)) {
        o.mode = m.into();
    }
    if let Some(m) = x.get("draw").and_then(Value::as_str).filter(|m| LAP_DRAWS.contains(m)) {
        o.draw = m.into();
    }
    if let Some(m) = x.get("side").and_then(Value::as_str).filter(|m| LAP_SIDES.contains(m)) {
        o.side = m.into();
    }
    o.half = x.get("half") == Some(&Value::Bool(true));
    o.top = x.get("top") == Some(&Value::Bool(true));
    o.at = places(x.get("at"));
    let mut bars: BTreeMap<usize, Vec<f64>> = BTreeMap::new();
    let entries: Vec<(String, &Value)> = match x.get("bars") {
        Some(Value::Object(m)) => m.iter().map(|(k, v)| (k.clone(), v)).collect(),
        Some(Value::Array(a)) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
        _ => vec![],
    };
    for (k, v) in entries.into_iter().take(500) {
        let i = crate::js::str_to_number(&k);
        let a = places(Some(v));
        if i.fract() == 0.0 && i >= 0.0 && i < 500.0 && !a.is_empty() {
            bars.insert(i as usize, a);
        }
    }
    if !bars.is_empty() {
        o.bars = Some(bars);
    }
    o.cover = in_range(x.get("cover"), 0.0, 500.0);
    o.clear = in_range(x.get("clear"), 0.0, 5000.0);
    o.odd = x.get("odd") == Some(&Value::Bool(true));
    o.share = in_range(x.get("share"), 1.0, 100.0);
    o
}

/// A straight of the centre line.
#[derive(Clone, Debug)]
pub struct StraightAt {
    pub n: usize,
    pub i: usize,
    pub s0: f64,
    pub s1: f64,
    pub a: V3,
    pub b: V3,
    pub dir: V3,
}
/// A bend of the centre line.
#[derive(Clone, Debug)]
pub struct BendAt {
    pub s0: f64,
    pub s1: f64,
    pub i: usize,
    pub r: f64,
    pub c: V3,
    pub a: V3,
    pub b: V3,
    pub angle: f64,
    pub wide: bool,
}
/// The centre line with the station of everything on it.
#[derive(Clone, Debug)]
pub struct BarLine {
    pub total: f64,
    pub straights: Vec<StraightAt>,
    pub bends: Vec<BendAt>,
    pub pts: Vec<V3>,
    pub rc: Rc,
    pub hooked: [bool; 2],
    pub adds: [f64; 2],
}
/// `barLine(pts, rc, wide)`: `i` = the number of the leg's first vertex; a bend of radius `wide` or more (MW.1645) can take a lap.
pub fn bar_line(pts: &[V3], rc: &Rc, wide: f64) -> BarLine {
    let mut straights = Vec::new();
    let mut bends = Vec::new();
    let (mut s, mut leg) = (0.0, 0usize);
    let g = |k: usize| pts.get(k).copied().unwrap_or([f64::NAN; 3]);
    for sg in segments(pts, rc) {
        match sg {
            Seg::Line { a, b } => {
                let l = len(sub(b, a));
                if l > 1e-6 {
                    let d = norm(sub(b, a));
                    while leg + 2 < pts.len() && dot(d, norm(sub(g(leg + 1), g(leg)))) < 1.0 - 1e-9 {
                        leg += 1;
                    }
                    straights.push(StraightAt { n: leg + 1, i: leg, s0: s, s1: s + l, a, b, dir: norm(sub(b, a)) });
                }
                s += l;
            }
            Seg::Arc { a, b, c, r, angle, i, .. } => {
                let l = r * angle;
                bends.push(BendAt { s0: s, s1: s + l, i, r, c, a, b, angle, wide: wide > 0.0 && r >= wide - 1e-6 });
                s += l;
                leg += 1;
            }
        }
    }
    BarLine { total: s, straights, bends, pts: pts.to_vec(), rc: rc.clone(), hooked: [false; 2], adds: [0.0; 2] }
}
/// A zone along the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zone {
    pub from: f64,
    pub to: f64,
}
/// `noLapZones(line, clear)`: each bend and `clear` mm either side; a hook at an end is a bend there (MW.1656).
pub fn no_lap_zones(line: &BarLine, clear: f64) -> Vec<Zone> {
    let mut zones: Vec<Zone> =
        line.bends.iter().filter(|b| !b.wide).map(|b| Zone { from: max(0.0, b.s0 - clear), to: min(line.total, b.s1 + clear) }).collect();
    if line.hooked[0] {
        zones.push(Zone { from: 0.0, to: min(line.total, clear) });
    }
    if line.hooked[1] {
        zones.push(Zone { from: max(0.0, line.total - clear), to: line.total });
    }
    zones
}
/// The point and direction at station s inside a bend.
fn on_arc(b: &BendAt, s: f64) -> (V3, V3) {
    let u = norm(sub(b.a, b.c));
    let w = sub(b.b, b.c);
    let v = norm(sub(w, mul(u, dot(w, u))));
    let t = max(0.0, min(b.angle, (s - b.s0) / b.r));
    (add(b.c, add(mul(u, b.r * cos(t)), mul(v, b.r * sin(t)))), norm(add(mul(u, -sin(t)), mul(v, cos(t)))))
}

// ---------------------------------------------------------------- intervals
type Iv = [f64; 2];
fn merge(list: &[Iv]) -> Vec<Iv> {
    let mut s: Vec<Iv> = list.iter().filter(|[a, b]| *b >= a - 1e-6).map(|[a, b]| [*a, max(*a, *b)]).collect();
    s.sort_by(|p, q| p[0].total_cmp(&q[0]));
    let mut out: Vec<Iv> = Vec::new();
    for v in s {
        match out.last_mut() {
            Some(last) if v[0] <= last[1] + 1e-6 => last[1] = max(last[1], v[1]),
            _ => out.push(v),
        }
    }
    out
}
fn meet(x: &[Iv], y: &[Iv]) -> Vec<Iv> {
    let all: Vec<Iv> = x.iter().flat_map(|[a, b]| y.iter().map(move |[c, d]| [max(*a, *c), min(*b, *d)])).collect();
    merge(&all)
}
fn nearest(set: &[Iv], v: f64) -> Option<f64> {
    let mut best: Option<f64> = None;
    for [a, b] in set {
        let c = min(*b, max(*a, v));
        if best.is_none_or(|bb| (c - v).abs() < (bb - v).abs()) {
            best = Some(c);
        }
    }
    best
}
/// `lapRoom(line, L, clear)`: where the centre of a lap of length L may stand: on a straight, the whole lap clear of every zone.
pub fn lap_room(line: &BarLine, l: f64, clear: f64) -> Vec<Iv> {
    let mut free: Vec<Iv> = vec![[0.0, line.total]];
    for z in no_lap_zones(line, clear) {
        free = free
            .into_iter()
            .flat_map(|[a, b]| {
                if z.to <= a || z.from >= b { vec![[a, b]] } else { [[a, z.from], [z.to, b]].into_iter().filter(|[p, q]| q > p).collect() }
            })
            .collect();
    }
    let shrunk: Vec<Iv> = free.iter().map(|[a, b]| [a + l / 2.0, b - l / 2.0]).collect();
    merge(&shrunk)
}
/// `snapPlace(line, L, clear, c)`: the nearest place a lap centre may stand.
pub fn snap_place(line: &BarLine, l: f64, clear: f64, c: f64) -> Option<f64> {
    nearest(&lap_room(line, l, clear), c)
}
/// Why `solveLaps` failed: the straight in the way.
#[derive(Clone, Debug, PartialEq)]
pub struct StraightWay {
    pub n: usize,
    pub len: f64,
    pub need: f64,
}
/// What `solveLaps` returns.
#[derive(Clone, Debug, PartialEq)]
pub enum Solved {
    Ok(Vec<f64>),
    No(Option<StraightWay>),
}
/// `solveLaps({ line, L, stock, clear, pref, count })`.
pub fn solve_laps(line: &BarLine, l: f64, stock: f64, clear: f64, pref: Option<&[f64]>, count: Option<usize>) -> Solved {
    let total = line.total;
    let (lead, trail) = (line.adds[0], line.adds[1]);
    let fits = total + lead + trail <= stock + 1e-6;
    if count.is_none() && fits {
        return Solved::Ok(vec![]);
    }
    if count == Some(0) {
        return if fits { Solved::Ok(vec![]) } else { Solved::No(None) };
    }
    let room = lap_room(line, l, clear);
    let step = stock - l;
    let last: Vec<Iv> = vec![[total + trail + l / 2.0 - stock, total - l / 2.0]];
    let mut reach: Vec<Vec<Iv>> = vec![meet(&room, &[[l / 2.0, stock - lead - l / 2.0]])];
    let mut found: Option<usize> = None;
    let mut k = 1;
    while k <= MAX_AT && step >= l - 1e-6 {
        let r = reach[k - 1].clone();
        if r.is_empty() {
            break;
        }
        let hit = !meet(&r, &last).is_empty();
        let stop = match count {
            None => hit,
            Some(c) => k == c,
        };
        if stop {
            if hit {
                found = Some(k);
            }
            break;
        }
        let grown: Vec<Iv> = r.iter().map(|[a, b]| [a + l, b + step]).collect();
        reach.push(meet(&merge(&grown), &room));
        k += 1;
    }
    let Some(k) = found else {
        // the straight that stands in the way: the first one past what can be reached that cannot hold a lap
        let far = reach.iter().flat_map(|r| r.iter().map(|[_, b]| b + l / 2.0)).fold(0.0, max);
        let holds = |q: &StraightAt| room.iter().any(|[a, b]| min(*b, q.s1 - l / 2.0) - max(*a, q.s0 + l / 2.0) >= -1e-6);
        let short: Vec<&StraightAt> = line.straights.iter().filter(|q| !holds(q)).collect();
        let mut past: Vec<&StraightAt> = short.iter().copied().filter(|q| q.s1 > far).collect();
        past.sort_by(|a, b| a.s0.total_cmp(&b.s0));
        let Some(next) = past.first().copied().or(short.last().copied()).or(line.straights.last()) else { return Solved::No(None) };
        let full = next.s1 - next.s0;
        let ends = (if next.i > 0 { 1.0 } else { 0.0 }) + (if next.i + 2 < line.pts.len() { 1.0 } else { 0.0 });
        return Solved::No(Some(StraightWay { n: next.n, len: r1(full), need: r1(l + clear * ends) }));
    };
    let even = (total + k as f64 * l) / (k as f64 + 1.0);
    let want = |j: usize| match pref {
        Some(p) if p.len() == k => p.get(j).copied().unwrap_or(f64::NAN),
        _ => (j as f64 + 1.0) * (even - l) + l / 2.0,
    };
    let mut centres = vec![0.0; k];
    centres[k - 1] = nearest(&meet(&reach[k - 1], &last), want(k - 1)).unwrap_or(0.0);
    for j in (0..k.saturating_sub(1)).rev() {
        centres[j] = nearest(&meet(&reach[j], &[[centres[j + 1] - step, centres[j + 1] - l]]), want(j)).unwrap_or(0.0);
    }
    Solved::Ok(centres)
}
/// What `dragLap` returns: where the lap goes and what held it (`zone`, `end`, `lap`).
#[derive(Clone, Debug, PartialEq)]
pub struct Dragged {
    pub at: f64,
    pub stop: Option<&'static str>,
}
/// `dragLap({ line, L, clear, from, want, others })`.
pub fn drag_lap(line: &BarLine, l: f64, clear: f64, from: f64, want: f64, others: &[f64]) -> Dragged {
    let w = round(want / 5.0) * 5.0;
    if !w.is_finite() {
        return Dragged { at: from, stop: None };
    }
    let zones = no_lap_zones(line, clear);
    let (mut lo, mut hi) = (l / 2.0, line.total - l / 2.0);
    let (mut lo_why, mut hi_why): (&'static str, &'static str) = ("end", "end");
    for z in &zones {
        if z.to + l / 2.0 <= from + TOL && z.to + l / 2.0 > lo {
            lo = z.to + l / 2.0;
            lo_why = "zone";
        }
        if z.from - l / 2.0 >= from - TOL && z.from - l / 2.0 < hi {
            hi = z.from - l / 2.0;
            hi_why = "zone";
        }
    }
    for q in others {
        if *q < from && q + l > lo {
            lo = q + l;
            lo_why = "lap";
        }
        if *q > from && q - l < hi {
            hi = q - l;
            hi_why = "lap";
        }
    }
    if w > hi + 1e-9 {
        return Dragged { at: r1(max(from, hi)), stop: Some(hi_why) };
    }
    if w < lo - 1e-9 {
        return Dragged { at: r1(min(from, lo)), stop: Some(lo_why) };
    }
    Dragged { at: r1(w), stop: None }
}
/// What `pointAt` finds: the point and direction at a station, and the bend or straight it is on.
#[derive(Clone, Debug)]
pub struct PointAt {
    pub p: V3,
    pub dir: V3,
    pub arc: Option<usize>,
    pub q: Option<usize>,
}
/// `pointAt(line, s)`.
pub fn point_at(line: &BarLine, s: f64) -> PointAt {
    if let Some((k, arc)) = line.bends.iter().enumerate().find(|(_, b)| b.r > 0.01 && s > b.s0 + 1e-6 && s < b.s1 - 1e-6) {
        let (p, dir) = on_arc(arc, s);
        return PointAt { p, dir, arc: Some(k), q: None };
    }
    let found = line.straights.iter().position(|x| s >= x.s0 - 1e-6 && s <= x.s1 + 1e-6);
    let qi = found.or_else(|| {
        let d = |q: &StraightAt| min((q.s0 - s).abs(), (q.s1 - s).abs());
        let mut best: Option<usize> = None;
        for (i, b) in line.straights.iter().enumerate() {
            match best {
                None => best = Some(i),
                Some(a) if d(b) < d(&line.straights[a]) => best = Some(i),
                _ => {}
            }
        }
        best
    });
    let Some(qi) = qi else { return PointAt { p: [f64::NAN; 3], dir: [f64::NAN; 3], arc: None, q: None } };
    let q = &line.straights[qi];
    PointAt { p: add(q.a, mul(q.dir, max(0.0, min(q.s1 - q.s0, s - q.s0)))), dir: q.dir, arc: None, q: Some(qi) }
}
fn shape_of(pts: &[V3], custom: bool) -> &'static str {
    if pts.len() == 2 {
        return "S";
    }
    if custom {
        return "K";
    }
    let g = |k: usize| pts.get(k).copied().unwrap_or([f64::NAN; 3]);
    let d: Vec<V3> = (1..pts.len()).map(|i| norm(sub(g(i), g(i - 1)))).collect();
    let square = |i: usize| dot(d[i], d[i + 1]).abs() < 0.02;
    if pts.len() == 3 && square(0) {
        return "L";
    }
    if pts.len() == 4 && square(0) && square(1) && dot(cross(d[0], d[1]), cross(d[1], d[2])) > 0.9 {
        return "U";
    }
    "K"
}
/// A piece of the centre line between two stations.
#[derive(Clone, Debug)]
pub struct CutPiece {
    pub pts: Vec<V3>,
    pub shape: &'static str,
    pub rc: Rc,
}
/// `cutPiece(line, s0, s1, def)`: the piece of the centre line between two stations: its own vertices and bend radius (one per corner
/// when they differ from `def`, the size table's bend). A cut inside an arc ends the piece on the arc (MW.1645). `def` None = one per
/// corner always.
pub fn cut_piece(line: &BarLine, s0: f64, s1: f64, def: Option<f64>) -> CutPiece {
    let mut inner: Vec<V3> = Vec::new();
    let mut radii: Vec<f64> = Vec::new();
    for b in &line.bends {
        if b.s1 <= s0 + 1e-6 || b.s0 >= s1 - 1e-6 {
            continue;
        }
        if b.s0 >= s0 - 1e-6 && b.s1 <= s1 + 1e-6 {
            inner.push(line.pts.get(b.i).copied().unwrap_or([f64::NAN; 3]));
        } else {
            let sa = max(s0, b.s0);
            let sb = min(s1, b.s1);
            let phi = (sb - sa) / (if b.r == 0.0 { 1.0 } else { b.r });
            if !(b.r > 0.01) || phi < 1e-5 {
                continue;
            }
            let (p, dir) = on_arc(b, sa);
            inner.push(add(p, mul(dir, b.r * libm::tan(phi / 2.0))));
        }
        radii.push(b.r);
    }
    let mut pts = vec![point_at(line, s0).p];
    pts.extend(inner);
    pts.push(point_at(line, s1).p);
    let custom = def.is_none() || radii.iter().any(|r| (r - def.unwrap_or(f64::NAN)).abs() > 0.01);
    let shape = shape_of(&pts, custom && def.is_some());
    CutPiece { pts, shape, rc: if custom { Rc::Each(radii) } else { Rc::One(def.unwrap_or(f64::NAN)) } }
}
/// The design-code options of a placed bar's lap, and where each came from.
#[derive(Clone, Debug, PartialEq)]
pub struct LapInputs {
    pub cover: f64,
    pub cover_from: &'static str,
    pub clear: Option<f64>,
    pub clear_from: &'static str,
    pub top: bool,
}
/// `inputs(rec, plan, spacing, db)`; `rec_cover` = the cover the bar was placed with on a face.
fn inputs(rec_cover: Option<f64>, plan: &BarLap, spacing: f64, db: f64) -> LapInputs {
    let cover = plan.cover.or(rec_cover).unwrap_or(DEFAULT_LAP_COVER);
    let cover_from = if plan.cover.is_some() {
        "typed"
    } else if rec_cover.is_some() {
        "face"
    } else {
        "default"
    };
    let clear = plan.clear.or(if spacing > db { Some(round((spacing - db) * 10.0) / 10.0) } else { None });
    let clear_from = if plan.clear.is_some() {
        "typed"
    } else if clear.is_some() {
        "set"
    } else {
        "alone"
    };
    LapInputs { cover, cover_from, clear, clear_from, top: plan.top }
}
/// A hook of an end (the way it turns, the angle, the tail).
pub use super::bars::EndHook;
/// A centre line in the bar's own frame, with its cranks and hooks (what `localPts` of handbars.js gives).
#[derive(Clone, Debug)]
pub struct Shape {
    pub pts: Vec<V3>,
    pub rc: Rc,
    pub def: f64,
}
/// A crank at a lap: where it stands and what it moves what follows by.
#[derive(Clone, Debug)]
pub struct LapCrank {
    pub s0: f64,
    pub s1: f64,
    pub after: bool,
    pub by: V3,
}
/// `localPts` of handbars.js.
#[derive(Clone, Debug)]
pub struct Loc {
    /// the line with its hooks attached
    pub pts: Vec<V3>,
    pub rc: Rc,
    pub def: f64,
    /// the shape alone
    pub base: Shape,
    /// cranked, no hooks
    pub core: Shape,
    pub hooks: [Option<EndHook>; 2],
    /// what each end adds to the cut length
    pub adds: [f64; 2],
    /// what the cranks add
    pub extra: f64,
    pub lap_cranks: Vec<LapCrank>,
}
/// A piece of a lapped bar.
#[derive(Clone, Debug)]
pub struct Piece {
    pub pts: Vec<V3>,
    pub rc: Rc,
    pub shape: String,
    pub s0: f64,
    pub s1: f64,
    pub length: f64,
    pub hooks: [Option<EndHook>; 2],
    pub cranked: bool,
}
/// A lap.
#[derive(Clone, Debug, PartialEq)]
pub struct LapAtPlace {
    pub at: f64,
    pub len: f64,
    pub share: f64,
}
/// What `lapBar` returns.
#[derive(Clone, Debug)]
pub struct LapResult {
    pub plan: BarLap,
    pub line: BarLine,
    pub l: f64,
    pub req: Value,
    pub inputs: LapInputs,
    pub share: f64,
    pub clear: f64,
    pub laps: Vec<LapAtPlace>,
    pub pieces: Vec<Piece>,
    pub issues: Vec<Value>,
    pub def: f64,
}
/// `o` of `lapBar`: the design settings, the bar's number in its set, how many bars there are, their spacing and the share counted
/// over a set's places typed by hand.
pub struct LapOpts<'a> {
    pub settings: &'a Value,
    pub index: usize,
    pub n: usize,
    pub spacing: f64,
    pub share: Option<f64>,
    /// the cover the bar was placed with on a face (`rec.cover`), the plan of the record (`rec.lapPlan`) and its shape code
    pub rec_cover: Option<f64>,
    pub lap_plan: &'a Value,
    pub shape: &'a str,
}
fn setting(s: &Value, k: &str) -> Option<f64> {
    s.get(k).filter(|v| !v.is_null()).map(to_number)
}
/// `lapBar(rec, bar, loc, o)`: the laps and pieces of bar `index` of `n` (a set) whose centre line in its own frame is `loc`.
pub fn lap_bar(bar: &Bar, full: &Loc, o: &LapOpts) -> LapResult {
    let s = o.settings;
    let plan = clean_bar_lap(o.lap_plan);
    let (hooks, adds) = (full.hooks, full.adds);
    let lp = &full.core;
    let lap_arc = setting(s, "lapArc").unwrap_or(LAP_ARC_DIAMETERS);
    let mut line = bar_line(&lp.pts, &lp.rc, lap_arc * bar.db);
    line.hooked = [hooks[0].is_some(), hooks[1].is_some()];
    line.adds = adds;
    let def = full.def;
    let clear = setting(s, "lapClear").unwrap_or(LAP_CLEAR_DIAMETERS) * bar.db;
    let inp = inputs(o.rec_cover, &plan, o.spacing, bar.db);
    let stock = setting(s, "stock").unwrap_or(f64::NAN);
    let mut opts = Map::new();
    for k in ["code", "fc", "fy", "lambda", "coating", "gammaC", "gammaS", "alphaCt", "lapClass"] {
        if let Some(v) = s.get(k).filter(|v| !v.is_null()) {
            opts.insert(k.into(), v.clone());
        }
    }
    opts.insert("top".into(), json!(inp.top));
    opts.insert("cover".into(), json!(inp.cover));
    // an unlimited clear spacing (the JS passes Infinity, which a JSON value cannot carry)
    opts.insert("clear".into(), json!(inp.clear.unwrap_or(1e300)));
    opts.insert("confined".into(), json!(true));
    let req_at = |share: f64| -> Value {
        let mut m = opts.clone();
        m.insert("lapPct".into(), json!(share));
        lap_len(bar.db, &Value::Object(m))
    };
    let mut issues: Vec<Value> = Vec::new();
    let (index, n) = (o.index, if o.n == 0 { 1 } else { o.n });
    let staggered = plan.half && (n > 1 || plan.share.is_some());
    let odd = (index + usize::from(plan.odd)) % 2 == 1; // MW.1656: a split set keeps which bars were the shifted ones
    let nf = n as f64;
    let share = o.share.or(plan.share).unwrap_or(if staggered { 100.0 * (nf / 2.0).ceil() / nf } else { 100.0 });
    let req = req_at(share);
    let l = round_up(req.get("value").and_then(Value::as_f64).unwrap_or(f64::NAN), 25.0);
    let no_lap = req.get("noLap").is_some_and(|v| crate::js::truthy(Some(v)));
    let sh = &full.base;
    let mut res = LapResult {
        plan: plan.clone(),
        line: line.clone(),
        l,
        req: req.clone(),
        inputs: inp.clone(),
        share,
        clear,
        laps: vec![],
        pieces: vec![],
        issues: vec![],
        def,
    };
    let whole = |res: &mut LapResult, issues: Vec<Value>| {
        res.pieces = vec![Piece {
            pts: lp.pts.clone(),
            rc: lp.rc.clone(),
            shape: o.shape.to_string(),
            s0: 0.0,
            s1: line.total,
            length: cut_length(o.shape, &sh.pts, bar, &sh.rc) + full.extra + adds[0] + adds[1],
            hooks,
            cranked: false,
        }];
        res.issues = issues;
    };
    if plan.mode == "none" {
        whole(&mut res, issues);
        return res;
    }
    let mut centres: Vec<f64> = Vec::new();
    if plan.mode == "at" {
        if no_lap {
            issues.push(json!({ "code": "no-lap" }));
        }
        let own = plan.bars.as_ref().and_then(|b| b.get(&index));
        let list: Vec<f64> = match own {
            Some(v) => v.clone(),
            None if staggered && odd => plan.at.iter().map(|c| c + lap_shift(l)).collect(),
            None => plan.at.clone(),
        };
        for c in list {
            let p = snap_place(&line, l, clear, c);
            match p {
                Some(p) if !(!centres.is_empty() && p - centres.last().copied().unwrap_or(0.0) < l - TOL) => centres.push(p),
                _ => issues.push(json!({ "code": "lap-out", "at": r1(c) })),
            }
        }
    } else {
        if line.total + adds[0] + adds[1] <= stock + 1e-6 {
            whole(&mut res, issues);
            return res;
        }
        if no_lap {
            issues.push(json!({ "code": "no-lap" }));
            whole(&mut res, issues);
            return res;
        }
        let shift = if staggered { lap_shift(l) } else { 0.0 };
        let mut base: Option<Solved> = None;
        if shift != 0.0 {
            base = Some(solve_laps(&line, l, stock - shift / 2.0, clear, None, None)); // room for the neighbours to lap either side
        }
        if !matches!(base, Some(Solved::Ok(_))) {
            base = Some(solve_laps(&line, l, stock, clear, None, None));
        }
        match base {
            Some(Solved::Ok(c)) => centres = c,
            Some(Solved::No(w)) => {
                issues.push(match w {
                    Some(w) => json!({ "code": "lap-straight", "n": w.n, "len": w.len, "need": w.need }),
                    None => json!({ "code": "lap-long", "len": r1(line.total), "stock": stock }),
                });
                whole(&mut res, issues);
                return res;
            }
            None => {}
        }
        if shift != 0.0 && !centres.is_empty() {
            let sg = if odd { 1.0 } else { -1.0 };
            let pref: Vec<f64> = centres.iter().map(|c| c + sg * shift / 2.0).collect();
            if let Solved::Ok(m) = solve_laps(&line, l, stock, clear, Some(&pref), Some(centres.len())) {
                centres = m;
            }
        }
    }
    if centres.is_empty() {
        whole(&mut res, issues.clone());
        if line.total + adds[0] + adds[1] > stock + 1e-6 {
            issues.push(json!({ "code": "lap-long", "len": r1(line.total), "stock": stock }));
        }
        res.issues = issues;
        return res;
    }
    res.laps = centres.iter().map(|c| LapAtPlace { at: r1(*c), len: l, share }).collect();
    for j in 0..=centres.len() {
        let s0 = if j == 0 { 0.0 } else { centres[j - 1] - l / 2.0 };
        let s1 = if j == centres.len() { line.total } else { centres[j] + l / 2.0 };
        let c = cut_piece(&line, s0, s1, Some(def));
        let length =
            cut_length(c.shape, &c.pts, bar, &c.rc) + if j == 0 { adds[0] } else { 0.0 } + if j == centres.len() { adds[1] } else { 0.0 };
        res.pieces.push(Piece {
            pts: c.pts,
            rc: c.rc,
            shape: c.shape.to_string(),
            s0,
            s1,
            length,
            hooks: [if j == 0 { hooks[0] } else { None }, if j == centres.len() { hooks[1] } else { None }],
            cranked: false,
        });
        if s1 - s0 > stock + 0.5 {
            issues.push(json!({ "code": "lap-long", "len": r1(s1 - s0), "stock": stock }));
        }
    }
    cranks_at_laps(&mut res.pieces, &full.lap_cranks);
    res.issues = issues;
    res
}
/// `cranksAtLaps(pieces, cranks)`: MW.1656: a crank at a lap joggles only the piece that holds it: the pieces on the far side of the lap
/// go back onto the line (those past it, or for an 'after' crank those short of it). A piece at such a lap is marked, so the drawing's
/// side-by-side offset is not added on top of the real one.
fn cranks_at_laps(pieces: &mut [Piece], cranks: &[LapCrank]) {
    if cranks.is_empty() || pieces.len() < 2 {
        return;
    }
    let far = |c: &LapCrank, pc: &Piece| if c.after { pc.s1 <= c.s0 + 1.0 } else { pc.s0 >= c.s1 - 1.0 };
    for j in 0..pieces.len() {
        for c in cranks {
            if far(c, &pieces[j]) {
                let k = if c.after { -1.0 } else { 1.0 };
                for p in pieces[j].pts.iter_mut() {
                    *p = [p[0] - k * c.by[0], p[1] - k * c.by[1], p[2] - k * c.by[2]];
                }
            }
        }
        if j > 0 {
            let differ = cranks.iter().any(|c| far(c, &pieces[j]) != far(c, &pieces[j - 1]));
            if differ {
                pieces[j].cranked = true;
                pieces[j - 1].cranked = true;
            }
        }
    }
}
/// `setShare(lists, L)`: when laps of a set are placed by hand: the largest share of bars lapped at one section.
pub fn set_share(lists: &[Vec<f64>], l: f64) -> f64 {
    lists.iter().flat_map(|li| li.iter().map(|c| lap_share_at(*c, lists, l))).fold(0.0, max)
}
/// `planeNormal(pts)`: the normal of the plane a centre line lies in (within 1 mm), [0, 0, 1] for a bar flat in its own frame; None =
/// not in one plane.
pub fn plane_normal(pts: &[V3]) -> Option<V3> {
    if pts.iter().all(|p| p[2].abs() <= 1e-6) {
        return Some([0.0, 0.0, 1.0]);
    }
    let o = pts[0];
    let at = |p: V3| sub(p, o);
    let mut x: Option<V3> = None;
    let mut best = 1.0;
    for p in pts {
        let v = at(*p);
        if len(v) > best {
            best = len(v);
            x = Some(v);
        }
    }
    let Some(x) = x else { return Some([0.0, 0.0, 1.0]) };
    let x = norm(x);
    best = 1.0;
    let mut n: Option<V3> = None;
    for p in pts {
        let q = cross(x, at(*p));
        if len(q) > best {
            best = len(q);
            n = Some(norm(q));
        }
    }
    let mut n = n.unwrap_or_else(|| norm(cross(x, if x[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] })));
    if n[2] < -1e-9 {
        n = mul(n, -1.0);
    }
    pts.iter().all(|p| dot(at(*p), n).abs() <= 1.0).then_some(n)
}
/// The plane of the legs at station s: its normal, the direction and the bend nearest to s (MW.1645).
fn plane_at(line: &BarLine, s: f64) -> (V3, V3, Option<usize>) {
    let mut best: Option<usize> = None;
    let mut d = f64::INFINITY;
    for (k, b) in line.bends.iter().enumerate() {
        let e = max(max(b.s0 - s, s - b.s1), 0.0);
        if e < d && b.r > 0.01 {
            d = e;
            best = Some(k);
        }
    }
    let t = point_at(line, s).dir;
    let mut n = match best {
        Some(k) => cross(sub(line.bends[k].a, line.bends[k].c), sub(line.bends[k].b, line.bends[k].c)),
        None => [0.0, 0.0, 1.0],
    };
    if len(n) < 1e-9 || len(cross(n, t)) < 1e-9 {
        n = cross(t, if t[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] });
    }
    (norm(n), t, best)
}
/// `acrossAt(line, s)`: the direction across the bar at station s: in the bar's plane (or the plane of the legs there).
pub fn across_at(line: &BarLine, s: f64) -> V3 {
    let n = plane_normal(&line.pts).unwrap_or_else(|| plane_at(line, s).0);
    norm(cross(n, point_at(line, s).dir))
}
fn shifted(pts: &[V3], all: &[V3], d: f64, n: V3) -> (Vec<V3>, f64) {
    let mid = mul(all.iter().fold([0.0; 3], |a, p| add(a, *p)), 1.0 / all.len() as f64);
    let dirs: Vec<V3> = (1..pts.len()).map(|i| norm(sub(pts[i], pts[i - 1]))).collect();
    let perp: Vec<V3> = dirs
        .iter()
        .map(|t| {
            let q = cross(n, *t);
            if len(q) < 1e-6 { [0.0, 1.0, 0.0] } else { norm(q) }
        })
        .collect();
    let mut score = 0.0;
    for i in 0..dirs.len() {
        score += dot(sub(mid, mul(add(pts[i], pts[i + 1]), 0.5)), perp[i]);
    }
    let k = if score < -1e-6 { -d } else { d };
    let moved = pts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let a = perp[i.saturating_sub(1).min(perp.len() - 1)];
            let b = perp[i.min(perp.len() - 1)];
            let c = 1.0 + dot(a, b);
            add(*p, mul(if c < 0.2 { b } else { mul(add(a, b), 1.0 / c) }, k))
        })
        .collect();
    (moved, k)
}
/// `besidePiece(pc, line, d, side, at, wide)`: a piece's points and radii moved sideways by d so the second bar of a lap lies beside the
/// first: in the bar's plane, to the inside of the shape (mitred at the bends; an arc's radius less or more by d), or square to the
/// plane. A bar out of plane is moved in the plane of the legs at the lap (station `at`).
pub fn beside_piece(pts_in: &[V3], pc_rc: Option<&Rc>, line: &BarLine, d: f64, side: &str, at: f64, wide: f64) -> (Vec<V3>, Rc) {
    let all = &line.pts;
    let rc = pc_rc.cloned().unwrap_or_else(|| line.rc.clone());
    let Some(n) = plane_normal(all) else {
        let (qn, qt, bend) = plane_at(line, at);
        let mut v = if side == "square" { qn } else { norm(cross(qn, qt)) };
        if side != "square"
            && let Some(k) = bend
            && dot(sub(line.bends[k].c, point_at(line, at).p), v) < 0.0
        {
            v = mul(v, -1.0);
        }
        return (pts_in.iter().map(|p| add(*p, mul(v, d))).collect(), rc);
    };
    if side == "square" {
        return (pts_in.iter().map(|p| [p[0] - d * n[0], p[1] - d * n[1], p[2] - d * n[2]]).collect(), rc);
    }
    let (pts, k) = shifted(pts_in, all, d, n);
    let mut out: Vec<f64> = Vec::new();
    let mut changed = false;
    for i in 1..pts_in.len().saturating_sub(1) {
        let mut r = match &rc {
            Rc::Each(v) => v.get(i - 1).copied().unwrap_or(f64::NAN),
            Rc::One(x) => *x,
        };
        if wide > 0.0 && r >= wide - 1e-6 {
            let left = dot(cross(norm(sub(pts_in[i], pts_in[i - 1])), norm(sub(pts_in[i + 1], pts_in[i]))), n) > 0.0;
            r += if left { -k } else { k };
            changed = true;
        }
        out.push(r);
    }
    (pts, if changed { Rc::Each(out) } else { rc })
}
/// What `flatten` finds: the frame of the plane and the points in it.
#[derive(Clone, Debug)]
pub struct Flat {
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub pts: Vec<[f64; 2]>,
}
/// `flatten(points)`: points of a bar read from a file as a flat shape; None when they are not in one plane.
pub fn flatten(points: &[V3]) -> Option<Flat> {
    if points.len() < 2 {
        return None;
    }
    let o = points[0];
    let x = norm(sub(points[1], o));
    let mut y: Option<V3> = None;
    let mut best = 1e-6;
    for p in points {
        let v = sub(*p, o);
        let q = sub(v, mul(x, dot(v, x)));
        if len(q) > best {
            best = len(q);
            y = Some(norm(q));
        }
    }
    let y = y.unwrap_or_else(|| norm(cross(if x[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] }, x)));
    let z = cross(x, y);
    if points.iter().any(|p| dot(sub(*p, o), z).abs() > 2.0) {
        return None;
    }
    Some(Flat { o, x, y, pts: points.iter().map(|p| [r3(dot(sub(*p, o), x)), r3(dot(sub(*p, o), y))]).collect() })
}

/// A refusal's JSON shape for a lap result's line: what the JS object holds.
pub fn bar_line_json(l: &BarLine) -> Value {
    json!({
        "total": l.total,
        "straights": l.straights.iter().map(|s| json!({ "n": s.n, "i": s.i, "s0": s.s0, "s1": s.s1, "a": s.a, "b": s.b, "dir": s.dir })).collect::<Vec<_>>(),
        "bends": l.bends.iter().map(|b| json!({ "s0": b.s0, "s1": b.s1, "i": b.i, "r": b.r, "c": b.c, "a": b.a, "b": b.b, "angle": b.angle, "wide": b.wide })).collect::<Vec<_>>(),
        "pts": l.pts,
        "rc": rc_json(&l.rc),
        "hooked": l.hooked,
        "adds": l.adds,
    })
}
/// An `rc` as the JS holds it: a number, or a list.
pub fn rc_json(r: &Rc) -> Value {
    match r {
        Rc::One(x) => json!(x),
        Rc::Each(v) => json!(v),
    }
}
/// A hook as the JS holds it, or null.
pub fn hook_json(h: &Option<EndHook>) -> Value {
    h.as_ref().map_or(Value::Null, |h| json!({ "angle": h.angle, "tail": h.tail, "u": h.u }))
}
/// A piece of a lapped bar as the JS holds it.
pub fn piece_json(p: &Piece) -> Value {
    let mut v = json!({ "pts": p.pts, "rc": rc_json(&p.rc), "shape": p.shape, "s0": p.s0, "s1": p.s1, "length": p.length, "hooks": [hook_json(&p.hooks[0]), hook_json(&p.hooks[1])] });
    if p.cranked {
        v["cranked"] = json!(true);
    }
    v
}
/// What `lapBar` returns, as the JS object.
pub fn lap_result_json(g: &LapResult) -> Value {
    let inp = &g.inputs;
    json!({
        "plan": g.plan.to_json(), "line": bar_line_json(&g.line), "L": g.l, "req": g.req,
        "inputs": { "cover": inp.cover, "coverFrom": inp.cover_from, "clear": inp.clear, "clearFrom": inp.clear_from, "top": inp.top },
        "share": g.share, "clear": g.clear,
        "laps": g.laps.iter().map(|l| json!({ "at": l.at, "len": l.len, "share": l.share })).collect::<Vec<_>>(),
        "pieces": g.pieces.iter().map(piece_json).collect::<Vec<_>>(),
        "issues": g.issues, "def": g.def,
    })
}
