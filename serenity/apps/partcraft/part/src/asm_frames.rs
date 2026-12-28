//! asm-frames.js (0.17.0) — Frame to frame between two parts of an assembly (MW.781). DOM-free.
//!   asm.framePlaces = [{ id, inst (the part that is moved), to (the part it lands on), from: FrameRef, onto: FrameRef,
//!                        ox, oy, oz (mm along the target frame's axes), rx, ry, rz (degrees about them) }]
//! FrameRef and the frame arithmetic are bodies.js (the same as Move body, Frame to frame). Placements are applied after the joints
//! have placed everything, those that others stand on first.

use crate::asm_world::World;
use crate::bodies_rows::{self as br, EdgeG, FaceG, Frame3, Line3, Refs};
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::vec::{self as v, M4, V3};
use serde_json::Value;
use std::collections::HashSet;

pub const PLACE_MAX: usize = 5000;
pub const FRAME_KINDS: [&str; 3] = ["corner", "face", "points"];
pub const FRAME_NUMBERS: [&str; 6] = ["ox", "oy", "oz", "rx", "ry", "rz"];

/// `usesFramePlaces(asm)`.
pub fn uses_frame_places(asm: &Value) -> bool {
    !jv::arr(asm.get("framePlaces")).is_empty()
}
/// `placementOf(asm, instId)`.
pub fn placement_of<'a>(asm: &'a Value, inst_id: &str) -> Option<&'a Value> {
    jv::arr(asm.get("framePlaces")).iter().find(|p| jv::is_str(p.get("inst"), inst_id))
}
/// `placedIds(asm)`.
pub fn placed_ids(asm: &Value) -> HashSet<String> {
    jv::arr(asm.get("framePlaces")).iter().map(|p| js::string_of(p.get("inst"))).collect()
}

fn p3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let n = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [n(0), n(1), n(2)]
}
fn dist(a: V3, b: V3) -> f64 {
    v::len(v::sub(a, b))
}
fn same_faces(a: &[Value], b: &[Value]) -> bool {
    let key = |l: &[Value]| {
        let mut s: Vec<String> = l.iter().map(|x| js::string_of(Some(x))).collect();
        s.sort_by(|p, q| js::cmp16(p, q));
        s.join("|")
    };
    key(a) == key(b)
}
/// `nearest(list, at, of)`: the first of the list nearest `at` (the list as it is when `at` is none or there is one).
fn nearest<'a>(list: Vec<&'a Value>, at: Option<&Value>, of: &dyn Fn(&Value) -> V3) -> Option<&'a Value> {
    let at = at.filter(|a| jv::truthy(Some(a)));
    let mut best: Option<&Value> = None;
    if let (Some(a), true) = (at, list.len() > 1) {
        let target = p3(Some(a));
        let mut bd = f64::INFINITY;
        for x in &list {
            let d = dist(of(x), target);
            if best.is_none() || d < bd {
                bd = d;
                best = Some(x);
            }
        }
        return best;
    }
    list.first().copied()
}

/// The page's answers to bodies.js `frameOf`, from a built part (`frameReaders(build)`).
pub struct Readers<'a> {
    pub build: Option<&'a Value>,
}

fn line_of(v_: Option<&Value>) -> Option<Line3> {
    let a = v_.filter(|a| jv::truthy(Some(a)))?;
    Some(Line3 { o: p3(a.get("o")), d: p3(a.get("d")) })
}

impl Readers<'_> {
    fn edge_rec(&self, r: &Value) -> Result<&Value, String> {
        let want = jv::arr(r.get("faces"));
        let list: Vec<&Value> = jv::arr(self.build.and_then(|b| b.get("edges")))
            .iter()
            .filter(|e| jv::truthy(e.get("faces")) && same_faces(jv::arr(e.get("faces")), want))
            .collect();
        let of = |e: &Value| if jv::truthy(e.get("at")) { p3(e.get("at")) } else { p3(e.get("a")) };
        nearest(list, r.get("at"), &of).ok_or_else(|| t("mw781.gone.edge", &[]))
    }
}

