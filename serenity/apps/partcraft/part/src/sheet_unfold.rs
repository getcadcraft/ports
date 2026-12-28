//! sheet-unfold.js — the flat pattern of a sheet metal part built by the mesh kernel (0.12 ORS4.3; DOM-free).
//!
//! `flat_from_regen(part, regen)` gives the same plain data as sheet-flat.js `sheetFlat()`: `{ kind, segs, bends, slits, forms,
//! box, area, notes, overlap, rollMarks? }` (mm, 2-D). Every triangle of the finished body that lies on the sheet's face A is
//! mapped back through the sheet state the build kept (a flat panel by its frame, a bend by the angle round its axis, a roll
//! by its developed length); what no triangle covers was cut away. The outline is what is left once edges shared by two
//! triangles cancel; the sheet's own corners are put back on their exact places, and a round hole or edge is written as a true
//! arc or circle.
//!
//! `regen` is the JSON of a rebuild: `{ results: { id: { status } }, mesh: { positions, indices, triFace? }, stats: { bbox },
//! faces, sheetmetal: { id: state } }` ([`crate::kernel::Regen::to_json`] gives exactly that). The sheet state and the flat
//! are JSON values, as in the JS.

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::sheet_check::{FlatSeg, arc_points};
use crate::sheet_flatcut::{FlatCut, cut_circle, snap_to_cuts};
use crate::sheet_gusset::{PlacedGusset, gusset_flat_marks};
use crate::sheet_mesh::{bend_flat, clip_keep, face_a_radius, near_loops, panel_flat, panel_local, sec_dirs, sec_of};
use crate::sheet_projcut::{Fit, ProjCut, fit_run, on_projected, snap_to_projected};
use crate::sheet_roll::{RollMatcher, RollPiece, RollTri, roll_circle, roll_flat, roll_key_points, roll_matcher};
use crate::sheetmetal::{bend_ids, starts_sheet};
use crate::sketch::inside_loops;
use crate::spline::P2;
use crate::vec::{self as v, V3};
use serde_json::Value;
use std::collections::HashMap;

const DEG: f64 = 180.0 / core::f64::consts::PI;

fn dist(a: P2, b: P2) -> f64 {
    js::hypot2(a[0] - b[0], a[1] - b[1])
}
fn cross2(a: P2, b: P2, c: P2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn p2(x: Option<&Value>) -> P2 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1)]
}
fn p3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn loops_of(x: Option<&Value>) -> Vec<Vec<P2>> {
    jv::arr(x).iter().map(|l| jv::arr(Some(l)).iter().map(|q| p2(Some(q))).collect()).collect()
}
/// `x || 0` for a number.
fn or0(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() { 0.0 } else { x }
}
fn num(x: f64) -> Value {
    jv::num(x)
}
fn pts_json(p: &[P2]) -> Value {
    Value::Array(p.iter().map(|q| jv::pt2(*q)).collect())
}
fn put(o: &mut Value, k: &str, x: Option<&Value>) {
    if let Some(x) = x {
        jv::set(o, k, x.clone());
    }
}
/// The key a value indexes an object by (`obj[piece]`).
fn key_of(x: Option<&Value>) -> String {
    js::string_of(x)
}

// ---------------------------------------------------------------- the sheet state of the part

/// The sheet as the last built feature of the first sheet left it: `(state, base)`; `state` may be missing.
pub struct Found<'a> {
    pub state: Option<&'a Value>,
    pub base: &'a Value,
}

fn result_status<'a>(regen: &'a Value, id: Option<&Value>) -> Option<&'a str> {
    regen.get("results").and_then(|r| r.get(js::str_of(id))).and_then(|x| x.get("status")).and_then(Value::as_str)
}

/// `sheetState(part, regen)`: `{ state, base }` or none.
pub fn sheet_state<'a>(part: &'a Value, regen: &'a Value) -> Option<Found<'a>> {
    let sm = regen.get("sheetmetal").filter(|x| jv::is_obj_like(Some(x)))?;
    let feats = jv::arr(part.get("features"));
    let st_of = |f: &Value| sm.get(js::str_of(f.get("id"))).filter(|x| jv::truthy(Some(x)));
    let base = feats.iter().find(|f| {
        starts_sheet(f) && !jv::truthy(f.get("suppressed")) && result_status(regen, f.get("id")) == Some("ok") && st_of(f).is_some()
    })?;
    let mut state = None;
    for f in feats {
        if let Some(st) = st_of(f) {
            if jv::strict_eq(st.get("baseId"), base.get("id")) && result_status(regen, f.get("id")) == Some("ok") {
                state = Some(st);
            }
        }
    }
    Some(Found { state, base })
}

// ---------------------------------------------------------------- which triangles are face A, and where they lie flat

/// What a matcher answers for a triangle: its three points in the flat's own coordinates (or several triangles).
type Hit = RollTri;
type TriFn<'a> = Box<dyn Fn(&[V3], Option<V3>, V3) -> Option<Hit> + 'a>;

struct Matcher<'a> {
    pc: &'a Value,
    order: i32,
    tri: TriFn<'a>,
}

/// For each piece: `tri(ps, n, cen)` → the triangle in the piece's flat coordinates when it is on the piece's face A.
fn matchers<'a>(state: &'a Value, size: f64) -> Vec<Matcher<'a>> {
    let th = jv::n(state, "t");
    let tol = 4e-6 * size + 4e-4;
    let mut out: Vec<Matcher<'a>> = Vec::new();
    for pc in jv::arr(state.get("pieces")) {
        let k = jv::s(pc, "k");
        if k == "panel" {
            let nb = p3(pc.get("nB"));
            let region = loops_of(pc.get("region"));
            out.push(Matcher {
                pc,
                order: 1,
                tri: Box::new(move |ps, n, cen| {
                    if let Some(n) = n {
                        if -v::dot(n, nb) < 0.985 {
                            return None;
                        }
                    }
                    let ls: Vec<V3> = ps.iter().map(|q| panel_local(pc, *q)).collect();
                    if ls.iter().any(|l| l[2].abs() > tol) {
                        return None;
                    }
                    let lc = panel_local(pc, cen);
                    let c2 = [lc[0], lc[1]];
                    if !inside_loops(&region, c2) && !near_loops(&region, c2, tol * 4.0) {
                        return None;
                    }
                    Some(RollTri::One(ls.iter().map(|l| [l[0], l[1]]).collect()))
                }),
            });
        } else if k == "roll" {
            let m: RollMatcher = roll_matcher(pc, th, tol);
            out.push(Matcher { pc, order: 0, tri: Box::new(move |ps, n, cen| m.tri(ps, n, cen)) });
        } else if !jv::truthy(pc.get("virtual")) {
            let sec = pc.get("sec").unwrap_or(&Value::Null);
            let ra = face_a_radius(pc, th);
            let theta = jv::n(pc, "theta");
            let delta = theta / jv::n(pc, "nseg");
            let chord = 1.0 - js::cos(delta / 2.0);
            let arc = jv::truthy(sec.get("arc"));
            let r3 = jv::n(pc, "r3");
            let length = or0(jv::n(pc, "length"));
            let n_arc = {
                let x = jv::n(pc, "nArc");
                if x == 0.0 || x.is_nan() { 64.0 } else { x }
            };
            let arc_sag =
                if arc { (jv::n(sec, "R") + r3 + th + length) * (1.0 - js::cos(core::f64::consts::PI / js::max(8.0, n_arc))) } else { 0.0 };
            let s_tol = if arc { tol / js::max(1.0, jv::n(sec, "R")) + 2e-3 } else { tol };
            let (s0, s1) = (jv::n(pc, "s0"), jv::n(pc, "s1"));
            let in_s = move |s: f64| s >= s0 - s_tol && s <= s1 + s_tol;
            let ba = jv::n(pc, "ba");
            let a_is_v = jv::truthy(pc.get("aIsV"));
            let wanted = move |nu: f64, nv: f64, s: f64| -> V3 {
                let (u3, v3) = sec_dirs(sec, s);
                v::add(v::mul(u3, nu), v::mul(v3, nv))
            };
            if k == "bend" {
                out.push(Matcher {
                    pc,
                    order: 0,
                    tri: Box::new(move |ps, n, cen| {
                        let mut raw: Vec<(f64, Option<f64>, f64)> = Vec::new();
                        for q in ps {
                            let [s, u, vv] = sec_of(sec, *q);
                            if !in_s(s) {
                                return None;
                            }
                            let rad = js::hypot2(u, r3 - vv);
                            if rad > ra + tol + arc_sag || rad < ra * (1.0 - chord) - tol - arc_sag {
                                return None;
                            }
                            let mut psi = js::atan2(u, r3 - vv);
                            if psi < -js::max(0.05, 3.0 * tol / ra) {
                                psi += 2.0 * core::f64::consts::PI;
                            }
                            let slack = js::min(delta / 2.0, 4.0 * (tol + arc_sag) / js::max(ra, 1e-6));
                            // where a curved bend meets a faceted face, points lie on the facet's chord, a sag inside the true edge
                            let on_chord = arc && u < 0.0 && u >= -(arc_sag + tol) && (vv - if a_is_v { 0.0 } else { -th }).abs() <= tol;
                            if on_chord {
                                raw.push((s, None, u));
                                continue;
                            }
                            if psi < -slack || psi > theta + slack {
                                return None;
                            }
                            if psi.abs() * ra <= 2.0 * tol {
                                psi = 0.0;
                            }
                            if (psi - theta).abs() * ra <= 2.0 * tol {
                                psi = theta;
                            }
                            // ORS4.30: a point a hair off the bend keeps its true distance on the flat side it is on
                            if psi < 0.0 {
                                raw.push((s, None, u));
                                continue;
                            }
                            if psi > theta {
                                raw.push((s, None, ba + ra * js::tan(psi - theta)));
                                continue;
                            }
                            raw.push((s, Some(psi), 0.0));
                        }
                        if let Some(n) = n {
                            let [s, u, vv] = sec_of(sec, cen);
                            let psi = js::atan2(u, r3 - vv);
                            let sense = if a_is_v { -1.0 } else { 1.0 };
                            if v::dot(n, wanted(sense * js::sin(psi), -sense * js::cos(psi), s)) < js::cos(js::min(1.0, delta * 1.2 + 0.05))
                            {
                                return None;
                            }
                        }
                        Some(RollTri::One(raw.into_iter().map(|(s, psi, u)| [s, psi.map_or(u, |p| ba * p / theta)]).collect()))
                    }),
                });
            } else {
                let th0 = theta;
                let pp = [ra * js::sin(th0), r3 - ra * js::cos(th0)];
                let dir = [js::cos(th0), js::sin(th0)];
                let nr = [js::sin(th0), -js::cos(th0)];
                let length_raw = jv::n(pc, "length");
                out.push(Matcher {
                    pc,
                    order: 0,
                    tri: Box::new(move |ps, n, cen| {
                        let mut raw: Vec<P2> = Vec::new();
                        for q in ps {
                            let [s, u, vv] = sec_of(sec, *q);
                            if !in_s(s) {
                                return None;
                            }
                            let off = (u - pp[0]) * nr[0] + (vv - pp[1]) * nr[1];
                            let mut w = (u - pp[0]) * dir[0] + (vv - pp[1]) * dir[1];
                            if off.abs() > tol + arc_sag || w < -tol - arc_sag || w > length_raw + tol + arc_sag {
                                return None;
                            }
                            if w.abs() <= 2.0 * tol {
                                w = 0.0;
                            }
                            raw.push([s, ba + js::max(0.0, w)]);
                        }
                        if let Some(n) = n {
                            let [s, _, _] = sec_of(sec, cen);
                            let sense = if a_is_v { -1.0 } else { 1.0 };
                            if v::dot(n, wanted(sense * nr[0], sense * nr[1], s)) < 0.97 {
                                return None;
                            }
                        }
                        Some(RollTri::One(raw))
                    }),
                });
            }
        }
    }
    out.sort_by_key(|m| m.order);
    out
}

