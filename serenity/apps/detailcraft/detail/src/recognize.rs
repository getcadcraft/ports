//! recognize.js, 0.17.0 — joints that came in as loose plates, holes and bolts (an IFC file has no connections), made into connections
//! that can be edited: end plates at level beams, shear tabs, moment connections with flange plates, and tubes bolted to a gusset by a
//! plate in their end. Millimeters. (detailcraft#38)
//!
//! `recognize_joints(state, built, marks)` → `{ found: [step], left: [{ why, count }] }`. A step is what `addConnection` needs (`conn`), the
//! loose bolts, the plate members it replaces, the member ends it moves and the typed holes the connection drills.
//! `apply_joints(tx, found)` does it in one edit: the connections take the place of the loose plates, holes and bolts.
//!
//! Nothing is guessed: a connection is made with the sizes read off the joint, then its plate, its bolts, and where the member stops are
//! compared with what the model has. Only when all of it is within [`FIT`] does it take the joint's place, so the steel stays what it was.

use crate::build::{Built, Part, frame_json};
use crate::conn_build::{build_end_plate_017, build_gusset_017, build_moment, build_shear_tab_017};
use crate::connections::{Bolt, Draft, Drafts, Made, PlateDraft, defaults_ref};
use crate::geom::{Frame, V3, add, cross, dist, dot, frame, mul, norm, sub, to_local, to_world, voff_for};
use crate::js::{max_of, min_of, round, sign};
use crate::loose_joints::loose_joints;
use crate::marks::Marks;
use crate::profiles::get_profile_str;
use crate::state::{Conn, Mem};
use crate::store::State;
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

/// mm
pub const FIT: f64 = 1.0;

/// A member end the connection moves onto the support's line.
#[derive(Clone, Debug, PartialEq)]
pub struct EndMove {
    pub member: String,
    pub end: String,
    pub point: V3,
}
/// What `recognizeJoints` finds for one joint.
#[derive(Clone, Debug)]
pub struct Step {
    /// the connection for `addConnection`: `{ type, beam | brace, end, column | support, params }`
    pub conn: Value,
    /// the loose bolts it replaces (their ids)
    pub bolts: Vec<String>,
    /// the plate members it replaces
    pub plates: Vec<String>,
    pub ends: Vec<EndMove>,
    /// typed holes the connection drills: `(member, hole id)`
    pub holes: Vec<(String, Option<String>)>,
    /// `member:end`
    pub key: String,
}
/// Why joints were left: 'plates' more than one plate, none, or one with something else on it; 'members' not two members; 'brace'; 'kind' no
/// connection of that kind; 'fit' one was tried and does not come out like the joint.
#[derive(Clone, Debug, PartialEq)]
pub struct Left {
    pub why: String,
    pub count: usize,
}
#[derive(Clone, Debug)]
pub struct Recognized {
    pub found: Vec<Step>,
    pub left: Vec<Left>,
}
impl Step {
    /// The step as the JS gives it.
    pub fn j(&self) -> Value {
        json!({
            "conn": self.conn,
            "bolts": self.bolts,
            "plates": self.plates,
            "ends": self.ends.iter().map(|e| json!({ "member": e.member, "end": e.end, "point": e.point })).collect::<Vec<_>>(),
            "holes": self.holes.iter().map(|(m, i)| json!({ "member": m, "id": i })).collect::<Vec<_>>(),
            "key": self.key,
        })
    }
}
impl Recognized {
    pub fn j(&self) -> Value {
        json!({
            "found": self.found.iter().map(Step::j).collect::<Vec<_>>(),
            "left": self.left.iter().map(|l| json!({ "why": l.why, "count": l.count })).collect::<Vec<_>>(),
        })
    }
}

/// A size as it was meant: a sixteenth of an inch or half a millimeter when it is one to 0.06 mm, so like joints get like numbers.
fn r2(v: f64) -> f64 {
    if !v.is_finite() {
        return v;
    }
    let a = round(v / (25.4 / 16.0)) * (25.4 / 16.0);
    let b = round(v / 0.5) * 0.5;
    let (q, off) = if (b - v).abs() < (a - v).abs() { (b, (b - v).abs()) } else { (a, (a - v).abs()) };
    round((if off <= 0.06 { q } else { v }) * 1e4) / 1e4 + 0.0
}
/// Values that are the same within 0.5 mm, once each, in order.
fn steps(list: &[f64]) -> Vec<f64> {
    let mut s = list.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<f64> = Vec::new();
    for v in s {
        if out.last().is_none_or(|l| v - l > 0.5) {
            out.push(v);
        }
    }
    out
}
/// The pitch of values spaced evenly within 0.6 mm, else None.
fn even(v: &[f64]) -> Option<f64> {
    let first = v.first().copied().unwrap_or(f64::NAN);
    let last = v.last().copied().unwrap_or(f64::NAN);
    let div = v.len() as f64 - 1.0;
    let p = (last - first) / if div == 0.0 || div.is_nan() { 1.0 } else { div };
    if v.iter().enumerate().all(|(i, x)| (x - first - i as f64 * p).abs() < 0.6) { Some(p) } else { None }
}
fn truthy_num(v: f64) -> bool {
    v != 0.0 && !v.is_nan()
}
fn num_json(v: f64) -> Value {
    json!(v)
}

/// A plate as the recognizer reads it: its frame and outline, its width and thickness, its holes.
#[derive(Clone, Debug)]
struct Pl {
    member: Option<String>,
    id: String,
    frame: Frame,
    length: f64,
    start: V3,
    end: V3,
    t: f64,
    b: f64,
    outline: Option<Value>,
    voff: f64,
    holes: Vec<PlHole>,
    material: String,
    attach_to: Option<String>,
}
#[derive(Clone, Copy, Debug)]
struct PlHole {
    x: f64,
    y: f64,
    d: f64,
    flagged: bool,
}
impl Pl {
    fn of(p: &Part) -> Pl {
        Pl {
            member: p.member.clone(),
            id: p.id.clone(),
            frame: p.frame,
            length: p.length,
            start: p.start,
            end: p.end,
            t: p.profile.t.unwrap_or(f64::NAN),
            b: p.profile.b.unwrap_or(f64::NAN),
            outline: p.outline.clone().filter(|o| !o.is_null()),
            voff: p.voff,
            holes: p.holes.iter().map(|h| PlHole { x: h.x, y: h.y, d: h.d, flagged: h.slot.is_some() || h.cone.is_some() }).collect(),
            material: p.material.as_str().to_string(),
            attach_to: p.attach_to.clone(),
        }
    }
    /// A rectangular plate that came in with its long side level (an importer takes the longer side as the length) read with its length up
    /// the joint.
    fn upright(&self) -> Pl {
        let f = self.frame;
        let b = self.b;
        if self.outline.is_some() || f.x[2].abs() > 0.1 || f.u[2].abs() < 0.99 {
            return self.clone();
        }
        let x = if f.u[2] > 0.0 { f.u } else { mul(f.u, -1.0) };
        let o = sub(add(f.o, mul(f.x, self.length / 2.0)), mul(x, b / 2.0));
        let g = Frame { o, x, u: cross(f.v, x), v: f.v, len: b };
        let holes = self
            .holes
            .iter()
            .map(|h| {
                let l = to_local(&g, to_world(&f, h.x, h.y, 0.0, self.voff), self.voff);
                PlHole { x: l.x, y: l.u, ..*h }
            })
            .collect();
        Pl { frame: g, length: b, start: o, end: add(o, mul(x, b)), b: self.length, holes, ..self.clone() }
    }
    /// `worldLoops(plate, 0)`.
    fn loops(&self) -> Vec<Vec<V3>> {
        world_loops_of(&self.frame, self.length, self.b, self.voff, self.outline.as_ref())
    }
}
fn world_loops_of(f: &Frame, length: f64, b: f64, voff: f64, outline: Option<&Value>) -> Vec<Vec<V3>> {
    let mut part = Map::new();
    part.insert("frame".into(), frame_json(f));
    part.insert("length".into(), json!(length));
    part.insert("profile".into(), json!({ "b": b }));
    part.insert("voff".into(), json!(voff));
    if let Some(o) = outline {
        part.insert("outline".into(), o.clone());
    }
    crate::plate_shape::world_loops(&Value::Object(part), 0.0, 7.5)
}

