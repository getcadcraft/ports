//! bolt-limits.js — which code's spacing and edge distances a connection's bolts are warned by, and the AISC 360 ones on the
//! finished parts. No DOM. Millimeters. Detailing limits, not a strength check: DetailCraft does not design connections and the
//! designer confirms the values.
//!
//!   `bolt_code(code, grade, bolt_class)` → Aisc | En   the project's design code (Analysis › Design code) when one is chosen;
//!     with none, the bolt: A325 / A490 → AISC; a strength class (8.8, 10.9: a grade or a check's bolt class) and anything
//!     else → EN, as this program always did
//!   `under_code(code, f)`           runs a connection's generator with that code in use
//!   `en_min(k, d0)`                 k · d0, EN 1993-1-8 Table 3.3, for a generator's own spacing warning; under AISC none
//!   `en_edge(k, d, d0)`             the same for an edge distance; a bolt size with no AISC value here keeps the EN warning
//!   `bolt_limits(…)`                for every bolt held to AISC (ANSI/AISC 360-22): J3.4 (centers at least 2⅔·d apart, at least
//!     d clear between holes or slots), J3.5 / Table J3.4M (center to an edge of a standard hole: M16, M20, M22, M24, M27, M30),
//!     J3.6 (the nearest edge of a plate or angle at most 12·t, not over 150 mm, from its outer bolts; bolts along a line that
//!     joins a plate or angle to another part at most 24·t of the thinner, not over 300 mm).

use crate::build::Part;
use crate::geom::{V3, dot, len, mul, sub, to_world};
use crate::i18n::F;
use crate::js::{hypot, max, min, num_to_string, round};
use crate::notes::Note;
use crate::plate_shape::{outline_of, tessellate_loop};
use crate::profiles::face_thickness;
use crate::slot::{Slot, SlotHole, slot_ends};
use serde_json::{Value, json};
use std::cell::Cell;

/// ANSI/AISC 360-22 Table J3.4M: bolt diameter (mm) → minimum edge distance (mm).
const EDGE_M: [[f64; 2]; 6] = [[16.0, 22.0], [20.0, 26.0], [22.0, 28.0], [24.0, 30.0], [27.0, 34.0], [30.0, 38.0]];
/// `minEdgeAISC(d)`.
pub fn min_edge_aisc(d: f64) -> Option<f64> {
    EDGE_M.iter().find(|[m, _]| (d - m).abs() < 0.1).map(|r| r[1])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    En,
    Aisc,
}

/// `boltCode(state, grade, boltClass)`: `design_code` is `state.analysis.design.code` (`en`, `asce-aisc` or anything else).
pub fn bolt_code(design_code: Option<&str>, grade: &str, bolt_class: &str) -> Code {
    match design_code {
        Some("en") => return Code::En,
        Some("asce-aisc") => return Code::Aisc,
        _ => {}
    }
    if bolt_class.is_empty() && grade_is_aisc(grade) { Code::Aisc } else { Code::En }
}
/// `/^\s*(?:ASTM\s*)?A\s?(?:325|490)M?(?!\d)/i`.
fn grade_is_aisc(grade: &str) -> bool {
    let s = grade.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    let up = s.to_ascii_uppercase();
    let mut r = up.as_str();
    if let Some(x) = r.strip_prefix("ASTM") {
        r = x.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    }
    let Some(r) = r.strip_prefix('A') else { return false };
    let r = match r.chars().next() {
        Some(c) if c.is_whitespace() || c == '\u{feff}' => &r[c.len_utf8()..],
        _ => r,
    };
    let Some(r) = r.strip_prefix("325").or_else(|| r.strip_prefix("490")) else { return false };
    // `M?(?!\d)`: only a digit right after the number fails (an M may be taken, or left, whichever the engine tries first)
    !r.chars().next().is_some_and(|c| c.is_ascii_digit())
}

thread_local! {
    static CUR: Cell<Code> = const { Cell::new(Code::En) };
}
/// `underCode(code, fn)`.
pub fn under_code<R>(code: Code, f: impl FnOnce() -> R) -> R {
    let was = CUR.with(Cell::get);
    CUR.with(|c| c.set(code));
    let r = f();
    CUR.with(|c| c.set(was));
    r
}
fn cur() -> Code {
    CUR.with(Cell::get)
}
/// `enMin(k, d0)`.
pub fn en_min(k: f64, d0: f64) -> f64 {
    if cur() == Code::Aisc { f64::NEG_INFINITY } else { k * d0 }
}
/// `enEdge(k, d, d0)`.
pub fn en_edge(k: f64, d: f64, d0: f64) -> f64 {
    if cur() == Code::Aisc && min_edge_aisc(d).is_some() { f64::NEG_INFINITY } else { k * d0 }
}