/// A panel's local triangle cut by its clip lines (a converted sharp corner), as a list of triangles.
pub fn clip_tri(tri: &[P2], clips: &[Value]) -> Vec<[P2; 3]> {
    let mut loops: Vec<Vec<P2>> = vec![tri.to_vec()];
    for c in clips {
        loops = clip_keep(&loops, c);
    }
    let mut out = Vec::new();
    for l in &loops {
        for i in 1..l.len().saturating_sub(1) {
            out.push([l[0], l[i], l[i + 1]]);
        }
    }
    out
}

fn area_pts(p: &[P2]) -> f64 {
    let n = p.len();
    let mut s = 0.0;
    for i in 0..n {
        let (a, b) = (p[i], p[(i + 1) % n]);
        s += a[0] * b[1] - b[0] * a[1];
    }
    s / 2.0
}

/// A gusset in the flat: the strip it is pressed into and what is marked there.
pub struct GussetFlat {
    pub rect: Vec<P2>,
    pub form: Value,
}
/// A shape pressed across a bend, in the flat.
pub struct BendFormFlat {
    pub rect: Vec<P2>,
    pub fill: Vec<Vec<P2>>,
    pub cuts: Vec<Value>,
    pub form: Value,
}

fn placed_gusset(g: &Value) -> PlacedGusset {
    PlacedGusset {
        style: jv::s(g, "style").to_string(),
        width: jv::n(g, "width"),
        h: jv::n(g, "H"),
        edge: jv::n(g, "edge"),
        lp: jv::n(g, "lp"),
        sin_half: jv::n(g, "sinHalf"),
        s: jv::n(g, "s"),
    }
}

/// 0.16: the gussets in the flat: the strip of the sheet each one is pressed into (counter-clockwise) and what is marked there.
pub fn gussets_flat(state: &Value) -> Vec<GussetFlat> {
    let mut out = Vec::new();
    for b in jv::arr(state.get("pieces")) {
        if jv::s(b, "k") != "bend" || jv::arr(b.get("gussets")).is_empty() {
            continue;
        }
        let fm = b.get("fm").unwrap_or(&Value::Null);
        let ba = jv::n(b, "ba");
        for g in jv::arr(b.get("gussets")) {
            let m = gusset_flat_marks(&placed_gusset(g), ba);
            let at = |q: [f64; 2]| bend_flat(fm, q[0], q[1]);
            let [s0, s1, d0, d1] = m.bbox;
            let mut rect: Vec<P2> = [[s0, d0], [s1, d0], [s1, d1], [s0, d1]].iter().map(|q| at(*q)).collect();
            if area_pts(&rect) < 0.0 {
                rect.reverse();
            }
            let mut form = jv::obj(vec![("kind", "gusset".into())]);
            put(&mut form, "name", g.get("name"));
            put(&mut form, "fid", g.get("fid"));
            jv::set(&mut form, "centre", jv::pt2(at([jv::n(g, "s"), ba / 2.0])));
            jv::set(&mut form, "angle", num(0.0));
            jv::set(&mut form, "up", jv::truthy(b.get("up")).into());
            jv::set(&mut form, "outline", pts_json(&m.outline.iter().map(|q| at(*q)).collect::<Vec<_>>()));
            jv::set(&mut form, "marks", Value::Array(vec![pts_json(&m.line.iter().map(|q| at(*q)).collect::<Vec<_>>())]));
            out.push(GussetFlat { rect, form });
        }
    }
    out
}

/// 0.16 MW.1676: the shapes pressed across bends, in the flat: the strip each is pressed into is filled again.
pub fn bend_forms_flat(state: &Value) -> Vec<BendFormFlat> {
    let mut out = Vec::new();
    for b in jv::arr(state.get("pieces")) {
        if jv::s(b, "k") != "bend" || jv::arr(b.get("forms")).is_empty() {
            continue;
        }
        let bfm = b.get("fm").unwrap_or(&Value::Null);
        for fm in jv::arr(b.get("forms")) {
            let at = |q: &Value| {
                let a = p2(Some(q));
                bend_flat(bfm, a[0], a[1])
            };
            let seg = |sg: &Value| -> Vec<P2> { jv::arr(Some(sg)).iter().map(at).collect() };
            let mut rect: Vec<P2> = seg(fm.get("strip").unwrap_or(&Value::Null));
            if area_pts(&rect) < 0.0 {
                rect.reverse();
            }
            let cen =
                p2(Some(&Value::Array(vec![fm.get("s").cloned().unwrap_or(Value::Null), fm.get("d").cloned().unwrap_or(Value::Null)])));
            let centre = bend_flat(bfm, cen[0], cen[1]);
            let fill: Vec<Vec<P2>> = jv::arr(fm.get("fill")).iter().map(|tr| seg(tr)).collect();
            let cuts: Vec<Value> = jv::arr(fm.get("cuts"))
                .iter()
                .map(|sg| {
                    let s = jv::arr(Some(sg));
                    let mut c = jv::obj(vec![
                        ("a", jv::pt2(s.first().map_or([f64::NAN; 2], |q| at(q)))),
                        ("b", jv::pt2(s.get(1).map_or([f64::NAN; 2], |q| at(q)))),
                    ]);
                    put(&mut c, "fid", fm.get("fid"));
                    c
                })
                .collect();
            let mut form = jv::obj(vec![]);
            put(&mut form, "kind", fm.get("shape"));
            put(&mut form, "name", fm.get("name"));
            put(&mut form, "fid", fm.get("fid"));
            jv::set(&mut form, "centre", jv::pt2(centre));
            put(&mut form, "angle", fm.get("angle"));
            put(&mut form, "up", fm.get("up"));
            jv::set(&mut form, "onBend", true.into());
            jv::set(&mut form, "outline", pts_json(&seg(fm.get("outline").unwrap_or(&Value::Null))));
            if jv::truthy(fm.get("circle")) {
                jv::set(
                    &mut form,
                    "circle",
                    jv::obj(vec![("c", jv::pt2(centre)), ("r", num(jv::n(fm.get("circle").unwrap_or(&Value::Null), "r")))]),
                );
            }
            if jv::truthy(fm.get("marks")) {
                jv::set(&mut form, "marks", Value::Array(jv::arr(fm.get("marks")).iter().map(|sg| pts_json(&seg(sg))).collect()));
            }
            if jv::truthy(fm.get("tabs")) {
                jv::set(&mut form, "tabs", pts_json(&seg(fm.get("tabs").unwrap_or(&Value::Null))));
            }
            if jv::truthy(fm.get("hole")) {
                jv::set(
                    &mut form,
                    "hole",
                    jv::obj(vec![("c", jv::pt2(centre)), ("r", num(jv::n(fm.get("hole").unwrap_or(&Value::Null), "r")))]),
                );
            }
            out.push(BendFormFlat { rect, fill, cuts, form });
        }
    }
    out
}

/// The parts of a convex polygon on each side of the line through a and b: `[left, right]`.
pub fn split(poly: &[P2], a: P2, b: P2) -> (Vec<P2>, Vec<P2>) {
    let side = |p: P2| cross2(a, b, p);
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        let (sp, sq) = (side(p), side(q));
        if sp >= 0.0 {
            left.push(p);
        }
        if sp <= 0.0 {
            right.push(p);
        }
        if sp * sq < 0.0 {
            let k = sp / (sp - sq);
            let x = [p[0] + (q[0] - p[0]) * k, p[1] + (q[1] - p[1]) * k];
            left.push(x);
            right.push(x);
        }
    }
    (left, right)
}