impl Refs for Readers<'_> {
    fn point(&self, r: &Value) -> Result<V3, String> {
        if !jv::is_str(r.get("kind"), "vertex") {
            return Err(t("mw781.gone.point", &[]));
        }
        let e = self.edge_rec(r.get("edge").unwrap_or(&Value::Null))?;
        let p = p3(r.get("p"));
        Ok(if dist(p3(e.get("a")), p) <= dist(p3(e.get("b")), p) { p3(e.get("a")) } else { p3(e.get("b")) })
    }
    fn edge(&self, r: &Value) -> Result<EdgeG, String> {
        let e = self.edge_rec(r)?;
        Ok(EdgeG { ty: js::string_of(e.get("type")), a: p3(e.get("a")), b: p3(e.get("b")), axis: line_of(e.get("axis")) })
    }
    fn face(&self, r: &Value) -> Result<FaceG, String> {
        let list: Vec<&Value> =
            jv::arr(self.build.and_then(|b| b.get("faces"))).iter().filter(|f| jv::strict_eq(f.get("name"), r.get("name"))).collect();
        let of = |f: &Value| if jv::truthy(f.get("at")) { p3(f.get("at")) } else { p3(f.get("o")) };
        let f = nearest(list, r.get("at"), &of).ok_or_else(|| t("mw781.gone.face", &[]))?;
        let pt = |k: &str| f.get(k).filter(|x| jv::truthy(Some(x))).map(|x| p3(Some(x)));
        Ok(FaceG {
            ty: js::string_of(f.get("type")),
            n: pt("n"),
            at: pt("at"),
            o: pt("o"),
            axis: line_of(f.get("axis")),
            r: f.get("r").and_then(Value::as_f64),
        })
    }
    fn dir(&self, _r: &Value) -> Result<Line3, String> {
        Err("R.dir is not a function".into())
    }
    fn body_of(&self, _name: &str) -> Option<String> {
        None
    }
}

fn round6(x: f64) -> f64 {
    js::fixed_num(x, 6)
}
fn edge_ref(e: &Value) -> Value {
    let at = if jv::truthy(e.get("at")) { p3(e.get("at")) } else { v::mul(v::add(p3(e.get("a")), p3(e.get("b"))), 0.5) };
    jv::obj(vec![("faces", Value::Array(jv::arr(e.get("faces")).to_vec())), ("at", jv::nums(&at.map(round6)))])
}
/// Distance from a point to a straight edge.
fn seg_dist(p: V3, a: V3, b: V3) -> f64 {
    let d = v::sub(b, a);
    let l = v::dot(d, d);
    let k = if l > 0.0 { js::max(0.0, js::min(1.0, v::dot(v::sub(p, a), d) / l)) } else { 0.0 };
    dist(p, v::add(a, v::mul(d, k)))
}
/// The straight edges of one face of a build.
fn straight_edges<'a>(build: Option<&'a Value>, face: &Value) -> Vec<&'a Value> {
    jv::arr(build.and_then(|b| b.get("edges")))
        .iter()
        .filter(|e| jv::is_str(e.get("type"), "line") && jv::arr(e.get("faces")).iter().any(|n| jv::strict_eq(Some(n), face.get("name"))))
        .collect()
}
/// The end of a straight edge of the face nearest to `p` → (edge, point, end, distance).
fn nearest_corner<'a>(edges: &[&'a Value], p: V3) -> Option<(&'a Value, V3)> {
    let mut best: Option<(&Value, V3, f64)> = None;
    for e in edges {
        for q in [p3(e.get("a")), p3(e.get("b"))] {
            let d = dist(p, q);
            if best.is_none_or(|b| d < b.2) {
                best = Some((e, q, d));
            }
        }
    }
    best.map(|b| (b.0, b.1))
}