const TOL: f64 = 0.05;
fn r1(v: f64) -> String {
    num_to_string(round(v * 10.0) / 10.0 + 0.0)
}

/// A hole of a built part, as boltLimits reads it.
#[derive(Clone, Debug)]
pub struct LimHole {
    pub face: String,
    pub x: f64,
    pub y: f64,
    pub d: f64,
    pub slot: Option<Slot>,
    /// `h.conn`
    pub conn: Option<String>,
}
/// A built part with what 0.17.0 adds to it that the Rust part does not carry yet (slots; `curve` and `bends`).
#[derive(Clone, Debug)]
pub struct LimPart<'a> {
    pub part: &'a Part,
    pub holes: Vec<LimHole>,
    pub curve: bool,
    pub bends: bool,
}
/// A built bolt as boltLimits reads it.
#[derive(Clone, Debug)]
pub struct LimBolt {
    pub conn: Option<String>,
    pub stair: Option<String>,
    pub d: f64,
    pub length: f64,
    pub grade: String,
    pub head: V3,
    pub axis: V3,
    pub kind: String,
}

struct Spot {
    at: V3,
    n: V3,
    t: f64,
}
/// A hole in the model: its middle, the way it is drilled and the thickness it goes through.
fn spot(lp: &LimPart, h: &LimHole) -> Spot {
    let part = lp.part;
    let p = &part.profile;
    let f = &part.frame;
    if h.face == "plate" || p.kind == "PL" {
        return Spot { at: to_world(f, h.x, h.y, 0.0, part.voff), n: f.v, t: p.t() };
    }
    let thick = if p.kind == "CHS" || p.kind == "RHS" { p.t() } else { face_thickness(p, &h.face).unwrap_or(f64::NAN) };
    if h.face == "web" {
        let u = if p.kind == "C" {
            -p.bf() / 2.0 + p.tw() / 2.0
        } else if p.kind == "L" {
            -p.b() / 2.0 + p.t() / 2.0
        } else {
            0.0
        };
        return Spot { at: to_world(f, h.x, u, h.y, part.voff), n: f.u, t: thick };
    }
    let s = if h.face == "top" { 1.0 } else { -1.0 };
    Spot { at: to_world(f, h.x, h.y, s * (p.depth / 2.0 - thick / 2.0), part.voff), n: f.v, t: thick }
}

