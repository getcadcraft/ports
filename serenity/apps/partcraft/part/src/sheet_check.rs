//! sheet-check.js — 0.14 MW.294: Check sheet metal. The pure helpers of the review of a built sheet metal part: the 2D
//! distances on the flat pattern, the holes of a flat, where things are on the folded part, the walls that cross, and the
//! small rules (`hasSheet`, `closesOnItself`, `failWhy`).
//!
//! Also here: the two pure helpers of sheet-flat.js the review reads (`mergeLines`, `arcPoints`); the rest of sheet-flat.js
//! runs on the exact kernel (OpenCascade) and is not in this crate.
//!
//! `check_sheet_metal` is `checkSheetMetal` (it reads `sheet_unfold`'s `sheet_state` and `flat_from_regen`). `applyFix` is the one other function of the module and already exists as `sheet_limits`-side editing of the
//! part value.

use crate::i18n::t;
use crate::js;
use crate::jv;
use crate::sheetmetal::{SHEET_STARTS_017, SHEET_TYPE_LIST_017};
use crate::sketch;
use crate::spline::P2;
use crate::vec::{self as v, V3};
use serde_json::Value;

const EPS: f64 = 1e-9;

/// `up4(v)`: a fix lands on the limit, never a hair under it.
pub fn up4(x: f64) -> f64 {
    (x * 1e4 - 1e-6).ceil() / 1e4
}

/// `round(v)`: to four places.
pub fn round4(x: f64) -> f64 {
    js::fixed_num(x, 4)
}

/// `hasSheet(part)`: does the part have a sheet metal feature that is not suppressed?
pub fn has_sheet(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|f| SHEET_TYPE_LIST_017.contains(&jv::s(f, "type")) && !jv::truthy(f.get("suppressed")))
}

/// `closesOnItself(part, regen)`: a Convert feature that failed to build. `result(id)` → `(status, message)`.
pub fn closes_on_itself(part: &Value, result: &dyn Fn(&str) -> Option<(String, String)>) -> bool {
    jv::arr(part.get("features"))
        .iter()
        .any(|f| jv::s(f, "type") == "sheetconvert" && result(jv::s(f, "id")).is_some_and(|(s, _)| s == "error"))
}

/// `failWhy(part, regen)`: why the part does not unfold: the first feature that did not build, in its own words.
pub fn fail_why(part: &Value, result: &dyn Fn(&str) -> Option<(String, String)>) -> String {
    for f in jv::arr(part.get("features")) {
        let ty = jv::s(f, "type");
        if let Some((status, message)) = result(jv::s(f, "id")) {
            if status != "ok" && !jv::truthy(f.get("suppressed")) && (SHEET_TYPE_LIST_017.contains(&ty) || SHEET_STARTS_017.contains(&ty)) {
                return js::trim(&format!("{}: {}", js::str_of(f.get("name")), message)).to_string();
            }
        }
    }
    t("sheet.flat.no_base", &[])
}

// ---------------------------------------------------------------- 2-D helpers (flat pattern)

/// `segDist(p, a, b)`: the distance from a point to a segment.
pub fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let k = if l2 < EPS { 0.0 } else { js::max(0.0, js::min(1.0, ((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2)) };
    js::hypot2(p[0] - a[0] - k * dx, p[1] - a[1] - k * dy)
}
fn cross3(a: P2, b: P2, c: P2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
/// `segsCross(a, b, c, d)`.
pub fn segs_cross(a: P2, b: P2, c: P2, d: P2) -> bool {
    cross3(a, b, c) * cross3(a, b, d) < 0.0 && cross3(c, d, a) * cross3(c, d, b) < 0.0
}
/// `segSegDist(a, b, c, d)`.
pub fn seg_seg_dist(a: P2, b: P2, c: P2, d: P2) -> f64 {
    if segs_cross(a, b, c, d) {
        0.0
    } else {
        js::min(js::min(seg_dist(a, c, d), seg_dist(b, c, d)), js::min(seg_dist(c, a, b), seg_dist(d, a, b)))
    }
}

/// A hole of a flat: a circle, or a closed piece of edges, with its box.
#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    pub circle: Option<(P2, f64)>,
    pub edges: Vec<[P2; 2]>,
    /// `[x0, x1, y0, y1]`
    pub bx: [f64; 4],
}

/// One segment of a flat: a line, a circle, an arc (angles in degrees) or a polyline.
#[derive(Clone, Debug)]
pub enum FlatSeg {
    Line(P2, P2),
    Circle { c: P2, r: f64 },
    Arc { c: P2, r: f64, a0: f64, a1: f64 },
    Poly(Vec<P2>),
}

impl FlatSeg {
    /// From the JSON of a flat's `segs` entry.
    pub fn from_json(s: &Value) -> FlatSeg {
        let p = |k: &str| {
            let a = jv::arr(s.get(k));
            [0, 1].map(|i| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN))
        };
        match jv::s(s, "type") {
            "line" => FlatSeg::Line(p("a"), p("b")),
            "circle" => FlatSeg::Circle { c: p("c"), r: jv::n(s, "r") },
            "poly" => FlatSeg::Poly(
                jv::arr(s.get("pts"))
                    .iter()
                    .map(|q| [0, 1].map(|i| jv::arr(Some(q)).get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN)))
                    .collect(),
            ),
            _ => FlatSeg::Arc { c: p("c"), r: jv::n(s, "r"), a0: jv::n(s, "a0"), a1: jv::n(s, "a1") },
        }
    }
    /// The JSON the JS keeps.
    pub fn to_json(&self) -> Value {
        match self {
            FlatSeg::Line(a, b) => jv::obj(vec![("type", "line".into()), ("a", jv::pt2(*a)), ("b", jv::pt2(*b))]),
            FlatSeg::Circle { c, r } => jv::obj(vec![("type", "circle".into()), ("c", jv::pt2(*c)), ("r", jv::num(*r))]),
            FlatSeg::Arc { c, r, a0, a1 } => {
                jv::obj(vec![("type", "arc".into()), ("c", jv::pt2(*c)), ("r", jv::num(*r)), ("a0", jv::num(*a0)), ("a1", jv::num(*a1))])
            }
            FlatSeg::Poly(p) => jv::obj(vec![("type", "poly".into()), ("pts", Value::Array(p.iter().map(|q| jv::pt2(*q)).collect()))]),
        }
    }
}