/// `cornerRef(build, face, point)`: the corner nearest to the click, as a FrameRef of kind 'corner': the two straight edges of the face
/// that meet there, x and y in the order that makes z the face's outward normal. Err in words.
pub fn corner_ref(build: Option<&Value>, face: &Value, point: V3) -> Result<Value, String> {
    let edges = straight_edges(build, face);
    let nope = || t("mw781.nope.corner", &[]);
    let (ce, cp) = nearest_corner(&edges, point).ok_or_else(nope)?;
    let tol = 1e-6 * js::max(1.0, dist(p3(ce.get("a")), p3(ce.get("b"))));
    let meet: Vec<&Value> = edges.iter().copied().filter(|e| dist(p3(e.get("a")), cp) <= tol || dist(p3(e.get("b")), cp) <= tol).collect();
    let dirs: Vec<V3> =
        meet.iter().map(|e| v::norm(v::sub(if dist(p3(e.get("a")), cp) <= tol { p3(e.get("b")) } else { p3(e.get("a")) }, cp))).collect();
    let n = p3(face.get("n"));
    for i in 0..meet.len() {
        for k in 0..meet.len() {
            if i != k && v::dot(v::cross(dirs[i], dirs[k]), n) > 1e-6 {
                return Ok(jv::obj(vec![("kind", "corner".into()), ("x", edge_ref(meet[i])), ("y", edge_ref(meet[k]))]));
            }
        }
    }
    Err(nope())
}

/// `faceEdgeRef(build, face, point)`: the straight edge of the face nearest to the click, its nearer end as the origin → a FrameRef
/// of kind 'face'.
pub fn face_edge_ref(build: Option<&Value>, face: &Value, point: V3) -> Result<Value, String> {
    let edges = straight_edges(build, face);
    if edges.is_empty() {
        return Err(t("mw781.nope.edge", &[]));
    }
    let mut e = edges[0];
    let mut bd = seg_dist(point, p3(e.get("a")), p3(e.get("b")));
    for x in edges.iter().skip(1) {
        let d = seg_dist(point, p3(x.get("a")), p3(x.get("b")));
        if d < bd {
            bd = d;
            e = x;
        }
    }
    let at = if jv::truthy(face.get("at")) { face.get("at") } else { face.get("o") };
    let end = if dist(point, p3(e.get("a"))) <= dist(point, p3(e.get("b"))) { 0.0 } else { 1.0 };
    Ok(jv::obj(vec![
        ("kind", "face".into()),
        ("face", jv::obj(vec![("name", face.get("name").cloned().unwrap_or(Value::Null)), ("at", jv::nums(&p3(at).map(round6)))])),
        ("edge", edge_ref(e)),
        ("end", jv::num(end)),
    ]))
}

/// `vertexRef(build, face, point)`: the corner of the face nearest to the click as a point (for a frame from three points).
pub fn vertex_ref(build: Option<&Value>, face: &Value, point: V3) -> Result<Value, String> {
    let edges = straight_edges(build, face);
    let (e, p) = nearest_corner(&edges, point).ok_or_else(|| t("mw781.nope.corner", &[]))?;
    Ok(jv::obj(vec![("kind", "vertex".into()), ("edge", edge_ref(e)), ("p", jv::nums(&p.map(round6)))]))
}

/// Does `from` stand (through placements) on `id`?
fn stands_on(asm: &Value, from: &str, id: &str) -> bool {
    let mut seen: Vec<String> = Vec::new();
    let mut at = Some(from.to_string());
    while let Some(a) = at {
        if seen.contains(&a) {
            break;
        }
        if a == id {
            return true;
        }
        seen.push(a.clone());
        at = placement_of(asm, &a).and_then(|p| p.get("to")).filter(|x| jv::truthy(Some(x))).map(|x| js::string_of(Some(x)));
    }
    false
}

