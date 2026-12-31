//! build.js — the stored model made into the parts a fabricator gets: members cut back by their connections, the
//! plates, holes, bolts and welds the connections make, stair stringers and treads, footings with their bars, and the
//! problems found on the way. Nothing here is stored.

use crate::connections::{
    Bolt, Draft, Drafts, Made, PlateDraft, WHole, Weld, build_base_plate, build_end_plate, build_gusset, build_mitre, build_shear_tab,
    build_splice,
};
use crate::geom::{Frame, V3, add, dot, frame, mul, sub, to_local, voff_for};
use crate::i18n::{F, t, t0};
use crate::js::num_to_string;
use crate::js::{Obj, Res, or, p3v};
use crate::jv::JStr;
use crate::profiles::{P, get_profile_str};
use crate::rebar::{BarGroup, Footing, Problem, footing_bars, footing_problems};
use crate::stair::{Stair, stair_geometry};
use crate::state::{Conn, Cut, Mem};
use serde_json::Value;
use std::collections::HashMap;

/// `IFC_CLASS[type]`.
pub fn ifc_class(kind: &str) -> Option<&'static str> {
    match kind {
        "beam" => Some("IfcBeam"),
        "column" => Some("IfcColumn"),
        "brace" | "stringer" => Some("IfcMember"),
        "plate" => Some("IfcPlate"),
        _ => None,
    }
}
fn role_key(kind: &str) -> Option<&'static str> {
    match kind {
        "beam" => Some("build.role.beam"),
        "column" => Some("build.role.column"),
        "brace" => Some("build.role.brace"),
        "plate" => Some("build.role.plate"),
        _ => None,
    }
}

/// A hole on a part: x along from the cut start, y across the face.
#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    pub face: crate::jv::JStr,
    pub x: f64,
    pub y: f64,
    pub d: f64,
    pub id: Option<String>,
    /// the connection that made it (one shared copy of its id for all its holes)
    pub conn: Option<std::sync::Arc<str>>,
    /// a countersink (prep.js)
    pub cone: Option<Value>,
    /// a slotted hole (slot.js)
    pub slot: Option<crate::slot::Slot>,
    /// -1, 0 (none) or 1: a tube drilled on one side only
    pub wall: f64,
}
impl Hole {
    pub fn j(&self) -> Value {
        Obj::new()
            .set("face", self.face.as_str())
            .set("x", self.x)
            .set("y", self.y)
            .set("d", self.d)
            .opt("id", self.id.clone())
            .opt("conn", self.conn.as_deref())
            .opt("cone", self.cone.clone())
            .opt("slot", self.slot.map(|q| Obj::new().set("run", q.run).set("a", q.a).done()))
            .opt("wall", if self.wall != 0.0 { Some(self.wall) } else { None })
            .done()
    }
}

/// A cut face of a member end on a mitre plane: `x` along the member = `x0 + ku*u + kv*v` (`geom.js endX`).
#[derive(Clone, Debug)]
pub struct Face {
    pub x0: f64,
    pub ku: f64,
    pub kv: f64,
    /// a saddle cut (saddle.js) is no plane: the other tube's cylinder, and the cut it came from
    pub saddle: Option<SaddleEnd>,
}
/// A saddle-cut end: `{ ...saddleFace, cut }`, `P` measured from the part's start.
#[derive(Clone, Debug)]
pub struct SaddleEnd {
    pub face: crate::saddle::SaddleFace,
    pub cut: crate::saddle::Saddle,
}
impl Face {
    /// A plane face.
    pub fn plane(x0: f64, ku: f64, kv: f64) -> Face {
        Face { x0, ku, kv, saddle: None }
    }
    pub fn j(&self) -> Value {
        let mut o = Obj::new().set("x0", self.x0).set("ku", self.ku).set("kv", self.kv);
        if let Some(s) = &self.saddle {
            o = o.set(
                "saddle",
                Obj::new()
                    .set("R", s.face.r)
                    .set("A", p3v(s.face.a))
                    .set("P", p3v(s.face.p))
                    .set("s", s.face.s)
                    .set(
                        "cut",
                        Obj::new()
                            .set("kind", "saddle")
                            .set("end", s.cut.end.as_str())
                            .set("d", s.cut.d)
                            .set("angle", s.cut.angle)
                            .set("turn", s.cut.turn)
                            .set("offset", s.cut.offset)
                            .set("shift", s.cut.shift)
                            .set("gap", s.cut.gap)
                            .done(),
                    )
                    .done(),
            );
        }
        o.done()
    }
}
/// The cut faces of a member part's ends (`part.endCuts`); a square end is null.
#[derive(Clone, Debug)]
pub struct EndCuts {
    pub start: Option<Face>,
    pub end: Option<Face>,
}
impl EndCuts {
    pub fn j(&self) -> Value {
        Obj::new()
            .set("start", self.start.as_ref().map_or(Value::Null, Face::j))
            .set("end", self.end.as_ref().map_or(Value::Null, Face::j))
            .done()
    }
}

/// A bent plate part: its bends and where they fall (bend.js `layout`).
#[derive(Clone, Debug)]
pub struct PartBends {
    pub list: Vec<crate::bend::Bend>,
    pub layout: crate::bend::Layout,
}
/// What 0.17 parts carry besides their section: a rolled arc, bends, prepared edges, bevels a groove weld cut on the ends.
#[derive(Clone, Debug, Default)]
pub struct Shaped {
    /// a member rolled to an arc (curve.js)
    pub curve: Option<crate::curve::PartCurve>,
    /// a plate bent on a press brake (bend.js)
    pub bends: Option<PartBends>,
    /// prepared edges of a plate (prep.js `cleanPrep` records)
    pub preps: Vec<Value>,
    /// the end faces of a member beveled for a groove weld: `[start, end]`, each `{ kind, angle, depth, double }`
    pub end_bevels: Option<[Option<Value>; 2]>,
    /// a part's own mark family (`hr`, `ld`: guard rails and ladders)
    pub mark_as: Option<String>,
}

