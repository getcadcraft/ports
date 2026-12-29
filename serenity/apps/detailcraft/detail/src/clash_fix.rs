//! clash-fix.js — what a clash check found, read as a person settles it: assembly against assembly, why, and what would clear it. Millimeters.
//!
//! [`bolt_clashes`]: bolts in steel they have no hole in, and heads or nuts in the steel beside their hole. [`review_clashes`]: the clashes grouped by the two
//! assemblies and the cause (`end`, `square`, `cross`, `member`, `plate`, `concrete`, `bolt`), the gravest first. [`fix_of`]: the fix that was tried on a copy
//! and clears the place (`connect`, `shorten`, `shift`), worked when asked for. [`apply_fixes`]: the fixes in one edit.

use crate::build::{Built, Part, build_017};
use crate::clash::{Clash, Obb, Solid, SolidIndex, clash_check_only, depth_in, intended, obb_overlap, overlap_of, solids};
use crate::connections::{Bolt, Joint, defaults_of, find_joints, free_brace_ends};
use crate::geom::{V3, add, cross, dist, dot, len, mul, norm, sub, to_local, to_world};
use crate::js::{hypot, max, min, round};
use crate::marks::Marks;
use crate::state::{Conn, Mem};
use crate::store::State;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// What happens this near a member's end is about its end (at most a quarter of its length).
const END: f64 = 600.0;
/// An end cut back by more than this is another design, not a clash settled.
const MOST: f64 = 300.0;
/// How closely a trial looks along the parts, so a thin web is not stepped over.
const FINE: f64 = 3.0;
fn up(v: f64, s: f64) -> f64 {
    ((v / s - 1e-9).ceil()) * s
}
fn r1(v: f64) -> f64 {
    round(v * 10.0) / 10.0
}
fn end_zone(p: &Part) -> f64 {
    min(END, p.length / 4.0)
}
fn loose(p: &Part) -> bool {
    p.member.is_some() && matches!(p.kind.as_str(), "beam" | "brace")
}

/// A clash as the review reads it: one of clash.js, or a bolt's.
#[derive(Clone, Debug)]
pub struct FClash {
    pub a: Value,
    pub b: Value,
    pub a_part: Option<String>,
    pub b_part: String,
    pub depth: f64,
    pub at: V3,
    /// "steel", "concrete" or "bolt"
    pub kind: &'static str,
    /// a bolt's: its index in `built.bolts`, and what is wrong (`hole`, `small`, `head`)
    pub bolt: Option<usize>,
    pub how: Option<&'static str>,
}
impl From<&Clash> for FClash {
    fn from(c: &Clash) -> FClash {
        FClash {
            a: c.a.clone(),
            b: c.b.clone(),
            a_part: Some(c.a_part.clone()),
            b_part: c.b_part.clone(),
            depth: c.depth,
            at: c.at,
            kind: if c.concrete { "concrete" } else { "steel" },
            bolt: None,
            how: None,
        }
    }
}

/// The solids of a set of parts and the hash over their boxes.
pub struct Ix {
    pub s: Vec<Solid>,
    pub idx: SolidIndex,
}
impl Ix {
    pub fn new(s: Vec<Solid>, margin: f64) -> Ix {
        let boxes: Vec<Obb> = s.iter().map(|q| q.bx).collect();
        let idx = SolidIndex::new(&boxes, 1000.0, margin);
        Ix { s, idx }
    }
    fn near(&self, p: V3) -> Vec<&Solid> {
        self.idx.near(p).into_iter().filter_map(|i| self.s.get(i)).collect()
    }
    fn within(&self, lo: V3, hi: V3, reach: f64) -> Vec<&Solid> {
        self.idx.within(lo, hi, reach).into_iter().filter_map(|i| self.s.get(i)).collect()
    }
}
/// The model the bolts are in, when `built` is only a part of it: `whole` = { index, byId, lines }.
pub struct Whole<'a> {
    pub ix: &'a Ix,
    pub built: &'a Built,
    lines: RefCell<HashMap<String, Vec<HoleLine>>>,
}
impl<'a> Whole<'a> {
    pub fn new(ix: &'a Ix, built: &'a Built) -> Whole<'a> {
        Whole { ix, built, lines: RefCell::new(HashMap::new()) }
    }
}