/// The joint as the recognizer reads it (`looseJoints`).
struct J<'a> {
    parts: Vec<&'a Part>,
    plates: Vec<&'a Part>,
    bolts: Vec<Bolt>,
}
/// Which end of the beam is at the joint, and where its line would reach the support's.
#[derive(Clone, Copy, Debug)]
struct Reach {
    end: &'static str,
    n: V3,
    t: f64,
    dir: V3,
}
/// The sizes a plate and its bolts give the connection.
struct Base {
    tp: f64,
    bolt_d: f64,
    hole: f64,
    grade: String,
    bolt_l: f64,
    plate_grade: String,
    weld: f64,
}
impl Base {
    /// `{ tp, boltD, hole, grade, boltL, plateGrade, weld }` (spread into a connection's params)
    fn put(&self, m: &mut Map<String, Value>) {
        m.insert("tp".into(), num_json(self.tp));
        m.insert("boltD".into(), num_json(self.bolt_d));
        m.insert("hole".into(), num_json(self.hole));
        m.insert("grade".into(), json!(self.grade));
        m.insert("boltL".into(), num_json(self.bolt_l));
        m.insert("plateGrade".into(), json!(self.plate_grade));
        m.insert("weld".into(), num_json(self.weld));
    }
}
/// A result that is not there (`undefined`: not this kind), did not fit (`null`), or is a step.
enum Try<T> {
    Not,
    Misfit,
    Got(T),
}
/// What a shear tab fit gives: the connection, where the beam's end reaches the support, and the parts it was made against.
struct TabHit {
    conn: Value,
    r: Reach,
    parts: Drafts,
    step: Option<Step>,
}

struct Rec<'a> {
    built: &'a Built,
    by: &'a HashMap<String, Mem>,
    profiles: &'a [Value],
    used_ends: &'a HashSet<String>,
}

fn kind_of(p: &Part) -> &str {
    p.kind.as_str()
}
fn has_cut_plumb(m: &Mem) -> bool {
    m.cuts.iter().any(|c| c.kind == "plumb")
}
fn defaults_map(kind: &str) -> Map<String, Value> {
    defaults_ref(kind).and_then(Value::as_object).cloned().unwrap_or_default()
}
/// `only(type, params)`: only the settings a kind keeps in the file.
fn only(kind: &str, params: Map<String, Value>) -> Map<String, Value> {
    let d = defaults_map(kind);
    params.into_iter().filter(|(k, _)| d.contains_key(k)).collect()
}
fn conn_of(kind: &str, fields: &[(&str, Value)], params: &Map<String, Value>) -> Value {
    let mut o = Map::new();
    o.insert("type".into(), json!(kind));
    for (k, v) in fields {
        o.insert((*k).to_string(), v.clone());
    }
    o.insert("params".into(), Value::Object(params.clone()));
    Value::Object(o)
}
/// `{ ...conn, id: 'try' }` as the builders read it.
fn try_conn(conn: &Value) -> Conn {
    let mut v = conn.clone();
    if let Some(o) = v.as_object_mut() {
        o.insert("id".into(), json!("try"));
    }
    Conn::from_json(&v)
}
fn fnum(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(f64::NAN)
}

impl<'a> Rec<'a> {
    fn mem_of(&self, p: &Part) -> Option<&Mem> {
        p.member.as_deref().and_then(|m| self.by.get(m))
    }
    /// A member as the generators read it: `draft(m, profiles, line)`.
    fn draft(&self, m: &Mem, line: Option<(&str, V3)>) -> Option<Draft> {
        let mut q = m.clone();
        if let Some((end, pt)) = line {
            if end == "start" {
                q.start = pt;
            } else {
                q.end = pt;
            }
        }
        let profile = get_profile_str(q.profile.as_str(), self.profiles)?;
        let voff = voff_for(q.position.as_str(), profile.depth);
        let f = frame(q.start, q.end, q.rotation);
        Some(Draft { m: q, profile, frame: f, voff, setback: [0.0, 0.0], plane: [None, None], bevels: [None, None], cuts: Vec::new() })
    }
    fn moved(&self, beam: &Part, r: &Reach) -> Option<Draft> {
        let m = self.mem_of(beam)?;
        self.draft(m, Some((r.end, r.n)))
    }

    /// The made connection against the joint: its plates corner by corner with their holes, and its bolts.
    fn same(&self, made: &Made, plates: &[Pl], bolts: &[Bolt]) -> bool {
        if !made.built || made.plates.len() != plates.len() {
            return false;
        }
        let mut left: Vec<&PlateDraft> = made.plates.iter().collect();
        for p in plates {
            let Some(at) = left.iter().position(|x| self.same_plate(made, x, p)) else { return false };
            left.remove(at);
        }
        made.bolts.len() == bolts.len()
            && bolts.iter().all(|a| {
                made.bolts.iter().any(|b| {
                    if (a.d - b.d).abs() > 0.05
                        || (a.length - b.length).abs() > 0.6
                        || a.grade != b.grade
                        || dot(a.axis, b.axis).abs() < 0.9999
                    {
                        return false;
                    }
                    let d = sub(a.head, b.head);
                    let s = dot(d, b.axis);
                    if crate::geom::len(sub(d, mul(b.axis, s))) > FIT {
                        return false;
                    }
                    // from either side, as long as it goes through what it clamps (a head can be drawn sunk into the steel)
                    let far = s + sign(dot(a.axis, b.axis)) * a.length;
                    s.min(far) <= 5.0 && s.max(far) >= b.grip - 5.0
                })
            })
    }
    fn same_plate(&self, made: &Made, q: &PlateDraft, plate: &Pl) -> bool {
        let plate = plate.upright();
        let Some(profile) = get_profile_str(&q.profile_name, self.profiles) else { return false };
        let f = frame(q.start, q.end, q.rotation);
        let (pt, pb) = (profile.t.unwrap_or(f64::NAN), profile.b.unwrap_or(f64::NAN));
        if (pt - plate.t).abs() > 0.02 || (f.len - plate.length).abs() > FIT || (pb - plate.b).abs() > 0.006 {
            return false;
        }
        let has = plate.loops();
        let gets = world_loops_of(&f, f.len, pb, 0.0, q.outline.as_ref().filter(|o| !o.is_null()));
        let (Some(h0), Some(g0)) = (has.first(), gets.first()) else { return false };
        if has.len() != 1 || g0.len() != h0.len() || (dot(f.v, plate.frame.v).abs() - 1.0).abs() > 1e-4 {
            return false;
        }
        if !h0.iter().all(|a| g0.iter().any(|b| dist(*a, *b) <= FIT)) {
            return false;
        }
        let at: Vec<(V3, f64)> = made.holes.iter().filter(|h| h.target == q.key).map(|h| (h.world, h.d)).collect();
        plate.holes.len() == at.len()
            && plate.holes.iter().all(|h| {
                let c = to_world(&plate.frame, h.x, h.y, 0.0, plate.voff);
                !h.flagged && at.iter().any(|g| dist(g.0, c) <= FIT + 0.5 && (g.1 - h.d).abs() <= 0.2)
            })
    }