/// A part.
#[derive(Clone, Debug)]
pub struct Part {
    pub id: String,
    pub member: Option<String>,
    pub conn: Option<String>,
    pub stair: Option<String>,
    pub kind: crate::jv::JStr,
    pub role: Option<String>,
    pub ifc: Option<&'static str>,
    pub name: Option<crate::jv::JStr>,
    pub profile: P,
    pub profile_name: String,
    pub material: crate::jv::JStr,
    pub frame: Frame,
    pub voff: f64,
    pub length: f64,
    pub start: V3,
    pub end: V3,
    pub position: crate::jv::JStr,
    pub rotation: f64,
    pub phase: f64,
    pub holes: Vec<Hole>,
    pub cuts: Vec<Cut>,
    pub setback: [f64; 2],
    /// member and stair parts carry `endCuts` (null when both ends are square)
    pub end_cuts: Option<EndCuts>,
    pub attach_to: Option<String>,
    /// plates only (`!!p.loose`)
    pub loose: Option<bool>,
    /// a shaped plate's outline (FX.852, 0.14 clipped stiffeners)
    pub outline: Option<Value>,
    /// a built-up main part's assembly mark family (`beam` / `column`, FX.852 `asmAs`)
    pub asm_as: Option<String>,
    pub weight: f64,
    /// the 0.17 shapes: rolled, bent, prepared, beveled ends
    pub shaped: Shaped,
}
impl Part {
    /// `endX(part, end, u, v)`: where a part's end face is along the part at section point (u, v): a saddle cut is no plane, a
    /// square end is at 0 / length, a plane cut is `x0 + ku·u + kv·v`.
    pub fn end_x(&self, end: &str, u: f64, v: f64) -> f64 {
        let c = self.end_cuts.as_ref().and_then(|e| if end == "start" { e.start.as_ref() } else { e.end.as_ref() });
        match c {
            None => {
                if end == "start" {
                    0.0
                } else {
                    self.length
                }
            }
            Some(f) => match &f.saddle {
                Some(s) => crate::saddle::saddle_x(&s.face, u, v),
                None => f.x0 + f.ku * u + f.kv * v,
            },
        }
    }
    /// `cutLength(part)`: the length a part is cut to: a rolled one by its developed length.
    pub fn cut_length(&self) -> f64 {
        crate::curve::cut_length(self.length, self.shaped.curve.as_ref())
    }
}