/// The triangle less the counter-clockwise convex quadrilaterals, as triangles.
pub fn less_rects(tri: &[P2], rects: &[Vec<P2>]) -> Vec<[P2; 3]> {
    let mut pieces: Vec<Vec<P2>> = vec![tri.to_vec()];
    for r in rects {
        let mut next: Vec<Vec<P2>> = Vec::new();
        for poly in &pieces {
            let apart = (0..2).any(|k| {
                js::max_of(poly.iter().map(|p| p[k])) <= js::min_of(r.iter().map(|p| p[k]))
                    || js::min_of(poly.iter().map(|p| p[k])) >= js::max_of(r.iter().map(|p| p[k]))
            });
            if apart {
                next.push(poly.clone());
                continue;
            }
            let mut inside = poly.clone();
            let mut i = 0;
            while i < r.len() && inside.len() >= 3 {
                let (left, right) = split(&inside, r[i], r[(i + 1) % r.len()]);
                if right.len() >= 3 {
                    next.push(right);
                }
                inside = left;
                i += 1;
            }
        }
        pieces = next;
    }
    let mut out = Vec::new();
    for l in &pieces {
        for i in 1..l.len().saturating_sub(1) {
            out.push([l[0], l[i], l[i + 1]]);
        }
    }
    out
}

/// The exact corners of the sheet's own pieces in the flat: rounding in the mesh is undone against them.
pub fn key_points(state: &Value) -> Vec<P2> {
    let mut pts = Vec::new();
    for pc in jv::arr(state.get("pieces")) {
        let k = jv::s(pc, "k");
        if k == "panel" {
            for l in jv::arr(pc.get("region")) {
                for q in jv::arr(Some(l)) {
                    let a = p2(Some(q));
                    pts.push(panel_flat(pc, a[0], a[1]));
                }
            }
        } else if k == "roll" {
            pts.extend(roll_key_points(&RollPiece::from_json(pc)));
        } else {
            let fm = pc.get("fm").unwrap_or(&Value::Null);
            let (s0, s1, ba) = (jv::n(pc, "s0"), jv::n(pc, "s1"), jv::n(pc, "ba"));
            if !jv::truthy(fm.get("arc")) {
                for s in [s0, s1] {
                    for d in [0.0, ba / 2.0, ba] {
                        pts.push(bend_flat(fm, s, d));
                    }
                }
            } else {
                let mut ds = vec![0.0, ba];
                if jv::truthy(pc.get("length")) {
                    ds.push(ba + jv::n(pc, "length"));
                }
                for s in [s0, s1] {
                    for d in &ds {
                        pts.push(bend_flat(fm, s, *d));
                    }
                }
            }
        }
    }
    pts
}

/// Points merged within M: the first one put in a place keeps its coordinates.
pub struct PointStore {
    m: f64,
    cells: HashMap<(i64, i64), Vec<usize>>,
    pub pts: Vec<P2>,
    known: HashMap<(u64, u64), usize>,
}

fn bits(x: f64) -> u64 {
    if x == 0.0 {
        0
    } else if x.is_nan() {
        u64::MAX
    } else {
        x.to_bits()
    }
}

impl PointStore {
    pub fn new(m: f64) -> PointStore {
        PointStore { m, cells: HashMap::new(), pts: Vec::new(), known: HashMap::new() }
    }
    fn place(&mut self, p: P2) -> usize {
        let m = self.m;
        let cx = js::i64_of((p[0] / m).floor());
        let cy = js::i64_of((p[1] / m).floor());
        let mut best: Option<usize> = None;
        let mut bd = m;
        for i in -1..=1 {
            for j in -1..=1 {
                if let Some(ids) = self.cells.get(&(cx + i, cy + j)) {
                    for &id in ids {
                        let d = self.pts.get(id).map_or(f64::NAN, |q| dist(*q, p));
                        if d <= bd {
                            bd = d;
                            best = Some(id);
                        }
                    }
                }
            }
        }
        if let Some(b) = best {
            return b;
        }
        let id = self.pts.len();
        self.pts.push(p);
        self.cells.entry((cx, cy)).or_default().push(id);
        id
    }
    /// One vertex, one point: asked again, it must not land on a neighbor that was stored in between.
    pub fn add(&mut self, p: P2) -> usize {
        let key = (bits(p[0]), bits(p[1]));
        if let Some(id) = self.known.get(&key) {
            return *id;
        }
        let id = self.place(p);
        self.known.insert(key, id);
        id
    }
}

/// What an edge of the outline lies on: a circle (centre, radius), or a projected outline's fit tolerance.
#[derive(Clone, Copy, Debug)]
pub enum Tag {
    Circle(P2, f64),
    Fit(f64),
}

#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub i: usize,
    pub j: usize,
    pub tag: Option<Tag>,
}

struct Counted {
    i: usize,
    j: usize,
    n: i64,
    tag: Option<Tag>,
}
#[derive(Default)]
struct Count {
    list: Vec<Counted>,
    at: HashMap<(usize, usize), usize>,
}
impl Count {
    fn push(&mut self, i: usize, j: usize, tag: Option<Tag>) {
        if i == j {
            return;
        }
        if let Some(&bi) = self.at.get(&(j, i)) {
            if let Some(back) = self.list.get_mut(bi) {
                if back.n > 0 {
                    back.n -= 1;
                    return;
                }
            }
        }
        if let Some(&ei) = self.at.get(&(i, j)) {
            if let Some(e) = self.list.get_mut(ei) {
                e.n += 1;
                if tag.is_some() {
                    e.tag = tag;
                }
            }
        } else {
            self.at.insert((i, j), self.list.len());
            self.list.push(Counted { i, j, n: 1, tag });
        }
    }
}

/// Directed edges less their opposites: what is left is the outline. Edges that only partly cover each other are split at
/// every point lying on them first.
pub fn boundary(tris: &[[usize; 3]], store: &PointStore, m: f64, tags: &HashMap<(usize, usize), Tag>) -> Vec<Edge> {
    let pp = &store.pts;
    let mut count = Count::default();
    for tr in tris {
        for k in 0..3 {
            let (i, j) = (tr[k], tr[(k + 1) % 3]);
            count.push(i, j, tags.get(&(i.min(j), i.max(j))).copied());
        }
    }
    let left: Vec<Counted> = count.list.into_iter().filter(|e| e.n > 0).collect();
    // split at points lying inside an edge, then cancel again
    let mut ends: Vec<usize> = Vec::new();
    {
        let mut seen: std::collections::HashSet<usize> = std::collections::HashSet::new();
        for e in &left {
            for x in [e.i, e.j] {
                if seen.insert(x) {
                    ends.push(x);
                }
            }
        }
    }
    let pt = |i: usize| pp.get(i).copied().unwrap_or([f64::NAN; 2]);
    let sorted: Vec<Vec<usize>> = (0..2)
        .map(|k| {
            let mut s = ends.clone();
            s.sort_by(|a, b| (pt(*a)[k] - pt(*b)[k]).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
            s
        })
        .collect();
    let first_from = |k: usize, val: f64| -> usize {
        let (mut lo, mut hi) = (0usize, sorted[k].len());
        while lo < hi {
            let mid = (lo + hi) >> 1;
            if pt(sorted[k][mid])[k] < val {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    };
    let mut count = Count::default();
    for e in &left {
        let (a, b) = (pt(e.i), pt(e.j));
        let l = dist(a, b);
        let (dx, dy) = ((b[0] - a[0]) / l, (b[1] - a[1]) / l);
        let mut on: Vec<(f64, usize)> = Vec::new();
        let opts: Vec<(usize, usize, usize)> =
            (0..2).map(|x| (x, first_from(x, js::min(a[x], b[x]) - 2.0 * m), first_from(x, js::max(a[x], b[x]) + 2.0 * m))).collect();
        let (k, i0, i1) = {
            let mut best = opts[0];
            if (opts[1].2 as i64 - opts[1].1 as i64) < (opts[0].2 as i64 - opts[0].1 as i64) {
                best = opts[1];
            }
            best
        };
        for at in i0..i1 {
            let Some(&q) = sorted[k].get(at) else { break };
            if q == e.i || q == e.j {
                continue;
            }
            let p = pt(q);
            let s = (p[0] - a[0]) * dx + (p[1] - a[1]) * dy;
            if s > m && s < l - m && ((p[0] - a[0]) * dy - (p[1] - a[1]) * dx).abs() <= m {
                on.push((s, q));
            }
        }
        on.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(core::cmp::Ordering::Equal));
        let mut chain = vec![e.i];
        chain.extend(on.iter().map(|x| x.1));
        chain.push(e.j);
        for _ in 0..e.n {
            for w in chain.windows(2) {
                count.push(w[0], w[1], e.tag);
            }
        }
    }
    let mut out = Vec::new();
    for e in &count.list {
        for _ in 0..e.n.max(0) {
            out.push(Edge { i: e.i, j: e.j, tag: e.tag });
        }
    }
    out
}

/// A vertex of a loop: its point, and the tag of the edge leaving it.
#[derive(Clone, Copy, Debug)]
pub struct LoopV {
    pub id: usize,
    pub p: P2,
    pub tag: Option<Tag>,
}

/// Boundary edges → closed loops of vertices. The sheet lies left of every edge.
pub fn chain_loops(edges: &[Edge], pp: &[P2]) -> Vec<Vec<LoopV>> {
    let pt = |i: usize| pp.get(i).copied().unwrap_or([f64::NAN; 2]);
    let mut from: HashMap<usize, Vec<usize>> = HashMap::new();
    for (ei, e) in edges.iter().enumerate() {
        from.entry(e.i).or_default().push(ei);
    }
    let mut used = vec![false; edges.len()];
    let mut loops = Vec::new();
    for start in 0..edges.len() {
        if used[start] {
            continue;
        }
        let mut lp: Vec<LoopV> = Vec::new();
        let mut cur = Some(start);
        while let Some(ei) = cur {
            if used[ei] {
                break;
            }
            used[ei] = true;
            let e = edges[ei];
            lp.push(LoopV { id: e.i, p: pt(e.i), tag: e.tag });
            let next: Vec<usize> = from.get(&e.j).map_or_else(Vec::new, |l| l.iter().copied().filter(|x| !used[*x]).collect());
            cur = if next.len() <= 1 {
                next.first().copied()
            } else {
                // two ways on: the one turning furthest right keeps the loops simple
                let back = js::atan2(pt(e.i)[1] - pt(e.j)[1], pt(e.i)[0] - pt(e.j)[0]);
                let turn = |x: usize| {
                    let xe = edges[x];
                    let mut a = js::atan2(pt(xe.j)[1] - pt(xe.i)[1], pt(xe.j)[0] - pt(xe.i)[0]) - back;
                    while a <= 1e-9 {
                        a += 2.0 * core::f64::consts::PI;
                    }
                    a
                };
                let mut q = next[0];
                for &x in &next[1..] {
                    if turn(x) < turn(q) {
                        q = x;
                    }
                }
                Some(q)
            };
        }
        if lp.len() >= 3 {
            loops.push(lp);
        }
    }
    loops
}

/// `loopArea(loop)`: the signed area of a loop of vertices.
pub fn loop_area(l: &[LoopV]) -> f64 {
    let mut s = 0.0;
    for (i, v0) in l.iter().enumerate() {
        let q = l[(i + 1) % l.len()].p;
        s += v0.p[0] * q[1] - q[0] * v0.p[1];
    }
    s / 2.0
}

/// Douglas-Peucker: the points of an open run that keep every dropped point within tol of the lines kept.
pub fn simplify(pts: &[P2], tol: f64) -> Vec<P2> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let (a, b) = (pts[0], pts[pts.len() - 1]);
    let l = dist(a, b);
    let mut at: Option<usize> = None;
    let mut far = tol;
    for (i, p) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let d = if l < 1e-12 {
            dist(a, *p)
        } else {
            let k = js::max(0.0, js::min(1.0, ((p[0] - a[0]) * (b[0] - a[0]) + (p[1] - a[1]) * (b[1] - a[1])) / (l * l)));
            dist(*p, [a[0] + k * (b[0] - a[0]), a[1] + k * (b[1] - a[1])])
        };
        if d > far {
            far = d;
            at = Some(i);
        }
    }
    let Some(at) = at else { return vec![a, b] };
    let mut left = simplify(&pts[..=at], tol);
    left.pop();
    left.extend(simplify(&pts[at..], tol));
    left
}