    /// The step that puts conn in the joint's place: which typed holes go, since the connection drills them.
    fn replace(&self, j: &J, plates: &[&Part], plate: &Pl, conn: Value, made: &Made, ends: Vec<EndMove>, key: String) -> Step {
        let mut holes: Vec<(String, Option<String>)> = Vec::new();
        let mut seen: Vec<Option<String>> = Vec::new();
        for h in &made.holes {
            let (Some(part), Some(m)) = (self.built.get(&h.target), self.by.get(&h.target)) else { continue };
            let l = to_local(&part.frame, h.world, part.voff);
            let y = if h.face == "web" { l.v } else { l.u };
            let hit = m.holes.iter().find(|q| {
                q.face == h.face
                    && q.slot.is_none()
                    && q.cone.is_none()
                    && (q.x - l.x).abs() <= FIT + 0.5
                    && (q.y - y).abs() <= FIT + 0.5
                    && (q.d - h.d).abs() <= 1.0
            });
            if let Some(hit) = hit
                && !seen.contains(&hit.id)
            {
                seen.push(hit.id.clone());
                holes.push((m.id.clone(), hit.id.clone()));
            }
        }
        let names: Vec<String> = if plates.is_empty() {
            plate.member.iter().cloned().collect()
        } else {
            plates.iter().filter_map(|p| p.member.clone()).collect()
        };
        Step { conn, bolts: j.bolts.iter().filter_map(|b| b.loose.clone()).collect(), plates: names, ends, holes, key }
    }

    /// The sizes the plate and the bolts give: None when the bolts differ or the holes do.
    fn common(&self, bolts: &[Bolt], plate: &Pl) -> Option<Base> {
        let b = bolts.first()?;
        let hole = plate.holes.first().map(|h| h.d)?;
        if !truthy_num(hole)
            || bolts.iter().any(|q| (q.d - b.d).abs() > 0.01 || (q.length - b.length).abs() > 0.5 || q.grade != b.grade)
            || plate.holes.iter().any(|h| (h.d - hole).abs() > 0.05)
        {
            return None;
        }
        let weld = plate.member.as_deref().and_then(|m| self.by.get(m)).and_then(|m| m.weld).filter(|w| *w > 0.0).unwrap_or(0.0);
        Some(Base {
            tp: plate.t,
            bolt_d: round(b.d * 1000.0) / 1000.0,
            hole: round(hole * 100.0) / 100.0,
            grade: b.grade.clone(),
            bolt_l: r2(b.length),
            plate_grade: plate.material.clone(),
            weld,
        })
    }

    /// Which end of the beam is at the joint, and where its line would reach the support's: `{ end, N, t (how far), dir }`.
    fn reach(&self, beam: &Part, support: &Part, j: &J) -> Option<Reach> {
        let m = self.mem_of(beam)?;
        let head = j.bolts.first()?.head;
        let x = dot(sub(head, beam.frame.o), beam.frame.x);
        let end: &'static str = if x < beam.length / 2.0 { "start" } else { "end" };
        if self.used_ends.contains(&format!("{}:{}", m.id, end))
            || beam.setback[0] != 0.0
            || beam.setback[1] != 0.0
            || (beam.end_cuts.is_some() && !has_cut_plumb(m))
        {
            return None;
        }
        let e = if end == "start" { m.start } else { m.end };
        let dir = norm(sub(if end == "start" { m.end } else { m.start }, e));
        let so = support.frame.o;
        let t;
        if kind_of(support) == "column" {
            let h = [dir[0], dir[1], 0.0];
            let l = dot(h, h);
            if l < 0.25 {
                return None;
            }
            t = dot(sub(e, so), h) / l;
        } else {
            let u = support.frame.u;
            let c = dot(dir, u);
            if c.abs() < 0.5 {
                return None;
            }
            t = dot(sub(e, so), u) / c;
        }
        let cut = beam.end_cuts.as_ref().is_some_and(|c| if end == "start" { c.start.is_some() } else { c.end.is_some() });
        if t < (if cut { -beam.profile.depth } else { -1.0 }) || t > 600.0 {
            return None;
        }
        let n = sub(e, mul(dir, t));
        Some(Reach { end, n: [round(n[0] * 1000.0) / 1000.0, round(n[1] * 1000.0) / 1000.0, round(n[2] * 1000.0) / 1000.0], t, dir })
    }

