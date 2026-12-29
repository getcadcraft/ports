//! openings.js (0.17.0): components that cut their own opening in the face they stand on (0.16). A component says so in its "stands on" setting
//! (`stands.cut`, see `stands_on.rs`). After every change the holes are made to agree with the placements ([`sync_openings`]): a placement whose back
//! is on a flat face (or pokes through it) holds one hole there and in the parallel face behind it, lined with side faces. What was made is kept on
//! the definition that holds the wall: `def.cuts = [{at, front, back, jambs}]` ([`CutRec`]).
//!
//! The JS calls `syncOpenings` from `Model.change` (a hook); this crate's `Model::change` does not, so a caller runs [`sync_openings`] inside its edit.
//! Limits as in the JS: the outline lies wholly inside one face (not touching its edges or another hole); the wall is at most 2 m thick.

use std::collections::{HashMap, HashSet};

use serde_json::{Value, json};

use crate::def::{Def, e_add0, e_remove, edge_between, ek, f_add, face_normal, v_add};
use crate::js;
use crate::model::Model;
use crate::model_extra::is_stacked as is_stacked_def;
use crate::stands_on::{Box3, CutSetting, STAND_BACK, Stands, ax, stands_of};
use crate::vec::{IDENT, M4, P3, add, apply, apply_dir, dot, frame, invert, len, mmul, mul, newell, norm, sub, to2};

/// In the wall definition's coordinates.
const TOL: f64 = 1e-6;
/// How near the face the component's back counts as on it.
const ON: f64 = 1e-5;
/// `MAX_DEPTH` (m): the thickest wall cut through.
pub const MAX_DEPTH: f64 = 2.0;

/// One hole a definition holds: `at` the outline in the definition's coordinates, `front` / `back` vertex ids, `jambs` the side faces' ids.
#[derive(Clone, Debug, PartialEq)]
pub struct CutRec {
    pub at: Vec<P3>,
    pub front: Vec<f64>,
    pub back: Vec<f64>,
    pub jambs: Vec<f64>,
}

impl CutRec {
    /// The record as `defToJSON` writes it.
    pub fn to_value(&self) -> Value {
        json!({ "at": self.at, "front": self.front, "back": self.back, "jambs": self.jambs })
    }
}

/// `cleanCuts(raw, def)`: a definition's records from a file, checked against its geometry; bad ones are left out.
pub fn clean_cuts(raw: Option<&Value>, def: &Def) -> Vec<CutRec> {
    let mut out = Vec::new();
    let ids = |a: Option<&Value>, has: &dyn Fn(f64) -> bool, min: usize| -> Option<Vec<f64>> {
        let a = a?.as_array().filter(|a| a.len() >= min && a.len() <= 400)?;
        a.iter().map(|x| x.as_f64().filter(|x| has(*x))).collect()
    };
    let raw: &[Value] = raw.and_then(Value::as_array).map_or(&[], |a| a.as_slice());
    for r in raw.iter().take(2000) {
        if !r.is_object() {
            continue;
        }
        let Some(front) = ids(r.get("front"), &|x| def.verts.has(x), 3) else { continue };
        let Some(at) = r.get("at").and_then(Value::as_array).filter(|a| a.len() == front.len()) else { continue };
        let pts: Option<Vec<P3>> = at
            .iter()
            .map(|p| {
                let a = p.as_array().filter(|a| a.len() == 3)?;
                let mut o = [0.0; 3];
                for (i, x) in a.iter().enumerate() {
                    *o.get_mut(i)? = x.as_f64().filter(|x| x.is_finite())?;
                }
                Some(o)
            })
            .collect();
        let Some(pts) = pts else { continue };
        let back = ids(r.get("back"), &|x| def.verts.has(x), 3).filter(|b| b.len() == front.len()).unwrap_or_default();
        let jambs = if back.is_empty() { Vec::new() } else { ids(r.get("jambs"), &|x| def.faces.has(x), 1).unwrap_or_default() };
        out.push(CutRec { at: pts, front, back, jambs });
    }
    out
}

/// What [`owned_of`] gives: the vertices, edges and faces that belong to a definition's holes.
#[derive(Clone, Debug, Default)]
pub struct Owned {
    pub verts: HashSet<u64>,
    pub edges: HashSet<u64>,
    pub faces: HashSet<u64>,
}

fn bits(x: f64) -> u64 {
    // ids are positive integers; −0 and 0 do not occur
    x.to_bits()
}

/// `ownedOf(def)`: the vertex, edge and face ids (as `f64::to_bits`) that belong to a definition's holes, or none when it has none.
pub fn owned_of(def: &Def) -> Option<Owned> {
    if def.cuts.is_empty() {
        return None;
    }
    let mut o = Owned::default();
    for r in &def.cuts {
        for v in r.front.iter().chain(&r.back) {
            o.verts.insert(bits(*v));
        }
        for f in &r.jambs {
            o.faces.insert(bits(*f));
        }
    }
    for (id, e) in def.edges.iter() {
        if o.verts.contains(&bits(e.a)) && o.verts.contains(&bits(e.b)) {
            o.edges.insert(bits(id));
        }
    }
    Some(o)
}