/// `refusal(asm, instId, toId)`: why `instId` cannot be held by a placement onto `toId`, or '' when it can.
pub fn refusal(asm: &Value, inst_id: &str, to_id: &str) -> String {
    let insts = jv::arr(asm.get("instances"));
    let (Some(i), Some(to)) =
        (insts.iter().find(|x| jv::is_str(x.get("id"), inst_id)), insts.iter().find(|x| jv::is_str(x.get("id"), to_id)))
    else {
        return t("model.assembly.no_part", &[]);
    };
    if inst_id == to_id {
        return t("mw781.err.same", &[]);
    }
    let name = F::S(js::string_of(i.get("name")));
    if insts.first().is_some_and(|f| std::ptr::eq(f, i)) {
        return t("mw781.err.grounded", &[("name", name)]);
    }
    if jv::truthy(i.get("pat")) || jv::truthy(i.get("mir")) || jv::truthy(i.get("hs")) {
        return t("mw781.err.copy_of_layout", &[("name", name)]);
    }
    if placement_of(asm, inst_id).is_some() {
        return t("mw781.err.already", &[("name", name)]);
    }
    if jv::arr(asm.get("joints"))
        .iter()
        .any(|j| jv::is_str(j.get("a").and_then(|e| e.get("inst")), inst_id) || jv::is_str(j.get("b").and_then(|e| e.get("inst")), inst_id))
    {
        return t("mw781.err.jointed", &[("name", name)]);
    }
    if jv::truthy(i.get("sub"))
        || jv::arr(asm.get("groups")).iter().any(|g| jv::arr(g.get("parts")).iter().any(|p| jv::is_str(Some(p), inst_id)))
    {
        return t("mw781.err.grouped", &[("name", name)]);
    }
    if stands_on(asm, to_id, inst_id) {
        return t("mw781.err.cycle", &[("a", name), ("b", F::S(js::string_of(to.get("name"))))]);
    }
    String::new()
}

/// `addPlacement(asm, { inst, to, from, onto })`: add a placement (Err in words when refused).
pub fn add_placement(asm: &mut Value, inst: &str, to: &str, from: &Value, onto: &Value) -> Result<Value, String> {
    let why = refusal(asm, inst, to);
    if !why.is_empty() {
        return Err(why);
    }
    if jv::arr(asm.get("framePlaces")).len() >= PLACE_MAX {
        return Err(t("mw781.err.too_many", &[]));
    }
    let seq = jv::n(asm, "seq");
    jv::set(asm, "seq", jv::num(seq + 1.0));
    let p = jv::obj(vec![
        ("id", format!("q{}", js::num_str(seq)).into()),
        ("inst", inst.into()),
        ("to", to.into()),
        ("from", from.clone()),
        ("onto", onto.clone()),
        ("ox", 0.into()),
        ("oy", 0.into()),
        ("oz", 0.into()),
        ("rx", 0.into()),
        ("ry", 0.into()),
        ("rz", 0.into()),
    ]);
    if !jv::truthy(asm.get("framePlaces")) {
        jv::set(asm, "framePlaces", Value::Array(vec![]));
    }
    if let Some(a) = asm.get_mut("framePlaces").and_then(Value::as_array_mut) {
        a.push(p.clone());
    }
    Ok(p)
}

/// `removePlacement(asm, id)`.
pub fn remove_placement(asm: &mut Value, id: &str) {
    if !jv::truthy(asm.get("framePlaces")) {
        return;
    }
    let keep: Vec<Value> = jv::arr(asm.get("framePlaces")).iter().filter(|p| !jv::is_str(p.get("id"), id)).cloned().collect();
    if keep.is_empty() {
        jv::del(asm, "framePlaces");
    } else {
        jv::set(asm, "framePlaces", Value::Array(keep));
    }
}

/// `dropFromPlacements(asm, instId)`: a part taken out of the assembly takes its own placement with it, and those onto it.
pub fn drop_from_placements(asm: &mut Value, inst_id: &str) {
    let ids: Vec<String> = jv::arr(asm.get("framePlaces"))
        .iter()
        .filter(|p| jv::is_str(p.get("inst"), inst_id) || jv::is_str(p.get("to"), inst_id))
        .map(|p| js::string_of(p.get("id")))
        .collect();
    for id in ids {
        remove_placement(asm, &id);
    }
}