/// `arcPoints(s, n)` (sheet-flat.js): points along an arc or circle of a flat (for its extent).
pub fn arc_points(s: &FlatSeg, n: usize) -> Vec<P2> {
    let (c, r, a0, sw) = match s {
        FlatSeg::Circle { c, r } => (*c, *r, 0.0, 360.0),
        FlatSeg::Arc { c, r, a0, a1 } => {
            let m = ((a1 - a0) % 360.0 + 360.0) % 360.0;
            (*c, *r, *a0, if m == 0.0 || m.is_nan() { 360.0 } else { m })
        }
        _ => return vec![],
    };
    (0..=n)
        .map(|k| {
            let a = (a0 + sw * js::f(k) / js::f(n)) * core::f64::consts::PI / 180.0;
            [c[0] + r * js::cos(a), c[1] + r * js::sin(a)]
        })
        .collect()
}

/// `mergeLines(segs, tol)` (sheet-flat.js): join straight segments that continue each other through a point no third
/// segment touches.
pub fn merge_lines(segs: &[FlatSeg], tol: f64) -> Vec<FlatSeg> {
    let mut out: Vec<FlatSeg> = segs.to_vec();
    let key = |p: P2| (js::round(p[0] / tol).to_string(), js::round(p[1] / tol).to_string());
    let key_eq = |a: P2, b: P2| key(a) == key(b);
    let mut changed = true;
    while changed {
        changed = false;
        let mut at: Vec<((String, String), Vec<usize>)> = Vec::new();
        for (i, s) in out.iter().enumerate() {
            let ends: Vec<P2> = match s {
                FlatSeg::Line(a, b) => vec![*a, *b],
                FlatSeg::Arc { .. } => arc_points(s, 1),
                FlatSeg::Poly(p) => match (p.first(), p.last()) {
                    (Some(a), Some(b)) => vec![*a, *b],
                    _ => vec![],
                },
                FlatSeg::Circle { .. } => vec![],
            };
            for p in ends {
                let k = key(p);
                if let Some(slot) = at.iter_mut().find(|(kk, _)| *kk == k) {
                    slot.1.push(i);
                } else {
                    at.push((k, vec![i]));
                }
            }
        }
        for (_, ids) in &at {
            if ids.len() != 2 {
                continue;
            }
            let (i, j) = (ids[0], ids[1]);
            let (FlatSeg::Line(aa, ab), FlatSeg::Line(ba, bb)) = (&out[i], &out[j]) else { continue };
            if i == j {
                continue;
            }
            let (aa, ab, ba, bb) = (*aa, *ab, *ba, *bb);
            let shared = if key_eq(aa, ba) || key_eq(aa, bb) { aa } else { ab };
            let pa = if key_eq(aa, shared) { ab } else { aa };
            let pb = if key_eq(ba, shared) { bb } else { ba };
            let d1 = [shared[0] - pa[0], shared[1] - pa[1]];
            let d2 = [pb[0] - shared[0], pb[1] - shared[1]];
            let (l1, l2) = (js::hypot2(d1[0], d1[1]), js::hypot2(d2[0], d2[1]));
            if (d1[0] * d2[1] - d1[1] * d2[0]).abs() > 1e-9 * l1 * l2 || d1[0] * d2[0] + d1[1] * d2[1] <= 0.0 {
                continue;
            }
            out[i] = FlatSeg::Line(pa, pb);
            out.remove(j);
            changed = true;
            break;
        }
    }
    out
}