/// One piece of an outline.
#[derive(Clone, Debug)]
pub enum Sg {
    Line(P2, P2),
    Poly(Vec<P2>),
    Circle(P2, f64),
    /// centre, radius, a0, a1 (degrees), from, to, sweep (the last three are dropped from the result)
    Arc {
        c: P2,
        r: f64,
        a0: f64,
        a1: f64,
        from: P2,
        to: P2,
        sweep: f64,
    },
}

impl Sg {
    /// The segment as the flat's `segs` entry (an arc without its `from`, `to` and `sweep`).
    pub fn to_flat(&self) -> FlatSeg {
        match self {
            Sg::Line(a, b) => FlatSeg::Line(*a, *b),
            Sg::Poly(p) => FlatSeg::Poly(p.clone()),
            Sg::Circle(c, r) => FlatSeg::Circle { c: *c, r: *r },
            Sg::Arc { c, r, a0, a1, .. } => FlatSeg::Arc { c: *c, r: *r, a0: *a0, a1: *a1 },
        }
    }
}

/// A run of straight points → line segments, long runs of gently turning short pieces as one polyline.
pub fn straight_segs(pts: &[P2], tol: f64) -> Vec<Sg> {
    let q = simplify(pts, tol);
    let turn = |i: usize| {
        let (a, b, c) = (q[i - 1], q[i], q[i + 1]);
        js::atan2(cross2(a, b, c), (b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1])).abs()
    };
    let mut segs = Vec::new();
    let mut i = 0;
    while i + 1 < q.len() {
        let mut j = i + 1;
        while j + 1 < q.len() && turn(j) < 15.0 / DEG {
            j += 1;
        }
        if j - i >= 4 {
            segs.push(Sg::Poly(q[i..=j].to_vec()));
            i = j;
        } else {
            segs.push(Sg::Line(q[i], q[i + 1]));
            i += 1;
        }
    }
    segs
}

fn same_tag(a: Option<Tag>, b: Option<Tag>, m: f64) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => match (x, y) {
            (Tag::Fit(_), Tag::Fit(_)) => true,
            (Tag::Fit(_), _) | (_, Tag::Fit(_)) => false,
            (Tag::Circle(c1, r1), Tag::Circle(c2, r2)) => dist(c1, c2) <= 4.0 * m && (r1 - r2).abs() <= 4.0 * m,
        },
        _ => false,
    }
}

/// A loop → segments (arcs and circles where the edges say which circle they lie on) and its area.
pub fn loop_segs(lp: &[LoopV], m: f64) -> (Vec<Sg>, f64) {
    let n = lp.len();
    let on_circle = |p: P2, c: P2, r: f64| {
        let (dx, dy) = (p[0] - c[0], p[1] - c[1]);
        let l = js::hypot2(dx, dy);
        [c[0] + dx * r / l, c[1] + dy * r / l]
    };
    let ang = |p: P2, c: P2| (js::atan2(p[1] - c[1], p[0] - c[0]) * DEG + 360.0) % 360.0;
    if n >= 6 && lp.iter().all(|x| matches!(x.tag, Some(Tag::Circle(..))) && same_tag(x.tag, lp[0].tag, m)) {
        if let Some(Tag::Circle(c, r)) = lp[0].tag {
            let hole = loop_area(lp) < 0.0;
            return (vec![Sg::Circle(c, r)], (if hole { -1.0 } else { 1.0 }) * core::f64::consts::PI * r * r);
        }
    }
    // start where the kind of edge changes (else at the sharpest corner)
    let mut start: Option<usize> = (0..n).find(|&i| !same_tag(lp[i].tag, lp[(i + n - 1) % n].tag, m));
    if start.is_none() {
        let mut best = -1.0;
        for i in 0..n {
            let (a, b, c) = (lp[(i + n - 1) % n].p, lp[i].p, lp[(i + 1) % n].p);
            let x = js::atan2(cross2(a, b, c), (b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1])).abs();
            if x > best {
                best = x;
                start = Some(i);
            }
        }
    }
    let start = start.unwrap_or(0);
    let at = |k: usize| lp[(start + k) % n];
    let mut segs: Vec<Sg> = Vec::new();
    let mut k = 0;
    while k < n {
        let mut mm = k + 1;
        while mm < n && same_tag(at(mm).tag, at(k).tag, m) {
            mm += 1;
        }
        let pts: Vec<P2> = (k..=mm).map(|i| at(i).p).collect();
        match at(k).tag {
            Some(Tag::Fit(tol)) => {
                // MW.1801: a projected outline: arcs and lines within its tolerance
                for g in fit_run(&pts, tol) {
                    match g {
                        Fit::Line { a, b } => segs.push(Sg::Line(a, b)),
                        Fit::Arc { c, r, sweep, from, to } => segs.push(Sg::Arc {
                            c,
                            r,
                            a0: ang(if sweep > 0.0 { from } else { to }, c),
                            a1: ang(if sweep > 0.0 { to } else { from }, c),
                            from,
                            to,
                            sweep,
                        }),
                    }
                }
            }
            Some(Tag::Circle(c, r)) => {
                let mut sweep = 0.0;
                for i in 0..pts.len() - 1 {
                    sweep += js::atan2(
                        cross2(c, pts[i], pts[i + 1]),
                        (pts[i][0] - c[0]) * (pts[i + 1][0] - c[0]) + (pts[i][1] - c[1]) * (pts[i + 1][1] - c[1]),
                    );
                }
                let a = on_circle(pts[0], c, r);
                let b = on_circle(pts[pts.len() - 1], c, r);
                let ccw = sweep > 0.0;
                segs.push(Sg::Arc {
                    c,
                    r,
                    a0: ang(if ccw { a } else { b }, c),
                    a1: ang(if ccw { b } else { a }, c),
                    from: a,
                    to: b,
                    sweep,
                });
            }
            None => segs.extend(straight_segs(&pts, m)),
        }
        k = mm;
    }
    // a straight run cut in two by where the loop started
    if segs.len() > 2 {
        let nl = segs.len();
        if let (Sg::Line(fa, fb), Sg::Line(la, lb)) = (segs[0].clone(), segs[nl - 1].clone()) {
            if dist(lb, fa) <= m {
                let l = dist(la, fb);
                if l > m && cross2(la, fa, fb).abs() / l <= m {
                    segs[0] = Sg::Line(la, fb);
                    segs.pop();
                }
            }
        }
    }
    let mut area = 0.0;
    let mut chord = |a: P2, b: P2| area += (a[0] * b[1] - b[0] * a[1]) / 2.0;
    let mut arc_extra = 0.0;
    for s in &segs {
        match s {
            Sg::Line(a, b) => chord(*a, *b),
            Sg::Poly(p) => {
                for w in p.windows(2) {
                    chord(w[0], w[1]);
                }
            }
            Sg::Arc { r, from, to, sweep, .. } => {
                chord(*from, *to);
                arc_extra += r * r * (sweep - js::sin(*sweep)) / 2.0;
            }
            Sg::Circle(..) => {}
        }
    }
    (segs, area + arc_extra)
}