/// `ordered(list)`: the placements in the order to apply them (what a part stands on first); one in a circle is left out.
pub fn ordered(list: &[Value]) -> Vec<Value> {
    // by: inst → the placement that moves it (the last one wins, as a Map built from the list)
    let mut by: Vec<(String, usize)> = Vec::new();
    for (k, p) in list.iter().enumerate() {
        let inst = js::string_of(p.get("inst"));
        match by.iter_mut().find(|b| b.0 == inst) {
            Some(b) => b.1 = k,
            None => by.push((inst, k)),
        }
    }
    let lookup = |to: &str| by.iter().find(|b| b.0 == to).map(|b| b.1);
    let mut state: Vec<(String, u8)> = Vec::new();
    let st = |state: &[(String, u8)], id: &str| state.iter().find(|s| s.0 == id).map(|s| s.1);
    let mut out: Vec<Value> = Vec::new();
    for first in list {
        let mut chain: Vec<usize> = Vec::new();
        let mut p: Option<usize> = list.iter().position(|x| std::ptr::eq(x, first));
        while let Some(pi) = p {
            let id = js::string_of(list[pi].get("id"));
            if st(&state, &id).is_some() {
                break;
            }
            state.push((id, 1));
            chain.push(pi);
            p = lookup(&js::string_of(list[pi].get("to")));
        }
        let circle = p.is_some_and(|pi| st(&state, &js::string_of(list[pi].get("id"))) == Some(1));
        for k in (0..chain.len()).rev() {
            let id = js::string_of(list[chain[k]].get("id"));
            if let Some(s) = state.iter_mut().find(|s| s.0 == id) {
                s.1 = 2;
            }
            if !circle {
                out.push(list[chain[k]].clone());
            }
        }
    }
    out
}

/// `placeFrames(asm, world, builds, problems, { byJoint, waits })`: place the held parts. `world` is already filled by the joints;
/// `by_joint`: the instances joints or ties placed; `waits`: instances that are out or unloaded. Writes each answer into `world` and the
/// part's `place`; what cannot be done is pushed to `problems` and the part stays where it was. `builds` = part id → build JSON.
pub fn place_frames(
    asm: &mut Value,
    world: &mut World,
    builds: &Value,
    problems: &mut Vec<Value>,
    by_joint: &HashSet<String>,
    waits: &HashSet<String>,
) {
    if jv::arr(asm.get("framePlaces")).is_empty() {
        return;
    }
    let list = ordered(jv::arr(asm.get("framePlaces")));
    for p in list {
        let (inst_id, to_id) = (js::string_of(p.get("inst")), js::string_of(p.get("to")));
        let insts = jv::arr(asm.get("instances"));
        let (Some(ix), Some(to)) =
            (insts.iter().position(|x| jv::is_str(x.get("id"), &inst_id)), insts.iter().find(|x| jv::is_str(x.get("id"), &to_id)).cloned())
        else {
            continue;
        };
        let i = insts[ix].clone();
        if waits.contains(&inst_id) || waits.contains(&to_id) {
            continue;
        }
        let say = |problems: &mut Vec<Value>, message: String| {
            problems.push(jv::obj(vec![
                ("inst", inst_id.as_str().into()),
                ("framePlace", p.get("id").cloned().unwrap_or(Value::Null)),
                ("message", message.into()),
            ]))
        };
        let grouped = jv::arr(asm.get("groups")).iter().any(|g| jv::arr(g.get("parts")).iter().any(|x| jv::is_str(Some(x), &inst_id)));
        if ix == 0 || by_joint.contains(&inst_id) || jv::truthy(i.get("sub")) || grouped {
            say(problems, t("mw781.problem.held", &[("name", F::S(js::string_of(i.get("name"))))]));
            continue;
        }
        let own = builds.get(js::str_of(i.get("part"))).filter(|b| jv::truthy(Some(b)));
        let other = builds.get(js::str_of(to.get("part"))).filter(|b| jv::truthy(Some(b)));
        let (Some(own), Some(other)) = (own, other) else { continue }; // still building
        let mut part_name = js::string_of(i.get("name"));
        let frames = (|| -> Result<(Frame3, Frame3), String> {
            let from = br::frame_of(p.get("from").unwrap_or(&Value::Null), &Readers { build: Some(own) })?;
            part_name = js::string_of(to.get("name"));
            let onto = br::frame_of(p.get("onto").unwrap_or(&Value::Null), &Readers { build: Some(other) })?;
            Ok((from, onto))
        })();
        let (from, onto) = match frames {
            Ok(f) => f,
            Err(e) => {
                say(
                    problems,
                    t("mw781.problem.lost", &[("part", F::S(part_name)), ("name", F::S(js::string_of(i.get("name")))), ("why", F::S(e))]),
                );
                continue;
            }
        };
        // as the JS: an offset a placement lacks is `undefined`, which makes the matrix NaN and the part stay
        let n = |k: &str| match p.get(k) {
            None => f64::NAN,
            Some(Value::Null) => 0.0,
            other => jv::as_num(other).unwrap_or(f64::NAN),
        };
        let fm = br::frame_matrix(&from, &onto, [n("ox"), n("oy"), n("oz")], [n("rx"), n("ry"), n("rz")]);
        let base: M4 = world.get(&to_id).copied().unwrap_or_else(|| place_of(&to));
        let m = v::mat_mul(&base, &fm);
        if !m.iter().all(|x| x.is_finite()) {
            continue;
        }
        world.set(&inst_id, m);
        if let Some(inst) = asm.get_mut("instances").and_then(|a| a.get_mut(ix)) {
            jv::set(inst, "place", jv::nums(&m));
        }
    }
}