/// `holesOf(flat)`: the holes of a flat: every closed piece that lies inside another. `bbox` is `[x0, x1, y0, y1]`.
pub fn holes_of(segs: &[FlatSeg], bbox: [f64; 4]) -> Vec<Hole> {
    let tol = 1e-3 * js::max(1.0, js::max(bbox[1] - bbox[0], bbox[3] - bbox[2])) * 0.01 + 1e-4;
    let circles: Vec<&FlatSeg> = segs.iter().filter(|s| matches!(s, FlatSeg::Circle { .. })).collect();
    let pieces: Vec<Vec<P2>> = segs
        .iter()
        .filter(|s| !matches!(s, FlatSeg::Circle { .. }))
        .map(|s| match s {
            FlatSeg::Line(a, b) => vec![*a, *b],
            FlatSeg::Poly(p) => p.clone(),
            other => arc_points(other, 16),
        })
        .collect();
    let mut parent: Vec<usize> = (0..pieces.len()).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let ends: Vec<[P2; 2]> = pieces.iter().map(|p| [p[0], p[p.len() - 1]]).collect();
    for i in 0..pieces.len() {
        for j in (i + 1)..pieces.len() {
            if ends[i].iter().any(|a| ends[j].iter().any(|b| js::hypot2(a[0] - b[0], a[1] - b[1]) <= tol)) {
                let (ri, rj) = (find(&mut parent, i), find(&mut parent, j));
                parent[ri] = rj;
            }
        }
    }
    let mut groups: Vec<(usize, Vec<&Vec<P2>>)> = Vec::new();
    for (i, p) in pieces.iter().enumerate() {
        let g = find(&mut parent, i);
        if let Some(slot) = groups.iter_mut().find(|(k, _)| *k == g) {
            slot.1.push(p);
        } else {
            groups.push((g, vec![p]));
        }
    }
    struct Comp {
        bx: [f64; 4],
        edges: Vec<[P2; 2]>,
    }
    let comps: Vec<Comp> = groups
        .iter()
        .map(|(_, ps)| {
            let pts: Vec<P2> = ps.iter().flat_map(|p| p.iter().copied()).collect();
            let bx = [
                js::min_of(pts.iter().map(|p| p[0])),
                js::max_of(pts.iter().map(|p| p[0])),
                js::min_of(pts.iter().map(|p| p[1])),
                js::max_of(pts.iter().map(|p| p[1])),
            ];
            let mut edges = Vec::new();
            for p in ps {
                for i in 0..p.len().saturating_sub(1) {
                    edges.push([p[i], p[i + 1]]);
                }
            }
            Comp { bx, edges }
        })
        .collect();
    let in_box = |inner: &[f64; 4], outer: &[f64; 4]| {
        inner[0] >= outer[0] - tol && inner[1] <= outer[1] + tol && inner[2] >= outer[2] - tol && inner[3] <= outer[3] + tol
    };
    let mut items: Vec<Hole> = Vec::new();
    for c in circles {
        if let FlatSeg::Circle { c, r } = c {
            items.push(Hole { circle: Some((*c, *r)), edges: vec![], bx: [c[0] - r, c[0] + r, c[1] - r, c[1] + r] });
        }
    }
    for c in comps {
        items.push(Hole { circle: None, edges: c.edges, bx: c.bx });
    }
    let same_box =
        |a: &[f64; 4], b: &[f64; 4]| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs() + (a[3] - b[3]).abs() < tol * 4.0;
    items
        .iter()
        .enumerate()
        .filter(|(i, it)| items.iter().enumerate().any(|(j, o)| j != *i && in_box(&it.bx, &o.bx) && !same_box(&it.bx, &o.bx)))
        .map(|(_, it)| it.clone())
        .collect()
}

/// `holeDistance(h, a, b)`: the distance from a hole to a segment.
pub fn hole_distance(h: &Hole, a: P2, b: P2) -> f64 {
    match h.circle {
        Some((c, r)) => js::max(0.0, seg_dist(c, a, b) - r),
        None => js::min_of(h.edges.iter().map(|[c, d]| seg_seg_dist(*c, *d, a, b))),
    }
}

// ---------------------------------------------------------------- where things are on the folded part

fn p3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    [0, 1, 2].map(|i| a.get(i).and_then(|y| jv::as_num(Some(y))).unwrap_or(f64::NAN))
}
fn p2(x: Option<&Value>) -> P2 {
    let a = jv::arr(x);
    [0, 1].map(|i| a.get(i).and_then(|y| jv::as_num(Some(y))).unwrap_or(f64::NAN))
}
fn loops_of(x: Option<&Value>) -> Vec<Vec<P2>> {
    jv::arr(x).iter().map(|l| jv::arr(Some(l)).iter().map(|p| p2(Some(p))).collect()).collect()
}

/// `panelsOf(state)`: the walls (panels that are not virtual, with a region and an origin).
pub fn panels_of(state: &Value) -> Vec<&Value> {
    jv::arr(state.get("pieces"))
        .iter()
        .filter(|p| {
            jv::s(p, "k") == "panel" && !jv::truthy(p.get("virtual")) && !jv::arr(p.get("region")).is_empty() && jv::truthy(p.get("o"))
        })
        .collect()
}

/// `pieceById(state, id)`.
pub fn piece_by_id<'a>(state: &'a Value, id: &Value) -> Option<&'a Value> {
    jv::arr(state.get("pieces")).iter().find(|p| p.get("id") == Some(id))
}

fn mid_point(pc: &Value, th: f64) -> V3 {
    v::add(p3(pc.get("o")), v::mul(p3(pc.get("nB")), th / 2.0))
}

/// `foldedAt(state, pt)`: the folded point under a spot of the flat: on a wall whose flat frame holds it; else none.
pub fn folded_at(state: &Value, pt: P2) -> Option<V3> {
    for pc in panels_of(state) {
        let Some(fl) = pc.get("flat").filter(|f| jv::truthy(Some(f))) else { continue };
        let (fo, fx, fy) = (p2(fl.get("fo")), p2(fl.get("fx")), p2(fl.get("fy")));
        let det = fx[0] * fy[1] - fx[1] * fy[0];
        if det.abs() < 1e-12 {
            continue;
        }
        let (dx, dy) = (pt[0] - fo[0], pt[1] - fo[1]);
        let a = (dx * fy[1] - dy * fy[0]) / det;
        let b = (fx[0] * dy - fx[1] * dx) / det;
        if sketch::inside_loops(&loops_of(pc.get("region")), [a, b]) {
            let th = jv::n(state, "t");
            return Some(v::add(
                p3(pc.get("o")),
                v::add(v::mul(p3(pc.get("x")), a), v::add(v::mul(p3(pc.get("y")), b), v::mul(p3(pc.get("nB")), th / 2.0))),
            ));
        }
    }
    None
}

/// Where a feature is: `{ point, flat: null, radius }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub point: V3,
    pub radius: f64,
}