    /// A full-depth plate's clips, neck and inside corners, read off its outline: x along it (up the web), y out from the web.
    /// `rise`: how much its plumb lines slide along x on the way out, at a sloped beam.
    fn neck(&self, plate: &Pl, own: &Part, span: f64, rise: f64) -> Option<Neck> {
        let o: Vec<Vec<f64>> = plate
            .outline
            .as_ref()?
            .get("pts")?
            .as_array()?
            .iter()
            .map(|q| q.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default())
            .collect();
        let b = plate.b;
        let s = &own.frame;
        let out = dot(sub(mul(add(plate.start, plate.end), 0.5), s.o), s.u);
        let sg = {
            let v = sign(dot(plate.frame.u, s.u) * out);
            if v == 0.0 || v.is_nan() { 1.0 } else { v }
        };
        let g = |q: &Vec<f64>, i: usize| q.get(i).copied().unwrap_or(f64::NAN);
        let bent: Vec<f64> = o.iter().map(|q| g(q, 0) - rise * (sg * g(q, 1) + b / 2.0)).collect();
        let low = if truthy_num(rise) {
            min_of(bent.iter().enumerate().filter(|(i, _)| o.get(*i).is_some_and(|q| sg * g(q, 1) + b / 2.0 < 0.5)).map(|(_, v)| *v))
        } else {
            0.0
        };
        let p: Vec<[f64; 2]> =
            o.iter().enumerate().map(|(i, q)| [bent.get(i).copied().unwrap_or(f64::NAN) - low, sg * g(q, 1) + b / 2.0]).collect();
        let web: Vec<f64> = p.iter().filter(|q| q[1] < 0.5).map(|q| q[0]).collect();
        let edge: Vec<f64> = p.iter().filter(|q| q[1] > b - 0.5).map(|q| q[0]).collect();
        let side: Vec<f64> = p.iter().filter(|q| q[0] < 0.5).map(|q| q[1]).collect();
        if web.len() != 2 || edge.len() != 2 || side.is_empty() {
            return None;
        }
        let i = o.iter().position(|q| {
            let v = q.get(2).copied().unwrap_or(0.0);
            (if v.is_nan() { 0.0 } else { v }).abs() > 0.01
        });
        let bulge = i.and_then(|i| p.get(i));
        let n = i.and_then(|i| p.get((i + 1) % p.len()));
        let (w0, w1) = (web.first().copied().unwrap_or(f64::NAN), web.get(1).copied().unwrap_or(f64::NAN));
        let (e0, e1) = (edge.first().copied().unwrap_or(f64::NAN), edge.get(1).copied().unwrap_or(f64::NAN));
        let neck_r = match (bulge, n) {
            (Some(bg), Some(n)) => r2((n[0] - bg[0]).abs()),
            _ => 0.0,
        };
        let at: Vec<[f64; 2]> =
            o.iter().enumerate().filter(|(k, _)| p.get(*k).is_some_and(|q| q[1] > b - 0.5)).map(|(_, q)| [g(q, 0), g(q, 1)]).collect();
        Some(Neck {
            clip_a: r2(min_of(web.iter().copied())),
            clip_b: r2(min_of(side.iter().copied())),
            neck_r,
            edge: r2(((e1 - e0).abs() - span) / 2.0),
            at: Some(at),
            side: max_of(side.iter().copied()),
            web: (w1 - w0).abs(),
        })
    }

    /// `part`: only fit it, as the web plate of a joint with flange plates (it then has the settings a moment connection's web plate has).
    fn try_tab(&self, j: &J, plate_in: &Part, own: &Part, other: &Part, part: bool) -> Try<TabHit> {
        let plate = Pl::of(plate_in).upright();
        let kind = if part { "moment" } else { "sheartab" };
        let Some(b0) = j.bolts.first() else { return Try::Not };
        if kind_of(other) != "beam"
            || !matches!(kind_of(own), "beam" | "column")
            || own.profile.kind != "I"
            || !matches!(other.profile.kind.as_str(), "I" | "C")
            || dot(b0.axis, other.frame.u).abs() < 0.999
        {
            return Try::Not;
        }
        let base = self.common(&j.bolts, &plate);
        let r = base.as_ref().and_then(|_| self.reach(other, own, j));
        let (Some(base), Some(r)) = (base, r) else { return Try::Not };
        let lcl = |p: V3| to_local(&other.frame, p, other.voff);
        let from = |p: V3| if r.end == "start" { lcl(p).x } else { other.length - lcl(p).x };
        let square = if plate.frame.x[2] != 0.0 { plate.frame.x[2].abs() > 0.9999 } else { false };
        let plumb = square && r.dir[2].abs() > 2e-3 && other.frame.u[2].abs() < 1e-3;
        let e = add(r.n, mul(r.dir, r.t));
        let flat_dir = norm([r.dir[0], r.dir[1], 0.0]);
        let rise = r.dir[2] / r.dir[0].hypot(r.dir[1]);
        let fv = other.frame.v;
        let out_ = |p: V3| if plumb { dot(sub(p, e), flat_dir) } else { from(p) };
        let high = |p: V3| {
            if plumb {
                p[2] - (e[2] + other.voff * fv[2] + (dot(sub(p, e), flat_dir) - other.voff * dot(fv, flat_dir)) * rise)
            } else {
                lcl(p).v
            }
        };
        let vs = steps(&j.bolts.iter().map(|b| high(b.head)).collect::<Vec<_>>());
        let pitch = even(&vs);
        let ss = steps(&j.bolts.iter().map(|b| out_(b.head)).collect::<Vec<_>>());
        let Some(pitch) = pitch else { return Try::Misfit };
        if ss.len() != 1 || vs.len() != j.bolts.len() {
            return Try::Misfit;
        }
        let loops = plate.loops();
        let pts = loops.first().cloned().unwrap_or_default();
        let far = max_of(pts.iter().map(|p| out_(*p)));
        let mid = (vs.first().copied().unwrap_or(f64::NAN) + vs.last().copied().unwrap_or(f64::NAN)) / 2.0;
        let rows = vs.len() as f64;
        let span = (rows - 1.0) * if truthy_num(pitch) { pitch } else { 0.0 };
        let flip = if lcl(mul(add(plate.start, plate.end), 0.5)).u < 0.0 && other.profile.kind == "I" { 1.0 } else { 0.0 };
        let (Some(dm_own), Some(dm_other)) = (self.mem_of(own), self.moved(other, &r)) else { return Try::Misfit };
        let Some(d_own) = self.draft(dm_own, None) else { return Try::Misfit };
        let mut parts = Drafts::default();
        parts.insert(d_own);
        parts.insert(dm_other);
        let on_web = kind_of(own) == "column" && dot(r.dir, own.frame.u).abs() > 0.7;
        let full_tries: [bool; 1] = [plate.outline.is_some()];
        let Some(other_mem) = self.mem_of(other) else { return Try::Misfit };
        let dsheartab = defaults_map("sheartab");
        for full in full_tries {
            let girders: &[f64] = if kind_of(own) == "beam" { &[0.0, 1.0] } else { &[0.0] };
            for &girder in girders {
                let outs: &[f64] = if on_web && part { if r.dir[2].abs() > 2e-3 { &[2.0, 1.0, 0.0] } else { &[1.0, 0.0] } } else { &[0.0] };
                for &out in outs {
                    let mut params = defaults_map(kind);
                    base.put(&mut params);
                    params.insert("rows".into(), num_json(rows));
                    let dpitch = fnum(dsheartab.get("pitch"));
                    params.insert("pitch".into(), num_json(r2(if truthy_num(pitch) { pitch } else { dpitch })));
                    params.insert("flip".into(), num_json(flip));
                    params.insert("girder".into(), num_json(girder));
                    params.insert("full".into(), num_json(if kind_of(own) == "beam" && full { 1.0 } else { 0.0 }));
                    params.insert("out".into(), num_json(out));
                    params.insert("plumb".into(), num_json(if plumb { 1.0 } else { 0.0 }));
                    params.insert("ev".into(), num_json(0.0));
                    params.insert("gap".into(), num_json(13.0));
                    params.insert("eh".into(), num_json(60.0));
                    params.insert("width".into(), num_json(110.0));
                    let cut = if full {
                        self.neck(&plate, own, span, if plumb { rise * sign(plate.frame.x[2]) } else { 0.0 })
                    } else {
                        Some(Neck { edge: r2((plate.length - span) / 2.0), ..Neck::default() })
                    };
                    let Some(mut cut) = cut else { continue };
                    if !(cut.edge > 0.0) {
                        continue;
                    }
                    // the plate's bolted part can sit higher than the middle of its bolts
                    let tall: [f64; 2] = match &cut.at {
                        Some(at) => {
                            let hs: Vec<f64> = at.iter().map(|q| high(to_world(&plate.frame, q[0], q[1], 0.0, 0.0))).collect();
                            [hs.first().copied().unwrap_or(f64::NAN), hs.get(1).copied().unwrap_or(f64::NAN)]
                        }
                        None => [high(plate.start), high(plate.end)],
                    };
                    let inside = cut.side;
                    let tallest = cut.web;
                    cut.at = None;
                    if kind_of(own) == "column" {
                        cut.clip_a = f64::NAN;
                        cut.clip_b = f64::NAN;
                        let drop_neck = !on_web || tallest < span + 2.0 * cut.edge + 0.5;
                        if drop_neck {
                            cut.neck_r = f64::NAN;
                        } else if full {
                            params.insert("baseH".into(), num_json(r2(tallest)));
                            params.insert("baseW".into(), num_json(r2(inside)));
                        }
                    }
                    cut.put(&mut params, kind_of(own) == "column");
                    params.insert("lift".into(), num_json(r2((tall[0] + tall[1]) / 2.0 - mid)));
                    let mut params = only(kind, params);
                    let fields: [(&str, Value); 3] = [("beam", json!(other.member)), ("end", json!(r.end)), ("column", json!(own.member))];
                    let mut made: Option<Made> = None;
                    for _ in 0..3 {
                        let conn = conn_of(kind, &fields, &params);
                        let m = build_shear_tab_017(&try_conn(&conn), &parts);
                        let built_ok = m.built;
                        made = Some(m);
                        if !built_ok {
                            break;
                        }
                        let Some(mm) = made.as_ref() else { break };
                        let (Some(sb), Some(q)) = (mm.setbacks.first(), mm.plates.first()) else { break };
                        let by0 = sb.by;
                        let into = |p: V3| if plumb { out_(p) } else { dot(sub(p, r.n), r.dir) - r.t };
                        let f = frame(q.start, q.end, q.rotation);
                        let Some(qp) = get_profile_str(&q.profile_name, self.profiles) else { break };
                        let w = qp.b.unwrap_or(f64::NAN) / 2.0;
                        let edge = max_of([-1.0, 1.0].iter().map(|sg| into(add(q.start, mul(f.u, sg * w)))));
                        let Some(od) = parts.get(other.member.as_deref()) else { break };
                        let bs: Vec<f64> = mm
                            .bolts
                            .iter()
                            .map(|b| if plumb { high(b.head) } else { dot(sub(b.head, r.n), od.frame.v) - od.voff })
                            .collect();
                        let Some(b0) = mm.bolts.first() else { break };
                        let gap = fnum(params.get("gap"));
                        let ref_u = if kind_of(own) == "beam" || on_web { own.frame.u } else { r.dir };
                        params.insert("gap".into(), num_json(r2(gap + (r.t - by0) * dot(r.dir, ref_u).abs())));
                        let eh = fnum(params.get("eh"));
                        params.insert("eh".into(), num_json(r2(eh + ss.first().copied().unwrap_or(f64::NAN) - into(b0.head))));
                        let wd = fnum(params.get("width"));
                        params.insert("width".into(), num_json(r2(wd + far - edge)));
                        let ev = fnum(params.get("ev"));
                        params
                            .insert("ev".into(), num_json(r2(ev + mid - (min_of(bs.iter().copied()) + max_of(bs.iter().copied())) / 2.0)));
                    }
                    // the plate's width to the hundredth: its name says it
                    for _ in 0..6 {
                        let Some(mm) = made.as_ref().filter(|m| m.built) else { break };
                        let Some(q) = mm.plates.first() else { break };
                        let Some(qp) = get_profile_str(&q.profile_name, self.profiles) else { break };
                        let wide = plate.b - qp.b.unwrap_or(f64::NAN);
                        if wide.abs() < 0.004 || wide.abs() > 0.2 {
                            break;
                        }
                        let wd = fnum(params.get("width"));
                        params.insert("width".into(), num_json(round((wd + wide / 2.0) * 1e4) / 1e4));
                        let conn = conn_of(kind, &fields, &params);
                        made = Some(build_shear_tab_017(&try_conn(&conn), &parts));
                    }
                    let Some(made) = made.filter(|m| m.built) else { continue };
                    let Some(sb) = made.setbacks.first() else { continue };
                    if fnum(params.get("gap")) < 0.0 || fnum(params.get("width")) <= 0.0 || (sb.by - r.t).abs() > 0.05 {
                        continue;
                    }
                    // a cope it does not have would be new steelwork
                    if !made.cuts.iter().all(|c| other_mem.cuts.iter().any(|q| q.end == c.cut.end && q.side == c.cut.side)) {
                        continue;
                    }
                    if self.same(&made, std::slice::from_ref(&plate), &j.bolts) {
                        let conn = conn_of(kind, &fields, &params);
                        let step = if part {
                            None
                        } else {
                            Some(self.replace(
                                j,
                                &j.plates,
                                &plate,
                                conn.clone(),
                                &made,
                                vec![EndMove { member: other.member.clone().unwrap_or_default(), end: r.end.to_string(), point: r.n }],
                                format!("{}:{}", other.member.clone().unwrap_or_default(), r.end),
                            ))
                        };
                        return Try::Got(TabHit { conn, r, parts, step });
                    }
                }
            }
        }
        Try::Misfit
    }