fn place_of(i: &Value) -> M4 {
    let mut m = [0.0; 16];
    for (k, x) in jv::arr(i.get("place")).iter().enumerate().take(16) {
        m[k] = jv::as_num(Some(x)).unwrap_or(f64::NAN);
    }
    m
}

/// `inWorld(F, M)`.
pub fn in_world(f: &Frame3, m: &M4) -> Frame3 {
    Frame3 { o: v::apply_mat(m, f.o), x: v::apply_dir(m, f.x), y: v::apply_dir(m, f.y), z: v::apply_dir(m, f.z) }
}

/// `worldFrames(asm, p, builds, world)`: the two frames of a placement in assembly coordinates, for the triads (those that still exist).
/// Each is `{ o, x, y, z, scale }`.
pub fn world_frames(asm: &Value, p: &Value, builds: &Value, world: &World) -> Vec<Value> {
    let mut out = Vec::new();
    for (rf, id, scale) in [(p.get("from"), js::string_of(p.get("inst")), 0.75), (p.get("onto"), js::string_of(p.get("to")), 1.0)] {
        let inst = jv::arr(asm.get("instances")).iter().find(|x| jv::is_str(x.get("id"), &id));
        let (Some(i), Some(m)) = (inst, world.get(&id)) else { continue };
        let Some(b) = builds.get(js::str_of(i.get("part"))).filter(|b| jv::truthy(Some(b))) else { continue };
        if let Ok(f) = br::frame_of(rf.unwrap_or(&Value::Null), &Readers { build: Some(b) }) {
            let w = in_world(&f, m);
            out.push(jv::obj(vec![
                ("o", jv::pt3(w.o)),
                ("x", jv::pt3(w.x)),
                ("y", jv::pt3(w.y)),
                ("z", jv::pt3(w.z)),
                ("scale", jv::num(scale)),
            ]));
        }
    }
    out
}

fn bad_file() -> String {
    t("mw781.err.file", &[])
}