/// `featureSpot(state, id)`: the middle of a feature's own bend or wall on the folded part.
pub fn feature_spot(state: &Value, id: &Value) -> Option<Spot> {
    let ps = jv::arr(state.get("pieces"));
    let bend = ps.iter().find(|p| jv::s(p, "k") == "bend" && p.get("fid") == Some(id) && jv::truthy(p.get("j")));
    let wall = ps.iter().find(|p| jv::s(p, "k") == "panel" && p.get("feat") == Some(id) && jv::truthy(p.get("j")));
    let pc = bend.or(wall)?;
    let th = jv::n(state, "t");
    let r3 = bend.map_or(0.0, |b| jv::as_num(b.get("r3")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(0.0) * 3.0);
    Some(Spot { point: p3(pc.get("j")), radius: js::max(4.0 * th, r3) })
}

/// A pair of walls that cross, and where.
#[derive(Clone, Debug)]
pub struct Clash {
    pub a: Value,
    pub b: Value,
    pub at: V3,
}

/// `wallClashes(state, part)`: walls whose middle surfaces cross, when they are not neighbours across a bend.
pub fn wall_clashes(state: &Value, part: &Value) -> Vec<Clash> {
    let th = jv::n(state, "t");
    let panels: Vec<&Value> = panels_of(state).into_iter().take(300).collect();
    let key = |a: &str, b: &str| if a < b { format!("{a}|{b}") } else { format!("{b}|{a}") };
    let sid = |x: Option<&Value>| js::str_of(x);
    let mut adj: Vec<String> = Vec::new();
    for pc in jv::arr(state.get("pieces")) {
        if jv::s(pc, "k") != "panel" || !jv::truthy(pc.get("parent")) {
            continue;
        }
        let Some(bend) = piece_by_id(state, pc.get("parent").unwrap_or(&Value::Null)) else { continue };
        if jv::s(bend, "k") == "bend" && jv::truthy(bend.get("parent")) {
            adj.push(key(&sid(pc.get("id")), &sid(bend.get("parent"))));
        } else {
            adj.push(key(&sid(pc.get("id")), &sid(bend.get("id"))));
        }
    }
    let mut closed: Vec<Value> = Vec::new();
    for f in jv::arr(part.get("features")) {
        if jv::s(f, "type") == "sheetcorner" && !jv::truthy(f.get("suppressed")) {
            closed.extend(jv::arr(f.get("flanges")).iter().cloned());
        }
    }
    let loops3 = |pc: &Value| -> Vec<Vec<V3>> {
        loops_of(pc.get("region"))
            .iter()
            .map(|lp| {
                lp.iter()
                    .map(|[a, b]| {
                        v::add(
                            p3(pc.get("o")),
                            v::add(v::mul(p3(pc.get("x")), *a), v::add(v::mul(p3(pc.get("y")), *b), v::mul(p3(pc.get("nB")), th / 2.0))),
                        )
                    })
                    .collect()
            })
            .collect()
    };
    let hits = |a: &Value, b: &Value| -> Option<V3> {
        let n = p3(b.get("nB"));
        let o = mid_point(b, th);
        for lp in loops3(a) {
            for i in 0..lp.len() {
                let (p, q) = (lp[i], lp[(i + 1) % lp.len()]);
                let d0 = v::dot(v::sub(p, o), n);
                let d1 = v::dot(v::sub(q, o), n);
                if !(d0 * d1 < 0.0) || js::min(d0.abs(), d1.abs()) < 1e-4 {
                    continue;
                }
                let x = v::add(p, v::mul(v::sub(q, p), d0 / (d0 - d1)));
                let l = v::sub(x, p3(b.get("o")));
                let (aa, bb) = (v::dot(l, p3(b.get("x"))), v::dot(l, p3(b.get("y"))));
                if sketch::inside_loops(&loops_of(b.get("region")), [aa, bb]) {
                    return Some(x);
                }
            }
        }
        None
    };
    let mut out = Vec::new();
    for i in 0..panels.len() {
        for j in (i + 1)..panels.len() {
            let (a, b) = (panels[i], panels[j]);
            if adj.contains(&key(&sid(a.get("id")), &sid(b.get("id")))) {
                continue;
            }
            let (fa, fb) = (a.get("feat").unwrap_or(&Value::Null), b.get("feat").unwrap_or(&Value::Null));
            if closed.contains(fa) && closed.contains(fb) {
                continue;
            }
            if let Some(x) = hits(a, b).or_else(|| hits(b, a)) {
                out.push(Clash { a: a.clone(), b: b.clone(), at: x });
            }
        }
    }
    out
}

/// `wideAt(loop)`: how wide a flat strip is at its widest: the farthest corner from the line of its longest edge.
pub fn wide_at(lp: &[P2]) -> f64 {
    let (mut a, mut b, mut long) = (lp[0], lp[0], 0.0);
    for (i, p) in lp.iter().enumerate() {
        let q = lp[(i + 1) % lp.len()];
        let l = js::hypot2(q[0] - p[0], q[1] - p[1]);
        if l > long {
            long = l;
            a = *p;
            b = q;
        }
    }
    let den = if long == 0.0 { 1.0 } else { long };
    js::max_of(lp.iter().map(|p| ((p[0] - a[0]) * (b[1] - a[1]) - (p[1] - a[1]) * (b[0] - a[0])).abs() / den))
}

// ---------------------------------------------------------------- the check

/// One item of the review: the defaults of `add` (`severity: 'warning'`, `where: null`) under the given fields.
fn item(fields: Vec<(&str, Value)>) -> Value {
    let mut o = jv::obj(vec![("severity", "warning".into()), ("where", Value::Null)]);
    for (k, x) in fields {
        jv::set(&mut o, k, x);
    }
    o
}

fn where_of(spot: Option<Spot>) -> Value {
    match spot {
        Some(sp) => jv::obj(vec![("point", jv::pt3(sp.point)), ("flat", Value::Null), ("radius", jv::num(sp.radius))]),
        None => Value::Null,
    }
}

fn fix_of(feature_id: Option<&Value>, key: &str, value: Value) -> Value {
    jv::obj(vec![("featureId", feature_id.cloned().unwrap_or(Value::Null)), ("key", key.into()), ("value", value)])
}

fn result_of<'a>(regen: Option<&'a Value>, id: Option<&Value>) -> Option<&'a Value> {
    regen.and_then(|r| r.get("results")).and_then(|r| r.get(js::str_of(id)))
}