    /// A plate on each flange and one on the web, all on the column.
    fn try_moment(&self, j: &J) -> Try<Step> {
        let beam = j.parts.iter().find(|p| kind_of(p) == "beam").copied();
        let col = j.parts.iter().find(|p| kind_of(p) == "column").copied();
        let (Some(beam), Some(col)) = (beam, col) else { return Try::Not };
        if j.plates.len() != 3
            || beam.profile.kind != "I"
            || col.profile.kind != "I"
            || j.plates.iter().any(|p| p.attach_to.as_deref() != Some(col.id.as_str()))
        {
            return Try::Not;
        }
        let v = beam.frame.v;
        let flat: Vec<&Part> = j.plates.iter().filter(|p| dot(p.frame.v, v).abs() > 0.999).copied().collect();
        let web = j.plates.iter().find(|p| dot(p.frame.v, beam.frame.u).abs() > 0.999).copied();
        let (2, Some(web)) = (flat.len(), web) else { return Try::Not };
        let fb: Vec<Bolt> = j.bolts.iter().filter(|b| dot(b.axis, v).abs() > 0.999).cloned().collect();
        let wb: Vec<Bolt> = j.bolts.iter().filter(|b| dot(b.axis, v).abs() <= 0.999).cloned().collect();
        let one = J { parts: j.parts.clone(), plates: vec![web], bolts: wb.clone() };
        let tab = if wb.is_empty() { None } else { Some(self.try_tab(&one, web, col, beam, true)) };
        let Some(flat0) = flat.first().copied() else { return Try::Not };
        let base = if fb.is_empty() { None } else { self.common(&fb, &Pl::of(flat0)) };
        let (Some(Try::Got(tab)), Some(base)) = (tab, base) else { return Try::Misfit };
        let (r, parts) = (tab.r, tab.parts);
        let bl = |p: V3| to_local(&beam.frame, p, beam.voff);
        let from = |p: V3| if r.end == "start" { bl(p).x } else { beam.length - bl(p).x };
        let high = |p: V3| bl(p).v;
        let rows_at = |sg: f64| steps(&fb.iter().filter(|b| high(b.head) * sg > 0.0).map(|b| from(b.head)).collect::<Vec<_>>());
        let mut both: Vec<(f64, Vec<f64>)> = [1.0, -1.0].iter().map(|&sg| (sg, rows_at(sg))).collect();
        both.sort_by(|a, b| {
            let (x, y) = (a.1.first().copied().unwrap_or(f64::NAN), b.1.first().copied().unwrap_or(f64::NAN));
            (x - y).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
        });
        let (Some((sg, ss)), Some(second)) = (both.first().cloned(), both.get(1)) else { return Try::Misfit };
        let main = flat.iter().find(|p| high(mul(add(p.start, p.end), 0.5)) * sg > 0.0).copied();
        let Some(main) = main else { return Try::Misfit };
        if second.1.len() != ss.len() {
            return Try::Misfit;
        }
        let cut_at = beam.end_cuts.as_ref().is_some_and(|c| if r.end == "start" { c.start.is_some() } else { c.end.is_some() });
        let inset = if cut_at {
            if r.end == "start" {
                beam.end_x("start", 0.0, sg * beam.profile.depth / 2.0)
            } else {
                beam.length - beam.end_x("end", 0.0, sg * beam.profile.depth / 2.0)
            }
        } else {
            0.0
        };
        let us = steps(&fb.iter().map(|b| bl(b.head).u).collect::<Vec<_>>());
        let pitch = even(&ss);
        let loops = Pl::of(main).loops();
        let pts = loops.first().cloned().unwrap_or_default();
        let far = max_of(pts.iter().map(|p| from(*p)));
        let tip: Vec<f64> = pts.iter().filter(|p| from(**p) > far - 0.5).map(|p| bl(*p).u).collect();
        let Some(pitch) = pitch else { return Try::Misfit };
        if us.len() != 2 || ss.len() * 4 != fb.len() {
            return Try::Misfit;
        }
        let mut params = tab.conn.get("params").and_then(Value::as_object).cloned().unwrap_or_default();
        let dm = defaults_map("moment");
        let web_plumb = params.get("plumb").cloned().unwrap_or(Value::Null);
        let f0 = Pl::of(flat0);
        let b2 = f0.b / 2.0;
        let corner = match &f0.outline {
            Some(o) => min_of(
                o.get("pts")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_array)
                    .filter(|q| (fnum(q.get(1)).abs() - b2).abs() < 0.5)
                    .map(|q| fnum(q.first()).min(f0.length - fnum(q.first()))),
            ),
            None => 0.0,
        };
        params.insert("plumb".into(), if r.dir[2].abs() > 2e-3 { web_plumb } else { dm.get("plumb").cloned().unwrap_or(Value::Null) });
        params.insert("fpT".into(), num_json(base.tp));
        params.insert("fpD".into(), num_json(base.bolt_d));
        params.insert("fpHole".into(), num_json(base.hole));
        params.insert("fpGrade".into(), json!(base.grade));
        params.insert("fpL".into(), num_json(base.bolt_l));
        params.insert("fpWeld".into(), num_json(base.weld));
        params.insert("fpW".into(), num_json(r2(max_of(tip.iter().copied()) - min_of(tip.iter().copied()))));
        params.insert("fpRows".into(), num_json(ss.len() as f64));
        params.insert("fpPitch".into(), num_json(r2(if truthy_num(pitch) { pitch } else { fnum(dm.get("fpPitch")) })));
        params.insert("fpGauge".into(), num_json(r2(us.get(1).copied().unwrap_or(f64::NAN) - us.first().copied().unwrap_or(f64::NAN))));
        params.insert("fpFirst".into(), num_json(r2(ss.first().copied().unwrap_or(f64::NAN) - inset)));
        params.insert("fpEdge".into(), num_json(r2(far - ss.last().copied().unwrap_or(f64::NAN))));
        params.insert("fpClip".into(), num_json(r2(corner)));
        let fields: [(&str, Value); 3] = [("beam", json!(beam.member)), ("end", json!(r.end)), ("column", json!(col.member))];
        let conn = conn_of("moment", &fields, &params);
        let made = build_moment(&try_conn(&conn), &parts);
        let plates: Vec<Pl> = j.plates.iter().map(|p| Pl::of(p)).collect();
        if !self.same(&made, &plates, &j.bolts) {
            return Try::Misfit;
        }
        let bm = beam.member.clone().unwrap_or_default();
        let step = self.replace(
            j,
            &j.plates,
            &Pl::of(web),
            conn,
            &made,
            vec![EndMove { member: bm.clone(), end: r.end.to_string(), point: r.n }],
            format!("{}:{}", bm, r.end),
        );
        Try::Got(step)
    }

    /// A tube with a plate slotted into it, bolted to a gusset. The gusset, which two braces can share, stays the plate it is.
    fn try_brace(&self, j: &J, ready: &dyn Fn(&Part, bool) -> bool) -> Try<Step> {
        let Some(brace) = j.parts.iter().find(|p| kind_of(p) == "brace").copied() else { return Try::Not };
        let knife = j.plates.iter().find(|p| p.attach_to.as_deref() == Some(brace.id.as_str())).copied();
        let gusset = j.plates.iter().find(|p| knife.is_none_or(|k| p.id != k.id)).copied();
        let (Some(knife), Some(gusset)) = (knife, gusset) else { return Try::Not };
        if j.plates.len() != 2
            || !ready(knife, false)
            || knife.outline.as_ref().is_some_and(|o| !o.is_null())
            || !matches!(brace.profile.kind.as_str(), "RHS" | "CHS")
            || self.mem_of(brace).is_none()
            || self.mem_of(gusset).is_none_or(|m| m.kind.as_str() != "plate")
            || dot(knife.frame.x, brace.frame.x).abs() < 0.9999
        {
            return Try::Not;
        }
        let kp = Pl::of(knife);
        let base = self.common(&j.bolts, &kp);
        let xl = |p: V3| to_local(&brace.frame, p, brace.voff).x;
        let Some(b0) = j.bolts.first() else { return Try::Not };
        let end: &str = if xl(b0.head) < brace.length / 2.0 { "start" } else { "end" };
        let bm = brace.member.clone().unwrap_or_default();
        let Some(base) = base else { return Try::Misfit };
        if self.used_ends.contains(&format!("{}:{}", bm, end)) {
            return Try::Misfit;
        }
        let out = |p: V3| if end == "start" { -xl(p) } else { xl(p) - brace.length };
        let q = norm(cross(knife.frame.v, brace.frame.x));
        let across = |p: V3| dot(sub(p, brace.frame.o), q);
        let rows = steps(&j.bolts.iter().map(|b| out(b.head)).collect::<Vec<_>>());
        let cols = steps(&j.bolts.iter().map(|b| across(b.head)).collect::<Vec<_>>());
        let (pitch, gauge) = (even(&rows), even(&cols));
        let ends = [out(knife.start), out(knife.end)];
        let (Some(pitch), Some(gauge)) = (pitch, gauge) else { return Try::Misfit };
        if rows.len() * cols.len() != j.bolts.len() {
            return Try::Misfit;
        }
        let d = defaults_map("gusset");
        let mut params = d.clone();
        // `{ tp, weld, boltL, ...bolt }`
        params.insert("boltD".into(), num_json(base.bolt_d));
        params.insert("hole".into(), num_json(base.hole));
        params.insert("grade".into(), json!(base.grade));
        params.insert("plateGrade".into(), json!(base.plate_grade));
        params.insert("tp".into(), num_json(gusset.profile.t.unwrap_or(f64::NAN)));
        params.insert("tube".into(), num_json(1.0));
        params.insert("tubeT".into(), num_json(base.tp));
        params.insert("tubeW".into(), num_json(r2(knife.profile.b.unwrap_or(f64::NAN))));
        params.insert("tubeWeld".into(), num_json(base.weld));
        params.insert("bolts".into(), num_json(rows.len() as f64));
        params.insert("bracePitch".into(), num_json(r2(if truthy_num(pitch) { pitch } else { fnum(d.get("bracePitch")) })));
        params.insert("tubeCols".into(), num_json(cols.len() as f64));
        params.insert("tubeGauge".into(), num_json(r2(if truthy_num(gauge) { gauge } else { fnum(d.get("tubeGauge")) })));
        params.insert("braceEdge".into(), num_json(r2(max_of(ends.iter().copied()) - rows.last().copied().unwrap_or(f64::NAN))));
        params.insert("tubeEnd".into(), num_json(r2(rows.first().copied().unwrap_or(f64::NAN))));
        let lap = r2(-min_of(ends.iter().copied()));
        params.insert("lap".into(), num_json(lap));
        let fields: [(&str, Value); 3] = [("brace", json!(brace.member)), ("end", json!(end)), ("support", json!(gusset.member))];
        let conn = conn_of("gusset", &fields, &params);
        let mut parts = Drafts::default();
        for p in [brace, gusset] {
            let Some(d) = self.mem_of(p).and_then(|m| self.draft(m, None)) else { return Try::Misfit };
            parts.insert(d);
        }
        let made = build_gusset_017(&try_conn(&conn), &parts, &[]);
        if !(lap > 0.0) || !self.same(&made, std::slice::from_ref(&kp), &j.bolts) {
            return Try::Misfit;
        }
        let jj = J { parts: j.parts.clone(), plates: vec![knife], bolts: j.bolts.clone() };
        Try::Got(self.replace(&jj, &jj.plates, &kp, conn, &made, Vec::new(), format!("{}:{}", bm, end)))
    }

    fn try_end(&self, j: &J, plate: &Part, own: &Part, other: &Part) -> Try<Step> {
        let Some(b0) = j.bolts.first() else { return Try::Not };
        let pl = Pl::of(plate);
        if kind_of(own) != "beam"
            || kind_of(other) != "column"
            || own.profile.kind != "I"
            || other.profile.kind != "I"
            || pl.outline.is_some()
            || dot(b0.axis, norm([own.frame.x[0], own.frame.x[1], 0.0])).abs() < 0.98
        {
            return Try::Not;
        }
        let base = self.common(&j.bolts, &pl);
        let r = base.as_ref().and_then(|_| self.reach(own, other, j));
        let (Some(base), Some(r)) = (base, r) else { return Try::Not };
        if r.dir[2].abs() > 2e-3 {
            return Try::Not; // an end plate here is for a level beam
        }
        let lcl = |p: V3| to_local(&own.frame, p, own.voff);
        let vs = steps(&j.bolts.iter().map(|b| lcl(b.head).v).collect::<Vec<_>>());
        let us = steps(&j.bolts.iter().map(|b| lcl(b.head).u).collect::<Vec<_>>());
        let rows = vs.len();
        if us.len() != 2 || rows * 2 != j.bolts.len() {
            return Try::Misfit;
        }
        let mut pitch = even(&vs);
        let mut mid = 0.0;
        if pitch.is_none() {
            // two like halves
            let h = rows as f64 / 2.0;
            let hi = h as usize;
            let (a, c) = (vs.get(..hi).unwrap_or(&[]), vs.get(hi..).unwrap_or(&[]));
            let p = if h >= 1.0 && h.fract() == 0.0 { even(a) } else { None };
            let (Some(p), Some(ec)) = (p, even(c)) else { return Try::Misfit };
            if (ec - p).abs() > 0.6 {
                return Try::Misfit;
            }
            pitch = Some(p);
            mid = r2(c.first().copied().unwrap_or(f64::NAN) - a.get(hi.wrapping_sub(1)).copied().unwrap_or(f64::NAN));
        }
        let pitch = pitch.unwrap_or(f64::NAN);
        let ends = [lcl(plate.start).v, lcl(plate.end).v];
        let d2 = own.profile.depth / 2.0;
        let de = defaults_map("endplate");
        let mut params = de.clone();
        base.put(&mut params);
        params.insert("width".into(), num_json(r2(pl.b)));
        params.insert("extTop".into(), num_json(r2(max_of(ends.iter().copied()) - d2)));
        params.insert("extBottom".into(), num_json(r2(-min_of(ends.iter().copied()) - d2)));
        params.insert("rows".into(), num_json(rows as f64));
        params.insert("pitch".into(), num_json(r2(if truthy_num(pitch) { pitch } else { fnum(de.get("pitch")) })));
        params.insert("mid".into(), num_json(mid));
        params.insert("gauge".into(), num_json(r2(us.get(1).copied().unwrap_or(f64::NAN) - us.first().copied().unwrap_or(f64::NAN))));
        let params = only("endplate", params);
        if fnum(params.get("extTop")) < 0.0 || fnum(params.get("extBottom")) < 0.0 {
            return Try::Misfit;
        }
        let fields: [(&str, Value); 3] = [("beam", json!(own.member)), ("end", json!(r.end)), ("column", json!(other.member))];
        let conn = conn_of("endplate", &fields, &params);
        let mut parts = Drafts::default();
        let (Some(d1), Some(d2m)) = (self.moved(own, &r), self.mem_of(other).and_then(|m| self.draft(m, None))) else { return Try::Misfit };
        parts.insert(d1);
        parts.insert(d2m);
        let made = build_end_plate_017(&try_conn(&conn), &parts);
        if !made.built
            || made.setbacks.is_empty()
            || (made.setbacks.first().map_or(f64::NAN, |s| s.by) - r.t).abs() > 0.1
            || !self.same(&made, &[pl.clone()], &j.bolts)
        {
            return Try::Misfit;
        }
        let om = own.member.clone().unwrap_or_default();
        Try::Got(self.replace(
            j,
            &[],
            &pl,
            conn,
            &made,
            vec![EndMove { member: om.clone(), end: r.end.to_string(), point: r.n }],
            format!("{}:{}", om, r.end),
        ))
    }
}

