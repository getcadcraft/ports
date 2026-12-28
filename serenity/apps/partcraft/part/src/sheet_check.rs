//! sheet-check.js — 0.14 MW.294: Check sheet metal. The pure helpers of the review of a built sheet metal part: the 2D
//! distances on the flat pattern, the holes of a flat, where things are on the folded part, the walls that cross, and the
//! small rules (`hasSheet`, `closesOnItself`, `failWhy`).
//!
//! Also here: the two pure helpers of sheet-flat.js the review reads (`mergeLines`, `arcPoints`); the rest of sheet-flat.js
//! runs on the exact kernel (OpenCascade) and is not in this crate.
//!
//! Not ported: `checkSheetMetal` itself, which starts from `sheetState` and `flatFromRegen` of sheet-unfold.js (not yet
//! ported). `applyFix` is the one other function of the module and already exists as `sheet_limits`-side editing of the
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