// ---- bolts ----
/// The line of every hole of a part, in the world: d, c (a point of it), n (its direction), side (1 | -1: only through the top or bottom flange; 0 both).
#[derive(Clone, Copy, Debug)]
struct HoleLine {
    d: f64,
    side: f64,
    c: V3,
    n: V3,
}
fn hole_lines(p: &Part) -> Vec<HoleLine> {
    let f = &p.frame;
    let h2 = p.profile.depth / 2.0;
    p.holes
        .iter()
        .map(|h| match h.face.as_str() {
            "plate" => HoleLine { d: h.d, side: 0.0, c: to_world(f, h.x, h.y, 0.0, p.voff), n: f.v },
            "web" => HoleLine { d: h.d, side: 0.0, c: to_world(f, h.x, 0.0, h.y, p.voff), n: f.u },
            face => {
                let side = if face == "top" { 1.0 } else { -1.0 };
                HoleLine { d: h.d, side, c: to_world(f, h.x, h.y, side * h2, p.voff), n: f.v }
            }
        })
        .collect()
}
/// The diameter of the hole of part p that the bolt is in (the largest there), or 0. `at`: the point asked about, so that the hole of one flange is not
/// taken for the other's.
fn hole_of(lines: &RefCell<HashMap<String, Vec<HoleLine>>>, p: &Part, b: &Bolt, z: V3, at: Option<V3>) -> f64 {
    let mut l = lines.borrow_mut();
    let list = l.entry(p.id.clone()).or_insert_with(|| hole_lines(p));
    let v = at.map_or(0.0, |a| to_local(&p.frame, a, p.voff).v);
    let mut most = 0.0;
    for h in list.iter() {
        if h.d <= most || h.side * v < 0.0 || dot(h.n, z).abs() < 0.99 {
            continue;
        }
        let q = sub(b.head, h.c);
        if len(sub(q, mul(z, dot(q, z)))) < 3.0 {
            most = h.d;
        }
    }
    most
}
/// Is the bolt in an opening of a shaped plate's outline (a slot, or a hole a file gives as part of the shape)? S: the plate's solid.
fn in_opening(s: &Solid, b: &Bolt, z: V3) -> bool {
    if s.loops.len() < 2 || dot(s.frame.x, z).abs() < 0.99 {
        return false;
    }
    let d = sub(b.head, s.frame.o);
    // where its line meets the face of the plate
    let at = sub(d, mul(z, dot(d, s.frame.x) / dot(z, s.frame.x)));
    s.loops.iter().skip(1).any(|l| cc_cad_geom::geom2d::point_in_ring(dot(at, s.frame.u), dot(at, s.frame.v), l))
}
/// Eight points round the bolt's axis, x from its head, r out from it.
fn ring_of(b: &Bolt, z: V3) -> impl Fn(f64, f64) -> Vec<V3> {
    let e1 = norm(cross(z, if z[2].abs() > 0.9 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] }));
    let e2 = cross(z, e1);
    let dirs: Vec<V3> = (0..8)
        .map(|k| {
            let a = f64::from(k) * std::f64::consts::PI / 4.0;
            add(mul(e1, crate::js::cos(a)), mul(e2, crate::js::sin(a)))
        })
        .collect();
    let head = b.head;
    move |x, r| {
        let c = add(head, mul(z, x));
        dirs.iter().map(|d| add(c, mul(*d, r))).collect()
    }
}
/// Where the steel a loose bolt holds begins and ends along it: (from, to), from its head; None when it is in no hole. A bolt put in by itself, or read from an
/// IFC file, does not carry its grip, so it is measured in the parts it goes through a hole of. `to` is 0 when less than half a diameter of the bolt stands out
/// past the steel: it is threaded in and has no nut.
fn steel_on(whole: &Whole, b: &Bolt, z: V3, ring: &dyn Fn(f64, f64) -> Vec<V3>) -> Option<(f64, f64)> {
    let tip = add(b.head, mul(z, b.length));
    let lo = [min(b.head[0], tip[0]), min(b.head[1], tip[1]), min(b.head[2], tip[2])];
    let hi = [max(b.head[0], tip[0]), max(b.head[1], tip[1]), max(b.head[2], tip[2])];
    let (mut from, mut to) = (f64::INFINITY, 0.0);
    for s in whole.ix.within(lo, hi, b.d) {
        let Some(p) = whole.built.get(&s.id) else { continue };
        if !(hole_of(&whole.lines, p, b, z, None) != 0.0 || (p.outline.is_some() && in_opening(s, b, z))) {
            continue;
        }
        for mode in 0..2 {
            let points = |x: f64| -> Vec<V3> { if mode == 0 { vec![add(b.head, mul(z, x))] } else { ring(x, 0.8 * b.d) } };
            let mut first: Option<f64> = None;
            let mut last = 0.0;
            let mut x = 0.5;
            while x < b.length {
                if points(x).iter().any(|w| depth_in(s, *w) > 0.0) {
                    first.get_or_insert(x - 0.5);
                    last = x + 0.5;
                }
                x += 1.0;
            }
            if let Some(f) = first {
                from = min(from, f);
                to = max(to, last);
                break;
            }
        }
    }
    if from == f64::INFINITY { None } else { Some((from, if b.length - to < b.d / 2.0 { 0.0 } else { to })) }
}