/// Where a line (point p, unit d) runs inside the outline: `[min, max]` of the distance along it between lo and hi, or none.
pub fn inside_span(p: P2, d: P2, lo: f64, hi: f64, polys: &[Vec<P2>]) -> Option<[f64; 2]> {
    let mut hits: Vec<f64> = Vec::new();
    for poly in polys {
        for w in poly.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
            let den = d[0] * ey - d[1] * ex;
            if den.abs() < 1e-12 {
                continue;
            }
            let k = ((a[0] - p[0]) * d[1] - (a[1] - p[1]) * d[0]) / den;
            if k < 0.0 || k >= 1.0 {
                continue;
            }
            hits.push(((a[0] - p[0]) * ey - (a[1] - p[1]) * ex) / den);
        }
    }
    hits.sort_by(|x, y| x.partial_cmp(y).unwrap_or(core::cmp::Ordering::Equal));
    let (mut from, mut to) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut i = 0;
    while i + 1 < hits.len() {
        let a = js::max(lo, hits[i]);
        let b = js::min(hi, hits[i + 1]);
        if b - a > 1e-6 {
            from = js::min(from, a);
            to = js::max(to, b);
        }
        i += 2;
    }
    if to > from { Some([from, to]) } else { None }
}

/// Does the outline cross itself (two parts of the sheet lying on each other in the flat)?
pub fn overlaps(polys: &[Vec<P2>], m: f64) -> bool {
    let mut segs: Vec<[P2; 2]> = Vec::new();
    for poly in polys {
        for w in poly.windows(2) {
            segs.push([w[0], w[1]]);
        }
    }
    if segs.len() > 4000 {
        return false;
    }
    segs.sort_by(|a, b| js::min(a[0][0], a[1][0]).partial_cmp(&js::min(b[0][0], b[1][0])).unwrap_or(core::cmp::Ordering::Equal));
    let side = |a: P2, b: P2, p: P2| {
        let l = dist(a, b);
        let x = cross2(a, b, p) / l;
        if x > 2.0 * m {
            1.0
        } else if x < -2.0 * m {
            -1.0
        } else {
            0.0
        }
    };
    for i in 0..segs.len() {
        let [a, b] = segs[i];
        let max_x = js::max(a[0], b[0]);
        for sj in &segs[i + 1..] {
            let [c, d] = *sj;
            if js::min(c[0], d[0]) > max_x {
                break;
            }
            if side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0 {
                return true;
            }
        }
    }
    false
}

/// 0.16: a simple polygon (counter-clockwise or not) cut into triangles by ear clipping.
pub fn ear_clip(pts: &[P2]) -> Vec<[P2; 3]> {
    let n = pts.len();
    let mut idx: Vec<usize> = (0..n).collect();
    let mut a2 = 0.0;
    for (i, p) in pts.iter().enumerate() {
        let q = pts[(i + 1) % n];
        a2 += p[0] * q[1] - q[0] * p[1];
    }
    if a2 < 0.0 {
        idx.reverse();
    }
    let cr = |a: P2, b: P2, c: P2| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let mut out = Vec::new();
    let mut guard = (idx.len() * idx.len() + 10) as i64;
    while idx.len() > 3 && guard > 0 {
        guard -= 1;
        let mut cut = false;
        for k in 0..idx.len() {
            let (i0, i1, i2) = (idx[(k + idx.len() - 1) % idx.len()], idx[k], idx[(k + 1) % idx.len()]);
            let (a, b, c) = (pts[i0], pts[i1], pts[i2]);
            if cr(a, b, c) <= 1e-12 {
                continue;
            }
            if idx.iter().any(|&j| {
                j != i0 && j != i1 && j != i2 && cr(a, b, pts[j]) >= -1e-12 && cr(b, c, pts[j]) >= -1e-12 && cr(c, a, pts[j]) >= -1e-12
            }) {
                continue;
            }
            out.push([a, b, c]);
            idx.remove(k);
            cut = true;
            break;
        }
        if !cut {
            break;
        }
    }
    if idx.len() == 3 {
        out.push([pts[idx[0]], pts[idx[1]], pts[idx[2]]]);
    }
    out
}

/// Slit bend reliefs: at each offset end of a slit edge flange, an open cut line from the plate's edge inward, square to the
/// edge and as long as the rectangular relief is deep (bend radius + thickness).
pub fn slit_lines(part: &Value, regen: &Value, state: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    for f in jv::arr(part.get("features")) {
        if jv::s(f, "type") != "sheetflange"
            || jv::s(f, "relief") != "slit"
            || jv::truthy(f.get("suppressed"))
            || result_status(regen, f.get("id")) != Some("ok")
        {
            continue;
        }
        let ids = state.get("flanges").and_then(|fl| fl.get(js::str_of(f.get("id"))));
        for id in jv::arr(ids) {
            let Some(bend) = jv::arr(state.get("pieces")).iter().find(|p| jv::strict_eq(p.get("id"), Some(id))) else { continue };
            let fm = bend.get("fm").unwrap_or(&Value::Null);
            if jv::truthy(fm.get("arc")) {
                continue;
            }
            let fd = p2(fm.get("fd"));
            let l = js::hypot2(fd[0], fd[1]);
            let deep = jv::n(bend, "r") + jv::n(state, "t");
            for (k, cut_here) in jv::arr(bend.get("slitEnds")).iter().enumerate() {
                if !jv::truthy(Some(cut_here)) {
                    continue;
                }
                let a = bend_flat(fm, if k > 0 { jv::n(bend, "s1") } else { jv::n(bend, "s0") }, 0.0);
                let mut o = jv::obj(vec![("a", jv::pt2(a)), ("b", jv::pt2([a[0] - fd[0] / l * deep, a[1] - fd[1] / l * deep]))]);
                put(&mut o, "fid", f.get("id"));
                out.push(o);
            }
        }
    }
    out
}

fn flat_cut_of(c: &Value) -> FlatCut {
    FlatCut {
        corners: jv::arr(c.get("corners")).iter().map(|q| p2(Some(q))).collect(),
        circles: jv::arr(c.get("circles")).iter().map(|k| (p2(k.get("c")), jv::n(k, "r"))).collect(),
        lines: jv::arr(c.get("lines"))
            .iter()
            .map(|l| {
                let a = jv::arr(Some(l));
                (p2(a.first()), p2(a.get(1)))
            })
            .collect(),
    }
}

/// The nearest-of-the-segments snap of `snapToProjected(c, piece, p, tol)` on the cut's own record.
fn snap_projected(c: &Value, piece: Option<&Value>, p: P2, tol: f64) -> P2 {
    let own = c.get("by").and_then(|by| by.get(key_of(piece)));
    let Some(own) = own.filter(|x| jv::truthy(Some(x))) else { return p };
    let segs: Vec<(P2, P2)> = jv::arr(own.get("segs"))
        .iter()
        .map(|s| {
            let a = jv::arr(Some(s));
            (p2(a.first()), p2(a.get(1)))
        })
        .collect();
    snap_to_projected(Some(&segs), p, tol)
}

fn add_tri(tris: &mut Vec<[usize; 3]>, store: &mut PointStore, flat_pts: &[P2]) {
    let area = cross2(flat_pts[0], flat_pts[1], flat_pts[2]);
    if area.abs() < 1e-10 {
        return;
    }
    let ids: Vec<usize> = flat_pts.iter().map(|p| store.add(*p)).collect();
    tris.push(if area > 0.0 { [ids[0], ids[1], ids[2]] } else { [ids[0], ids[2], ids[1]] });
}