/// The box a component's opening is measured in: `{min, size}` in its coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutBox {
    pub min: P3,
    pub size: P3,
}

/// `boxOf(model, d)`: the box a component's opening is measured in, or none.
pub fn box_of(model: &Model, def_id: &str) -> Option<CutBox> {
    let d = model.def(def_id)?;
    let src = match &d.dyn_ {
        Some(dy) => model.def(&dy.src).unwrap_or(d),
        None => d,
    };
    let b = model.bbox(&src.id, &IDENT)?;
    match &d.dyn_ {
        Some(dy) if src.id != d.id => {
            let mut size = [0.0; 3];
            for (k, s) in size.iter_mut().enumerate() {
                *s = dy.size.get(k).copied().unwrap_or(f64::NAN);
            }
            Some(CutBox { min: b.min, size })
        }
        _ => Some(CutBox { min: b.min, size: [b.max[0] - b.min[0], b.max[1] - b.min[1], b.max[2] - b.min[2]] }),
    }
}

/// `outlineOf(model, d, st)`: the opening's outline in the coordinates of component definition `d`, on the plane of its back side; or none.
pub fn outline_of(model: &Model, def_id: &str, st: &Stands) -> Option<Vec<P3>> {
    let cut = st.cut.as_ref()?;
    let bx = box_of(model, def_id)?;
    let a = ax(if STAND_BACK.contains(&st.back.as_str()) { &st.back } else { "z" });
    let b = if a == 0 { 1 } else { 0 };
    let c = 3 - a - b;
    let at = |vb: f64, vc: f64| -> P3 {
        let mut p = [0.0; 3];
        p[a] = bx.min[a];
        p[b] = vb;
        p[c] = vc;
        p
    };
    match cut {
        CutSetting::Back => {
            if !(bx.size[b] > 1e-4) || !(bx.size[c] > 1e-4) {
                return None;
            }
            let (x, y, w, h) = (bx.min[b], bx.min[c], bx.size[b], bx.size[c]);
            Some(vec![at(x, y), at(x + w, y), at(x + w, y + h), at(x, y + h)])
        }
        CutSetting::Marked { loop_, min, size } => {
            let map = |k: usize| -> Option<(f64, f64, f64, f64)> {
                let lo = loop_.iter().fold(f64::INFINITY, |m, p| js::min(m, p[k]));
                let hi = loop_.iter().fold(f64::NEG_INFINITY, |m, p| js::max(m, p[k]));
                let lo2 = bx.min[k] + (lo - min[k]);
                let hi2 = bx.min[k] + bx.size[k] - (min[k] + size[k] - hi);
                (hi - lo > 1e-9 && hi2 - lo2 > 1e-4).then_some((lo, hi, lo2, hi2))
            };
            let (m0, m1) = (map(b)?, map(c)?);
            let f = |m: (f64, f64, f64, f64), v: f64| m.2 + ((v - m.0) / (m.1 - m.0)) * (m.3 - m.2);
            Some(loop_.iter().map(|p| at(f(m0, p[b]), f(m1, p[c]))).collect())
        }
    }
}

// ---- the walk ----

fn starts_with(p: &[f64], q: &[f64]) -> bool {
    q.len() <= p.len() && q.iter().zip(p).all(|(x, y)| x == y)
}

/// A definition a wall face could be in, with where it stands.
#[derive(Clone, Debug)]
pub struct Host {
    pub def: String,
    pub m: M4,
    pub path: Vec<f64>,
    pub chain: Vec<String>,
    boxv: Option<[P3; 2]>,
}

/// A component that wants an opening.
#[derive(Clone, Debug)]
pub struct Want {
    pub d: String,
    pub st: Stands,
    pub m: M4,
    pub path: Vec<f64>,
}

/// What [`survey`] finds: every placement under the top: the components that cut, and every definition a wall face could be in.
#[derive(Clone, Debug, Default)]
pub struct Survey {
    pub hosts: Vec<Host>,
    pub wanting: Vec<Want>,
    refs: HashMap<String, i64>,
}

fn survey(model: &Model) -> Survey {
    let mut s = Survey::default();
    let mut seen: HashSet<String> = HashSet::new();
    visit(model, &mut s, &mut seen, "root", IDENT, &[], &[], false);
    s
}