/// A full-depth plate's clips, neck and inside corners (`neck()`); only `edge` for a plate that is not full depth.
#[derive(Clone, Debug)]
struct Neck {
    clip_a: f64,
    clip_b: f64,
    neck_r: f64,
    edge: f64,
    at: Option<Vec<[f64; 2]>>,
    side: f64,
    web: f64,
}
impl Default for Neck {
    fn default() -> Neck {
        Neck { clip_a: f64::NAN, clip_b: f64::NAN, neck_r: f64::NAN, edge: f64::NAN, at: None, side: f64::NAN, web: f64::NAN }
    }
}
impl Neck {
    /// `Object.assign(params, cut)`: what was not deleted. A NaN stands for a key that is not there.
    fn put(&self, params: &mut Map<String, Value>, _column: bool) {
        if !self.clip_a.is_nan() {
            params.insert("clipA".into(), num_json(self.clip_a));
        }
        if !self.clip_b.is_nan() {
            params.insert("clipB".into(), num_json(self.clip_b));
        }
        if !self.neck_r.is_nan() {
            params.insert("neckR".into(), num_json(self.neck_r));
        }
        params.insert("edge".into(), num_json(self.edge));
    }
}

/// `recognizeJoints(state, built, marks)`.
pub fn recognize_joints(state: &State, built: &Built, marks: &Marks) -> Recognized {
    let profiles = crate::js::arr(state.get("profiles"));
    let members = crate::state::members(state);
    let conns = crate::state::conns(state);
    let by: HashMap<String, Mem> = members.iter().map(|m| (m.id.clone(), m.clone())).collect();
    let mut used_ends: HashSet<String> = HashSet::new();
    for c in &conns {
        let who = c.beam.as_deref().filter(|s| !s.is_empty()).or(c.brace.as_deref().filter(|s| !s.is_empty()));
        if let Some(w) = who {
            used_ends.insert(format!("{}:{}", w, c.end));
        }
    }
    let carries: HashSet<&str> = members.iter().filter_map(|m| m.attach.as_deref()).filter(|s| !s.is_empty()).collect();
    let joints = loose_joints(built, marks);
    let mut bolted: HashMap<String, usize> = HashMap::new();
    for j in &joints {
        for &pi in &j.plates {
            if let Some(p) = built.parts.get(pi) {
                *bolted.entry(p.id.clone()).or_insert(0) += 1;
            }
        }
    }
    let mut why: Vec<(String, usize)> = Vec::new();
    fn say(k: &str, why: &mut Vec<(String, usize)>) {
        match why.iter_mut().find(|(w, _)| w == k) {
            Some(e) => e.1 += 1,
            None => why.push((k.to_string(), 1)),
        }
    }
    let mut found: Vec<Step> = Vec::new();
    let mut used: HashSet<String> = HashSet::new();
    let part_of = |i: usize| built.parts.get(i);
    for j in &joints {
        if j.parts.len() != 2 {
            say("members", &mut why);
            continue;
        }
        let parts: Vec<&Part> = j.parts.iter().filter_map(|&i| part_of(i)).collect();
        let plates: Vec<&Part> = j.plates.iter().filter_map(|&i| part_of(i)).collect();
        let jj = J { parts, plates, bolts: j.bolts.clone() };
        let rec = Rec { built, by: &by, profiles, used_ends: &used_ends };
        // a bolt of another joint can run through a flange plate that has no hole for it: samePlate counts the holes
        let ready = |p: &Part, shared: bool| -> bool {
            let Some(m) = p.member.as_deref().and_then(|m| by.get(m)) else { return false };
            m.kind.as_str() == "plate"
                && !carries.contains(m.id.as_str())
                && m.preps.is_empty()
                && (shared || bolted.get(&p.id) == Some(&1))
                && !used.contains(&p.id)
        };
        if jj.plates.len() == 3 && jj.plates.iter().all(|p| ready(p, true)) {
            match rec.try_moment(&jj) {
                Try::Got(step) => {
                    used_ends.insert(step.key.clone());
                    for p in &jj.plates {
                        used.insert(p.id.clone());
                    }
                    found.push(step);
                }
                Try::Misfit => say("fit", &mut why),
                Try::Not => say("plates", &mut why),
            }
            continue;
        }
        if jj.parts.iter().any(|p| kind_of(p) == "brace") {
            match rec.try_brace(&jj, &ready) {
                Try::Got(step) => {
                    used_ends.insert(step.key.clone());
                    found.push(step);
                }
                Try::Misfit => say("fit", &mut why),
                Try::Not => say("brace", &mut why),
            }
            continue;
        }
        let Some(&plate) = jj.plates.first() else {
            say("plates", &mut why);
            continue;
        };
        if jj.plates.len() != 1 || !ready(plate, false) {
            say("plates", &mut why);
            continue;
        }
        let own = plate.attach_to.as_deref().and_then(|a| built.get(a));
        let (Some(own), Some(other)) = (own, jj.parts.iter().find(|p| own.is_none_or(|o| p.id != o.id)).copied()) else {
            say("plates", &mut why);
            continue;
        };
        if !jj.parts.iter().any(|p| p.id == own.id) || rec.mem_of(other).is_none() || rec.mem_of(own).is_none() {
            say("plates", &mut why);
            continue;
        }
        let mut step: Option<Step> = None;
        let mut tried = false;
        match rec.try_tab(&jj, plate, own, other, false) {
            Try::Got(h) => step = h.step,
            Try::Misfit => tried = true,
            Try::Not => {}
        }
        if step.is_none() {
            match rec.try_end(&jj, plate, own, other) {
                Try::Got(s) => step = Some(s),
                Try::Misfit => tried = true,
                Try::Not => {}
            }
        }
        match step {
            Some(s) => {
                if !s.key.is_empty() {
                    used_ends.insert(s.key.clone());
                }
                used.insert(plate.id.clone());
                found.push(s);
            }
            None => say(if tried { "fit" } else { "kind" }, &mut why),
        }
    }
    let mut left: Vec<Left> = why.into_iter().map(|(why, count)| Left { why, count }).collect();
    left.sort_by_key(|a| std::cmp::Reverse(a.count));
    Recognized { found, left }
}

/// `applyJoints(tx, { found })`: in one edit the connections take the place of the loose plates, holes and bolts. Returns the new connections.
pub fn apply_joints(tx: &mut crate::model::Tx, found: &[Step]) -> Vec<crate::js::Res<Value>> {
    let bolts: Vec<&String> = found.iter().flat_map(|s| s.bolts.iter()).collect();
    tx.remove_bolts(Some(&json!(bolts)));
    for s in found {
        for (m, h) in &s.holes {
            tx.remove_hole(Some(&json!(m)), Some(&json!(h)));
        }
    }
    let plates: Vec<&String> = found.iter().flat_map(|s| s.plates.iter()).collect();
    tx.remove_members(Some(&json!(plates)));
    for s in found {
        for e in &s.ends {
            let mut patch = Map::new();
            patch.insert(e.end.clone(), json!(e.point));
            let _ = tx.update_member(Some(&json!(e.member)), Some(&Value::Object(patch)));
        }
    }
    found.iter().map(|s| tx.add_connection(Some(&s.conn))).collect()
}