/// `checkSheetMetal(part, regen, limits, opts)`: one review of a built sheet metal part: `{ items, flat, stock, sheet, row }`.
/// `regen` is the JSON of the part's build (`results` with `status`, `message`, `info`; `mesh`, `stats`, `faces`,
/// `sheetmetal`); `limits` the table (`limitsOf(part)` when none); `opts_flat` is `opts.flat` (a flat made before).
pub fn check_sheet_metal(part: &Value, regen: Option<&Value>, limits: Option<&Value>, opts_flat: Option<&Value>) -> Value {
    let limits = limits.cloned().unwrap_or_else(|| crate::sheet_limits::limits_of(part));
    let row = crate::sheet_limits::row_of(&limits);
    let mut items: Vec<Value> = Vec::new();
    let stock_key = limits.get("stock").cloned();
    let stock = stock_key.clone().filter(|x| jv::truthy(Some(x)));
    let finish = |items: Vec<Value>, flat: Option<Value>, sheet: bool| -> Value {
        let mut o = jv::obj(vec![("items", Value::Array(items))]);
        jv::set(&mut o, "flat", flat.unwrap_or(Value::Null));
        if let Some(st) = &stock_key {
            jv::set(&mut o, "stock", st.clone());
        }
        jv::set(&mut o, "sheet", sheet.into());
        jv::set(&mut o, "row", row.clone());
        o
    };
    if !has_sheet(part) {
        return finish(items, None, false);
    }
    let feats = jv::arr(part.get("features"));
    let found = regen.and_then(|r| crate::sheet_unfold::sheet_state(part, r));
    let state = found.as_ref().and_then(|f| f.state);
    let th = state.map_or(0.0, |s| jv::as_num(s.get("t")).unwrap_or(0.0));
    let feat = |id: Option<&Value>| feats.iter().find(|f| jv::strict_eq(f.get("id"), id));
    let built =
        |f: &Value| !jv::truthy(f.get("suppressed")) && result_of(regen, f.get("id")).is_some_and(|r| jv::is_str(r.get("status"), "ok"));
    let rn = |k: &str| jv::n(&row, k);
    let Some(state) = state else {
        let first = feats.iter().find(|f| SHEET_TYPE_LIST_017.contains(&jv::s(f, "type")) && !jv::truthy(f.get("suppressed")));
        let res = |id: &str| {
            result_of(regen, Some(&Value::String(id.to_string())))
                .map(|r| (jv::s(r, "status").to_string(), jv::s(r, "message").to_string()))
        };
        items.push(item(vec![
            ("code", "no-flat".into()),
            ("severity", "error".into()),
            ("featureId", first.and_then(|f| f.get("id")).cloned().unwrap_or(Value::Null)),
            ("why", fail_why(part, &res).into()),
            ("value", Value::Null),
            ("limit", Value::Null),
        ]));
        return finish(items, None, true);
    };
    let Some(found) = found else { return finish(items, None, true) };
    let base = found.base;
    let spot = |id: &Value| where_of(feature_spot(state, id));
    let pieces = jv::arr(state.get("pieces"));
    // ---- 1 radius-small: the inside radius of the bends, each reported on the feature that owns the number
    let mut owners: Vec<(Value, f64, Value, &Value)> = Vec::new();
    for b in pieces {
        let r = jv::as_num(b.get("r"));
        if jv::s(b, "k") != "bend" || jv::truthy(b.get("virtual")) || !r.is_some_and(|x| x >= 0.0) {
            continue;
        }
        let Some(f) = feat(b.get("fid")) else { continue };
        let ty = jv::s(f, "type");
        if ["sheethem", "sheetseam", "sheetrip", "sheetcorner"].contains(&ty) {
            continue;
        }
        let own =
            if ["sheetjog", "sheetbend", "sheetjoin"].contains(&ty) && !matches!(f.get("r"), Some(Value::Null)) || ty == "sheetconvert" {
                f
            } else {
                base
            };
        let r = r.unwrap_or(f64::NAN);
        let oid = own.get("id").cloned().unwrap_or(Value::Null);
        match owners.iter_mut().find(|o| jv::strict_eq(Some(&o.0), Some(&oid))) {
            Some(o) => {
                if r < o.1 {
                    o.1 = r;
                    o.2 = b.get("fid").cloned().unwrap_or(Value::Null);
                }
            }
            None => owners.push((oid, r, b.get("fid").cloned().unwrap_or(Value::Null), own)),
        }
    }
    let min_r = rn("r") * th;
    for (_, r, at, f) in &owners {
        if *r < min_r - 1e-9 {
            let bend_r = jv::s(f, "type") == "sheetconvert" && !jv::nullish(f.get("bendR"));
            items.push(item(vec![
                ("code", "radius-small".into()),
                ("featureId", f.get("id").cloned().unwrap_or(Value::Null)),
                ("where", spot(at)),
                ("value", jv::num(round4(*r))),
                ("limit", jv::num(round4(min_r))),
                ("fix", fix_of(f.get("id"), if bend_r { "bendR" } else { "r" }, jv::num(up4(min_r)))),
            ]));
        }
    }
    // ---- 12 contour rolls (0.16 MW.1430)
    for pc in pieces {
        if jv::s(pc, "k") != "roll" {
            continue;
        }
        let wh = jv::obj(vec![("point", jv::pt3(crate::sheet_roll::roll_spot(pc))), ("flat", Value::Null), ("radius", jv::num(8.0 * th))]);
        let roll_r = jv::n(pc, "rollR");
        if roll_r < min_r - 1e-9 {
            items.push(item(vec![
                ("code", "roll-radius".into()),
                ("featureId", pc.get("fid").cloned().unwrap_or(Value::Null)),
                ("where", wh.clone()),
                ("name", pc.get("name").cloned().unwrap_or(Value::Null)),
                ("value", jv::num(round4(roll_r))),
                ("limit", jv::num(round4(min_r))),
            ]));
        }
        let corner = jv::arr(pc.get("cuts")).iter().any(|c| jv::truthy(c.get("corner")));
        let dup = items.iter().any(|i| jv::s(i, "code") == "radius-small" && jv::strict_eq(i.get("featureId"), base.get("id")));
        if corner && jv::n(pc, "r") < min_r - 1e-9 && !dup {
            items.push(item(vec![
                ("code", "radius-small".into()),
                ("featureId", base.get("id").cloned().unwrap_or(Value::Null)),
                ("where", wh.clone()),
                ("value", jv::num(round4(jv::n(pc, "r")))),
                ("limit", jv::num(round4(min_r))),
                ("fix", fix_of(base.get("id"), "r", jv::num(up4(min_r)))),
            ]));
        }
        let un = pc.get("un").unwrap_or(&Value::Null);
        let worst = js::max(jv::n(un, "stretch"), jv::n(un, "shrink"));
        let most = crate::sheet_limits::stretch_limit(&limits);
        if worst > most + 1e-9 {
            items.push(item(vec![
                ("code", "roll-stretch".into()),
                ("featureId", pc.get("fid").cloned().unwrap_or(Value::Null)),
                ("where", wh),
                ("name", pc.get("name").cloned().unwrap_or(Value::Null)),
                ("value", jv::num(round4(worst))),
                ("limit", jv::num(round4(most))),
            ]));
        }
    }
    // ---- 2 flange-short, 4 no-relief
    for f in feats {
        if !built(f) {
            continue;
        }
        let ty = jv::s(f, "type");
        let fid = f.get("id").unwrap_or(&Value::Null);
        if ty == "sheetflange" || ty == "sheetmiter" {
            let bend = pieces.iter().find(|p| jv::s(p, "k") == "bend" && jv::strict_eq(p.get("fid"), Some(fid)));
            let r = bend.map_or_else(|| jv::n(base, "r"), |b| jv::n(b, "r"));
            let used = if jv::truthy(f.get("segments")) {
                js::min_of(jv::arr(f.get("segments")).iter().map(|x| jv::n(x, "length")))
            } else {
                let li = result_of(regen, Some(fid)).and_then(|r| r.get("info")).and_then(|i| i.get("lengthUsed"));
                if jv::nullish(li) { jv::n(f, "length") } else { jv::as_num(li).unwrap_or(f64::NAN) }
            };
            let need = rn("f") * th + r;
            if used < need - 1e-9 {
                let mut it = item(vec![
                    ("code", "flange-short".into()),
                    ("featureId", fid.clone()),
                    ("where", spot(fid)),
                    ("name", f.get("name").cloned().unwrap_or(Value::Null)),
                    ("value", jv::num(round4(used))),
                    ("limit", jv::num(round4(need))),
                ]);
                if ty == "sheetflange" && !jv::truthy(f.get("upTo")) && !jv::truthy(f.get("segments")) && !jv::truthy(f.get("profile")) {
                    jv::set(&mut it, "fix", fix_of(Some(fid), "length", jv::num(up4(need))));
                }
                items.push(it);
            }
        }
        if ty == "sheetflange" && jv::is_str(f.get("relief"), "none") && !jv::truthy(f.get("segments")) {
            let info = result_of(regen, Some(fid)).and_then(|r| r.get("info")).filter(|x| jv::truthy(Some(x)));
            let short = if jv::truthy(f.get("profile")) {
                info.map_or(0.0, |i| jv::n(i, "edgeLen") - jv::n(i, "run"))
            } else {
                js::max_of(jv::arr(f.get("offsets")).iter().map(|x| jv::as_num(Some(x)).unwrap_or(f64::NAN)))
            };
            if short > 1e-6 {
                items.push(item(vec![
                    ("code", "no-relief".into()),
                    ("featureId", fid.clone()),
                    ("where", spot(fid)),
                    ("name", f.get("name").cloned().unwrap_or(Value::Null)),
                    ("value", jv::num(round4(short))),
                    ("limit", jv::num(0.0)),
                    ("fix", fix_of(Some(fid), "relief", "rect".into())),
                ]));
            }
        }
    }
    // ---- 11 bump-strip (0.16)
    for f in feats {
        if jv::s(f, "type") != "sheetbend" || !jv::truthy(f.get("bump")) || !built(f) {
            continue;
        }
        let bump_v = f.get("bump").unwrap_or(&Value::Null);
        let min = rn("f") * th;
        let fr = if !jv::nullish(f.get("r")) {
            jv::n(f, "r")
        } else if !jv::nullish(base.get("r")) {
            jv::n(base, "r")
        } else {
            jv::n(state, "r")
        };
        let bump = crate::sheetmetal::Bump {
            radius: jv::n(bump_v, "radius"),
            count: jv::as_num(bump_v.get("count")),
            step: jv::n(bump_v, "step"),
        };
        let allow = |a: f64| {
            jv::n(
                &crate::sheet_mesh::bend_of(state, a, if jv::nullish(f.get("r")) { jv::n(state, "r") } else { jv::n(f, "r") }, None),
                "ba",
            )
        };
        let plan = crate::sheetmetal::bump_plan(
            jv::n(f, "angle"),
            bump.radius,
            th,
            fr,
            &bump,
            &crate::sheetmetal::BumpOpts { k: jv::n(state, "k"), min_flange: min, allow: Some(&allow) },
        );
        if jv::is_str(plan.get("why"), "flange") {
            items.push(item(vec![
                ("code", "bump-strip".into()),
                ("featureId", f.get("id").cloned().unwrap_or(Value::Null)),
                ("where", spot(f.get("id").unwrap_or(&Value::Null))),
                ("name", f.get("name").cloned().unwrap_or(Value::Null)),
                ("value", jv::num(round4(jv::n(&plan, "strip")))),
                ("limit", jv::num(round4(min))),
            ]));
        }
    }
    // ---- 13 loft-strip (0.16 MW.1431)
    for f in feats {
        if jv::s(f, "type") != "sheetloft" || jv::is_str(f.get("output"), "formed") || !built(f) {
            continue;
        }
        let min = rn("f") * th;
        let mut widths: Vec<f64> = Vec::new();
        for (i, pc) in pieces.iter().enumerate() {
            let prev_bend = i > 0 && pieces.get(i - 1).is_some_and(|p| jv::s(p, "k") == "bend");
            let next_bend = pieces.get(i + 1).is_some_and(|p| jv::s(p, "k") == "bend");
            if jv::strict_eq(pc.get("feat"), f.get("id")) && jv::s(pc, "k") == "panel" && prev_bend && next_bend {
                let lp: Vec<P2> = jv::arr(jv::arr(pc.get("region")).first()).iter().map(|q| p2(Some(q))).collect();
                widths.push(wide_at(&lp));
            }
        }
        let narrow: Vec<f64> = widths.into_iter().filter(|w| *w < min - 1e-9).collect();
        if !narrow.is_empty() {
            items.push(item(vec![
                ("code", "loft-strip".into()),
                ("featureId", f.get("id").cloned().unwrap_or(Value::Null)),
                ("where", spot(f.get("id").unwrap_or(&Value::Null))),
                ("name", f.get("name").cloned().unwrap_or(Value::Null)),
                ("value", jv::num(round4(js::min_of(narrow.iter().copied())))),
                ("limit", jv::num(round4(min))),
                ("count", jv::unum(narrow.len())),
            ]));
        }
    }
    // ---- 10 gusset (0.16)
    for f in feats {
        let res = if jv::s(f, "type") == "sheetgusset" && !jv::truthy(f.get("suppressed")) { result_of(regen, f.get("id")) } else { None };
        if let Some(res) = res.filter(|r| !jv::is_str(r.get("status"), "ok")) {
            let bend = js::str_of(f.get("bend"));
            let cut = if jv::truthy(f.get("bend")) {
                bend.rfind('.').map_or_else(|| js::slice16(&bend, bend.len()), |i| bend[..i].to_string())
            } else {
                String::new()
            };
            items.push(item(vec![
                ("code", "gusset".into()),
                ("severity", "error".into()),
                ("featureId", f.get("id").cloned().unwrap_or(Value::Null)),
                ("where", spot(&Value::String(cut))),
                ("name", f.get("name").cloned().unwrap_or(Value::Null)),
                ("why", res.get("message").cloned().unwrap_or(Value::Null)),
                ("value", Value::Null),
                ("limit", Value::Null),
            ]));
        }
    }
    // ---- 5 walls-clash
    for c in wall_clashes(state, part) {
        let (fa, fb) = (feat(c.a.get("feat")), feat(c.b.get("feat")));
        items.push(item(vec![
            ("code", "walls-clash".into()),
            ("severity", "error".into()),
            ("featureId", c.a.get("feat").cloned().unwrap_or(Value::Null)),
            ("where", jv::obj(vec![("point", jv::pt3(c.at)), ("flat", Value::Null), ("radius", jv::num(4.0 * th))])),
            ("name", format!("{} / {}", js::str_of(fa.and_then(|f| f.get("name"))), js::str_of(fb.and_then(|f| f.get("name")))).into()),
            ("value", Value::Null),
            ("limit", Value::Null),
        ]));
    }
    // ---- 14 form-bend (MW.1676)
    for f in feats {
        let r = result_of(regen, f.get("id"));
        if jv::s(f, "type") == "sheetform" && jv::is_str(f.get("place"), "bend") && !jv::truthy(f.get("suppressed")) {
            if let Some(r) = r.filter(|r| jv::is_str(r.get("status"), "error")) {
                items.push(item(vec![
                    ("code", "form-bend".into()),
                    ("severity", "error".into()),
                    ("featureId", f.get("id").cloned().unwrap_or(Value::Null)),
                    ("name", f.get("name").cloned().unwrap_or(Value::Null)),
                    ("why", if jv::truthy(r.get("message")) { r.get("message").cloned().unwrap_or(Value::Null) } else { "".into() }),
                    ("value", Value::Null),
                    ("limit", Value::Null),
                ]));
            }
        }
    }
    // ---- the flat pattern: 3 hole-near-bend, 6 flat-overlap, 7 flat-too-big, 8 no-flat
    let flat = match opts_flat.filter(|x| jv::truthy(Some(x))) {
        Some(f) => Ok(f.clone()),
        None => match regen {
            Some(r) => crate::sheet_unfold::flat_from_regen(part, r),
            None => Err("Cannot read properties of undefined (reading 'sheetmetal')".to_string()),
        },
    };
    let flat = match flat {
        Ok(f) => f,
        Err(e) => {
            items.push(item(vec![
                ("code", "no-flat".into()),
                ("severity", "error".into()),
                ("featureId", base.get("id").cloned().unwrap_or(Value::Null)),
                ("why", e.into()),
                ("value", Value::Null),
                ("limit", Value::Null),
            ]));
            return finish(items, None, true);
        }
    };
    let segs: Vec<FlatSeg> = jv::arr(flat.get("segs")).iter().map(FlatSeg::from_json).collect();
    let bx = flat.get("box").unwrap_or(&Value::Null);
    let holes = holes_of(&segs, [jv::n(bx, "x0"), jv::n(bx, "x1"), jv::n(bx, "y0"), jv::n(bx, "y1")]);
    let mut seen: Vec<String> = Vec::new();
    let fbends = jv::arr(flat.get("bends"));
    for b in fbends {
        let need = rn("h") * th + jv::n(b, "r");
        for (i, h) in holes.iter().enumerate() {
            let d = hole_distance(h, p2(b.get("a")), p2(b.get("b")));
            if d >= need - 1e-9 {
                continue;
            }
            let k = format!("{i}|{}", js::str_of(b.get("fid")));
            if seen.contains(&k) {
                continue;
            }
            seen.push(k);
            let c = match h.circle {
                Some((c, _)) => c,
                None => [(h.bx[0] + h.bx[1]) / 2.0, (h.bx[2] + h.bx[3]) / 2.0],
            };
            let fid = if jv::truthy(b.get("fid")) {
                b.get("fid").cloned().unwrap_or(Value::Null)
            } else {
                base.get("id").cloned().unwrap_or(Value::Null)
            };
            let point = match folded_at(state, c) {
                Some(p) => jv::pt3(p),
                None => feature_spot(state, b.get("fid").unwrap_or(&Value::Null)).map_or(Value::Null, |s| jv::pt3(s.point)),
            };
            let name = match h.circle {
                Some((_, r)) => t("sheet.check.hole_round", &[("d", crate::i18n::F::N(round4(r * 2.0)))]),
                None => t("sheet.check.hole_cut", &[]),
            };
            items.push(item(vec![
                ("code", "hole-near-bend".into()),
                ("featureId", fid),
                (
                    "where",
                    jv::obj(vec![("point", point), ("flat", jv::pt2(c)), ("radius", jv::num(h.circle.map_or(4.0 * th, |(_, r)| r * 2.0)))]),
                ),
                ("value", jv::num(round4(d))),
                ("limit", jv::num(round4(need))),
                ("name", name.into()),
            ]));
        }
    }
    // ---- 9 form-near-bend
    for fm in jv::arr(flat.get("forms")) {
        if jv::is_str(fm.get("kind"), "gusset") || jv::truthy(fm.get("onBend")) {
            continue;
        }
        let outline: Vec<P2> = jv::arr(fm.get("outline")).iter().map(|q| p2(Some(q))).collect();
        for b in fbends {
            let need = rn("h") * th + jv::n(b, "r");
            let d = if jv::truthy(b.get("arc")) {
                f64::INFINITY
            } else {
                js::min_of(
                    (0..outline.len()).map(|i| seg_seg_dist(outline[i], outline[(i + 1) % outline.len()], p2(b.get("a")), p2(b.get("b")))),
                )
            };
            if d >= need - 1e-9 {
                continue;
            }
            let centre = p2(fm.get("centre"));
            let point = match folded_at(state, centre) {
                Some(p) => jv::pt3(p),
                None => feature_spot(state, fm.get("fid").unwrap_or(&Value::Null)).map_or(Value::Null, |s| jv::pt3(s.point)),
            };
            items.push(item(vec![
                ("code", "form-near-bend".into()),
                ("featureId", fm.get("fid").cloned().unwrap_or(Value::Null)),
                ("where", jv::obj(vec![("point", point), ("flat", jv::pt2(centre)), ("radius", jv::num(4.0 * th))])),
                ("value", jv::num(round4(d))),
                ("limit", jv::num(round4(need))),
                ("name", fm.get("name").cloned().unwrap_or(Value::Null)),
            ]));
        }
    }
    if jv::truthy(flat.get("overlap")) {
        items.push(item(vec![
            ("code", "flat-overlap".into()),
            ("severity", "error".into()),
            ("featureId", base.get("id").cloned().unwrap_or(Value::Null)),
            ("value", Value::Null),
            ("limit", Value::Null),
        ]));
    }
    if let Some(st) = &stock {
        let (w, h) = (jv::n(bx, "x1") - jv::n(bx, "x0"), jv::n(bx, "y1") - jv::n(bx, "y0"));
        let (sw, sh) = (jv::n(st, "w"), jv::n(st, "h"));
        let fits = (w <= sw + 1e-9 && h <= sh + 1e-9) || (w <= sh + 1e-9 && h <= sw + 1e-9);
        if !fits {
            let n = |x: f64| js::num_str(round4(x));
            items.push(item(vec![
                ("code", "flat-too-big".into()),
                ("severity", "error".into()),
                ("featureId", base.get("id").cloned().unwrap_or(Value::Null)),
                ("value", format!("{} \u{d7} {}", n(w), n(h)).into()),
                ("limit", format!("{} \u{d7} {}", n(sw), n(sh)).into()),
            ]));
        }
    }
    // stable: errors first
    let rank = |i: &Value| if jv::is_str(i.get("severity"), "error") { 0 } else { 1 };
    items.sort_by_key(rank);
    finish(items, Some(flat), true)
}