/// `readFramePlaces(raw, ids, take)`: the list from a file (untrusted). `ids` = instance ids, `take(id, prefix)` claims an id. Bad
/// entries are an Err.
pub fn read_frame_places(
    raw: Option<&Value>,
    ids: &HashSet<String>,
    take: &mut dyn FnMut(Option<&Value>, char) -> Result<String, String>,
) -> Result<Vec<Value>, String> {
    let Some(raw) = raw.filter(|r| !r.is_null()) else { return Ok(vec![]) };
    let list = raw.as_array().filter(|a| a.len() <= PLACE_MAX).ok_or_else(bad_file)?;
    let text = |x: Option<&Value>| -> Result<Value, String> {
        match x {
            Some(Value::String(s)) if !s.is_empty() && js::len16(s) <= 300 => Ok(Value::String(s.clone())),
            _ => Err(bad_file()),
        }
    };
    let at = |x: Option<&Value>| -> Result<Value, String> {
        match x {
            Some(Value::Array(a)) if a.len() == 3 && a.iter().all(|n| n.as_f64().is_some_and(|f| f.is_finite() && f.abs() < 1e9)) => {
                Ok(Value::Array(a.clone()))
            }
            _ => Err(bad_file()),
        }
    };
    let edge_ref = |e: Option<&Value>| -> Result<Value, String> {
        let e = e.filter(|e| jv::truthy(Some(e))).ok_or_else(bad_file)?;
        let faces = e.get("faces").and_then(Value::as_array).filter(|f| (1..=2).contains(&f.len())).ok_or_else(bad_file)?;
        let names: Result<Vec<Value>, String> = faces.iter().map(|f| text(Some(f))).collect();
        Ok(jv::obj(vec![("faces", Value::Array(names?)), ("at", at(e.get("at"))?)]))
    };
    let face_ref = |f: Option<&Value>| -> Result<Value, String> {
        let f = f.filter(|f| jv::truthy(Some(f))).ok_or_else(bad_file)?;
        Ok(jv::obj(vec![("name", text(f.get("name"))?), ("at", at(f.get("at"))?)]))
    };
    let point_ref = |p: Option<&Value>| -> Result<Value, String> {
        match p {
            Some(p) if jv::is_str(p.get("kind"), "vertex") => {
                Ok(jv::obj(vec![("kind", "vertex".into()), ("edge", edge_ref(p.get("edge"))?), ("p", at(p.get("p"))?)]))
            }
            _ => Err(bad_file()),
        }
    };
    // bodies.js readFrame(r, R)
    let read_frame = |r: Option<&Value>| -> Result<Value, String> {
        let bad_ref = || t("model.bodies.bad_ref", &[]);
        let r = r
            .filter(|r| r.is_object() && r.get("kind").and_then(Value::as_str).is_some_and(|k| FRAME_KINDS.contains(&k)))
            .ok_or_else(bad_ref)?;
        match jv::s(r, "kind") {
            "corner" => Ok(jv::obj(vec![("kind", "corner".into()), ("x", edge_ref(r.get("x"))?), ("y", edge_ref(r.get("y"))?)])),
            "face" => Ok(jv::obj(vec![
                ("kind", "face".into()),
                ("face", face_ref(r.get("face"))?),
                ("edge", edge_ref(r.get("edge"))?),
                ("end", (if jv::as_num(r.get("end")) == Some(1.0) { 1 } else { 0 }).into()),
            ])),
            _ => Ok(jv::obj(vec![
                ("kind", "points".into()),
                ("origin", point_ref(r.get("origin"))?),
                ("x", point_ref(r.get("x"))?),
                ("xy", point_ref(r.get("xy"))?),
            ])),
        }
    };
    let mut out: Vec<Value> = Vec::new();
    let mut moved: HashSet<String> = HashSet::new();
    for r in list {
        let known = |k: &str| r.get(k).and_then(Value::as_str).is_some_and(|s| ids.contains(s));
        if !jv::truthy(Some(r))
            || !known("inst")
            || !known("to")
            || jv::strict_eq(r.get("inst"), r.get("to"))
            || moved.contains(jv::s(r, "inst"))
        {
            return Err(bad_file());
        }
        let id = take(r.get("id"), 'q')?;
        let mut p = jv::obj(vec![
            ("id", id.into()),
            ("inst", r.get("inst").cloned().unwrap_or(Value::Null)),
            ("to", r.get("to").cloned().unwrap_or(Value::Null)),
            ("from", read_frame(r.get("from"))?),
            ("onto", read_frame(r.get("onto"))?),
        ]);
        for k in FRAME_NUMBERS {
            let x = match r.get(k) {
                None | Some(Value::Null) => 0.0,
                Some(Value::Number(n)) if n.as_f64().is_some_and(|f| f.is_finite() && f.abs() <= 1e9) => n.as_f64().unwrap_or(0.0),
                _ => return Err(bad_file()),
            };
            jv::set(&mut p, k, r.get(k).filter(|x| x.is_number()).cloned().unwrap_or_else(|| jv::num(x)));
        }
        moved.insert(jv::s(&p, "inst").to_string());
        out.push(p);
    }
    if ordered(&out).len() != out.len() {
        return Err(bad_file());
    }
    Ok(out)
}