/// `boltClashes(state, built, { tol, phases, whole })`: the clashes of clash.js with kind `bolt`, `bolt` (its index in built.bolts) and `how`: `hole` (steel with
/// no hole for it), `small` (its hole is narrower than the bolt; depth = the steel in its way on each side, told whatever the tolerance) or `head` (its head or nut).
pub fn bolt_clashes(state: &State, built: &Built, tol: f64, phases: Option<&[f64]>, whole: Option<&Whole>) -> Vec<FClash> {
    let mut steel = state.clone();
    steel.set_records("footings", Vec::new());
    let ix = Ix::new(solids(&steel, built, phases), 3.0);
    let lines: RefCell<HashMap<String, Vec<HoleLine>>> = RefCell::new(HashMap::new());
    let mut out: Vec<FClash> = Vec::new();
    // `all`: the index the loose bolts look in: of every part when only some are shown
    let ix_all = if whole.is_none() && phases.is_some() && built.bolts.iter().any(|b| b.loose.is_some()) {
        Some(Ix::new(solids(&steel, built, None), 3.0))
    } else {
        None
    };
    let own_whole;
    let all: &Whole = match whole {
        Some(w) => w,
        None => {
            own_whole = Whole { ix: ix_all.as_ref().unwrap_or(&ix), built, lines: RefCell::new(HashMap::new()) };
            &own_whole
        }
    };
    let main_of = |id: &str| -> Option<String> {
        let mut p = built.get(id)?;
        while let Some(a) = p.attach_to.as_deref().and_then(|a| built.get(a)) {
            p = a;
        }
        Some(p.id.clone())
    };
    for (i, b) in built.bolts.iter().enumerate() {
        if b.kind == "ANCHORBOLT" || phases.is_some_and(|ph| !ph.contains(&crate::js::or(b.phase, 1.0))) {
            continue;
        }
        let z = norm(b.axis);
        let ring = ring_of(b, z);
        // part id -> its deepest clash with this bolt; the parts it has a hole in
        let mut worst: Vec<(String, f64, V3, &'static str)> = Vec::new();
        let mut own: Vec<String> = Vec::new();
        let put = |worst: &mut Vec<(String, f64, V3, &'static str)>, id: &str, depth: f64, at: V3, how: &'static str| match worst
            .iter_mut()
            .find(|w| w.0 == id)
        {
            Some(w) => {
                if depth > w.1 {
                    *w = (id.to_string(), depth, at, how);
                }
            }
            None => {
                if depth > 0.0 {
                    worst.push((id.to_string(), depth, at, how));
                }
            }
        };
        // the shank: in steel with no hole for it, or in a hole too small
        let mut x = 1.0;
        while x < b.length {
            let mut pts = ring(x, b.d / 2.0);
            pts.push(add(b.head, mul(z, x)));
            for w in pts {
                for s in ix.near(w) {
                    let Some(p) = built.get(&s.id) else { continue };
                    let hole = hole_of(&lines, p, b, z, Some(w));
                    if hole == 0.0 {
                        let d = depth_in(s, w);
                        if d > tol {
                            put(&mut worst, &s.id, d, w, "hole");
                        }
                        continue;
                    }
                    if !own.contains(&s.id) {
                        own.push(s.id.clone());
                    }
                    let over = (b.d - hole) / 2.0;
                    if over > 0.05 && depth_in(s, w) > 0.0 {
                        put(&mut worst, &s.id, over, w, "small");
                    }
                }
            }
            x += 4.0;
        }
        // the head and the nut, half their height off the steel the bolt holds: 0.8 d is half a hexagon's width across flats
        let held = if b.loose.is_some() { steel_on(all, b, z, &ring) } else { Some((0.0, b.grip)) };
        let mut caps: Vec<V3> = Vec::new();
        if let Some((from, to)) = held {
            caps.extend(ring(from - 0.31 * b.d, 0.8 * b.d));
            if to > 0.0 {
                caps.extend(ring(to + 0.45 * b.d, 0.8 * b.d));
            }
        }
        for w in caps {
            for s in ix.near(w) {
                let Some(p) = built.get(&s.id) else { continue };
                if hole_of(&lines, p, b, z, None) == 0.0 {
                    let d = depth_in(s, w);
                    if d > tol {
                        put(&mut worst, &s.id, d, w, "head");
                    }
                }
            }
        }
        for (id, depth, at, how) in worst {
            let Some(p) = built.get(&id) else { continue };
            // what it bolts, of another assembly where there is one
            let mates: Vec<&String> = own.iter().filter(|x| **x != id).collect();
            let a_part = mates.iter().find(|x| main_of(x) != main_of(&id)).or(mates.first()).map(|x| (*x).clone());
            out.push(FClash {
                a: match &b.conn {
                    Some(c) => json!({ "kind": "conn", "id": c }),
                    None => json!({ "kind": "bolt", "id": b.loose }),
                },
                b: if let Some(m) = &p.member {
                    json!({ "kind": "member", "id": m })
                } else if let Some(s) = &p.stair {
                    json!({ "kind": "stair", "id": s })
                } else {
                    json!({ "kind": "conn", "id": p.conn })
                },
                a_part,
                b_part: id,
                depth: r1(depth),
                at: at.map(r1),
                kind: "bolt",
                bolt: Some(i),
                how: Some(how),
            });
        }
    }
    out.sort_by(|p, q| crate::js::ord(q.depth - p.depth));
    out
}

// ---- review ----
const GRAVE: [&str; 7] = ["concrete", "member", "square", "end", "bolt", "plate", "cross"];
fn grave(c: &str) -> i32 {
    GRAVE.iter().position(|x| *x == c).map_or(-1, |i| i as i32)
}

/// The end of a member that has no connection (and may be cut back).
#[derive(Clone, Debug)]
pub struct EndRef {
    pub part: String,
    pub end: &'static str,
    pub other: String,
}
/// Why a clash is there.
#[derive(Clone, Debug)]
pub struct Cause {
    pub cause: &'static str,
    pub pair: Option<(String, String)>,
    pub ends: Vec<EndRef>,
}
impl Cause {
    fn of(cause: &'static str) -> Cause {
        Cause { cause, pair: None, ends: vec![] }
    }
}
/// A fix.
#[derive(Clone, Debug, PartialEq)]
pub enum Fix {
    Connect { conn: Value },
    Shorten { member: String, end: &'static str, by: f64 },
    Shift { member: String, by: f64, vec: V3 },
}
impl Fix {
    pub fn j(&self) -> Value {
        match self {
            Fix::Connect { conn } => json!({ "kind": "connect", "conn": conn }),
            Fix::Shorten { member, end, by } => json!({ "kind": "shorten", "member": member, "end": end, "by": by }),
            Fix::Shift { member, by, vec } => json!({ "kind": "shift", "member": member, "by": by, "vec": vec }),
        }
    }
}
/// A place: the same two assemblies, with the clashes between them.
pub struct Place {
    pub asm: [String; 2],
    pub clashes: Vec<FClash>,
    /// each clash with its cause, the gravest first
    pub all: Vec<(FClash, Cause)>,
    pub cause: &'static str,
    fix: RefCell<Option<Option<Fix>>>,
}
impl Place {
    /// The clash that gives the cause.
    pub fn hit(&self) -> Option<&(FClash, Cause)> {
        self.all.first()
    }
}
/// One kind of meeting: the same two assembly marks, the same part marks and the same cause, at one or more places.
pub struct Group {
    pub marks: Vec<String>,
    pub cause: &'static str,
    pub places: Vec<Place>,
    pub count: usize,
    pub depth: f64,
    pub parts: Vec<[String; 2]>,
    pub at: V3,
}
/// What the causes and the trials ask again and again.
pub struct Ctx<'a> {
    state: &'a State,
    built: &'a Built,
    marks: &'a Marks,
    tol: f64,
    gap: f64,
    by_id: HashMap<String, Mem>,
    ix: Ix,
    skip: HashSet<String>,
    subs: HashMap<String, Vec<String>>,
    ends: HashSet<String>,
    lines: RefCell<HashMap<String, Vec<HoleLine>>>,
    joints: RefCell<Option<(Vec<Joint>, Vec<crate::connections::BraceEnd>)>>,
}
pub struct Review<'a> {
    pub groups: Vec<Group>,
    pub ctx: Ctx<'a>,
}

/// `reviewClashes(state, built, marks, clashes, { tol, gap })`. `footing_mark`: the marks of the footings (`marks.footingMark`).
pub fn review_clashes<'a>(
    state: &'a State,
    built: &'a Built,
    marks: &'a Marks,
    footing_mark: &HashMap<String, String>,
    clashes: &[FClash],
    tol: f64,
    gap: f64,
) -> Review<'a> {
    let ctx = context(state, built, marks, tol, gap);
    let asm_of = |id: &str| -> String {
        if id.starts_with("footing:") { id.to_string() } else { marks.asm_of(id).map_or_else(|| id.to_string(), str::to_string) }
    };
    let part_name = |id: Option<&str>| -> String {
        match id {
            None | Some("") => String::new(),
            Some(i) => match i.strip_prefix("footing:") {
                Some(f) => footing_mark.get(f).cloned().unwrap_or_default(),
                None => marks.part_mark(i).unwrap_or("").to_string(),
            },
        }
    };
    let asm_name = |id: &str| -> String {
        match marks.asm_mark(id) {
            Some(m) if !m.is_empty() => m.to_string(),
            _ => part_name(Some(id)),
        }
    };
    // places, in the order they are first met
    let mut places: Vec<([String; 2], bool, Vec<FClash>)> = Vec::new();
    for c in clashes {
        let a0 = asm_of(c.a_part.as_deref().unwrap_or(&c.b_part));
        let a1 = asm_of(&c.b_part);
        let mut asm = [a0, a1];
        asm.sort();
        let is_bolt = c.kind == "bolt";
        match places.iter_mut().find(|p| p.0 == asm && p.1 == is_bolt) {
            Some(p) => p.2.push(c.clone()),
            None => places.push((asm, is_bolt, vec![c.clone()])),
        }
    }
    let mut groups: Vec<(String, Group)> = Vec::new();
    for (asm, _, cl) in places {
        let mut all: Vec<(FClash, Cause)> = cl.iter().map(|c| (c.clone(), cause_of(&ctx, c))).collect();
        all.sort_by(|x, y| (grave(x.1.cause) - grave(y.1.cause)).cmp(&0).then_with(|| crate::js::ord(y.0.depth - x.0.depth)));
        let Some(hit) = all.first().cloned() else { continue };
        let cause = hit.1.cause;
        let mut names: Vec<String> = asm.iter().map(|a| asm_name(a)).collect();
        names.sort_by(|x, y| crate::js::ord(crate::js::locale_compare_num(x, y)));
        let mut pairs: Vec<String> = Vec::new();
        for c in &cl {
            let mut pr = [if c.kind == "bolt" { "*".to_string() } else { part_name(c.a_part.as_deref()) }, part_name(Some(&c.b_part))];
            pr.sort();
            let j = serde_json::to_string(&pr).unwrap_or_default();
            if !pairs.contains(&j) {
                pairs.push(j);
            }
        }
        pairs.sort();
        let key = serde_json::to_string(&json!([names, cause, pairs])).unwrap_or_default();
        let depth_here = cl.iter().fold(f64::NEG_INFINITY, |m, c| max(m, c.depth));
        let n = cl.len();
        let place = Place { asm, clashes: cl, all, cause, fix: RefCell::new(None) };
        match groups.iter_mut().find(|g| g.0 == key) {
            Some((_, g)) => {
                g.places.push(place);
                g.count += n;
                g.depth = max(g.depth, depth_here);
            }
            None => {
                let parts: Vec<[String; 2]> = pairs.iter().filter_map(|p| serde_json::from_str::<[String; 2]>(p).ok()).collect();
                groups.push((
                    key,
                    Group { marks: names, cause, places: vec![place], count: n, depth: max(0.0, depth_here), parts, at: hit.0.at },
                ));
            }
        }
    }
    let mut gs: Vec<Group> = groups.into_iter().map(|g| g.1).collect();
    gs.sort_by(|x, y| {
        (grave(x.cause) - grave(y.cause)).cmp(&0).then_with(|| crate::js::ord(y.depth - x.depth)).then_with(|| y.count.cmp(&x.count))
    });
    Review { groups: gs, ctx }
}
/// `fixOf(review, place)`: worked when it is asked for (some take 0.3 s), and kept with the place.
pub fn fix_of(review: &Review, place: &Place) -> Option<Fix> {
    if let Some(f) = &*place.fix.borrow() {
        return f.clone();
    }
    let f = fix_for(&review.ctx, place);
    *place.fix.borrow_mut() = Some(f.clone());
    f
}
/// `fixesOf(review, places)`: one for each member's end and one for each crossing.
pub fn fixes_of(review: &Review, places: &[&Place]) -> Vec<Fix> {
    let mut out: Vec<(String, Fix)> = Vec::new();
    for p in places {
        let Some(f) = fix_of(review, p) else { continue };
        let by = |f: &Fix| match f {
            Fix::Shorten { by, .. } | Fix::Shift { by, .. } => *by,
            Fix::Connect { .. } => 0.0,
        };
        let k = match &f {
            Fix::Connect { conn } => serde_json::to_string(conn).unwrap_or_default(),
            Fix::Shift { member, .. } => format!("shift:{member}"),
            Fix::Shorten { member, end, .. } => format!("{member}:{end}"),
        };
        match out.iter_mut().find(|(x, _)| *x == k) {
            Some((_, had)) => {
                if by(&f) > by(had) {
                    *had = f;
                }
            }
            None => out.push((k, f)),
        }
    }
    out.into_iter().map(|x| x.1).collect()
}