/// A build problem.
#[derive(Clone, Debug)]
pub struct BProblem {
    pub r#ref: Option<String>,
    pub text: String,
    pub hard: Option<bool>,
}
impl BProblem {
    pub fn j(&self) -> Value {
        Obj::new().set("ref", self.r#ref.clone()).set("text", self.text.as_str()).opt("hard", self.hard).done()
    }
}

/// A footing with its bars and checks.
#[derive(Clone, Debug)]
pub struct BuiltFooting {
    pub f: Footing,
    pub bars: Vec<BarGroup>,
    pub problems: Vec<Problem>,
}

/// `build(state)`.
#[derive(Clone, Debug, Default)]
pub struct Built {
    pub parts: Vec<Part>,
    pub by_id: HashMap<String, usize, cc_m3d::omap::FxBuild>,
    pub bolts: Vec<Bolt>,
    pub welds: Vec<Weld>,
    pub footings: Vec<BuiltFooting>,
    pub problems: Vec<BProblem>,
    /// what each connection generator reports (`build` → `infos`)
    pub infos: Vec<(String, Value)>,
}
impl Built {
    pub fn get(&self, id: &str) -> Option<&Part> {
        self.by_id.get(id).and_then(|&i| self.parts.get(i))
    }
}

/// V8's message for `null.name`.
fn null_name() -> String {
    "Cannot read properties of null (reading 'name')".into()
}

/// `build(state)` as 0.16 made it: no shared bolts, no hole-on-missing-face check and no AISC bolt limits (what the 0.16 oracle tests pin).
pub fn build(state: &crate::store::State) -> Res<Built> {
    build_with(state, false)
}
/// `build(state)` of 0.17.0: two connections back to back on one web share their bolts, a hole on a face the section does not have is
/// reported, and the AISC bolt spacing and edge limits are checked where AISC applies.
pub fn build_017(state: &crate::store::State) -> Res<Built> {
    build_with(state, true)
}
const SAME: f64 = 0.1;
/// `shareBolts(bolts, problems)`: two connections back to back on one web (a beam each side of a column or a girder) share their bolts: one
/// bolt goes through both plates. The first is kept, its grip and length taken over both (`also`: the other connection); the other goes.
/// Bolts of another size or grade are left as they are.
pub fn share_bolts(mut bolts: Vec<Bolt>, problems: &mut Vec<BProblem>) -> Vec<Bolt> {
    let mut told: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut at: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    let mut order: Vec<[i64; 3]> = Vec::new();
    let cell = |p: V3| -> [i64; 3] { p.map(|v| (v / 300.0).floor() as i64) };
    for (i, b) in bolts.iter().enumerate() {
        if b.conn.is_some() && b.kind == "BOLT" {
            let k = cell(b.head);
            if !at.contains_key(&k) {
                order.push(k);
            }
            at.entry(k).or_default().push(i);
        }
    }
    let mut gone: std::collections::HashSet<usize> = std::collections::HashSet::new();
    if at.is_empty() {
        return bolts;
    }
    for i in 0..bolts.len() {
        let Some(b) = bolts.get(i).cloned() else { continue };
        if b.conn.is_none() || b.kind != "BOLT" || gone.contains(&i) {
            continue;
        }
        let [x, y, z] = cell(b.head);
        let mut near: Vec<usize> = Vec::new();
        for p in -1..=1 {
            for q in -1..=1 {
                for s in -1..=1 {
                    if let Some(l) = at.get(&[x + p, y + q, z + s]) {
                        near.extend(l.iter().copied());
                    }
                }
            }
        }
        for j in near {
            let Some(q) = bolts.get(j) else { continue };
            if j <= i || gone.contains(&j) || q.conn == b.conn || q.d != b.d || q.grade != b.grade || dot(b.axis, q.axis) > -0.999 {
                continue;
            }
            let d = sub(q.head, b.head);
            let s = dot(d, b.axis);
            let off = crate::geom::len(sub(d, mul(b.axis, s)));
            let (bc, qc) = (b.conn.clone().unwrap_or_default(), q.conn.clone().unwrap_or_default());
            if off > 0.5 && off < 2.4 * b.d && s >= 0.0 && s <= b.length + q.length && !told.contains(&format!("{bc}{qc}")) {
                told.insert(format!("{bc}{qc}"));
                problems.push(BProblem {
                    r#ref: b.conn.clone(),
                    text: t("build.warn.bolts-across", &[("e", F::from(num_to_string(crate::js::round(off * 10.0) / 10.0)))]),
                    hard: None,
                });
            }
            if s <= crate::js::max(b.grip, q.grip) || s >= b.grip + q.grip || off > SAME {
                continue;
            }
            let also = q.conn.clone();
            if let Some(slot) = bolts.get_mut(i) {
                *slot = Bolt { grip: s, length: ((s + b.length - b.grip) / 5.0 - 1e-9).ceil() * 5.0, also, shop: false, ..b.clone() };
            }
            gone.insert(j);
            break;
        }
    }
    if gone.is_empty() {
        return bolts;
    }
    bolts.into_iter().enumerate().filter(|(i, _)| !gone.contains(i)).map(|(_, b)| b).collect()
}

fn build_with(state: &crate::store::State, v017: bool) -> Res<Built> {
    let custom = crate::js::arr(state.get("profiles"));
    let members = crate::state::members(state);
    let conns = crate::state::conns(state);
    let mut problems = Vec::new();
    let mut drafts = Drafts::default();
    drafts.list.reserve(members.len());
    drafts.by.reserve(members.len());
    for m in members {
        let Some(profile) = get_profile_str(&m.profile, custom) else {
            problems.push(BProblem {
                r#ref: Some(m.id.clone()),
                text: t("build.err.profile", &[("name", F::from(m.profile.as_str()))]),
                hard: None,
            });
            continue;
        };
        let f = frame(m.start, m.end, m.rotation);
        let voff = voff_for(&m.position, profile.depth);
        drafts.insert(Draft {
            m,
            profile,
            frame: f,
            voff,
            setback: [0.0, 0.0],
            plane: [None, None],
            bevels: [None, None],
            cuts: Vec::new(),
        });
    }
    let mut plates: Vec<(PlateDraft, String)> = Vec::new();
    let mut world_holes: Vec<(WHole, std::sync::Arc<str>)> = Vec::new();
    let mut bolts: Vec<Bolt> = Vec::new();
    let mut welds: Vec<Weld> = Vec::new();
    // each connection is made from the drafts alone (in parallel on the desktop), then applied in order
    let design =
        state.get("analysis").and_then(|a| a.get("design")).and_then(|d| d.get("code")).and_then(Value::as_str).map(str::to_string);
    let made: Vec<Made> = crate::js::par_map(&conns, |c| {
        // 0.17: under AISC the finished parts are checked against the AISC limits (bolt_limits) instead of the EN minimums
        let code = if v017 {
            let grade = {
                let g = c.pv("fpGrade");
                if g.is_empty() || !crate::js::truthy(c.params.get("fpGrade")) { c.pv("grade") } else { g }
            };
            crate::bolt_limits::bolt_code(design.as_deref(), &grade, &c.pv("boltClass"))
        } else {
            crate::bolt_limits::Code::En
        };
        crate::bolt_limits::under_code(code, || match c.kind.as_str() {
            "endplate" if v017 => crate::conn_build::build_end_plate_017(c, &drafts),
            "sheartab" if v017 => crate::conn_build::build_shear_tab_017(c, &drafts),
            "clipangle" if v017 => crate::conn_build::build_clip_angles(c, &drafts),
            "moment" if v017 => crate::conn_build::build_moment(c, &drafts),
            "endplate" => build_end_plate(c, &drafts),
            "sheartab" => build_shear_tab(c, &drafts),
            "baseplate" => build_base_plate(c, &drafts),
            "splice" => build_splice(c, &drafts),
            "gusset" if v017 => crate::conn_build::build_gusset_017(c, &drafts, &conns),
            "gusset" => build_gusset(c, &drafts, &conns),
            "mitre" => build_mitre(c, &drafts),
            "purlin" if v017 => crate::conn_build::build_purlin_cleat(c, c.purlin.as_deref().unwrap_or(""), &drafts),
            _ => Made { built: false, problems: vec![t0("build.err.connection")], ..Made::default() },
        })
    });
    // room for what the connections made, at once
    let total = |f: fn(&Made) -> usize| made.iter().filter(|r| r.built).map(f).sum::<usize>();
    plates.reserve(total(|r| r.plates.len()));
    world_holes.reserve(total(|r| r.holes.len()));
    bolts.reserve(total(|r| r.bolts.len()));
    welds.reserve(total(|r| r.welds.len()));
    let mut out = Built::default();
    let mut spent = Vec::with_capacity(made.len());
    for (c, mut r) in conns.iter().zip(made) {
        for text in &r.problems {
            problems.push(BProblem { r#ref: Some(c.id.clone()), text: text.clone(), hard: Some(!r.built) });
        }
        if v017 && r.welds.iter().any(|w| w.pending) {
            problems.push(BProblem { r#ref: Some(c.id.clone()), text: t0("conn.warn.weld-pending"), hard: Some(false) });
        }
        if let Some(info) = r.info.clone() {
            out.infos.push((c.id.clone(), info));
        }
        if !r.built {
            spent.push(r);
            continue;
        }
        for s in &r.setbacks {
            if let Some(d) = drafts.get_mut(&s.member) {
                let i = if s.end == "start" { 0 } else { 1 };
                if let Some(slot) = d.setback.get_mut(i) {
                    *slot = crate::js::max(*slot, s.by);
                }
            }
        }
        for pl in r.planes.drain(..) {
            if let Some(d) = drafts.get_mut(&pl.member) {
                let i = if pl.end == "start" { 0 } else { 1 };
                if let Some(slot) = d.plane.get_mut(i) {
                    *slot = Some(pl);
                }
            }
        }
        for mc in r.cuts.drain(..) {
            if let Some(d) = drafts.get_mut(&mc.member)
                && !d.m.cuts.iter().any(|x| x.kind == mc.cut.kind && x.end == mc.cut.end && x.side == mc.cut.side)
            {
                d.cuts.push(mc.cut);
            }
        }
        for g in r.bevels.drain(..) {
            if let Some(d) = drafts.get_mut(&g.member) {
                let i = if g.end == "start" { 0 } else { 1 };
                if let Some(slot) = d.bevels.get_mut(i) {
                    *slot = Some(g.groove);
                }
            }
        }
        for p in r.plates.drain(..) {
            plates.push((p, c.id.clone()));
        }
        if !r.holes.is_empty() {
            // one copy of the connection's id for all its holes
            let cid: std::sync::Arc<str> = std::sync::Arc::from(c.id.as_str());
            for h in r.holes.drain(..) {
                world_holes.push((h, cid.clone()));
            }
        }
        let phase = drafts.get(c.main_of()).map_or(1.0, |d| d.m.phase1());
        for mut b in r.bolts.drain(..) {
            b.phase = phase;
            bolts.push(b);
        }
        welds.append(&mut r.welds);
        spent.push(r);
    }
    drop(spent);
    if v017 {
        bolts = share_bolts(bolts, &mut problems);
    }

    out.parts.reserve(drafts.list.len().saturating_add(plates.len()));
    out.by_id.reserve(drafts.list.len().saturating_add(plates.len()));
    let finish = |out: &mut Built, part: Part| {
        out.by_id.insert(part.id.clone(), out.parts.len());
        out.parts.push(part);
    };
    for d in &drafts.list {
        let l0 = d.frame.len;
        let mut a = d.setback[0];
        let mut b = l0 - d.setback[1];
        let w2 = d.profile.width / 2.0;
        let h2 = d.profile.depth / 2.0;
        let box_ = [[-w2, -h2], [w2, -h2], [w2, h2], [-w2, h2]];
        let mut faces: [Option<Face>; 2] = [None, None];
        for (i, end) in ["start", "end"].iter().enumerate() {
            let pl = d.plane[i].as_ref();
            // an end cut plumb or at an angle (geom.js cutFace), or a saddle (saddle.js), where no connection cut a plane
            let cut_here =
                if pl.is_none() && d.m.curve.is_none() { d.m.cuts.iter().find(|c| c.is_end_cut() && c.end == *end) } else { None };
            let sad = cut_here.filter(|c| c.kind == "saddle");
            let own = if sad.is_some() { None } else { cut_here };
            if let Some(sc) = sad {
                if d.profile.kind != "CHS" {
                    problems.push(BProblem { r#ref: Some(d.m.id.clone()), text: t0("build.err.saddle-round"), hard: None });
                } else if let Some(cut) = &sc.saddle {
                    let sf = crate::saddle::saddle_face(cut, if i == 0 { a } else { b });
                    let xs: Vec<f64> = d.profile.loops.iter().flatten().map(|q| crate::saddle::saddle_x(&sf, q[0], q[1])).collect();
                    if cut.d + 2.0 * cut.gap < d.profile.depth - 1e-6 {
                        problems.push(BProblem {
                            r#ref: Some(d.m.id.clone()),
                            text: t(
                                "build.warn.saddle-wider",
                                &[
                                    ("d", F::from(num_to_string(crate::js::round(d.profile.depth)))),
                                    ("on", F::from(num_to_string(crate::js::round(cut.d)))),
                                ],
                            ),
                            hard: None,
                        });
                    }
                    if d.profile.loops.first().is_some_and(|l| l.iter().any(|q| crate::saddle::saddle_misses(&sf, q[0], q[1]))) {
                        problems.push(BProblem { r#ref: Some(d.m.id.clone()), text: t0("build.warn.saddle-miss"), hard: None });
                    }
                    if i == 0 {
                        a = crate::js::min_of(xs);
                    } else {
                        b = crate::js::max_of(xs);
                    }
                    let c = if i == 0 { a } else { b };
                    faces[i] = Some(Face { x0: c, ku: 0.0, kv: 0.0, saddle: Some(SaddleEnd { face: sf, cut: cut.clone() }) });
                }
            }
            if let Some(oc) = own {
                if i == 0 {
                    a += oc.back;
                } else {
                    b -= oc.back;
                }
                let rec = serde_json::json!({ "kind": oc.kind, "end": oc.end, "web": oc.web, "flange": oc.flange, "back": 0 });
                faces[i] = crate::geom::cut_face(&rec, &d.frame, d.profile.width, d.profile.depth, if i == 0 { a } else { b })
                    .map(|c| Face::plane(c.c, c.ku, c.kv));
            }
            let Some(pl) = pl else { continue };
            let nx = dot(pl.n, d.frame.x);
            if if *end == "start" { nx > -0.1 } else { nx < 0.1 } {
                problems.push(BProblem { r#ref: Some(d.m.id.clone()), text: t0("build.err.cut-plane"), hard: Some(true) });
                continue;
            }
            let c = (dot(pl.n, sub(pl.p, d.frame.o)) - d.voff * dot(pl.n, d.frame.v)) / nx;
            let ku = -dot(pl.n, d.frame.u) / nx;
            let kv = -dot(pl.n, d.frame.v) / nx;
            let xs: Vec<f64> = box_.iter().map(|&[u, v]| c + ku * u + kv * v).collect();
            if *end == "start" {
                a = crate::js::min_of(xs);
            } else {
                b = crate::js::max_of(xs);
            }
            faces[i] = Some(Face::plane(c, ku, kv));
        }
        if b - a < 1.0 {
            problems.push(BProblem { r#ref: Some(d.m.id.clone()), text: t0("build.err.cut-to-nothing"), hard: Some(true) });
            continue;
        }
        let o = add(d.frame.o, mul(d.frame.x, a));
        let f = Frame { o, len: b - a, ..d.frame };
        // faces are kept from the part's start: x0 = c - a (a saddle's P moves the same way)
        let from_start = |fc: &Option<Face>| -> Option<Face> {
            fc.as_ref().map(|q| Face {
                x0: q.x0 - a,
                ku: q.ku,
                kv: q.kv,
                saddle: q.saddle.as_ref().map(|s| SaddleEnd {
                    face: crate::saddle::SaddleFace { p: [s.face.p[0] - a, s.face.p[1], s.face.p[2]], ..s.face },
                    cut: s.cut.clone(),
                }),
            })
        };
        let end_cuts = if faces[0].is_some() || faces[1].is_some() {
            Some(EndCuts { start: from_start(&faces[0]), end: from_start(&faces[1]) })
        } else {
            None
        };
        let m: &Mem = &d.m;
        finish(
            &mut out,
            Part {
                id: m.id.clone(),
                member: Some(m.id.clone()),
                conn: None,
                stair: None,
                kind: m.kind.clone(),
                role: role_key(&m.kind).map(t0),
                ifc: ifc_class(&m.kind),
                name: Some(m.name.clone()),
                profile: d.profile.clone(),
                profile_name: d.profile.name.clone(),
                material: m.material.clone(),
                frame: f,
                voff: d.voff,
                length: f.len,
                start: o,
                end: add(o, mul(f.x, f.len)),
                position: m.position.clone(),
                rotation: m.rotation,
                phase: m.phase1(),
                holes: m
                    .holes
                    .iter()
                    .map(|h| Hole {
                        face: crate::jv::JStr::new(&h.face),
                        x: h.x,
                        y: h.y,
                        d: h.d,
                        id: h.id.clone(),
                        conn: None,
                        cone: h.cone.clone(),
                        slot: h.slot,
                        wall: h.wall,
                    })
                    .collect(),
                cuts: m
                    .cuts
                    .iter()
                    .filter(|c| !c.is_end_cut())
                    .cloned()
                    .chain(d.cuts.iter().cloned().map(|c| Cut { conn: true, ..c }))
                    .collect(),
                setback: d.setback,
                end_cuts,
                attach_to: m.attach.clone(),
                loose: None,
                outline: m.outline.clone(),
                asm_as: m.asm_as.as_ref().map(|v| v.to_string()).filter(|s| !s.is_empty()),
                weight: 0.0,
                shaped: Shaped {
                    curve: crate::curve::part_curve(m.curve.as_ref(), l0, a, f.len),
                    bends: if m.bends.is_empty() || d.profile.kind != "PL" {
                        None
                    } else {
                        Some(PartBends { list: m.bends.clone(), layout: crate::bend::layout(&m.bends, d.profile.t(), a) })
                    },
                    preps: m.preps.clone(),
                    end_bevels: if d.bevels[0].is_some() || d.bevels[1].is_some() { Some(d.bevels.clone()) } else { None },
                    mark_as: None,
                },
            },
        );
    }
    // FX.852: the fillets of parts welded on by hand or by a built-up member
    for d in &drafts.list {
        let (Some(w), Some(at)) = (d.m.weld, d.m.attach.as_deref()) else { continue };
        if !(w > 0.0) {
            continue;
        }
        let (Some(&si), Some(&ai)) = (out.by_id.get(d.m.id.as_str()), out.by_id.get(at)) else { continue };
        let _ = ai;
        welds.push(Weld {
            conn: None,
            stair: None,
            kind: "fillet",
            size: w,
            between: [at.to_string(), d.m.id.to_string()],
            length: out.parts.get(si).map_or(f64::NAN, |q| q.length),
            r#where: t0("build.weld.both-sides"),
            all_round: false,
            open: false,
            both: false,
            groove: None,
            x: crate::connections::WeldX::default(),
            pending: false,
        });
    }
    for (p, cid) in &plates {
        let profile = get_profile_str(&p.profile_name, custom).ok_or_else(null_name)?;
        let f = frame(p.start, p.end, p.rotation);
        let phase = p.attach_to.as_deref().and_then(|a| drafts.get(Some(a))).map_or(1.0, |d| d.m.phase1());
        finish(
            &mut out,
            Part {
                id: p.key.clone(),
                member: None,
                conn: Some(cid.clone()),
                stair: None,
                kind: p.kind.map_or_else(|| "plate".into(), |k| k.0.into()),
                role: Some(p.role.clone()),
                ifc: Some(p.kind.map_or("IfcPlate", |k| k.1)),
                name: Some(JStr::new(&p.role)),
                profile_name: profile.name.clone(),
                profile,
                material: JStr::new(&p.material),
                frame: f,
                voff: 0.0,
                length: f.len,
                start: p.start,
                end: p.end,
                position: "middle".into(),
                rotation: p.rotation,
                phase,
                holes: vec![],
                cuts: vec![],
                setback: [0.0, 0.0],
                end_cuts: None,
                attach_to: p.attach_to.clone(),
                loose: Some(p.loose),
                outline: p.outline.clone(),
                asm_as: None,
                weight: 0.0,
                shaped: Shaped { preps: p.preps.clone(), ..Shaped::default() },
            },
        );
    }
    for b in crate::js::arr(state.get("bolts")) {
        bolts.push(Bolt {
            conn: None,
            loose: Some(crate::js::s(b.get("id")).to_string()),
            d: crate::js::f(b.get("d")),
            length: crate::js::f(b.get("length")),
            grip: 0.0,
            grade: crate::js::s(b.get("grade")).to_string(),
            head: crate::js::p3_of(b.get("head")),
            axis: crate::js::p3_of(b.get("axis")),
            kind: crate::js::s(b.get("kind")).to_string(),
            phase: or(crate::js::f(b.get("phase")), 1.0),
            also: None,
            shop: false,
        });
    }
    for sv in crate::js::arr(state.get("stairs")) {
        if crate::js::truthy(sv.get("gen")) {
            build_gen_stair(sv, custom, &mut out, &mut problems, &mut welds)?;
            continue;
        }
        let st = Stair::from_value(sv);
        let g = stair_geometry(&st, &|name: &str| get_profile_str(name, custom));
        for pr in &g.problems {
            problems.push(BProblem { r#ref: Some(st.id.clone()), text: t(pr.text, &pr.fills), hard: Some(pr.code == "stringer") });
        }
        if g.problems.iter().any(|pr| pr.code == "stringer") {
            continue;
        }
        for q in &g.parts {
            let profile = get_profile_str(&q.profile_name, custom).ok_or_else(null_name)?;
            let f = frame(q.start, q.end, q.rotation);
            finish(
                &mut out,
                Part {
                    id: format!("{}.{}", st.id, q.key),
                    member: None,
                    conn: None,
                    stair: Some(st.id.clone()),
                    kind: q.kind.into(),
                    role: Some(q.role.clone()),
                    ifc: Some(if q.kind == "stringer" { "IfcMember" } else { "IfcPlate" }),
                    name: Some(JStr::new(&q.role)),
                    profile_name: profile.name.clone(),
                    profile,
                    material: JStr::new(&q.material),
                    frame: f,
                    voff: 0.0,
                    length: f.len,
                    start: q.start,
                    end: q.end,
                    position: "middle".into(),
                    rotation: q.rotation,
                    phase: st.phase,
                    holes: vec![],
                    cuts: vec![],
                    setback: [0.0, 0.0],
                    end_cuts: None,
                    attach_to: q.attach_to.as_ref().map(|a| format!("{}.{}", st.id, a)),
                    loose: None,
                    outline: None,
                    asm_as: None,
                    weight: 0.0,
                    shaped: Shaped::default(),
                },
            );
        }
        for w in &g.welds {
            welds.push(Weld {
                conn: None,
                stair: Some(st.id.clone()),
                kind: "fillet",
                size: w.size,
                between: [format!("{}.{}", st.id, w.between[0]), format!("{}.{}", st.id, w.between[1])],
                length: w.length,
                r#where: w.r#where.clone(),
                all_round: false,
                open: false,
                both: false,
                groove: None,
                x: crate::connections::WeldX::default(),
                pending: false,
            });
        }
    }
    // each part's holes made room for at once
    let at: Vec<Option<usize>> = world_holes.iter().map(|(h, _)| out.by_id.get(&h.target).copied()).collect();
    let mut more = vec![0usize; out.parts.len()];
    for i in at.iter().flatten() {
        if let Some(n) = more.get_mut(*i) {
            *n = n.saturating_add(1);
        }
    }
    for (p, n) in out.parts.iter_mut().zip(&more) {
        p.holes.reserve(*n);
    }
    for ((h, cid), i) in world_holes.iter().zip(&at) {
        let Some(i) = *i else { continue };
        let Some(part) = out.parts.get_mut(i) else { continue };
        let l = to_local(&part.frame, h.world, part.voff);
        let y = if h.face == "web" { l.v } else { l.u };
        // 0.17: the connection on the other side of the web drilled it already: one hole
        if v017
            && part.holes.iter().any(|q| {
                q.conn.as_deref().is_some_and(|qc| qc != cid.as_ref())
                    && q.face.as_str() == h.face
                    && q.d == h.d
                    && q.wall == 0.0
                    && h.wall.is_none()
                    && (q.x - l.x).abs() < SAME
                    && (q.y - y).abs() < SAME
            })
        {
            continue;
        }
        // a connection says the way a slot runs in the model
        let slot = h.slot.and_then(|(run, dir)| {
            let along = if h.face == "web" { part.frame.v } else { part.frame.u };
            let rec = serde_json::json!({ "run": run, "a": crate::js::atan2(dot(dir, along), dot(dir, part.frame.x)) * 180.0 / std::f64::consts::PI });
            crate::slot::clean_slot(Some(&rec))
        });
        part.holes.push(Hole {
            face: crate::jv::JStr::S(h.face),
            x: l.x,
            y,
            d: h.d,
            id: None,
            conn: Some(cid.clone()),
            cone: None,
            slot,
            wall: h.wall.map_or(0.0, |w| if dot(w, part.frame.u) < 0.0 { -1.0 } else { 1.0 }),
        });
    }
    for p in &mut out.parts {
        p.holes.sort_by(|a, b| {
            let c = a.x - b.x;
            crate::js::ord(if c == 0.0 || c.is_nan() { a.y - b.y } else { c })
        });
        p.weight = match &p.outline {
            Some(o) => crate::plate_shape::outline_area(o) * p.profile.t() * crate::sections::STEEL_DENSITY * 1e-9,
            None => p.profile.mass * p.cut_length() / 1000.0,
        };
        for h in &p.holes {
            if h.x < -0.5 || h.x > p.length + 0.5 {
                let label = format!("{} {}", p.role.as_deref().unwrap_or("undefined"), p.name.as_deref().unwrap_or(""));
                problems.push(BProblem {
                    r#ref: p.member.clone().or_else(|| p.conn.clone()).or_else(|| p.stair.clone()),
                    text: t("build.err.hole-off", &[("part", F::from(label))]),
                    hard: None,
                });
            }
        }
        if v017
            && p.member.is_some()
            && p.holes.iter().any(|h| h.conn.is_none() && crate::profiles::misses_steel(&p.profile, h.face.as_str()))
        {
            let label = format!("{} {}", p.role.as_deref().unwrap_or("undefined"), p.name.as_deref().unwrap_or(""));
            problems.push(BProblem {
                r#ref: p.member.clone(),
                text: t("build.err.hole-face", &[("part", F::from(label)), ("profile", F::from(p.profile_name.clone()))]),
                hard: None,
            });
        }
    }
    for fv in state.list("footings") {
        let f = Footing::from_value(fv);
        let bars = footing_bars(&f);
        let probs = footing_problems(&f);
        for pr in &probs {
            problems.push(BProblem { r#ref: Some(f.id.clone()), text: pr.text.clone(), hard: None });
        }
        out.footings.push(BuiltFooting { f, bars, problems: probs });
    }
    out.bolts = bolts;
    out.welds = welds;
    out.problems = problems;
    if v017 {
        for (r, text) in bolt_limits_of(state, &out) {
            out.problems.push(BProblem { r#ref: r, text, hard: None });
        }
    }
    Ok(out)
}

/// `boltLimits(state, { parts, bolts })`: the AISC bolt spacing and edge notes of a built model.
fn bolt_limits_of(state: &crate::store::State, b: &Built) -> Vec<(Option<String>, String)> {
    use crate::bolt_limits::{LimBolt, LimHole, LimPart};
    let design =
        state.get("analysis").and_then(|a| a.get("design")).and_then(|d| d.get("code")).and_then(Value::as_str).map(str::to_string);
    let classes: HashMap<String, String> = crate::state::conns(state)
        .iter()
        .map(|c| (c.id.clone(), c.params.get("boltClass").and_then(crate::jv::Jsv::js_str).unwrap_or("").to_string()))
        .collect();
    let lim: Vec<LimPart> = b
        .parts
        .iter()
        .map(|p| LimPart {
            part: p,
            holes: p
                .holes
                .iter()
                .map(|h| LimHole {
                    face: h.face.as_str().to_string(),
                    x: h.x,
                    y: h.y,
                    d: h.d,
                    slot: h.slot,
                    conn: h.conn.as_deref().map(str::to_string),
                })
                .collect(),
            curve: p.shaped.curve.is_some(),
            bends: p.shaped.bends.is_some(),
        })
        .collect();
    let bolts: Vec<LimBolt> = b
        .bolts
        .iter()
        .map(|x| LimBolt {
            conn: x.conn.clone(),
            stair: None,
            d: x.d,
            length: x.length,
            grade: x.grade.clone(),
            head: x.head,
            axis: x.axis,
            kind: x.kind.clone(),
        })
        .collect();
    crate::bolt_limits::bolt_limits(design.as_deref(), &|c: &str| classes.get(c).cloned().unwrap_or_default(), &bolts, &lim)
}

fn fills_f(v: Option<&Value>) -> Vec<(String, F)> {
    v.and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .map(|(k, x)| {
                    (
                        k.clone(),
                        match x {
                            Value::Number(n) => F::N(n.as_f64().unwrap_or(f64::NAN)),
                            Value::String(s) => F::S(s.clone()),
                            _ => F::S(crate::js::to_js_string(x)),
                        },
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A generator stair (0.10 SU.1814c): `steelstair.js build`, turned into parts and welds the way build.js does.
fn build_gen_stair(sv: &Value, custom: &[Value], out: &mut Built, problems: &mut Vec<BProblem>, welds: &mut Vec<Weld>) -> Res<()> {
    let st_id = crate::js::string_of(sv.get("id"));
    let g = crate::steelstair::build(sv, &|name: &str| get_profile_str(name, custom).map(|p| crate::profiles::profile_json(&p, true)));
    for pr in crate::js::arr(g.get("problems")) {
        let code = crate::js::s(pr.get("code")).to_string();
        let key = format!("stair.gen.prob.{code}");
        let fs = fills_f(pr.get("fills"));
        let vars: Vec<(&str, F)> = fs.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        problems.push(BProblem { r#ref: Some(st_id.clone()), text: t(&key, &vars), hard: Some(code == "stringer") });
    }
    if crate::js::arr(g.get("problems")).iter().any(|pr| crate::js::s(pr.get("code")) == "stringer") {
        return Ok(());
    }
    let phase = or(crate::js::f(sv.get("phase")), 1.0);
    for q in crate::js::arr(g.get("parts")) {
        let qkey = crate::js::s(q.get("key")).to_string();
        let pname = crate::js::s(q.get("profileName")).to_string();
        let Some(qprof) = get_profile_str(&pname, custom) else {
            problems.push(BProblem {
                r#ref: Some(st_id.clone()),
                text: t("stair.gen.prob.section", &[("name", F::S(pname.clone()))]),
                hard: Some(true),
            });
            continue;
        };
        let qtype = crate::js::s(q.get("type")).to_string();
        let qrole = crate::js::string_of(q.get("role"));
        let start = crate::js::p3_of(q.get("start"));
        let end = crate::js::p3_of(q.get("end"));
        let rot = crate::js::f(q.get("rotation"));
        let mut f = frame(start, end, rot);
        let mut a0 = 0.0f64;
        let mut end_cuts: Option<EndCuts> = None;
        let mut start_p = start;
        let mut end_p = end;
        if let Some(planes) = q.get("planes").filter(|v| v.is_object()) {
            let turned = (rot % 180.0).abs() == 90.0;
            let w2 = if turned { qprof.depth } else { qprof.width } / 2.0;
            let h2 = if turned { qprof.width } else { qprof.depth } / 2.0;
            let box_ = [[-w2, -h2], [w2, -h2], [w2, h2], [-w2, h2]];
            let mut faces: [Option<(f64, f64, f64)>; 2] = [None, None];
            let (mut a, mut b) = (0.0f64, f.len);
            let mut bad = false;
            for (i, e) in ["start", "end"].iter().enumerate() {
                let Some(pl) = planes.get(*e) else { continue };
                let n = crate::js::p3_of(pl.get("n"));
                let p = crate::js::p3_of(pl.get("p"));
                let nx = dot(n, f.x);
                if if *e == "start" { nx > -0.1 } else { nx < 0.1 } {
                    problems.push(BProblem { r#ref: Some(st_id.clone()), text: t0("build.err.cut-plane"), hard: Some(true) });
                    bad = true;
                    continue;
                }
                let c = dot(n, sub(p, f.o)) / nx;
                let ku = -dot(n, f.u) / nx;
                let kv = -dot(n, f.v) / nx;
                let xs: Vec<f64> = box_.iter().map(|&[u, v]| c + ku * u + kv * v).collect();
                if *e == "start" {
                    a = crate::js::min_of(xs);
                } else {
                    b = crate::js::max_of(xs);
                }
                faces[i] = Some((c, ku, kv));
            }
            if !bad && b - a >= 1.0 {
                a0 = a;
                start_p = add(f.o, mul(f.x, a));
                end_p = add(start_p, mul(f.x, b - a));
                end_cuts = if faces[0].is_some() || faces[1].is_some() {
                    Some(EndCuts {
                        start: faces[0].map(|(c, ku, kv)| Face::plane(c - a, ku, kv)),
                        end: faces[1].map(|(c, ku, kv)| Face::plane(c - a, ku, kv)),
                    })
                } else {
                    None
                };
                f = Frame { o: start_p, len: b - a, ..f };
            }
        }
        let holes: Vec<Hole> = crate::js::arr(q.get("holes"))
            .iter()
            .map(|h| Hole {
                face: JStr::new(crate::js::s(h.get("face"))),
                x: crate::js::f(h.get("x")) - a0,
                y: crate::js::f(h.get("y")),
                d: crate::js::f(h.get("d")),
                id: None,
                conn: None,
                cone: None,
                slot: None,
                wall: 0.0,
            })
            .collect();
        let ifc = if qtype == "stringer" {
            "IfcMember"
        } else if qtype == "column" {
            "IfcColumn"
        } else {
            "IfcPlate"
        };
        let attach = q.get("attachTo").filter(|v| !v.is_null()).map(|v| format!("{st_id}.{}", crate::js::to_js_string(v)));
        let id = format!("{st_id}.{qkey}");
        let profile_name = qprof.name.clone();
        out.by_id.insert(id.clone(), out.parts.len());
        out.parts.push(Part {
            id,
            member: None,
            conn: None,
            stair: Some(st_id.clone()),
            kind: JStr::new(&qtype),
            role: Some(qrole.clone()),
            ifc: Some(ifc),
            name: Some(JStr::new(&qrole)),
            profile: qprof,
            profile_name,
            material: JStr::new(crate::js::s(q.get("material"))),
            frame: f,
            voff: 0.0,
            length: f.len,
            start: start_p,
            end: end_p,
            position: "middle".into(),
            rotation: rot,
            phase,
            holes,
            cuts: vec![],
            setback: [0.0, 0.0],
            end_cuts,
            attach_to: attach,
            loose: None,
            outline: None,
            asm_as: None,
            weight: 0.0,
            shaped: Shaped::default(),
        });
    }
    for w in crate::js::arr(g.get("welds")) {
        let between = crate::js::arr(w.get("between"));
        let (Some(b0), Some(b1)) = (between.first().and_then(Value::as_str), between.get(1).and_then(Value::as_str)) else { continue };
        welds.push(Weld {
            conn: None,
            stair: Some(st_id.clone()),
            kind: "fillet",
            size: crate::js::f(w.get("size")),
            between: [format!("{st_id}.{b0}"), format!("{st_id}.{b1}")],
            length: crate::js::f(w.get("length")),
            r#where: crate::js::string_of(w.get("where")),
            all_round: false,
            open: false,
            both: false,
            groove: None,
            x: crate::connections::WeldX::default(),
            pending: false,
        });
    }
    Ok(())
}

/// The JSON of a frame.
pub fn frame_json(f: &Frame) -> Value {
    Obj::new().set("o", p3v(f.o)).set("x", p3v(f.x)).set("u", p3v(f.u)).set("v", p3v(f.v)).set("len", f.len).done()
}
/// The JSON of a part (the profile by name: the record itself is checked by the profile cases).
pub fn part_json(p: &Part) -> Value {
    let mut o = Obj::new()
        .set("id", p.id.as_str())
        .set("member", p.member.clone())
        .set("conn", p.conn.clone())
        .opt("stair", p.stair.clone())
        .set("type", p.kind.as_str())
        .opt("role", p.role.clone())
        .opt("ifc", p.ifc)
        .opt("name", p.name.clone())
        .set("profile", p.profile.name.as_str())
        .set("profileName", p.profile_name.as_str())
        .set("material", p.material.as_str())
        .set("frame", frame_json(&p.frame))
        .set("voff", p.voff)
        .set("length", p.length)
        .set("start", p3v(p.start))
        .set("end", p3v(p.end))
        .set("position", p.position.as_str())
        .set("rotation", p.rotation)
        .set("phase", p.phase)
        .set("holes", Value::Array(p.holes.iter().map(Hole::j).collect()))
        .set("cuts", Value::Array(p.cuts.iter().map(Cut::j).collect()))
        .set("setback", Obj::new().set("start", p.setback[0]).set("end", p.setback[1]).done());
    if p.member.is_some() || p.stair.is_some() {
        o = o.set("endCuts", p.end_cuts.as_ref().map_or(Value::Null, EndCuts::j));
    }
    let mut o = o.set("attachTo", p.attach_to.clone()).opt("outline", p.outline.clone()).set("weight", p.weight);
    if let Some(l) = p.loose {
        o.put("loose", l);
    }
    o.done()
}
/// The JSON of a bolt.
pub fn bolt_json(b: &Bolt) -> Value {
    let mut o = Obj::new()
        .set("conn", b.conn.clone())
        .opt("loose", b.loose.clone())
        .set("d", b.d)
        .set("length", b.length)
        .set("grip", b.grip)
        .set("grade", b.grade.as_str())
        .set("head", p3v(b.head))
        .set("axis", p3v(b.axis))
        .set("kind", b.kind.as_str())
        .set("phase", b.phase);
    if b.shop {
        o = o.set("shop", true);
    }
    o.done()
}
/// The JSON of a weld.
pub fn weld_json(w: &Weld) -> Value {
    let mut o = Obj::new();
    if let Some(s) = &w.stair {
        o.put("stair", s.as_str());
    } else {
        o.put("conn", w.conn.clone());
    }
    let o = o
        .set("kind", w.kind)
        .set("size", w.size)
        .set("between", vec![w.between[0].clone(), w.between[1].clone()])
        .set("length", w.length)
        .set("where", w.r#where.as_str());
    let mut o = o;
    if w.all_round {
        o = o.set("allRound", true);
    }
    if let Some(d) = w.x.open_dir {
        o = o.set("open", p3v(d));
    } else if w.open {
        o = o.set("open", true);
    }
    if let Some(z) = w.x.zone {
        o = o.set("zone", z);
    }
    if w.x.moment {
        o = o.set("moment", true);
    }
    if w.x.site {
        o = o.set("site", true);
    }
    if let Some(q) = w.x.toe {
        o = o.set("toe", p3v(q));
    }
    if let Some(e) = w.x.edge {
        o = o.set("edge", e);
    }
    if let Some(f) = w.x.face {
        o = o.set("face", f);
    }
    if let Some((tk, lap)) = w.x.slot {
        o = o.set("slot", serde_json::json!({ "t": tk, "lap": lap }));
    }
    if w.both {
        o = o.set("both", true);
    }
    if let Some(g) = &w.groove {
        o = o.set("groove", g.clone());
    }
    if w.pending {
        o = o.set("pending", true);
    }
    o.done()
}
/// The JSON of a build (parts, bolts, welds, footings with bars, problems).
pub fn built_json(b: &Built) -> Value {
    Obj::new()
        .set("parts", Value::Array(b.parts.iter().map(part_json).collect()))
        .set("bolts", Value::Array(b.bolts.iter().map(bolt_json).collect()))
        .set("welds", Value::Array(b.welds.iter().map(weld_json).collect()))
        .set(
            "footings",
            Value::Array(
                b.footings
                    .iter()
                    .map(|f| {
                        Obj::new()
                            .set("id", f.f.id.as_str())
                            .set("bars", Value::Array(f.bars.iter().map(BarGroup::j).collect()))
                            .set("problems", Value::Array(f.problems.iter().map(Problem::j).collect()))
                            .done()
                    })
                    .collect(),
            ),
        )
        .set("problems", Value::Array(b.problems.iter().map(BProblem::j).collect()))
        .set("infos", Value::Object(b.infos.iter().map(|(k, v)| (k.clone(), v.clone())).collect()))
        .done()
}

/// The `Conn` views a build reads (for callers that hold a state).
pub fn conns_of(state: &crate::store::State) -> Vec<Conn> {
    crate::state::conns(state)
}

#[cfg(test)]
mod mitre_build_tests {
    use super::*;
    use crate::js::Res;
    use crate::model::{Model, starter_state};
    use serde_json::{Value, json};

    fn norm(v: &Value) -> Value {
        match v {
            Value::Number(n) => match n.as_f64() {
                Some(f) if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e15 => json!(f as i64),
                _ => v.clone(),
            },
            Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
            Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), norm(x))).collect()),
            _ => v.clone(),
        }
    }
    fn call(m: &mut Model, op: &str, args: &[Value]) -> Res<Option<Value>> {
        let a = args.to_vec();
        m.change(op, move |tx| tx.call(op, &a))
    }
    fn run(name: &str, m1: Value, m2: Value, a_end: &str, b_end: &str, params: Value) -> Value {
        let mut m = Model::new(starter_state(name));
        let a = call(&mut m, "addMember", &[m1]).ok().flatten().unwrap_or(Value::Null);
        let b = call(&mut m, "addMember", &[m2]).ok().flatten().unwrap_or(Value::Null);
        call(&mut m, "addConnection", &[json!({ "type": "mitre", "a": a, "aEnd": a_end, "b": b, "bEnd": b_end, "params": params })])
            .expect("add mitre");
        let r = build(&m.state).expect("build");
        let mut j = built_json(&r);
        if let Some(parts) = j.get_mut("parts").and_then(Value::as_array_mut) {
            for p in parts.iter_mut() {
                if let Some(o) = p.as_object_mut() {
                    o.remove("profile");
                }
            }
        }
        if let Some(o) = j.as_object_mut() {
            o.insert("infos".into(), Value::Array(r.infos.iter().map(|(k, v)| json!([k, v])).collect()));
        }
        j
    }

    #[test]
    fn mitre_build_oracle() {
        // oracle: node on app/build.js over models built with app/model.js (mitre corner, plate, option, error cases)
        let o: Value = serde_json::from_str(include_str!("../tests/data/mitre_build_oracle.json")).unwrap_or(Value::Null);
        let beam = |prof: &str, start: Value, end: Value| json!({ "type": "beam", "profile": prof, "start": start, "end": end });
        let s0 = json!([0, 0, 0]);
        let s4 = json!([4000, 0, 0]);
        let cases: Vec<(&str, &str, Value, Value, &str, &str, Value)> = vec![
            (
                "corner90",
                "C90",
                beam("W12x50", s0.clone(), s4.clone()),
                beam("W12x50", s4.clone(), json!([4000, 3000, 0])),
                "end",
                "start",
                json!({ "plates": 0 }),
            ),
            (
                "corner90p",
                "C90P",
                beam("W12x50", s0.clone(), s4.clone()),
                beam("W12x50", s4.clone(), json!([4000, 3000, 0])),
                "end",
                "start",
                json!({}),
            ),
            (
                "vertical90",
                "V90",
                beam("W12x50", s0.clone(), s4.clone()),
                beam("W12x50", s4.clone(), json!([4000, 0, 3000])),
                "end",
                "start",
                json!({}),
            ),
            (
                "vertical90opts",
                "V90O",
                beam("W12x50", s0.clone(), s4.clone()),
                beam("W14x22", s4.clone(), json!([4000, 0, 3000])),
                "end",
                "start",
                json!({ "mGap": 10, "tp": 16, "stiffs": 1, "outRow": 1, "extOuter": 80, "extInner": 20, "mPitch": 100, "boltD": 20, "hole": 22, "rows": 3, "weld": 6 }),
            ),
            (
                "vertical90stiff",
                "V90S",
                beam("W16x26", s0.clone(), s4.clone()),
                beam("W16x26", s4.clone(), json!([4000, 0, 3000])),
                "end",
                "start",
                json!({ "stiffs": 1, "mGauge": 60, "mWidth": 220, "rows": 2, "extOuter": 40, "extInner": 10, "weld": 8, "stiffT": 12, "stiffDist": 60 }),
            ),
            (
                "angle45",
                "A45",
                beam("W12x50", s0.clone(), s4.clone()),
                beam("W12x50", s4.clone(), json!([7000, 3000, 0])),
                "end",
                "start",
                json!({ "plates": 0 }),
            ),
            (
                "twisted",
                "TW",
                beam("W12x50", s0.clone(), s4.clone()),
                beam("W12x50", s4.clone(), json!([4000, 2000, 2000])),
                "end",
                "start",
                json!({ "plates": 0 }),
            ),
            (
                "nonI",
                "NI",
                beam("W12x50", s0.clone(), s4.clone()),
                beam("HSS4x4x1/4", s4.clone(), json!([4000, 3000, 0])),
                "end",
                "start",
                json!({ "plates": 0 }),
            ),
            (
                "inLine",
                "IL",
                beam("W12x50", s0.clone(), s4.clone()),
                beam("W12x50", s4.clone(), json!([8000, 0, 0])),
                "end",
                "start",
                json!({ "plates": 0 }),
            ),
            (
                "sharp",
                "SH",
                beam("W12x50", s0.clone(), s4.clone()),
                beam("W12x50", s4.clone(), json!([8000, 200, 0])),
                "end",
                "start",
                json!({ "plates": 0 }),
            ),
            (
                "farOffset",
                "FO",
                beam("W12x50", s0.clone(), s4.clone()),
                beam("W12x50", json!([4000, 2000, 0]), json!([4000, 5000, 0])),
                "end",
                "start",
                json!({ "plates": 0 }),
            ),
            (
                "twisted2",
                "TW2",
                json!({ "type": "beam", "profile": "W12x50", "start": [0, 0, 0], "end": [4000, 0, 0], "position": "middle" }),
                json!({ "type": "beam", "profile": "W12x50", "start": [4000, 0, 0], "end": [4000, 3000, 0], "rotation": 45, "position": "middle" }),
                "end",
                "start",
                json!({ "plates": 0 }),
            ),
            (
                "acute",
                "AC",
                beam("W12x50", s0.clone(), s4.clone()),
                beam("W12x50", s4.clone(), json!([0, 300, 0])),
                "end",
                "start",
                json!({ "plates": 0 }),
            ),
        ];
        for (key, name, m1, m2, a_end, b_end, params) in cases {
            let got = run(name, m1, m2, a_end, b_end, params);
            let want = &o[key];
            for field in ["parts", "bolts", "welds", "problems", "infos"] {
                assert_eq!(norm(&got[field]), norm(&want[field]), "{key}: {field} differs\ngot {}\nwant {}", got[field], want[field]);
            }
        }
    }
}