#[allow(clippy::too_many_arguments)]
fn visit(model: &Model, s: &mut Survey, seen: &mut HashSet<String>, def_id: &str, m: M4, path: &[f64], chain: &[String], in_cutter: bool) {
    let Some(def) = model.def(def_id) else { return };
    if seen.insert(def_id.to_string()) {
        for i in def.insts.values() {
            *s.refs.entry(i.def.clone()).or_insert(0) += 1;
        }
    }
    if !in_cutter && def.mesh.is_none() && !is_stacked_def(def) {
        s.hosts.push(Host { def: def_id.to_string(), m, path: path.to_vec(), chain: chain.to_vec(), boxv: None });
    }
    if path.len() > 24 {
        return;
    }
    for (iid, inst) in def.insts.iter() {
        let Some(d) = model.def(&inst.def) else { continue };
        if is_stacked_def(def) {
            continue;
        }
        let w = mmul(&m, &inst.m);
        let mut p = path.to_vec();
        p.push(iid);
        let st = stands_of(model, &d.id);
        let cuts = st.as_ref().is_some_and(|st| st.cut.is_some());
        if let (true, Some(st)) = (cuts, st) {
            s.wanting.push(Want { d: d.id.clone(), st, m: w, path: p.clone() });
        }
        let mut ch = chain.to_vec();
        ch.push(d.id.clone());
        visit(model, s, seen, &d.id.clone(), w, &p, &ch, in_cutter || cuts);
    }
}

/// A wanted opening in world coordinates.
#[derive(Clone, Debug)]
pub struct Wanted {
    pub loop_: Vec<P3>,
    pub n: P3,
    pub depth: f64,
    pub path: Vec<f64>,
}

fn wanted(model: &Model, w: &Want) -> Option<Wanted> {
    let loop_ = outline_of(model, &w.d, &w.st)?;
    let a = ax(if STAND_BACK.contains(&w.st.back.as_str()) { &w.st.back } else { "z" });
    let mut dir = [0.0; 3];
    dir[a] = 1.0;
    let axis = apply_dir(&w.m, dir);
    let bx = box_of(model, &w.d)?;
    if !(len(axis) > 1e-12) {
        return None;
    }
    Some(Wanted {
        loop_: loop_.iter().map(|p| apply(&w.m, *p)).collect(),
        n: norm(axis),
        depth: len(axis) * js::max(0.0, bx.size[a]),
        path: w.path.clone(),
    })
}

// ---- 2D ----

fn in_poly(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (Some(a), Some(b)) = (poly.get(i), poly.get(j)) else { break };
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn seg_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (ux, uy) = (b[0] - a[0], b[1] - a[1]);
    let l = ux * ux + uy * uy;
    let s = if l > 0.0 { js::max(0.0, js::min(1.0, ((p[0] - a[0]) * ux + (p[1] - a[1]) * uy) / l)) } else { 0.0 };
    js::hypot2(p[0] - a[0] - s * ux, p[1] - a[1] - s * uy)
}