fn context<'a>(state: &'a State, built: &'a Built, marks: &'a Marks, tol: f64, gap: f64) -> Ctx<'a> {
    let ix = Ix::new(solids(state, built, None), tol + 1.0);
    let by_id: HashMap<String, Mem> = state.list("members").iter().map(|m| Mem::from_value(m)).map(|m| (m.id.clone(), m)).collect();
    let mut subs: HashMap<String, Vec<String>> = HashMap::new();
    for p in &built.parts {
        if let Some(a) = &p.attach_to {
            subs.entry(a.clone()).or_default().push(p.id.clone());
        }
    }
    let mut ends: HashSet<String> = HashSet::new();
    for cv in state.list("connections") {
        let c = Conn::from_value(cv);
        let g = |x: &Option<String>| x.clone().unwrap_or_else(|| "undefined".into());
        if c.is_beam_end() {
            ends.insert(format!("{}:{}", g(&c.beam), c.end));
        } else if c.kind == "gusset" {
            ends.insert(format!("{}:{}", g(&c.brace), c.end));
        } else if c.kind == "baseplate" {
            ends.insert(format!("{}:start", g(&c.column)));
            ends.insert(format!("{}:end", g(&c.column)));
        } else if c.kind == "splice" || c.kind == "mitre" {
            // the end of the second member is the one nearest the first's
            let a = c.a.as_ref().and_then(|i| by_id.get(i));
            let b = c.b.as_ref().and_then(|i| by_id.get(i));
            ends.insert(format!("{}:{}", g(&c.a), c.a_end));
            if let (Some(a), Some(b)) = (a, b) {
                let at = if c.a_end == "start" { a.start } else { a.end };
                ends.insert(format!("{}:{}", g(&c.b), if dist(b.start, at) < dist(b.end, at) { "start" } else { "end" }));
            }
        }
    }
    let skip = intended(state.list("connections"), built);
    Ctx { state, built, marks, tol, gap, by_id, ix, skip, subs, ends, lines: RefCell::new(HashMap::new()), joints: RefCell::new(None) }
}
/// The middle of part q, along p.
fn mid_x(p: &Part, q: &Part) -> f64 {
    to_local(&p.frame, mul(add(q.start, q.end), 0.5), p.voff).x
}
/// The end of a member a point is at: "start", "end" or None.
fn end_at(p: &Part, at: V3) -> Option<&'static str> {
    let x = to_local(&p.frame, at, p.voff).x;
    let z = end_zone(p);
    if x < z {
        Some("start")
    } else if x > p.length - z {
        Some("end")
    } else {
        None
    }
}
/// Is something made at that end: a connection, a hole, a plate on it (also one that runs along the member as far as there)? A member welded to another is held by it.
fn made(ctx: &Ctx, p: &Part, end: &str) -> bool {
    let z = end_zone(p);
    let near = |x: f64| if end == "start" { x < z } else { x > p.length - z };
    p.attach_to.is_some()
        || ctx.ends.contains(&format!("{}:{end}", p.id))
        || p.holes.iter().any(|h| near(h.x))
        || ctx.subs.get(&p.id).is_some_and(|l| {
            l.iter().filter_map(|i| ctx.built.get(i)).any(|q| [q.start, q.end].iter().any(|w| near(to_local(&p.frame, *w, p.voff).x)))
        })
}
/// Has a sloped member a plate across it at that end that is not square to it (it stands on the column, and the end was cut square)?
fn square_end(ctx: &Ctx, p: &Part, end: &str) -> bool {
    let slope = p.frame.x[2].abs();
    if !(0.02..=0.9).contains(&slope) {
        return false;
    }
    ctx.subs.get(&p.id).is_some_and(|l| {
        l.iter().filter_map(|i| ctx.built.get(i)).any(|q| {
            let c = dot(q.frame.v, p.frame.x).abs();
            q.profile.kind == "PL" && c < 0.9999 && c > 0.7 && (mid_x(p, q) - if end == "start" { 0.0 } else { p.length }).abs() < 100.0
        })
    })
}
fn cause_of(ctx: &Ctx, c: &FClash) -> Cause {
    if c.kind == "bolt" {
        return Cause::of("bolt");
    }
    let (Some(a), Some(b)) = (c.a_part.as_deref().and_then(|i| ctx.built.get(i)), ctx.built.get(&c.b_part)) else {
        return Cause::of("concrete");
    };
    let at_a = if loose(a) { end_at(a, c.at) } else { None };
    let at_b = if loose(b) { end_at(b, c.at) } else { None };
    if a.kind == "brace" && b.kind == "brace" && at_a.is_none() && at_b.is_none() {
        return Cause { cause: "cross", pair: Some((a.id.clone(), b.id.clone())), ends: vec![] };
    }
    let mut ends: Vec<(&Part, &'static str, &Part)> = Vec::new();
    if let Some(e) = at_a {
        ends.push((a, e, b));
    }
    if let Some(e) = at_b {
        ends.push((b, e, a));
    }
    // a brace gives way before a beam
    ends.sort_by_key(|x| i32::from(x.0.kind != "brace"));
    let free: Vec<&(&Part, &'static str, &Part)> = ends.iter().filter(|x| !made(ctx, x.0, x.1)).collect();
    if !free.is_empty() {
        return Cause {
            cause: "end",
            pair: None,
            ends: free.iter().map(|x| EndRef { part: x.0.id.clone(), end: x.1, other: x.2.id.clone() }).collect(),
        };
    }
    if ends.iter().any(|x| x.2.kind == "column" && square_end(ctx, x.0, x.1)) {
        return Cause::of("square");
    }
    Cause::of(if a.profile.kind == "PL" || b.profile.kind == "PL" { "plate" } else { "member" })
}

// ---- fixes ----
fn solid_of(p: &Part) -> Option<Solid> {
    let b = Built { parts: vec![p.clone()], ..Built::default() };
    solids(&State::new(), &b, None).into_iter().next()
}
/// The solids whose box the solid q, in the place of part `id`, is in; what is meant to meet it left out.
fn around<'a>(ctx: &'a Ctx, q: &Solid, id: &str) -> Vec<&'a Solid> {
    let r: Vec<f64> = (0..3).map(|k| (0..3).map(|i| q.bx.h[i] * q.bx.ax[i][k].abs()).sum::<f64>()).collect();
    let lo = [q.bx.c[0] - r[0], q.bx.c[1] - r[1], q.bx.c[2] - r[2]];
    let hi = [q.bx.c[0] + r[0], q.bx.c[1] + r[1], q.bx.c[2] + r[2]];
    ctx.ix
        .within(lo, hi, ctx.tol + 1.0)
        .into_iter()
        .filter(|o| o.id != id && !ctx.skip.contains(&format!("{id}|{}", o.id)) && obb_overlap(&q.bx, &o.bx, ctx.tol))
        .collect()
}
/// Do two solids run into each other (at a point `at` is true for)?
fn hits(ctx: &Ctx, q: &Solid, o: &Solid, at: &dyn Fn(V3) -> bool) -> bool {
    obb_overlap(&q.bx, &o.bx, ctx.tol) && overlap_of(q, o, ctx.tol, FINE, Some(at)).is_some()
}
fn fix_for(ctx: &Ctx, place: &Place) -> Option<Fix> {
    match place.cause {
        "end" => connect(ctx, place).or_else(|| shorten(ctx, place)),
        "cross" => shift(ctx, place),
        "member" => connect(ctx, place),
        _ => None,
    }
}
/// The end cut back until it is clear of everything there, if that settles the place.
fn shorten(ctx: &Ctx, place: &Place) -> Option<Fix> {
    let hit = place.hit()?;
    for e in &hit.1.ends {
        let Some(p) = ctx.built.get(&e.part) else { continue };
        let end = e.end;
        if !place.all.iter().all(|x| x.1.cause == "end" && x.1.ends.iter().any(|y| y.part == p.id && y.end == end)) {
            continue;
        }
        // only the end's stretch is looked at: cutting it back cannot bring the rest anywhere new
        let reach = end_zone(p) + 100.0;
        let tail = |by: f64| {
            let mut q = p.clone();
            q.cuts.retain(|c| c.end == end);
            q.length = reach - by;
            q.frame.o = add(p.frame.o, mul(p.frame.x, if end == "start" { by } else { p.length - reach }));
            solid_of(&q)
        };
        let q0 = tail(0.0)?;
        let near = around(ctx, &q0, &p.id);
        let in_end = |w: V3| end_at(p, w) == Some(end);
        let far = std::cell::Cell::new(0.0f64);
        for o in &near {
            if far.get() <= MOST {
                let at = |w: V3| -> bool {
                    if in_end(w) {
                        let x = to_local(&p.frame, w, p.voff).x;
                        far.set(max(far.get(), if end == "start" { x } else { p.length - x }));
                    }
                    far.get() > MOST
                };
                let _ = overlap_of(&q0, o, ctx.tol, FINE, Some(&at));
            }
        }
        let by = up(far.get() + ctx.gap, 5.0);
        let q = tail(by)?;
        if by <= MOST && by < p.length / 2.0 && !near.iter().any(|o| hits(ctx, &q, o, &in_end)) {
            return Some(Fix::Shorten { member: p.member.clone().unwrap_or_default(), end, by });
        }
    }
    None
}
/// How many bolts of the model are in a part, or would be in it there.
fn bolts_in(ctx: &Ctx, p: &Part) -> usize {
    let (ax, o) = (p.frame.x, p.frame.o);
    let bolts: Vec<Bolt> = ctx
        .built
        .bolts
        .iter()
        .filter(|b| {
            let d = sub(b.head, o);
            let x = dot(d, ax);
            x > -200.0 && x < p.length + 200.0 && len(sub(d, mul(ax, x))) < 400.0
        })
        .cloned()
        .collect();
    let mut by_id = HashMap::default();
    by_id.insert(p.id.clone(), 0usize);
    let b = Built { parts: vec![p.clone()], by_id, bolts, ..Built::default() };
    let whole = Whole { ix: &ctx.ix, built: ctx.built, lines: RefCell::new(std::mem::take(&mut *ctx.lines.borrow_mut())) };
    let n = bolt_clashes(ctx.state, &b, ctx.tol, None, Some(&whole)).len();
    *ctx.lines.borrow_mut() = whole.lines.into_inner();
    n
}
/// One of two crossing braces moved across both, just past the other. Neither may have anything made on it.
fn shift(ctx: &Ctx, place: &Place) -> Option<Fix> {
    if place.clashes.len() != 1 {
        return None;
    }
    let (ia, ib) = place.hit()?.1.pair.as_ref()?;
    let (a, b) = (ctx.built.get(ia)?, ctx.built.get(ib)?);
    let n0 = cross(a.frame.x, b.frame.x);
    if len(n0) < 0.05 {
        return None; // side by side: they do not cross
    }
    let n = norm(n0);
    let round_ = a.profile.kind == "CHS" && b.profile.kind == "CHS";
    let half = |p: &Part| -> f64 {
        if round_ {
            p.profile.dd.unwrap_or(f64::NAN) / 2.0
        } else {
            dot(p.frame.u, n).abs() * p.profile.width / 2.0 + dot(p.frame.v, n).abs() * p.profile.depth / 2.0
        }
    };
    // what is measured across them is to the middle of their boxes
    let mid = |p: &Part| add(p.frame.o, mul(p.frame.v, p.voff));
    let apart = dot(sub(mid(b), mid(a)), n);
    for (p, other, off) in [(b, a, apart), (a, b, -apart)] {
        if p.member.is_none()
            || p.attach_to.is_some()
            || !p.holes.is_empty()
            || ctx.subs.contains_key(&p.id)
            || ctx.ends.contains(&format!("{}:start", p.id))
            || ctx.ends.contains(&format!("{}:end", p.id))
        {
            continue;
        }
        let was = solid_of(p)?;
        let bolts = bolts_in(ctx, p);
        let s0 = if off >= 0.0 { 1.0 } else { -1.0 };
        for s in [s0, -s0] {
            let by = up(half(p) + half(other) - s * off + 2.0, 1.0);
            let vec = mul(n, s * by);
            let mut there = p.clone();
            there.frame.o = add(p.frame.o, vec);
            let q = solid_of(&there)?;
            // clear of the other, and in nothing it was not in before
            let always = |_: V3| true;
            if around(ctx, &q, &p.id).iter().any(|o| hits(ctx, &q, o, &always) && (o.id == other.id || !hits(ctx, &was, o, &always))) {
                continue;
            }
            if bolts_in(ctx, &there) <= bolts {
                return Some(Fix::Shift { member: p.member.clone().unwrap_or_default(), by, vec: vec.map(|v| round(v * 1000.0) / 1000.0) });
            }
        }
    }
    None
}
/// A gusset joins angles, flats and tubes; a solid rod drawn as a thick tube needs an end of its own.
fn gussetable(p: &Part) -> bool {
    matches!(p.profile.kind.as_str(), "L" | "PL" | "RHS") || (p.profile.kind == "CHS" && p.profile.dd.unwrap_or(f64::NAN) > 60.0)
}
/// The connection the joint has none of (a shear tab on a column, a gusset), made on a copy of what is around it.
fn connect(ctx: &Ctx, place: &Place) -> Option<Fix> {
    let (state, built, tol) = (ctx.state, ctx.built, ctx.tol);
    let mut ids: HashSet<String> = HashSet::new();
    for c in &place.clashes {
        for id in [c.a_part.as_deref(), Some(c.b_part.as_str())].into_iter().flatten() {
            if let Some(m) = built.get(id).and_then(|p| p.member.clone()) {
                ids.insert(m);
            }
        }
    }
    for a in &place.asm {
        ids.insert(a.clone());
    }
    if ctx.joints.borrow().is_none() {
        let ms: Vec<Mem> = state.list("members").iter().map(|m| Mem::from_value(m)).collect();
        let cs: Vec<Conn> = state.list("connections").iter().map(|c| Conn::from_value(c)).collect();
        *ctx.joints.borrow_mut() = Some((find_joints(&ms), free_brace_ends(&ms, &cs, None)));
    }
    let joints = ctx.joints.borrow();
    let (beam, brace) = joints.as_ref()?;
    let free = |id: &str, end: &str| built.get(id).is_some_and(|p| !made(ctx, p, end));
    let tab = beam.iter().find(|j| ids.contains(&j.beam) && ids.contains(&j.column) && free(&j.beam, j.end));
    let gu = if tab.is_none() {
        brace.iter().find(|j| {
            ids.contains(&j.brace) && ids.contains(&j.support) && free(&j.brace, j.end) && built.get(&j.brace).is_some_and(gussetable)
        })
    } else {
        None
    };
    let (mine, end, conn, mids): (String, &str, Value, Vec<String>) = match (tab, gu) {
        (Some(t), _) => (
            t.beam.clone(),
            t.end,
            json!({ "type": "sheartab", "beam": t.beam, "end": t.end, "column": t.column }),
            vec![t.column.clone(), t.beam.clone()],
        ),
        (None, Some(g)) => (
            g.brace.clone(),
            g.end,
            json!({ "type": "gusset", "brace": g.brace, "end": g.end, "support": g.support }),
            vec![g.support.clone(), g.brace.clone()],
        ),
        _ => return None,
    };
    // a clash of other parts stays
    if place.clashes.iter().any(|c| c.a_part.as_deref() != Some(mine.as_str()) && c.b_part != mine) {
        return None;
    }
    let ctype = conn.get("type").and_then(Value::as_str).unwrap_or("");
    // the copy: the members near the joint, whole assemblies, with the connections among them
    let m = ctx.by_id.get(&mine)?;
    let at = if end == "start" { m.start } else { m.end };
    let mut near: HashSet<String> = mids.iter().cloned().collect();
    for s in ctx.ix.within([at[0] - 1500.0, at[1] - 1500.0, at[2] - 1500.0], [at[0] + 1500.0, at[1] + 1500.0, at[2] + 1500.0], 0.0) {
        if let Some(mm) = &s.member {
            near.insert(mm.clone());
        }
    }
    for mm in state.list("members") {
        let mem = Mem::from_value(mm);
        if let Some(a) = &mem.attach
            && near.contains(&mem.id)
        {
            near.insert(a.clone());
        }
    }
    let mut few = state.clone();
    let members: Vec<_> = state
        .list("members")
        .iter()
        .filter(|m| m.get("id").and_then(crate::jv::JVal::as_str).is_some_and(|i| near.contains(i)))
        .cloned()
        .collect();
    few.set_records("members", members);
    let conns: Vec<_> = state
        .list("connections")
        .iter()
        .filter(|c| crate::state::members_of_v(*c).iter().all(|id| id.and_then(crate::jv::JVal::as_str).is_some_and(|i| near.contains(i))))
        .cloned()
        .collect();
    few.set_records("connections", conns);
    for k in ["bolts", "stairs", "plant"] {
        few.insert(k, json!([]));
    }
    let foots: Vec<_> = state
        .list("footings")
        .iter()
        .filter(|f| {
            let g = |k: &str| f.get(k).map_or(f64::NAN, |v| v.as_f64().unwrap_or(f64::NAN));
            hypot(g("x") - at[0], g("y") - at[1]) < 3000.0
        })
        .cloned()
        .collect();
    few.set_records("footings", foots);
    let mut model = few.clone();
    let mut tryc = conn.clone();
    if let Some(o) = tryc.as_object_mut() {
        o.insert("id".into(), json!("try"));
        o.insert("params".into(), defaults_of(ctype).unwrap_or(Value::Null));
    }
    model.list_mut("connections").push(crate::jv::JVal::from_value(&tryc));
    let (was, now) = (build_017(&few).ok()?, build_017(&model).ok()?);
    if now.problems.iter().any(|x| x.r#ref.as_deref() == Some("try") && x.hard == Some(true)) {
        return None;
    }
    // only the beam or brace and the new plates are other than they were: their clashes are the ones to look at. None new, and none left between the two assemblies
    let key = |c: &Clash| {
        let mut k = [c.a_part.clone(), c.b_part.clone()];
        k.sort();
        k.join("|")
    };
    let side = |x: &str| -> Option<String> {
        if x.starts_with("footing:") { Some(x.to_string()) } else { ctx.marks.asm_of(x).map(str::to_string) }
    };
    let mut only: HashSet<String> = HashSet::new();
    only.insert(mine.clone());
    only.extend(now.parts.iter().filter(|p| p.conn.as_deref() == Some("try")).map(|p| p.id.clone()));
    let left = clash_check_only(&model, &now, tol, None, Some(&only)).0;
    if left
        .iter()
        .any(|c| place.asm.iter().all(|a| side(&c.a_part).as_deref() == Some(a.as_str()) || side(&c.b_part).as_deref() == Some(a.as_str())))
    {
        return None;
    }
    if !left.is_empty() {
        let only1: HashSet<String> = std::iter::once(mine.clone()).collect();
        let base: HashSet<String> = clash_check_only(&few, &was, tol, None, Some(&only1)).0.iter().map(key).collect();
        if left.iter().any(|c| !base.contains(&key(c))) {
            return None;
        }
    }
    // nor may its bolts be in the way of anything, or anything in theirs
    if bolt_clashes(&model, &now, tol, None, None).len() > bolt_clashes(&few, &was, tol, None, None).len() {
        None
    } else {
        Some(Fix::Connect { conn })
    }
}