/// `flatFromRegen(part, regen)`: the flat pattern of the part as plain JSON (see the module's head).
pub fn flat_from_regen(part: &Value, regen: &Value) -> Result<Value, String> {
    let found = sheet_state(part, regen).ok_or_else(|| t("sheet.flat.no_base", &[]))?;
    let (Some(state), base) = (found.state, found.base) else { return Err(t("sheet.flat.no_base", &[])) };
    let mut notes: Vec<String> = Vec::new();
    let feats = jv::arr(part.get("features"));
    let absorbed = jv::arr(state.get("absorbed"));
    if feats
        .iter()
        .filter(|f| starts_sheet(f) && !jv::truthy(f.get("suppressed")) && !absorbed.iter().any(|a| jv::strict_eq(Some(a), f.get("id"))))
        .count()
        > 1
    {
        notes.push(t("sheet.flat.first_base", &[("name", F::S(js::str_of(base.get("name"))))]));
    }
    let mesh = regen.get("mesh").filter(|m| jv::truthy(Some(m))).ok_or_else(|| t("sheet.flat.no_base", &[]))?;
    let pos: Vec<f64> = jv::arr(mesh.get("positions")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect();
    let ind: Vec<usize> =
        jv::arr(mesh.get("indices")).iter().map(|x| jv::as_num(Some(x)).map_or(usize::MAX, |n| js::usize_of(js::i64_of(n)))).collect();
    let nt = ind.len() / 3;
    let pt = |i: usize| -> V3 {
        [
            pos.get(i * 3).copied().unwrap_or(f64::NAN),
            pos.get(i * 3 + 1).copied().unwrap_or(f64::NAN),
            pos.get(i * 3 + 2).copied().unwrap_or(f64::NAN),
        ]
    };
    let size = {
        let bb = regen.get("stats").and_then(|s| s.get("bbox")).filter(|b| jv::truthy(Some(b)));
        match bb {
            Some(bb) => {
                let mut xs: Vec<f64> = Vec::new();
                for k in ["max", "min"] {
                    for x in jv::arr(bb.get(k)) {
                        xs.push(jv::as_num(Some(x)).unwrap_or(f64::NAN).abs());
                    }
                }
                js::max(1.0, js::max_of(xs))
            }
            None => 100.0,
        }
    };
    let m = js::max(4e-3, 6e-6 * size);
    let matchers = matchers(state, size);
    // the triangle across each edge (for the round face a hole or an edge was cut with)
    let mut across: HashMap<(usize, usize), usize> = HashMap::new();
    for q in 0..nt {
        for k in 0..3 {
            let a = ind[q * 3 + k];
            let b = ind[q * 3 + (k + 1) % 3];
            across.insert((a, b), q);
        }
    }
    let mut store = PointStore::new(m);
    for k in key_points(state) {
        store.add(k);
    }
    let mut tris: Vec<[usize; 3]> = Vec::new();
    let mut owner: Vec<i32> = vec![-1; nt];
    let mut flats: Vec<Option<Hit>> = vec![None; nt];
    for q in 0..nt {
        let ps: Vec<V3> = (0..3).map(|k| pt(ind[q * 3 + k])).collect();
        let cr = v::cross(v::sub(ps[1], ps[0]), v::sub(ps[2], ps[0]));
        let l = v::len(cr);
        let longest = js::max(js::max(v::len(v::sub(ps[1], ps[0])), v::len(v::sub(ps[2], ps[1]))), v::len(v::sub(ps[0], ps[2])));
        if !(l > 1e-5 * longest * longest) && l < 1e-6 {
            continue; // a needle: its edges are covered by its neighbours'
        }
        let n = if l > 1e-4 * longest * longest { Some(v::mul(cr, 1.0 / l)) } else { None };
        let cen = v::mul(v::add(v::add(ps[0], ps[1]), ps[2]), 1.0 / 3.0);
        for (mi, mt) in matchers.iter().enumerate() {
            if let Some(hit) = (mt.tri)(&ps, n, cen) {
                owner[q] = mi as i32;
                flats[q] = Some(hit);
                break;
            }
        }
    }
    let tri_face: Option<Vec<f64>> = mesh
        .get("triFace")
        .filter(|x| jv::truthy(Some(x)))
        .map(|a| jv::arr(Some(a)).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)).collect());
    let faces = jv::arr(regen.get("faces"));
    // The circle an edge of face A lies on in the flat, from the face across it (or, for a curved flange, its own arc).
    let circle_of = |mi: usize, q: usize, k: usize, raw: &[P2], flat_pts: &[P2]| -> Option<Tag> {
        let pc = matchers[mi].pc;
        let (a, b) = (ind[q * 3 + k], ind[q * 3 + (k + 1) % 3]);
        let o = *across.get(&(b, a))?;
        if owner[o] >= 0 {
            return None;
        }
        let kind = jv::s(pc, "k");
        if kind == "roll" {
            return roll_circle(&RollPiece::from_json(pc), raw[k], raw[(k + 1) % 3]).map(|(c, r)| Tag::Circle(c, r));
        }
        if kind != "panel" {
            let fm = pc.get("fm").unwrap_or(&Value::Null);
            if jv::truthy(fm.get("arc")) && (raw[k][1] - raw[(k + 1) % 3][1]).abs() <= m {
                return Some(Tag::Circle(p2(fm.get("fc")), jv::n(fm, "R") + jv::n(fm, "sg") * raw[k][1]));
            }
            return None;
        }
        let fi = tri_face.as_ref().map_or(-1.0, |tf| tf.get(o).copied().unwrap_or(f64::NAN));
        let face = if fi >= 0.0 { faces.get(js::usize_of(js::i64_of(fi))) } else { None }?;
        let ax = face.get("axis")?;
        if jv::s(face, "type") != "cylinder" || (v::dot(v::norm(p3(ax.get("d"))), p3(pc.get("nB"))).abs() - 1.0).abs() > 1e-6 {
            return None;
        }
        let la = panel_local(pc, p3(ax.get("o")));
        let c = panel_flat(pc, la[0], la[1]);
        let fr = jv::n(face, "r");
        let (ra, rb) = (dist(flat_pts[k], c), dist(flat_pts[(k + 1) % 3], c));
        if (ra - fr).abs() <= 3.0 * m && (rb - fr).abs() <= 3.0 * m { Some(Tag::Circle(c, fr)) } else { None }
    };
    // the circle an edge lies on, by its two points, so it outlives a triangle being cut at a converted corner
    let mut tagged: HashMap<(usize, usize), Tag> = HashMap::new();
    // 0.16: gussets. The sheet was whole where one is pressed: what the mesh still shows there is left out and each strip filled.
    let gussets = gussets_flat(state);
    let pressed = bend_forms_flat(state);
    let strips: Vec<Vec<P2>> = gussets.iter().map(|g| g.rect.clone()).chain(pressed.iter().map(|p| p.rect.clone())).collect();
    // MW.1523: cuts drawn on the flat stay exactly as drawn: points beside them are put on them
    let cuts: &[Value] = jv::arr(state.get("flatCuts"));
    let cut_tol = js::max(0.02, 2.0 * m);
    for c in cuts {
        for p in jv::arr(c.get("corners")) {
            store.add(p2(Some(p)));
        }
    }
    // MW.1801: a projected outline belongs to its own piece only
    let drawn_cuts: Vec<&Value> = cuts.iter().filter(|c| !jv::truthy(c.get("proj"))).collect();
    let projected: Vec<&Value> = cuts.iter().filter(|c| jv::truthy(c.get("proj"))).collect();
    let drawn_flat: Vec<FlatCut> = drawn_cuts.iter().map(|c| flat_cut_of(c)).collect();
    let all_flat: Vec<FlatCut> = cuts.iter().map(flat_cut_of).collect();
    let proj_cuts: Vec<ProjCut> =
        projected.iter().map(|c| ProjCut { proj: true, loops: loops_of(c.get("loops")), tol: jv::n(c, "tol") }).collect();
    let snap = |p: P2, piece: Option<&Value>| -> P2 {
        let mut q = if drawn_flat.is_empty() { p } else { snap_to_cuts(&drawn_flat, p, cut_tol) };
        for c in &projected {
            let k = jv::arr(c.get("circles")).iter().find(|o| {
                jv::strict_eq(o.get("piece"), piece)
                    && (js::hypot2(q[0] - p2(o.get("c"))[0], q[1] - p2(o.get("c"))[1]) - jv::n(o, "r")).abs() <= cut_tol
            });
            if let Some(k) = k {
                let kc = p2(k.get("c"));
                let kr = jv::n(k, "r");
                let l = js::hypot2(q[0] - kc[0], q[1] - kc[1]);
                q = [kc[0] + (q[0] - kc[0]) * kr / l, kc[1] + (q[1] - kc[1]) * kr / l];
            } else {
                q = snap_projected(c, piece, q, cut_tol);
            }
        }
        q
    };
    for q in 0..nt {
        let mi = owner[q];
        if mi < 0 {
            continue;
        }
        let mi = mi as usize;
        let pc = matchers[mi].pc;
        let kind = jv::s(pc, "k");
        let rolls = RollPiece::from_json(pc);
        let hits: Vec<Vec<P2>> = match &flats[q] {
            Some(RollTri::Many(l)) => l.clone(),
            Some(RollTri::One(r)) => vec![r.clone()],
            None => vec![],
        };
        let many = matches!(flats[q], Some(RollTri::Many(_)));
        for raw in hits {
            let mut flat_pts: Vec<P2> = raw
                .iter()
                .map(|[a, b]| match kind {
                    "panel" => panel_flat(pc, *a, *b),
                    "roll" => roll_flat(&rolls, *a, *b),
                    _ => bend_flat(pc.get("fm").unwrap_or(&Value::Null), *a, *b),
                })
                .collect();
            if !cuts.is_empty() {
                flat_pts = flat_pts.iter().map(|p| snap(*p, pc.get("id"))).collect();
            }
            let circles: Vec<Option<Tag>> =
                if many { vec![None, None, None] } else { (0..3).map(|k| circle_of(mi, q, k, &raw, &flat_pts)).collect() };
            for (k, c) in circles.iter().enumerate() {
                if let Some(c) = c {
                    let i = store.add(flat_pts[k]);
                    let j = store.add(flat_pts[(k + 1) % 3]);
                    tagged.insert((i.min(j), i.max(j)), *c);
                }
            }
            let clips = jv::arr(pc.get("clips"));
            let clipped = kind == "panel"
                && !clips.is_empty()
                && raw.iter().any(|[a, b]| clips.iter().any(|c| jv::n(c, "na") * a + jv::n(c, "nb") * b > jv::n(c, "c") + 1e-9));
            if clipped {
                for part3 in clip_tri(&raw, clips) {
                    let fp: Vec<P2> = part3.iter().map(|[a, b]| panel_flat(pc, *a, *b)).collect();
                    add_tri(&mut tris, &mut store, &fp);
                }
            } else if !strips.is_empty() {
                for tr in less_rects(&flat_pts, &strips) {
                    add_tri(&mut tris, &mut store, &tr);
                }
            } else {
                add_tri(&mut tris, &mut store, &flat_pts);
            }
        }
    }
    for g in &gussets {
        if let [a, b, c, d] = g.rect[..] {
            add_tri(&mut tris, &mut store, &[a, b, c]);
            add_tri(&mut tris, &mut store, &[a, c, d]);
        }
    }
    for p in &pressed {
        for tri in &p.fill {
            add_tri(&mut tris, &mut store, tri);
        }
    }
    // 0.15: formed shapes. The wall inside a footprint is not face A any more, but the sheet was whole there before it was
    // formed: fill each footprint back in the panel's own flat frame, with the same outline the tools were cut by.
    let mut forms: Vec<Value> = Vec::new();
    let mut form_cuts: Vec<Value> = Vec::new();
    for pc in jv::arr(state.get("pieces")) {
        if jv::s(pc, "k") != "panel" || jv::arr(pc.get("forms")).is_empty() {
            continue;
        }
        let region = loops_of(pc.get("region"));
        for fm in jv::arr(pc.get("forms")) {
            if jv::truthy(fm.get("ghost")) {
                continue; // MW.1676: where a shape on a bend runs onto this wall (drawn with its bend)
            }
            let c = p2(fm.get("centre"));
            let pts: Vec<P2> = jv::arr(fm.get("outline")).iter().map(|q| p2(Some(q))).collect();
            if !inside_loops(&region, c) && !near_loops(&region, c, 4e-3) {
                continue;
            }
            let pf = |q: P2| panel_flat(pc, q[0], q[1]);
            let cen = pts.iter().fold([0.0, 0.0], |q, p| [q[0] + p[0] / js::f(pts.len()), q[1] + p[1] / js::f(pts.len())]);
            if jv::truthy(fm.get("hole")) {
                // 0.16: a flanged hole: the sheet round the pre-punch hole only (a real hole of the flat outline)
                let hr = jv::n(fm.get("hole").unwrap_or(&Value::Null), "r");
                let inner: Vec<P2> = pts
                    .iter()
                    .map(|p| {
                        let d = {
                            let h = js::hypot2(p[0] - c[0], p[1] - c[1]);
                            if h == 0.0 || h.is_nan() { 1.0 } else { h }
                        };
                        [c[0] + (p[0] - c[0]) * hr / d, c[1] + (p[1] - c[1]) * hr / d]
                    })
                    .collect();
                for i in 0..pts.len() {
                    let j = (i + 1) % pts.len();
                    add_tri(&mut tris, &mut store, &[pf(pts[i]), pf(pts[j]), pf(inner[j])]);
                    add_tri(&mut tris, &mut store, &[pf(pts[i]), pf(inner[j]), pf(inner[i])]);
                }
            } else if jv::truthy(fm.get("fill")) {
                // 0.16: a knockout: the disc and the slit's ring (the tabs keep their own metal)
                for tri in jv::arr(fm.get("fill")) {
                    let fp: Vec<P2> = jv::arr(Some(tri)).iter().map(|q| pf(p2(Some(q)))).collect();
                    add_tri(&mut tris, &mut store, &fp);
                }
            } else if jv::s(fm, "shape") == "own" {
                // 0.16: a shape of your own: any simple outline, cut into triangles by ears
                for tri in ear_clip(&pts) {
                    add_tri(&mut tris, &mut store, &[pf(tri[0]), pf(tri[1]), pf(tri[2])]);
                }
            } else {
                for i in 0..pts.len() {
                    add_tri(&mut tris, &mut store, &[pf(cen), pf(pts[i]), pf(pts[(i + 1) % pts.len()])]);
                }
            }
            let centre = pf(c);
            let seg2 = |sg: &Value| -> Value { pts_json(&jv::arr(Some(sg)).iter().map(|q| pf(p2(Some(q)))).collect::<Vec<_>>()) };
            for pair in jv::arr(fm.get("cuts")) {
                let pr = jv::arr(Some(pair));
                let mut o = jv::obj(vec![("a", jv::pt2(pf(p2(pr.first())))), ("b", jv::pt2(pf(p2(pr.get(1)))))]);
                put(&mut o, "fid", fm.get("fid"));
                form_cuts.push(o);
            }
            let mut form = jv::obj(vec![]);
            put(&mut form, "kind", fm.get("shape"));
            put(&mut form, "name", fm.get("name"));
            put(&mut form, "fid", fm.get("fid"));
            jv::set(&mut form, "centre", jv::pt2(centre));
            put(&mut form, "angle", fm.get("angle"));
            put(&mut form, "up", fm.get("up"));
            jv::set(&mut form, "outline", pts_json(&pts.iter().map(|p| pf(*p)).collect::<Vec<_>>()));
            if jv::truthy(fm.get("circle")) {
                jv::set(
                    &mut form,
                    "circle",
                    jv::obj(vec![("c", jv::pt2(centre)), ("r", num(jv::n(fm.get("circle").unwrap_or(&Value::Null), "r")))]),
                );
            }
            if jv::truthy(fm.get("marks")) {
                jv::set(&mut form, "marks", Value::Array(jv::arr(fm.get("marks")).iter().map(seg2).collect()));
            }
            if jv::truthy(fm.get("tabs")) {
                jv::set(&mut form, "tabs", pts_json(&jv::arr(fm.get("tabs")).iter().map(|q| pf(p2(Some(q)))).collect::<Vec<_>>()));
            }
            if jv::truthy(fm.get("hole")) {
                jv::set(
                    &mut form,
                    "hole",
                    jv::obj(vec![("c", jv::pt2(centre)), ("r", num(jv::n(fm.get("hole").unwrap_or(&Value::Null), "r")))]),
                );
            }
            forms.push(form);
        }
    }
    forms.extend(gussets.iter().map(|g| g.form.clone()));
    for p in &pressed {
        forms.push(p.form.clone());
        form_cuts.extend(p.cuts.iter().cloned());
    }
    // converted sharp corners have no bend in the solid: the strip is as wide as the allowance, along each edge on the cut line
    for bend in jv::arr(state.get("pieces")).iter().filter(|p| jv::s(p, "k") == "bend" && jv::truthy(p.get("virtual"))) {
        let parent = jv::arr(state.get("pieces")).iter().find(|p| jv::strict_eq(p.get("id"), bend.get("clipOf")));
        let clip = parent.and_then(|pp| jv::arr(pp.get("clips")).iter().find(|c| jv::strict_eq(c.get("bend"), bend.get("id"))));
        if clip.is_none() {
            continue;
        }
        let fm = bend.get("fm").unwrap_or(&Value::Null);
        let (fo, fs, fd) = (p2(fm.get("fo")), p2(fm.get("fs")), p2(fm.get("fd")));
        let (s0, s1, ba) = (jv::n(bend, "s0"), jv::n(bend, "s1"), jv::n(bend, "ba"));
        let mut line_edges: Vec<(P2, P2)> = Vec::new();
        for e in boundary(&tris, &store, m, &HashMap::new()) {
            let (a, b) = (store.pts[e.i], store.pts[e.j]);
            // on the cut line of the parent: the bend's own d = 0 line in the flat, within its run
            let k = |p: P2| {
                let d = [p[0] - fo[0], p[1] - fo[1]];
                [d[0] * fs[0] + d[1] * fs[1], d[0] * fd[0] + d[1] * fd[1]]
            };
            let (aa, bb) = (k(a), k(b));
            if aa[1].abs() <= m && bb[1].abs() <= m && js::min(aa[0], bb[0]) >= s0 - 4.0 * m && js::max(aa[0], bb[0]) <= s1 + 4.0 * m {
                line_edges.push((a, b));
            }
        }
        for (a, b) in line_edges {
            let off = [fd[0] * ba, fd[1] * ba];
            let a2 = [a[0] + off[0], a[1] + off[1]];
            let b2 = [b[0] + off[0], b[1] + off[1]];
            add_tri(&mut tris, &mut store, &[a, b, b2]);
            add_tri(&mut tris, &mut store, &[a, b2, a2]);
        }
    }
    if tris.is_empty() {
        return Err(t("sheet.flat.nothing", &[]));
    }
    let mut edges = boundary(&tris, &store, m, &tagged);
    if !cuts.is_empty() {
        for e in &mut edges {
            if e.tag.is_none() {
                e.tag = cut_circle(&all_flat, store.pts[e.i], store.pts[e.j]).map(|(c, r)| Tag::Circle(c, r)); // MW.1523
            }
        }
    }
    if !projected.is_empty() {
        for e in &mut edges {
            if e.tag.is_none() {
                e.tag = on_projected(&proj_cuts, store.pts[e.i], store.pts[e.j], cut_tol).map(Tag::Fit); // MW.1801
            }
        }
    }
    let mut loops: Vec<(f64, Vec<LoopV>)> = chain_loops(&edges, &store.pts)
        .into_iter()
        .filter(|l| {
            let mut per = 0.0;
            for i in 0..l.len() {
                per += dist(l[i].p, l[(i + 1) % l.len()].p);
            }
            loop_area(l).abs() > per * m // a sliver where two pieces meet is not a hole
        })
        .map(|l| (loop_area(&l), l))
        .collect();
    loops.sort_by(|a, b| b.0.abs().partial_cmp(&a.0.abs()).unwrap_or(core::cmp::Ordering::Equal));
    let mut segs: Vec<Sg> = Vec::new();
    let mut polys: Vec<Vec<P2>> = Vec::new();
    let mut area = 0.0;
    for (_, l) in &loops {
        let (s, a) = loop_segs(l, m);
        segs.extend(s);
        area += a;
        let mut pl: Vec<P2> = l.iter().map(|x| x.p).collect();
        pl.push(l[0].p);
        polys.push(pl);
    }
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    for s in &segs {
        let pts: Vec<P2> = match s {
            Sg::Line(a, b) => vec![*a, *b],
            Sg::Poly(p) => p.clone(),
            _ => arc_points(&s.to_flat(), 64),
        };
        for p in pts {
            xs.push(p[0]);
            ys.push(p[1]);
        }
    }
    let bx = jv::obj(vec![
        ("x0", num(js::min_of(xs.iter().copied()))),
        ("y0", num(js::min_of(ys.iter().copied()))),
        ("x1", num(js::max_of(xs.iter().copied()))),
        ("y1", num(js::max_of(ys.iter().copied()))),
    ]);
    let outers = loops.iter().filter(|(a, _)| *a > 0.0).count();
    if outers > 1 {
        notes.push(t("sheet.flat.pieces", &[("n", F::N(js::f(outers)))]));
    }
    let overlap = overlaps(&polys, m); // 0.14 MW.294: the Check panel reads it
    if overlap {
        notes.push(t("sheet.flat.overlap", &[]));
    }
    // the bend lines: the middle of each strip, as far as there is metal
    let mut bends: Vec<Value> = Vec::new();
    for b in jv::arr(state.get("pieces")).iter().filter(|p| jv::s(p, "k") == "bend") {
        let fm = b.get("fm").unwrap_or(&Value::Null);
        let mk = |a: Option<(P2, P2)>, arc: Option<Value>| -> Value {
            let mut o = jv::obj(vec![]);
            if let Some((p, q)) = a {
                jv::set(&mut o, "a", jv::pt2(p));
                jv::set(&mut o, "b", jv::pt2(q));
            }
            if let Some(arc) = arc {
                jv::set(&mut o, "arc", arc);
            }
            jv::set(&mut o, "angle", num(js::fixed_num(jv::n(b, "theta") * DEG, 9)));
            if let Some(r) = b.get("r") {
                jv::set(&mut o, "r", r.clone());
            }
            jv::set(&mut o, "up", jv::truthy(b.get("up")).into());
            put(&mut o, "name", b.get("bendName"));
            put(&mut o, "ba", b.get("ba"));
            jv::set(&mut o, "deduction", b.get("deduction").filter(|x| !x.is_null()).cloned().unwrap_or(Value::Null));
            put(&mut o, "from", b.get("from"));
            put(&mut o, "fid", b.get("fid"));
            if let Some(k) = b.get("ownK") {
                jv::set(&mut o, "ownK", k.clone());
            }
            o
        };
        if jv::truthy(fm.get("arc")) {
            let (fr, fsg, ba) = (jv::n(fm, "R"), jv::n(fm, "sg"), jv::n(b, "ba"));
            let rr = fr + fsg * ba / 2.0;
            let p0 = bend_flat(fm, jv::n(b, "s0"), ba / 2.0);
            let p1 = bend_flat(fm, jv::n(b, "s1"), ba / 2.0);
            let fc = p2(fm.get("fc"));
            let ang = |p: P2| (js::atan2(p[1] - fc[1], p[0] - fc[0]) * DEG + 360.0) % 360.0;
            let (fa0, fa1) = (p2(fm.get("fa0")), p2(fm.get("fa1")));
            let turns_ccw = fa0[0] * fa1[1] - fa0[1] * fa1[0] > 0.0;
            let arc = jv::obj(vec![
                ("c", jv::pt2(fc)),
                ("r", num(rr)),
                ("a0", num(ang(if turns_ccw { p0 } else { p1 }))),
                ("a1", num(ang(if turns_ccw { p1 } else { p0 }))),
            ]);
            bends.push(mk(Some((p0, p1)), Some(arc)));
            continue;
        }
        let ba = jv::n(b, "ba");
        let mid = bend_flat(fm, 0.0, ba / 2.0);
        let fs = p2(fm.get("fs"));
        let dl = js::hypot2(fs[0], fs[1]);
        let d = [fs[0] / dl, fs[1] / dl];
        // a hair off the exact line, so an outline edge along it does not hide the crossing
        let (lo, hi) = match jv::as_arr(b.get("centre")) {
            Some(c) if jv::truthy(b.get("centre")) => (jv::as_num(c.first()).unwrap_or(f64::NAN), jv::as_num(c.get(1)).unwrap_or(f64::NAN)),
            _ => (jv::n(b, "s0"), jv::n(b, "s1")),
        };
        if let Some(span) = inside_span(mid, d, lo, hi, &polys) {
            bends.push(mk(
                Some(([mid[0] + d[0] * span[0], mid[1] + d[1] * span[0]], [mid[0] + d[0] * span[1], mid[1] + d[1] * span[1]])),
                None,
            ));
        }
    }
    // MW.1430: rolls: the bends of their sections, the start and end lines, and what an unrolled section stretches
    let mut roll_marks: Vec<Value> = Vec::new();
    for pc in jv::arr(state.get("pieces")).iter().filter(|p| jv::s(p, "k") == "roll") {
        let rp = RollPiece::from_json(pc);
        let mut no = 0;
        for c in jv::arr(pc.get("cuts")) {
            let Some(al) = c.get("al").filter(|x| jv::truthy(Some(x))) else { continue };
            let y = jv::n(c, "s0") + jv::n(c, "len") / 2.0;
            no += 1;
            let mut o = jv::obj(vec![
                ("a", jv::pt2(roll_flat(&rp, 0.0, y))),
                ("b", jv::pt2(roll_flat(&rp, rp.phi, y))),
                ("angle", num(js::fixed_num(jv::n(c, "theta") * DEG, 9))),
            ]);
            put(&mut o, "r", c.get("ri"));
            jv::set(&mut o, "up", (jv::truthy(pc.get("aUp")) == jv::truthy(pc.get("aDrawn"))).into());
            jv::set(&mut o, "name", format!("{} {}", js::str_of(pc.get("name")), no).into());
            put(&mut o, "ba", al.get("ba"));
            jv::set(&mut o, "deduction", al.get("deduction").filter(|x| !x.is_null()).cloned().unwrap_or(Value::Null));
            put(&mut o, "from", al.get("from"));
            put(&mut o, "fid", pc.get("fid"));
            bends.push(o);
        }
        let un = pc.get("un").unwrap_or(&Value::Null);
        for phi in [0.0, rp.phi] {
            let mut o = jv::obj(vec![("a", jv::pt2(roll_flat(&rp, phi, 0.0))), ("b", jv::pt2(roll_flat(&rp, phi, rp.total)))]);
            put(&mut o, "r", un.get("markR"));
            jv::set(&mut o, "roll", true.into());
            put(&mut o, "fid", pc.get("fid"));
            put(&mut o, "name", pc.get("name"));
            roll_marks.push(o);
        }
        let (stretch, shrink) = (jv::n(un, "stretch"), jv::n(un, "shrink"));
        if stretch > 5e-4 || shrink > 5e-4 {
            notes.push(t(
                "sheet.roll.flat_stretch",
                &[
                    ("name", F::S(js::str_of(pc.get("name")))),
                    ("stretch", F::N(js::fixed_num(stretch, 2))),
                    ("shrink", F::N(js::fixed_num(shrink, 2))),
                ],
            ));
        }
    }
    let st_notes = jv::arr(state.get("notes"));
    let has_note = |n: &str| st_notes.iter().any(|x| jv::is_str(Some(x), n));
    if has_note("curved") {
        notes.push(t("sheet.flat.curved", &[]));
    }
    if has_note("formed") {
        notes.push(t("sheet.loft.flat_formed", &[])); // 0.16 MW.1431
    }
    if has_note("sharp") {
        notes.push(t("sheet.flat.sharp", &[]));
    }
    let miss = jv::arr(state.get("pieces"))
        .iter()
        .filter(|p| jv::s(p, "k") == "bend" && jv::truthy(state.get("table")) && jv::is_str(p.get("from"), "k"))
        .count();
    if miss > 0 {
        notes.push(t("sheet.flat.no_row", &[("n", F::N(js::f(miss)))]));
    }
    // material added by features that are not sheet metal can hide part of the sheet's face
    let base_at = feats.iter().position(|f| jv::strict_eq(f.get("id"), base.get("id"))).unwrap_or(0);
    let added: Vec<String> = feats
        .iter()
        .skip(base_at + 1)
        .filter(|f| {
            let ty = jv::s(f, "type");
            !jv::truthy(f.get("suppressed"))
                && result_status(regen, f.get("id")) == Some("ok")
                && ((["extrude", "revolve"].contains(&ty) && !jv::is_str(f.get("op"), "cut"))
                    || ["sweep", "pipe", "loft", "rib", "member", "import", "mirror", "shell", "draft"].contains(&ty))
        })
        .map(|f| js::str_of(f.get("name")))
        .collect();
    if !added.is_empty() {
        notes.push(t("sheet.flat.added", &[("names", F::S(added.join(", ")))]));
    }
    bend_ids(&mut bends, None);
    let mut slits = slit_lines(part, regen, state);
    slits.extend(form_cuts);
    let mut out = jv::obj(vec![]);
    if !roll_marks.is_empty() {
        jv::set(&mut out, "rollMarks", Value::Array(roll_marks));
    }
    jv::set(&mut out, "kind", if jv::is_str(state.get("kind"), "bent") { "bent" } else { "plate" }.into());
    jv::set(&mut out, "segs", Value::Array(segs.iter().map(|s| s.to_flat().to_json()).collect()));
    jv::set(&mut out, "bends", Value::Array(bends));
    jv::set(&mut out, "slits", Value::Array(slits));
    jv::set(&mut out, "forms", Value::Array(forms));
    jv::set(&mut out, "box", bx);
    jv::set(&mut out, "area", num(area));
    jv::set(&mut out, "notes", Value::Array(notes.into_iter().map(Value::String).collect()));
    jv::set(&mut out, "overlap", overlap.into());
    Ok(out)
}

/// `flatFromRegen` on a rebuild of this crate's kernel.
pub fn flat_from_kernel(part: &Value, regen: &crate::kernel::Regen) -> Result<Value, String> {
    flat_from_regen(part, &regen.to_json())
}