fn side(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn crosses(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

fn near_ring(p: [f64; 2], ring: &[[f64; 2]]) -> bool {
    ring.iter().enumerate().any(|(i, q)| seg_dist(p, *q, ring.get((i + 1) % ring.len()).copied().unwrap_or(*q)) <= TOL)
}

/// `relation(loops, out)`: face loops (2D) against an outline: `in` (wholly inside), `hole` (it is one of the face's holes), `over` (partly), `out`.
fn relation(loops: &[Vec<[f64; 2]>], out: &[[f64; 2]]) -> &'static str {
    for l in loops.iter().skip(1) {
        if l.len() == out.len() && out.iter().all(|p| l.iter().any(|q| js::hypot2(p[0] - q[0], p[1] - q[1]) <= TOL)) {
            return "hole";
        }
    }
    let outer: &[[f64; 2]] = loops.first().map_or(&[], |l| l.as_slice());
    let in_face = |p: [f64; 2]| in_poly(p, outer) && !loops.iter().skip(1).any(|h| in_poly(p, h));
    let (mut meets, mut inside) = (false, 0usize);
    for p in out {
        if loops.iter().any(|l| near_ring(*p, l)) {
            meets = true;
        } else if in_face(*p) {
            inside += 1;
        }
    }
    let n = out.len();
    for i in 0..n {
        for l in loops {
            for j in 0..l.len() {
                if let (Some(&o0), Some(&o1), Some(&l0), Some(&l1)) = (out.get(i), out.get((i + 1) % n), l.get(j), l.get((j + 1) % l.len()))
                {
                    if crosses(o0, o1, l0, l1) {
                        meets = true;
                    }
                }
            }
        }
    }
    let holds = loops.iter().enumerate().any(|(i, l)| i > 0 && l.iter().any(|q| in_poly(*q, out) && !near_ring(*q, out)));
    if !meets && !holds && inside == out.len() {
        return "in";
    }
    let nf = n as f64;
    let mid = [out.iter().fold(0.0, |s, p| s + p[0]) / nf, out.iter().fold(0.0, |s, p| s + p[1]) / nf];
    if inside > 0 || holds || in_face(mid) { "over" } else { "out" }
}

fn loops2(def: &Def, f: &crate::def::Face, fr: &crate::vec::Frame) -> Vec<Vec<[f64; 2]>> {
    f.loops.iter().map(|l| l.iter().map(|v| to2(fr, def.v(*v))).collect()).collect()
}

/// What [`find_face`] gives: the wall face for a wanted opening.
#[derive(Clone, Debug)]
pub enum Found {
    /// `{host, fid, loop (host coordinates, counter-clockwise about the face normal), n, rel}`; `host` indexes `Survey::hosts`.
    Hit { host: usize, fid: f64, loop_: Vec<P3>, n: P3, rel: &'static str },
    /// `{why: 'none' | 'edge'}`.
    Why(&'static str),
}

fn find_face(model: &Model, s: &mut Survey, z: &Wanted) -> Found {
    let mut best: Option<(usize, f64, Vec<P3>, P3, &'static str, [f64; 2])> = None;
    let mut why = "none";
    let mut zl = [0.0; 3];
    let mut zh = [0.0; 3];
    for k in 0..3 {
        zl[k] = z.loop_.iter().fold(f64::INFINITY, |m, p| js::min(m, p[k])) - z.depth - ON;
        zh[k] = z.loop_.iter().fold(f64::NEG_INFINITY, |m, p| js::max(m, p[k])) + z.depth + ON;
    }
    for hi in 0..s.hosts.len() {
        let Some(host) = s.hosts.get_mut(hi) else { continue };
        let Some(def) = model.def(&host.def) else { continue };
        if starts_with(&host.path, &z.path) || def.faces.is_empty() {
            continue;
        }
        // a definition whose own corners are nowhere near the outline is passed over (worked out once a survey)
        let hm = host.m;
        let bx = *host.boxv.get_or_insert_with(|| {
            let mut b = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
            for v in def.verts.values() {
                let q = apply(&hm, *v);
                for k in 0..3 {
                    b[0][k] = js::min(b[0][k], q[k]);
                    b[1][k] = js::max(b[1][k], q[k]);
                }
            }
            b
        });
        if (0..3).any(|k| bx[1][k] < zl[k] || bx[0][k] > zh[k]) {
            continue;
        }
        let inv = invert(&hm);
        let nl: Vec<P3> = z.loop_.iter().map(|p| apply(&inv, *p)).collect();
        for (fid, f) in def.faces.iter() {
            if f.hidden {
                continue;
            }
            let Some(l0) = f.loops.first() else { continue };
            let wl: Vec<P3> = l0.iter().map(|v| apply(&hm, def.v(*v))).collect();
            let mut wn = newell(&wl);
            if !(len(wn) > 1e-12) {
                continue;
            }
            wn = norm(wn);
            let facing = dot(wn, z.n);
            if facing.abs() < 1.0 - 1e-6 {
                continue;
            }
            let Some(&w0) = wl.first() else { continue };
            let h = dot(z.n, sub(w0, z.loop_.first().copied().unwrap_or([f64::NAN; 3])));
            // the back is on the face, or the component pokes through it (then the face must look the way the component does)
            if h < -ON || h > z.depth + ON || (facing < 0.0 && h.abs() > ON) {
                continue;
            }
            let n = norm(face_normal(def, f));
            let p0 = l0.first().map_or([f64::NAN; 3], |v| def.v(*v));
            let mut lp: Vec<P3> = nl.iter().map(|p| add(*p, mul(n, dot(n, sub(p0, *p))))).collect();
            if dot(newell(&lp), n) < 0.0 {
                lp.reverse();
            }
            let fr = frame(n);
            let rel = relation(&loops2(def, f, &fr), &lp.iter().map(|p| to2(&fr, *p)).collect::<Vec<_>>());
            if rel == "over" {
                why = "edge";
                continue;
            }
            if rel == "out" {
                continue;
            }
            let rank = [if facing > 0.0 { 1.0 } else { 0.0 }, h];
            if best.as_ref().is_none_or(|b| rank[0] > b.5[0] || (rank[0] == b.5[0] && rank[1] > b.5[1])) {
                best = Some((hi, fid, lp, n, rel, rank));
            }
        }
    }
    match best {
        Some((host, fid, loop_, n, rel, _)) => Found::Hit { host, fid, loop_, n, rel },
        None => Found::Why(why),
    }
}

/// What [`find_back`] gives: the parallel face behind, `Why` or none (a single sheet: nothing behind).
#[derive(Clone, Debug, PartialEq)]
pub enum Back {
    Face { fid: f64, loop_: Vec<P3> },
    Why(&'static str),
}

fn find_back(def: &mut Def, fid: f64, loop_: &[P3], n: P3) -> Option<Back> {
    let fr = frame(n);
    let out: Vec<[f64; 2]> = loop_.iter().map(|p| to2(&fr, *p)).collect();
    let mut best: Option<(f64, f64, &'static str)> = None;
    let l0 = loop_.first().copied().unwrap_or([f64::NAN; 3]);
    for (gid, g) in def.faces.iter() {
        if gid == fid || g.hidden {
            continue;
        }
        let gn = norm(face_normal(def, g));
        if dot(gn, n) > -1.0 + 1e-6 {
            continue;
        }
        let g0 = g.loops.first().and_then(|l| l.first()).map_or([f64::NAN; 3], |v| def.v(*v));
        let t = dot(n, sub(l0, g0));
        if !(t > ON) {
            continue;
        }
        let rel = relation(&loops2(def, g, &fr), &out);
        if rel == "out" {
            continue;
        }
        if best.is_none_or(|b| t < b.1) {
            best = Some((gid, t, rel));
        }
    }
    let Some((bfid, bt, brel)) = best else {
        // a face of a closed shape with nothing parallel behind it: there is no way through that could be lined
        let _ = ek(def);
        let Some(f) = def.faces.get(fid) else { return None };
        let mut used: HashSet<u64> = HashSet::new();
        for (id, g) in def.faces.iter() {
            if id != fid {
                for l in &g.loops {
                    for i in 0..l.len() {
                        if let (Some(&a), Some(&b)) = (l.get(i), l.get((i + 1) % l.len())) {
                            if let Some(e) = def.ek.as_ref().and_then(|m| m.get(&crate::def::key(a, b))) {
                                used.insert(bits(*e));
                            }
                        }
                    }
                }
            }
        }
        let l = f.loops.first()?;
        let all = l.iter().enumerate().all(|(i, v)| {
            let w = l.get((i + 1) % l.len()).copied().unwrap_or(*v);
            def.ek.as_ref().and_then(|m| m.get(&crate::def::key(*v, w))).is_some_and(|e| used.contains(&bits(*e)))
        });
        return all.then_some(Back::Why("back"));
    };
    if bt > MAX_DEPTH {
        return Some(Back::Why("deep"));
    }
    if brel != "in" {
        return Some(Back::Why("back"));
    }
    Some(Back::Face { fid: bfid, loop_: loop_.iter().map(|p| sub(*p, mul(n, bt))).collect() })
}

// ---- making and taking away ----

fn ring(def: &mut Def, ids: &[f64]) {
    for i in 0..ids.len() {
        if let (Some(&a), Some(&b)) = (ids.get(i), ids.get((i + 1) % ids.len())) {
            e_add0(def, a, b);
        }
    }
}

fn cut(def: &mut Def, fid: f64, loop_: &[P3], back: Option<(f64, &[P3])>) {
    let front: Vec<f64> = loop_.iter().map(|p| v_add(def, *p)).collect();
    let mut color = None;
    if let Some(f) = def.faces.get_mut(fid) {
        let mut rev = front.clone();
        rev.reverse();
        f.loops.push(rev);
        color = f.color.clone();
    }
    ring(def, &front);
    let mut rec = CutRec { at: loop_.to_vec(), front: front.clone(), back: Vec::new(), jambs: Vec::new() };
    if let Some((bfid, bloop)) = back {
        let b: Vec<f64> = bloop.iter().map(|p| v_add(def, *p)).collect();
        if let Some(g) = def.faces.get_mut(bfid) {
            g.loops.push(b.clone());
        }
        ring(def, &b);
        rec.back = b.clone();
        for i in 0..front.len() {
            let j = (i + 1) % front.len();
            if let (Some(&fi), Some(&fj), Some(&bj), Some(&bi)) = (front.get(i), front.get(j), b.get(j), b.get(i)) {
                let id = f_add(def, vec![vec![fi, fj, bj, bi]], color.clone(), None, false);
                rec.jambs.push(id);
            }
        }
        if front.len() > 8 {
            // a round opening reads as one surface
            for i in 0..front.len() {
                if let (Some(&fi), Some(&bi)) = (front.get(i), b.get(i)) {
                    if let Some(eid) = edge_between(def, fi, bi) {
                        if let Some(e) = def.edges.get_mut(eid) {
                            e.soft = true;
                        }
                    }
                }
            }
        }
    }
    def.cuts.push(rec);
}

/// `heal(def, rec)`: take a hole away: its inner loops, side faces, edges and vertices; what else was drawn stays.
fn heal(def: &mut Def, rec: &CutRec) {
    let mut owned: HashSet<u64> = rec.front.iter().chain(&rec.back).filter(|v| def.verts.has(**v)).map(|v| bits(*v)).collect();
    // vertices added on the hole's edges since (a line drawn onto its rim)
    let mut segs: Vec<(f64, f64)> = Vec::new();
    for l in [&rec.front, &rec.back] {
        for i in 0..l.len() {
            if let (Some(&a), Some(&b)) = (l.get(i), l.get((i + 1) % l.len())) {
                segs.push((a, b));
            }
        }
    }
    for i in 0..rec.back.len() {
        if let (Some(&a), Some(&b)) = (rec.front.get(i), rec.back.get(i)) {
            segs.push((a, b));
        }
    }
    for (v, p) in def.verts.iter() {
        if owned.contains(&bits(v)) {
            continue;
        }
        for (a, b) in &segs {
            let (Some(aa), Some(bb)) = (def.verts.get(*a), def.verts.get(*b)) else { continue };
            let d = sub(*bb, *aa);
            let l = dot(d, d);
            let s = if l > 0.0 { dot(sub(*p, *aa), d) / l } else { 0.0 };
            if s > 0.0 && s < 1.0 && len(sub(*p, add(*aa, mul(d, s)))) <= TOL {
                owned.insert(bits(v));
                break;
            }
        }
    }
    let fids: Vec<f64> = def.faces.keys().collect();
    for fid in fids {
        let Some(f) = def.faces.get_mut(fid) else { continue };
        if f.loops.first().is_some_and(|l| l.iter().all(|v| owned.contains(&bits(*v)))) {
            def.faces.delete(fid);
        } else if f.loops.len() > 1 {
            let loops = std::mem::take(&mut f.loops);
            f.loops = loops
                .into_iter()
                .enumerate()
                .filter(|(i, l)| *i == 0 || !l.iter().all(|v| owned.contains(&bits(*v))))
                .map(|(_, l)| l)
                .collect();
        }
    }
    let _ = ek(def);
    let mut used: HashSet<u64> = HashSet::new();
    for f in def.faces.values() {
        for l in &f.loops {
            for i in 0..l.len() {
                if let (Some(&a), Some(&b)) = (l.get(i), l.get((i + 1) % l.len())) {
                    if let Some(e) = def.ek.as_ref().and_then(|m| m.get(&crate::def::key(a, b))) {
                        used.insert(bits(*e));
                    }
                }
            }
        }
    }
    let eids: Vec<(f64, f64, f64)> = def.edges.iter().map(|(id, e)| (id, e.a, e.b)).collect();
    for (eid, a, b) in eids {
        if owned.contains(&bits(a)) && owned.contains(&bits(b)) && !used.contains(&bits(eid)) {
            e_remove(def, eid);
        }
    }
    let mut live: HashSet<u64> = HashSet::new();
    for e in def.edges.values() {
        live.insert(bits(e.a));
        live.insert(bits(e.b));
    }
    let owned_ids: Vec<f64> = def.verts.keys().filter(|v| owned.contains(&bits(*v)) && !live.contains(&bits(*v))).collect();
    for v in owned_ids {
        def.verts.delete(v);
    }
}

/// `intact(def, rec)`: is the hole still there as it was made (the faces still have it)?
fn intact(def: &Def, rec: &CutRec) -> bool {
    if ![&rec.front, &rec.back].iter().all(|l| l.iter().all(|v| def.verts.has(*v))) || !rec.jambs.iter().all(|f| def.faces.has(*f)) {
        return false;
    }
    [&rec.front, &rec.back].iter().all(|ids| {
        if ids.is_empty() {
            return true;
        }
        let s: HashSet<u64> = ids.iter().map(|v| bits(*v)).collect();
        def.faces.values().any(|f| f.loops.iter().skip(1).any(|l| l.len() == ids.len() && l.iter().all(|v| s.contains(&bits(*v)))))
    })
}

fn same_loop(a: &[P3], b: &[P3]) -> bool {
    a.len() == b.len() && a.iter().all(|p| b.iter().any(|q| len(sub(*p, *q)) <= TOL))
}

fn rec_loop(def: &Def, r: &CutRec) -> Vec<P3> {
    r.front.iter().map(|v| def.verts.get(*v).copied().unwrap_or([f64::NAN; 3])).collect()
}

/// `ownHost(model, S, hit, z)`: a group with several copies gets its own definition before it is cut; a component shared like that is left alone.
fn own_host(model: &mut Model, s: &mut Survey, host: usize, z: &Wanted) -> Option<String> {
    let (path, chain) = {
        let h = s.hosts.get(host)?;
        (h.path.clone(), h.chain.clone())
    };
    let mut common = 0;
    while common < path.len() && path.get(common) == z.path.get(common) {
        common += 1;
    }
    for i in common..path.len() {
        let cid = chain.get(i)?.clone();
        if s.refs.get(&cid).copied().unwrap_or(0) <= 1 {
            continue;
        }
        let old = model.def(&cid)?;
        if i != path.len() - 1 || old.kind != "group" {
            return None;
        }
        let parent_id = if i > 0 { chain.get(i - 1)?.clone() } else { "root".to_string() };
        let base = strip_hash_number(&old.name);
        let name = model.unique_name(if base.is_empty() { "Group" } else { &base });
        let nd_id = model.new_def("group", Some(&name));
        let old = model.def(&cid)?.clone();
        {
            let nd = model.def_mut(&nd_id)?;
            crate::model_kernel::copy_own_geometry(&old, nd).ok()?;
            for (id, inst) in old.insts.iter() {
                nd.insts.set(id, inst.clone());
            }
            nd.next = js::max(nd.next, old.next);
        }
        let iid = *path.get(i)?;
        model.def_mut(&parent_id)?.insts.get_mut(iid)?.def = nd_id.clone();
        *s.refs.entry(cid).or_insert(0) -= 1;
        s.refs.insert(nd_id.clone(), 1);
        s.hosts.get_mut(host)?.def = nd_id.clone();
        return Some(nd_id);
    }
    Some(s.hosts.get(host)?.def.clone())
}

/// `name.replace(/#\d+$/, '')`.
fn strip_hash_number(name: &str) -> String {
    let t = name.trim_end_matches(|c: char| c.is_ascii_digit());
    if t.len() < name.len() && t.ends_with('#') { t[..t.len() - 1].to_string() } else { name.to_string() }
}

/// `anyCuts(model)`: does any definition hold a hole or ask for one?
pub fn any_cuts(model: &Model) -> bool {
    model.defs.values().any(|d| !d.cuts.is_empty() || d.stands.as_ref().is_some_and(|s| s.cut.is_some()))
}

/// `syncOpenings(model)`: make the holes agree with the placements. Call inside an edit. → true when geometry changed.
pub fn sync_openings(model: &mut Model) -> bool {
    if !any_cuts(model) {
        return false;
    }
    let mut s = survey(model);
    let mut changed = false;
    let zs: Vec<Wanted> = s.wanting.iter().filter_map(|w| wanted(model, w)).collect();
    let found: Vec<Found> = zs.iter().map(|z| find_face(model, &mut s, z)).collect();
    let host_def = |s: &Survey, h: &Found| -> Option<String> {
        match h {
            Found::Hit { host, .. } => s.hosts.get(*host).map(|x| x.def.clone()),
            Found::Why(_) => None,
        }
    };
    let loop_of = |h: &Found| -> Vec<P3> {
        match h {
            Found::Hit { loop_, .. } => loop_.clone(),
            Found::Why(_) => Vec::new(),
        }
    };
    let mut claimed: HashSet<usize> = HashSet::new();
    let mut lost: Vec<Vec<P3>> = Vec::new();
    let mut done: HashSet<String> = HashSet::new();
    let hosts: Vec<(String, M4)> = s.hosts.iter().map(|h| (h.def.clone(), h.m)).collect();
    for (def_id, m) in hosts {
        let Some(def) = model.def(&def_id) else { continue };
        if def.cuts.is_empty() || done.contains(&def_id) {
            continue;
        }
        done.insert(def_id.clone());
        let cuts = def.cuts.clone();
        let mut keep: Vec<CutRec> = Vec::new();
        for r in cuts {
            let Some(def) = model.def(&def_id) else { break };
            let ok = intact(def, &r);
            let rl = rec_loop(def, &r);
            let i = if ok {
                found.iter().enumerate().position(|(k, h)| {
                    !claimed.contains(&k) && host_def(&s, h).as_deref() == Some(def_id.as_str()) && same_loop(&loop_of(h), &rl)
                })
            } else {
                None
            };
            if let Some(i) = i {
                claimed.insert(i);
                keep.push(r);
                let fl = found.get(i).map(&loop_of).unwrap_or_default();
                for (k, h) in found.iter().enumerate() {
                    if host_def(&s, h).as_deref() == Some(def_id.as_str()) && same_loop(&loop_of(h), &fl) {
                        claimed.insert(k);
                    }
                }
                continue;
            }
            if r.front.iter().all(|v| def.verts.has(*v)) {
                if let Some(d) = model.def_mut(&def_id) {
                    heal(d, &r);
                }
            } else {
                lost.push(r.at.iter().map(|p| apply(&m, *p)).collect());
            }
            changed = true;
        }
        if let Some(d) = model.def_mut(&def_id) {
            d.cuts = keep;
        }
    }
    let mut made: Vec<(String, Vec<P3>)> = Vec::new();
    for (k, z) in zs.iter().enumerate() {
        if claimed.contains(&k) {
            continue;
        }
        let Found::Hit { host, fid, loop_, n, rel } = find_face(model, &mut s, z) else { continue };
        let Some(hd) = s.hosts.get(host).map(|h| h.def.clone()) else { continue };
        if made.iter().any(|(d, l)| *d == hd && same_loop(l, &loop_)) {
            continue;
        }
        if rel == "hole" {
            // a hole that moved with its faces (grouped, exploded) is taken over; a hand-made one is left alone
            let hm = s.hosts.get(host).map_or(IDENT, |h| h.m);
            let world: Vec<P3> = loop_.iter().map(|p| apply(&hm, *p)).collect();
            if lost.iter().any(|l| same_loop(l, &world)) && model.def_mut(&hd).is_some_and(|d| adopt(d, &loop_)) {
                changed = true;
                made.push((hd, loop_));
            }
            continue;
        }
        let back = match model.def_mut(&hd) {
            Some(d) => find_back(d, fid, &loop_, n),
            None => None,
        };
        if matches!(back, Some(Back::Why(_))) {
            continue;
        }
        let Some(def_id) = own_host(model, &mut s, host, z) else { continue };
        if let Some(d) = model.def_mut(&def_id) {
            let b = match &back {
                Some(Back::Face { fid, loop_ }) => Some((*fid, loop_.as_slice())),
                _ => None,
            };
            cut(d, fid, &loop_, b);
        }
        made.push((def_id, loop_));
        changed = true;
    }
    if changed {
        model.bump_version();
    }
    changed
}

/// `adopt(def, hit)`: take over an existing hole that matches the outline as this definition's own.
fn adopt(def: &mut Def, loop_: &[P3]) -> bool {
    let at = |p: P3| -> Option<f64> { def.verts.iter().find(|(_, q)| len(sub(p, **q)) <= TOL).map(|(v, _)| v) };
    let front: Vec<Option<f64>> = loop_.iter().map(|p| at(*p)).collect();
    if front.iter().any(Option::is_none) {
        return false;
    }
    let front: Vec<f64> = front.into_iter().flatten().collect();
    let depth: Vec<Vec<f64>> = def
        .faces
        .values()
        .filter(|f| f.loops.len() == 1 && f.loops.first().is_some_and(|l| l.len() == 4))
        .filter_map(|f| f.loops.first().cloned())
        .collect();
    let mut back: Vec<f64> = Vec::new();
    let mut jambs: Vec<f64> = Vec::new();
    for i in 0..front.len() {
        let j = (i + 1) % front.len();
        let (Some(&fi), Some(&fj)) = (front.get(i), front.get(j)) else { break };
        let Some(q) = depth.iter().find(|l| l.contains(&fi) && l.contains(&fj)) else { break };
        let Some(k) = q.iter().position(|v| *v == fi) else { break };
        let (Some(&prev), Some(&next)) = (q.get((k + 3) % 4), q.get((k + 1) % 4)) else { break };
        back.push(if next == fj { prev } else { next });
    }
    if back.len() == front.len() {
        for (fid, f) in def.faces.iter() {
            if let Some(l) = f.loops.first() {
                if l.iter().all(|v| front.contains(v) || back.contains(v))
                    && l.iter().any(|v| back.contains(v))
                    && l.iter().any(|v| front.contains(v))
                {
                    jambs.push(fid);
                }
            }
        }
    }
    let ok = jambs.len() == front.len();
    def.cuts.push(CutRec {
        at: loop_.to_vec(),
        front,
        back: if ok { back } else { Vec::new() },
        jambs: if ok { jambs } else { Vec::new() },
    });
    true
}

/// `openingState(model, path)`: what the opening of placement `path` is now: `off` (it cuts nothing by its setting), `cut`, or why not: `none` (not on
/// a flat face), `edge` (reaches the face's edge or another opening), `back`, `deep`, `shared`.
pub fn opening_state(model: &mut Model, path: &[f64]) -> &'static str {
    let mut s = survey(model);
    let Some(w) = s.wanting.iter().find(|x| x.path.len() == path.len() && starts_with(&x.path, path)).cloned() else { return "off" };
    let Some(z) = wanted(model, &w) else { return "none" };
    match find_face(model, &mut s, &z) {
        Found::Why(w) => w,
        Found::Hit { host, fid, loop_, n, rel } => {
            let Some(hd) = s.hosts.get(host).map(|h| h.def.clone()) else { return "none" };
            if rel == "hole" {
                let yes = model.def(&hd).is_some_and(|d| d.cuts.iter().any(|r| same_loop(&loop_, &rec_loop(d, r))));
                return if yes { "cut" } else { "edge" };
            }
            match model.def_mut(&hd).and_then(|d| find_back(d, fid, &loop_, n)) {
                Some(Back::Why(w)) => w,
                _ => "shared",
            }
        }
    }
}

/// `markFrom(model, d, st, def, fid, m)`: the outline a marked face gives: `{loop, min, size}` in component definition `d`'s coordinates, from face
/// `fid` of definition `def` standing at matrix `m` inside it, laid on the component's back; or none (the face is not parallel to the back).
pub fn mark_from(model: &Model, d: &str, st_back: &str, def: &Def, fid: f64, m: &M4) -> Option<CutSetting> {
    let f = def.faces.get(fid)?;
    let bx = box_of(model, d)?;
    let a = ax(if STAND_BACK.contains(&st_back) { st_back } else { "z" });
    let mut loop_: Vec<P3> = f.loops.first()?.iter().map(|v| apply(m, def.v(*v))).collect();
    let n = norm(newell(&loop_));
    if !(n[a].abs() > 1.0 - 1e-6) {
        return None;
    }
    for p in &mut loop_ {
        p[a] = bx.min[a];
    }
    crate::stands_on::clean_cut(Some(&json!({ "loop": loop_, "min": bx.min, "size": bx.size })))
}

/// The box of [`box_of`] as the `{min, max}` box `stand_matrix` takes.
pub fn as_box3(b: &CutBox) -> Box3 {
    Box3 { min: b.min, max: [b.min[0] + b.size[0], b.min[1] + b.size[1], b.min[2] + b.size[2]] }
}