/// `applyFixes(tx, fixes)`: in one edit.
pub fn apply_fixes(tx: &mut crate::model::Tx, fixes: &[Fix]) -> crate::js::Res<()> {
    for f in fixes {
        let id = match f {
            Fix::Connect { conn } => {
                tx.add_connection(Some(conn))?;
                continue;
            }
            Fix::Shorten { member, .. } | Fix::Shift { member, .. } => member,
        };
        let Some(m) = tx.s.find_value("members", id) else { continue };
        if m.get("gen").is_some() {
            detach_member(tx, id, &m);
        }
        let pt = |k: &str| -> V3 {
            let a = m.get(k).and_then(Value::as_array);
            let g = |i: usize| a.and_then(|a| a.get(i)).and_then(Value::as_f64).unwrap_or(f64::NAN);
            [g(0), g(1), g(2)]
        };
        let id_v = json!(id);
        match f {
            Fix::Shift { vec, .. } => {
                let patch = json!({ "start": add(pt("start"), *vec), "end": add(pt("end"), *vec) });
                tx.update_member(Some(&id_v), Some(&patch))?;
            }
            Fix::Shorten { end, by, .. } => {
                let other = if *end == "start" { "end" } else { "start" };
                let step = mul(norm(sub(pt(other), pt(end))), *by);
                let mut patch = serde_json::Map::new();
                patch.insert((*end).to_string(), json!(add(pt(end), step)));
                // holes are kept from the start of the member: they stay where they are when it moves
                let holes = m.get("holes").and_then(Value::as_array).cloned().unwrap_or_default();
                if *end == "start" && !holes.is_empty() {
                    let moved: Vec<Value> = holes
                        .iter()
                        .map(|h| {
                            let mut h = h.clone();
                            if let Some(o) = h.as_object_mut() {
                                let x = o.get("x").and_then(Value::as_f64).unwrap_or(f64::NAN);
                                o.insert("x".into(), json!(x - by));
                            }
                            h
                        })
                        .collect();
                    patch.insert("holes".into(), Value::Array(moved));
                }
                tx.update_member(Some(&id_v), Some(&Value::Object(patch)))?;
            }
            Fix::Connect { .. } => {}
        }
    }
    Ok(())
}
/// `tx.detachMember(id)`: a member a plant steel record made: the record would put it back at its next change.
fn detach_member(tx: &mut crate::model::Tx, id: &str, m: &Value) {
    let Some(gen_) = m.get("gen").and_then(Value::as_str) else { return };
    let (pid, key) = gen_.split_once(':').unwrap_or((gen_, ""));
    if let Some(Value::Array(plant)) = tx.s.get_mut("plant")
        && let Some(e) = plant.iter_mut().find(|x| x.get("id").and_then(Value::as_str) == Some(pid))
        && let Some(o) = e.as_object_mut()
    {
        let mut det: Vec<Value> = o.get("detached").and_then(Value::as_array).cloned().unwrap_or_default();
        if !det.iter().any(|d| d.as_str() == Some(key)) {
            det.push(json!(key));
        }
        o.insert("detached".into(), Value::Array(det));
    }
    let mut mm = m.clone();
    if let Some(o) = mm.as_object_mut() {
        o.remove("gen");
    }
    if let Some(slot) = tx.s.list_mut("members").iter_mut().find(|x| x.get("id").and_then(crate::jv::JVal::as_str) == Some(id)) {
        *slot = crate::jv::JVal::from_value(&mm);
    }
}