/// How far a point is from the segment a → b.
fn seg_dist(q: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let s = if l2 > 0.0 { max(0.0, min(1.0, ((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / l2)) } else { 0.0 };
    hypot(a[0] + s * dx - q[0], a[1] + s * dy - q[1])
}
/// A free edge a hole can be near: its distance from (x, y).
#[derive(Clone, Debug)]
enum Edge {
    Seg([f64; 2], [f64; 2]),
    Start,
    End(f64),
    /// `c - y`
    Above(f64),
    /// `c + y`
    Below(f64),
}
impl Edge {
    fn at(&self, q: [f64; 2]) -> f64 {
        match self {
            Edge::Seg(a, b) => seg_dist(q, *a, *b),
            Edge::Start => q[0],
            Edge::End(l) => l - q[0],
            Edge::Above(c) => c - q[1],
            Edge::Below(c) => c + q[1],
        }
    }
}
/// The free edges a hole on that face can be near.
fn edges_of(lp: &LimPart, face: &str) -> Vec<Edge> {
    let part = lp.part;
    if lp.curve || lp.bends {
        return vec![];
    }
    let p = &part.profile;
    if p.kind == "PL" {
        let pv = json!({ "outline": part.outline.clone().unwrap_or(Value::Null), "length": part.length, "profile": { "b": p.b.map_or(Value::Null, |b| json!(b)) } });
        let o = outline_of(&pv);
        let mut loops: Vec<&Value> = Vec::new();
        if let Some(v) = o.get("pts") {
            loops.push(v);
        }
        if let Some(a) = o.get("inner").and_then(Value::as_array) {
            loops.extend(a.iter());
        }
        let mut out = Vec::new();
        for l in loops {
            let q = tessellate_loop(l, 3.0);
            for (i, a) in q.iter().enumerate() {
                out.push(Edge::Seg(*a, q[(i + 1) % q.len()]));
            }
        }
        return out;
    }
    let mut out = vec![Edge::Start, Edge::End(part.length)];
    if face == "web" {
        if p.kind == "L" {
            out.push(Edge::Above(p.depth / 2.0));
        }
    } else if ["I", "C", "L", "T"].contains(&p.kind.as_str()) {
        out.push(Edge::Above(p.width / 2.0));
        if p.kind == "I" || p.kind == "T" {
            out.push(Edge::Below(p.width / 2.0));
        }
    }
    out
}
/// `clearBetween(a, b)`: the clear distance between two holes or slots.
pub fn clear_between(a: &SlotHole, b: &SlotHole) -> f64 {
    let (ea, eb) = (slot_ends(a), slot_ends(b));
    let sd = |q: [f64; 2], s: &[[f64; 2]; 2]| seg_dist(q, s[0], s[1]);
    min(min(sd(ea[0], &eb), sd(ea[1], &eb)), min(sd(eb[0], &ea), sd(eb[1], &ea))) - (a.d + b.d) / 2.0
}
fn to_slot_hole(h: &LimHole) -> SlotHole {
    SlotHole { x: h.x, y: h.y, d: h.d, slot: h.slot, wall: 0.0, sh: false }
}

/// What `boltLimits` says: `{ ref, text }` with the note it is made from.
#[derive(Clone, Debug)]
pub struct LimitNote {
    pub r#ref: Option<String>,
    pub note: Note,
}
impl LimitNote {
    pub fn text(&self) -> String {
        self.note.text()
    }
}

struct Q {
    part: usize,
    hole: usize,
    bolt: usize,
}
fn owner(b: &LimBolt) -> String {
    b.conn.clone().filter(|s| !s.is_empty()).or_else(|| b.stair.clone().filter(|s| !s.is_empty())).unwrap_or_default()
}
fn key_of(x: f64) -> u64 {
    if x.is_nan() { f64::NAN.to_bits() } else { (x + 0.0).to_bits() }
}

/// `boltLimits(state, built)`: `design_code` is `state.analysis.design.code`; `bolt_class` gives a connection's `params.boltClass`
/// ("" when none); `bolts` and `parts` are the built model's. Parts without holes are skipped.
pub fn bolt_limits_notes(
    design_code: Option<&str>,
    bolt_class: &dyn Fn(&str) -> String,
    bolts: &[LimBolt],
    parts: &[LimPart],
) -> Vec<LimitNote> {
    // the bolts held to AISC, by owner (insertion order of the owners)
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    for (i, b) in bolts.iter().enumerate() {
        let bc = b.conn.as_deref().map(bolt_class).unwrap_or_default();
        if b.kind == "ANCHORBOLT" || bolt_code(design_code, &b.grade, &bc) != Code::Aisc {
            continue;
        }
        let k = owner(b);
        match groups.iter_mut().find(|(g, _)| *g == k) {
            Some(g) => g.1.push(i),
            None => groups.push((k, vec![i])),
        }
    }
    if groups.is_empty() {
        return vec![];
    }
    let all: Vec<usize> = groups.iter().flat_map(|g| g.1.iter().copied()).collect();
    // bolt → the parts it goes through: part id → thickness
    let mut through: Vec<Vec<(String, f64)>> = vec![Vec::new(); bolts.len()];
    let mut faces: Vec<Vec<Q>> = Vec::new();
    for (pi, lp) in parts.iter().enumerate() {
        if lp.holes.is_empty() {
            continue;
        }
        let mut own: Vec<(String, Vec<Q>)> = Vec::new();
        for (hi, h) in lp.holes.iter().enumerate() {
            let s = spot(lp, h);
            let mut best: Option<usize> = None;
            let mut off = h.d / 2.0 + h.slot.map_or(0.0, |s| s.run) / 2.0 + 0.5;
            let cand: &[usize] = match &h.conn {
                Some(c) if !c.is_empty() => groups.iter().find(|(g, _)| g == c).map_or(&[][..], |g| &g.1[..]),
                _ => &all[..],
            };
            for &bi in cand {
                let b = &bolts[bi];
                if dot(b.axis, s.n).abs() < 0.7 {
                    continue;
                }
                let d = sub(s.at, b.head);
                let along = dot(d, b.axis);
                if along < -40.0 || along > b.length + 40.0 {
                    continue;
                }
                let o = len(sub(d, mul(b.axis, along)));
                if o <= off {
                    off = o;
                    best = Some(bi);
                }
            }
            let Some(bi) = best else { continue };
            let q = Q { part: pi, hole: hi, bolt: bi };
            match own.iter_mut().find(|(f, _)| *f == h.face) {
                Some(e) => e.1.push(q),
                None => own.push((h.face.clone(), vec![q])),
            }
            let id = &lp.part.id;
            match through[bi].iter_mut().find(|(k, _)| k == id) {
                Some(e) => e.1 = min(s.t, e.1),
                None => through[bi].push((id.clone(), min(s.t, f64::INFINITY))),
            }
        }
        faces.extend(own.into_iter().map(|(_, v)| v));
    }
    // one line for each kind, connection and part: the worst of its places
    let mut worst: Vec<(String, f64, LimitNote)> = Vec::new();
    let mut say = |q: &Q, kind: &str, x: f64, key: &str, fills: Vec<(&str, F)>| {
        let part = parts[q.part].part;
        let b = &bolts[q.bolt];
        let rf = b
            .conn
            .clone()
            .filter(|s| !s.is_empty())
            .or_else(|| part.member.clone().filter(|s| !s.is_empty()))
            .or_else(|| b.stair.clone().filter(|s| !s.is_empty()))
            .or_else(|| part.conn.clone().filter(|s| !s.is_empty()));
        let name = part
            .role
            .clone()
            .filter(|s| !s.is_empty())
            .or_else(|| part.name.as_ref().map(|n| n.as_str().to_string()).filter(|s| !s.is_empty()))
            .unwrap_or_else(|| part.id.clone());
        let k = format!("{kind}|{}|{name}", rf.clone().unwrap_or_default());
        let mut f = vec![("part", F::S(name))];
        f.extend(fills);
        let item = LimitNote { r#ref: rf, note: Note::new(key, f) };
        match worst.iter_mut().find(|(wk, _, _)| *wk == k) {
            Some(w) => {
                if x > w.1 {
                    w.1 = x;
                    w.2 = item;
                }
            }
            None => worst.push((k, x, item)),
        }
    };
    let thinnest = |b: usize| through[b].iter().fold(f64::INFINITY, |a, (_, t)| min(a, *t));
    let thick_of = |b: usize, id: &str| through[b].iter().find(|(k, _)| k == id).map_or(f64::NAN, |e| e.1);
    for list in &faces {
        let Some(first) = list.first() else { continue };
        let lp = &parts[first.part];
        let face = lp.holes[first.hole].face.clone();
        let edges = edges_of(lp, &face);
        let plate = lp.part.profile.kind == "PL" || lp.part.profile.kind == "L";
        let hole_of = |q: &Q| &parts[q.part].holes[q.hole];
        for i in 0..list.len() {
            let q = &list[i];
            let qh = hole_of(q);
            let d = bolts[q.bolt].d;
            let pt = [qh.x, qh.y];
            for o in &list[i + 1..] {
                if o.bolt == q.bolt {
                    continue;
                }
                let oh = hole_of(o);
                let s = hypot(qh.x - oh.x, qh.y - oh.y);
                let most = max(d, bolts[o.bolt].d);
                let mn = 8.0 * most / 3.0;
                if s < mn - TOL {
                    say(q, "space", 1e4 + mn - s, "conn.warn.aisc-space", vec![("s", F::S(r1(s))), ("min", F::S(r1(mn)))]);
                } else if s < mn + most + qh.slot.map_or(0.0, |s| s.run) + oh.slot.map_or(0.0, |s| s.run) {
                    let clear = clear_between(&to_slot_hole(qh), &to_slot_hole(oh));
                    if clear < most - TOL {
                        say(q, "space", most - clear, "conn.warn.aisc-clear", vec![("s", F::S(r1(clear))), ("min", F::S(r1(most)))]);
                    }
                }
            }
            if edges.is_empty() {
                continue;
            }
            let mut near = f64::INFINITY;
            let mut edge: Option<&Edge> = None;
            for g in &edges {
                let e = g.at(pt);
                if e < near {
                    near = e;
                    edge = Some(g);
                }
            }
            if let Some(mn) = min_edge_aisc(d) {
                if near < mn - TOL {
                    say(q, "edge", mn - near, "conn.warn.aisc-edge", vec![("e", F::S(r1(max(0.0, near)))), ("min", F::S(r1(mn)))]);
                }
            }
            let th = thick_of(q.bolt, &parts[q.part].part.id);
            let mx = min(12.0 * th, 150.0);
            if plate && near > mx + TOL {
                if let Some(edge) = edge {
                    let nearer = list.iter().any(|o| {
                        !std::ptr::eq(o, q) && {
                            let oh = hole_of(o);
                            edge.at([oh.x, oh.y]) < near - 1.0
                        }
                    });
                    if !nearer {
                        say(
                            q,
                            "edge-max",
                            near - mx,
                            "conn.warn.aisc-edge-max",
                            vec![("e", F::S(r1(near))), ("max", F::S(r1(mx))), ("t", F::S(r1(th)))],
                        );
                    }
                }
            }
        }
        if !plate {
            continue;
        }
        // J3.6 along a line: the line runs the way it has more bolts
        let joins: Vec<&Q> = list.iter().filter(|q| through[q.bolt].len() > 1).collect();
        let mut gs: Vec<(String, Vec<&Q>)> = Vec::new();
        for q in joins {
            let k = owner(&bolts[q.bolt]);
            match gs.iter_mut().find(|(g, _)| *g == k) {
                Some(g) => g.1.push(q),
                None => gs.push((k, vec![q])),
            }
        }
        for (_, group) in &gs {
            let hx = |q: &Q| (hole_of(q).x, hole_of(q).y);
            let lines = |across_y: bool| -> Vec<Vec<&Q>> {
                let mut m: Vec<(u64, Vec<&Q>)> = Vec::new();
                for &q in group {
                    let (x, y) = hx(q);
                    let k = key_of(round(if across_y { y } else { x }));
                    match m.iter_mut().find(|(g, _)| *g == k) {
                        Some(e) => e.1.push(q),
                        None => m.push((k, vec![q])),
                    }
                }
                m.into_iter()
                    .map(|(_, mut l)| {
                        l.sort_by(|a, b| {
                            let (va, vb) = if across_y { (hx(a).0, hx(b).0) } else { (hx(a).1, hx(b).1) };
                            (va - vb).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
                        });
                        l
                    })
                    .collect()
            };
            let xs = lines(true);
            let ys = lines(false);
            let most_n = |l: &Vec<Vec<&Q>>| l.iter().map(Vec::len).max().unwrap_or(0);
            let long_x = most_n(&xs) >= most_n(&ys);
            for l in if long_x { &xs } else { &ys } {
                for i in 1..l.len() {
                    let (qa, qb) = (l[i - 1], l[i]);
                    let a = &through[qa.bolt];
                    let b = &through[qb.bolt];
                    let pid = &lp.part.id;
                    if !a.iter().any(|(id, _)| id != pid && b.iter().any(|(k, _)| k == id)) {
                        continue;
                    }
                    let along = |q: &Q| if long_x { hx(q).0 } else { hx(q).1 };
                    let s = along(qb) - along(qa);
                    let th = min(thinnest(qb.bolt), thinnest(qa.bolt));
                    let mx = min(24.0 * th, 300.0);
                    if s > mx + TOL {
                        say(
                            qb,
                            "space-max",
                            s - mx,
                            "conn.warn.aisc-space-max",
                            vec![("s", F::S(r1(s))), ("max", F::S(r1(mx))), ("t", F::S(r1(th)))],
                        );
                    }
                }
            }
        }
    }
    worst.into_iter().map(|(_, _, n)| n).collect()
}

/// `boltLimits(state, built)` → `[{ ref, text }]`.
pub fn bolt_limits(
    design_code: Option<&str>,
    bolt_class: &dyn Fn(&str) -> String,
    bolts: &[LimBolt],
    parts: &[LimPart],
) -> Vec<(Option<String>, String)> {
    bolt_limits_notes(design_code, bolt_class, bolts, parts).into_iter().map(|n| (n.r#ref.clone(), n.text())).collect()
}
