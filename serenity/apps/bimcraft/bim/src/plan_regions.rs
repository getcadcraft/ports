//! plan-regions.js (MW.685) — plan regions: an outline drawn on a floor plan that has its own view range inside it.
//! Clean, parse and serialize regions, `regionProblem`, outline tests, segment and arc clipping, the polygon
//! boolean (`booleanLoops`, `booleanPieces`), and a plan scene cut to outlines (`mergeRegionScenes`). Plan
//! millimetres (the JavaScript 0.17.0 `app/plan-regions.js`).

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::indexing_slicing)]

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value as J};

use crate::js;
use crate::jsv::{get, is_obj, jarr_f, jnum, jstr, num, parse, stringify, sval, truthy};

pub const MIN_AREA: f64 = 1e4;
const EPS: f64 = 1e-6;
const SNAP: f64 = 0.01;
type P2 = [f64; 2];

fn round2(v: f64) -> f64 {
    js::round(v * 100.0) / 100.0
}
fn hyp(a: f64, b: f64) -> f64 {
    js::hypot3(a, b, 0.0)
}
fn sgn(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}
/// `area(p)`: the signed area of a polygon.
pub fn area(p: &[P2]) -> f64 {
    let mut a = 0.0;
    for i in 0..p.len() {
        let q = p[(i + 1) % p.len()];
        a += p[i][0] * q[1] - q[0] * p[i][1];
    }
    a / 2.0
}
fn self_crosses(p: &[P2]) -> bool {
    let n = p.len();
    for i in 0..n {
        for j in i + 1..n {
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            let (a, b, c, d) = (p[i], p[(i + 1) % n], p[j], p[(j + 1) % n]);
            let o = |u: P2, v: P2, w: P2| sgn((v[0] - u[0]) * (w[1] - u[1]) - (v[1] - u[1]) * (w[0] - u[0]));
            if o(a, b, c) * o(a, b, d) < 0.0 && o(c, d, a) * o(c, d, b) < 0.0 {
                return true;
            }
        }
    }
    false
}

/// `cleanRegions(list)`: the valid regions, rounded (a bad entry is left out).
pub fn clean_regions(list: Option<&J>) -> Vec<J> {
    let Some(J::Array(all)) = list else { return Vec::new() };
    let mut out = Vec::new();
    let mut used: HashSet<String> = HashSet::new();
    for r in all.iter().take(100) {
        let pts: Vec<P2> = match get(r, "pts") {
            Some(J::Array(a)) => a
                .iter()
                .take(200)
                .map(|p| match p {
                    J::Array(v) => [round2(num(v.first())), round2(num(v.get(1)))],
                    _ => [f64::NAN; 2],
                })
                .collect(),
            _ => Vec::new(),
        };
        let nn = |k: &str, dflt: bool| -> f64 {
            match get(r, k) {
                None | Some(J::Null) if dflt => 0.0,
                other => num(other),
            }
        };
        let n = [nn("cut", false), nn("top", true), nn("bottom", true), nn("depth", true)];
        if pts.len() < 3
            || !pts.iter().all(|p| p[0].is_finite() && p[1].is_finite())
            || !n.iter().all(|v| v.is_finite())
            || area(&pts).abs() < MIN_AREA
            || self_crosses(&pts)
        {
            continue;
        }
        let rid = get(r, "id");
        let cand = match rid {
            Some(J::String(s)) if crate::jsv::digits_after(s, "r") && s.len() <= 7 && !used.contains(s) => Some(s.clone()),
            _ => None,
        };
        let id = cand.unwrap_or_else(|| {
            let mut i = 1;
            while used.contains(&format!("r{i}")) || all.iter().any(|x| get(x, "id").and_then(J::as_str) == Some(&format!("r{i}"))) {
                i += 1;
            }
            format!("r{i}")
        });
        used.insert(id.clone());
        let mut m = Map::new();
        m.insert("id".into(), jstr(&id));
        m.insert("pts".into(), J::Array(pts.iter().map(|p| jarr_f(p)).collect()));
        m.insert("cut".into(), jnum(n[0]));
        m.insert("top".into(), jnum(js::max(0.0, n[1])));
        m.insert("bottom".into(), jnum(n[2]));
        m.insert("depth".into(), jnum(js::max(0.0, n[3])));
        out.push(J::Object(m));
    }
    out
}
/// `parseRegions(text)`.
pub fn parse_regions(text: Option<&str>) -> Vec<J> {
    let t = text.filter(|s| !s.is_empty()).unwrap_or("[]");
    match parse(t) {
        Some(v) => clean_regions(Some(&v)),
        None => Vec::new(),
    }
}
/// `serializeRegions(list)`.
pub fn serialize_regions(list: Option<&J>) -> String {
    stringify(&J::Array(clean_regions(list)))
}
fn pts_of(v: Option<&J>) -> Vec<P2> {
    match v {
        Some(J::Array(a)) => a.iter().map(pt_of).collect(),
        _ => Vec::new(),
    }
}
fn pt_of(v: &J) -> P2 {
    match v {
        J::Array(a) => [num(a.first()), num(a.get(1))],
        _ => [f64::NAN; 2],
    }
}
/// `regionProblem(region, levelHeight)`: None | 'few' | 'small' | 'cross' | 'order'.
pub fn region_problem(r: &J, level_height: f64) -> Option<&'static str> {
    let pts = match get(r, "pts") {
        Some(J::Array(a)) if a.len() >= 3 => pts_of(get(r, "pts")),
        _ => return Some("few"),
    };
    if area(&pts).abs() < MIN_AREA {
        return Some("small");
    }
    if self_crosses(&pts) {
        return Some("cross");
    }
    let (cut, bottom, depth) = (num(get(r, "cut")), num(get(r, "bottom")), num(get(r, "depth")));
    let top = if num(get(r, "top")) > 0.0 { num(get(r, "top")) } else { level_height };
    if bottom <= cut && cut <= top && depth >= 0.0 { None } else { Some("order") }
}

fn parity(x: f64, y: f64, loops: &[&[P2]]) -> bool {
    let mut inside = false;
    for p in loops {
        let n = p.len();
        let mut j = n.wrapping_sub(1);
        for i in 0..n {
            let (a, b) = (p[i], p[j]);
            if (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) {
                inside = !inside;
            }
            j = i;
        }
    }
    inside
}
fn on_edge(x: f64, y: f64, p: &[P2]) -> bool {
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx * dx + dy * dy;
        let t = if l != 0.0 { js::max(0.0, js::min(1.0, ((x - a[0]) * dx + (y - a[1]) * dy) / l)) } else { 0.0 };
        if hyp(x - a[0] - dx * t, y - a[1] - dy * t) <= SNAP {
            return true;
        }
    }
    false
}
/// `inOutline(x, y, poly)`: on the outline counts as inside.
pub fn in_outline(x: f64, y: f64, poly: &[P2]) -> bool {
    on_edge(x, y, poly) || parity(x, y, &[poly])
}
fn edges_of(p: &[P2]) -> Vec<(P2, P2)> {
    p.iter().enumerate().map(|(i, a)| (*a, p[(i + 1) % p.len()])).collect()
}
fn lerp(a: P2, b: P2, t: f64) -> P2 {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
/// `cutsAlong(a, b, edges)`: parameters 0 to 1 along a to b where it meets the segments of `edges`, ends included.
pub fn cuts_along(a: P2, b: P2, edges: &[(P2, P2)]) -> Vec<f64> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let l = l2.sqrt();
    let mut ts = vec![0.0, 1.0];
    if !(l > EPS) {
        return ts;
    }
    for (c, d) in edges {
        let (ex, ey) = (d[0] - c[0], d[1] - c[1]);
        let den = dx * ey - dy * ex;
        let (cx, cy) = (c[0] - a[0], c[1] - a[1]);
        if den.abs() <= 1e-9 * l * hyp(ex, ey) {
            if (cx * dy - cy * dx).abs() / l > SNAP {
                continue;
            }
            for q in [c, d] {
                let t = ((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / l2;
                if t > 0.0 && t < 1.0 {
                    ts.push(t);
                }
            }
        } else {
            let t = (cx * ey - cy * ex) / den;
            let u = (cx * dy - cy * dx) / den;
            let he = hyp(ex, ey);
            let tol = SNAP / if he == 0.0 || he.is_nan() { 1.0 } else { he };
            if t > 0.0 && t < 1.0 && u >= -tol && u <= 1.0 + tol {
                ts.push(t);
            }
        }
    }
    ts.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
    ts
}
/// A piece of a segment: its two ends, and whether each is the segment's own end point.
type Piece = (P2, P2, bool, bool);
/// `segmentPieces(a, b, poly, keepIn)`: the pieces of one segment inside (keepIn) or outside the outline, neighbours joined.
fn segment_pieces_flagged(a: P2, b: P2, poly: &[P2], keep_in: bool) -> Vec<Piece> {
    let ts = cuts_along(a, b, &edges_of(poly));
    let mut runs: Vec<[f64; 2]> = Vec::new();
    for i in 0..ts.len().saturating_sub(1) {
        if ts[i + 1] - ts[i] < 1e-12 {
            continue;
        }
        let m = lerp(a, b, (ts[i] + ts[i + 1]) / 2.0);
        if in_outline(m[0], m[1], poly) != keep_in {
            continue;
        }
        match runs.last_mut() {
            Some(last) if (last[1] - ts[i]).abs() < 1e-12 => last[1] = ts[i + 1],
            _ => runs.push([ts[i], ts[i + 1]]),
        }
    }
    runs.iter()
        .map(|[s, t]| (if *s == 0.0 { a } else { lerp(a, b, *s) }, if *t == 1.0 { b } else { lerp(a, b, *t) }, *s == 0.0, *t == 1.0))
        .collect()
}
/// `segmentPieces`: the pieces as end-point pairs.
pub fn segment_pieces(a: P2, b: P2, poly: &[P2], keep_in: bool) -> Vec<(P2, P2)> {
    segment_pieces_flagged(a, b, poly, keep_in).into_iter().map(|p| (p.0, p.1)).collect()
}
/// `clipSegments(flat, poly, keepIn)`: flat segments inside (or outside) the outline; on the outline counts as inside.
pub fn clip_segments(flat: &[f64], poly: &[P2], keep_in: bool) -> Vec<f64> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 3 < flat.len() {
        for (p, q) in segment_pieces([flat[i], flat[i + 1]], [flat[i + 2], flat[i + 3]], poly, keep_in) {
            out.extend([p[0], p[1], q[0], q[1]]);
        }
        i += 4;
    }
    out
}

struct Node {
    p: P2,
    out: Vec<usize>,
}
struct Edge {
    a: usize,
    b: usize,
}
/// `booleanLoops(loops, poly, op)`: (even-odd area of loops) ∩ outline ('and') or − outline ('sub'), as loops.
pub fn boolean_loops(loops: &[Vec<P2>], poly: &[P2], op: &str) -> Vec<Vec<P2>> {
    let subject: Vec<&[P2]> = loops.iter().filter(|l| l.len() >= 3).map(Vec::as_slice).collect();
    if subject.is_empty() {
        return Vec::new();
    }
    let mut edges: Vec<(P2, P2)> = subject.iter().flat_map(|l| edges_of(l)).collect();
    edges.extend(edges_of(poly));
    let mut nodes: Vec<Node> = Vec::new();
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut node = |p: P2, nodes: &mut Vec<Node>| -> usize {
        let i = js::round(p[0] / (SNAP * 4.0)) as i64;
        let j = js::round(p[1] / (SNAP * 4.0)) as i64;
        for di in -1..=1i64 {
            for dj in -1..=1i64 {
                if let Some(v) = grid.get(&(i + di, j + dj)) {
                    for &n in v {
                        if hyp(nodes[n].p[0] - p[0], nodes[n].p[1] - p[1]) <= SNAP * 2.0 {
                            return n;
                        }
                    }
                }
            }
        }
        nodes.push(Node { p, out: Vec::new() });
        grid.entry((i, j)).or_default().push(nodes.len() - 1);
        nodes.len() - 1
    };
    let is_and = op == "and";
    let result = |x: f64, y: f64| parity(x, y, &subject) && (parity(x, y, &[poly]) == is_and);
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    let mut es: Vec<Edge> = Vec::new();
    for (a, b) in &edges {
        let ts = cuts_along(*a, *b, &edges);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = hyp(dx, dy);
        if !(l > SNAP) {
            continue;
        }
        let mut from = node(*a, &mut nodes);
        let mut t0 = 0.0;
        for i in 1..ts.len() {
            let to = node(if ts[i] == 1.0 { *b } else { lerp(*a, *b, ts[i]) }, &mut nodes);
            if to == from {
                continue;
            }
            let key = if from < to { (from, to) } else { (to, from) };
            if seen.insert(key) {
                let m = lerp(*a, *b, (t0 + ts[i]) / 2.0);
                let h = SNAP / 2.0;
                let (nx, ny) = (-dy / l * h, dx / l * h);
                let left = result(m[0] + nx, m[1] + ny);
                let right = result(m[0] - nx, m[1] - ny);
                if left != right {
                    let e = if left { Edge { a: from, b: to } } else { Edge { a: to, b: from } };
                    let ea = e.a;
                    es.push(e);
                    nodes[ea].out.push(es.len() - 1);
                }
            }
            from = to;
            t0 = ts[i];
        }
    }
    let ang = |e: &Edge, nodes: &Vec<Node>| (nodes[e.b].p[1] - nodes[e.a].p[1]).atan2(nodes[e.b].p[0] - nodes[e.a].p[0]);
    let mut used = vec![false; es.len()];
    let mut out = Vec::new();
    let two_pi = std::f64::consts::PI * 2.0;
    for first in 0..es.len() {
        if used[first] {
            continue;
        }
        let mut pts: Vec<P2> = Vec::new();
        let mut e = Some(first);
        while let Some(ei) = e {
            if used[ei] {
                break;
            }
            used[ei] = true;
            pts.push(nodes[es[ei].a].p);
            let back = ang(&es[ei], &nodes) + std::f64::consts::PI;
            let mut best: Option<usize> = None;
            let mut turn = f64::INFINITY;
            for &ni in &nodes[es[ei].b].out {
                if used[ni] {
                    continue;
                }
                let mut d = back - ang(&es[ni], &nodes);
                while d <= 1e-9 {
                    d += two_pi;
                }
                while d > two_pi {
                    d -= two_pi;
                }
                if d < turn {
                    turn = d;
                    best = Some(ni);
                }
            }
            e = best;
        }
        let clean = drop_straight(&pts);
        if clean.len() >= 3 && area(&clean).abs() > 1.0 {
            out.push(clean);
        }
    }
    out
}
fn drop_straight(p: &[P2]) -> Vec<P2> {
    let mut out = p.to_vec();
    let mut i = out.len() as i64 - 1;
    while i >= 0 && out.len() > 3 {
        let len = out.len() as i64;
        let a = out[((i - 1 + len) % len) as usize];
        let b = out[(i % len) as usize];
        let c = out[((i + 1) % len) as usize];
        let (ux, uy) = (c[0] - a[0], c[1] - a[1]);
        let l = hyp(ux, uy);
        if l > 0.0
            && ((b[0] - a[0]) * uy - (b[1] - a[1]) * ux).abs() / l < 1e-7
            && (b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1]) > 0.0
        {
            out.remove(i as usize);
        }
        i -= 1;
    }
    out
}
/// `booleanPieces(polys, poly, op, depth)`: as `boolean_loops`, but no holes: a shape with one is split along a line through it.
pub fn boolean_pieces(polys: &[Vec<P2>], poly: &[P2], op: &str, depth: usize) -> Vec<Vec<P2>> {
    let loops = boolean_loops(polys, poly, op);
    let hole = loops.iter().find(|l| area(l) < 0.0);
    let Some(hole) = hole else { return loops };
    if depth > 8 {
        return loops;
    }
    let x = hole.iter().fold(0.0, |s, p| s + p[0]) / hole.len() as f64;
    let b = 1e7;
    let halves: [Vec<P2>; 2] = [vec![[-b, -b], [x, -b], [x, b], [-b, b]], vec![[x, -b], [b, -b], [b, b], [x, b]]];
    let all: Vec<P2> = vec![[-b, -b], [b, -b], [b, b], [-b, b]];
    halves.iter().flat_map(|half| boolean_pieces(&boolean_loops(&loops, half, "and"), &all, "and", depth + 1)).collect()
}
/// `regionsOverlap(a, b)`: the two outlines share area.
pub fn regions_overlap(a: &[P2], b: &[P2]) -> bool {
    !boolean_loops(&[a.to_vec()], b, "and").is_empty()
}

// ------------------------------------------------------------------------------------------- a plan scene cut to outlines
fn box_of(pts: &[P2]) -> [f64; 4] {
    let mut b = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    for p in pts {
        if p[0] < b[0] {
            b[0] = p[0];
        }
        if p[1] < b[1] {
            b[1] = p[1];
        }
        if p[0] > b[2] {
            b[2] = p[0];
        }
        if p[1] > b[3] {
            b[3] = p[1];
        }
    }
    b
}
fn meets(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[2] && a[2] >= b[0] && a[1] <= b[3] && a[3] >= b[1]
}
fn flat_of(v: Option<&J>) -> Vec<f64> {
    match v {
        Some(J::Array(a)) => a.iter().map(|x| num(Some(x))).collect(),
        _ => Vec::new(),
    }
}
fn pairs(flat: &[f64]) -> Vec<P2> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < flat.len() {
        out.push([flat[i], flat[i + 1]]);
        i += 2;
    }
    out
}
fn points_of(it: &J) -> Vec<P2> {
    let mut out = Vec::new();
    match get(it, "pieces").filter(|p| truthy(Some(p))) {
        Some(J::Array(ps)) => {
            for p in ps {
                out.extend(pts_of(Some(p)));
            }
        }
        _ => {
            if truthy(get(it, "poly")) {
                out.extend(pts_of(get(it, "poly")));
            }
        }
    }
    out.extend(pairs(&flat_of(get(it, "segs"))));
    out.extend(pts_of(get(it, "pts")));
    if let Some(J::Array(ls)) = get(it, "loops") {
        for l in ls {
            out.extend(pairs(&flat_of(Some(l))));
        }
    }
    for k in ["lines", "thin", "dashed"] {
        if let Some(J::Array(ls)) = get(it, k) {
            for l in ls {
                out.extend(pairs(&flat_of(Some(l))));
            }
        }
    }
    if let Some(J::Array(arcs)) = get(it, "arcs") {
        for a in arcs {
            let c = pt_of(get(a, "c").unwrap_or(&J::Null));
            let r = num(get(a, "r"));
            out.push([c[0] - r, c[1] - r]);
            out.push([c[0] + r, c[1] + r]);
        }
    }
    for k in ["solid", "fill"] {
        if let Some(J::Array(ps)) = get(it, k) {
            for p in ps {
                out.extend(pts_of(Some(p)));
            }
        }
    }
    if let Some(J::Array(ts)) = get(it, "texts") {
        for x in ts {
            out.push(pt_of(get(x, "p").unwrap_or(&J::Null)));
        }
    }
    out
}
/// `clipArc(a, poly, keepIn)`: the parts of an arc { c, r, a0, a1 } inside (or outside) the outline, as arcs.
pub fn clip_arc(a: &J, poly: &[P2], keep_in: bool) -> Vec<J> {
    let c = pt_of(get(a, "c").unwrap_or(&J::Null));
    let (r, a0, a1) = (num(get(a, "r")), num(get(a, "a0")), num(get(a, "a1")));
    let span = a1 - a0;
    let at = |t: f64| [c[0] + r * t.cos(), c[1] + r * t.sin()];
    let mut ts = vec![0.0, 1.0];
    for (p, q) in edges_of(poly) {
        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
        let (fx, fy) = (p[0] - c[0], p[1] - c[1]);
        let aa = dx * dx + dy * dy;
        let bb = 2.0 * (fx * dx + fy * dy);
        let cc = fx * fx + fy * fy - r * r;
        let dd = bb * bb - 4.0 * aa * cc;
        if !(aa > 0.0) || dd < 0.0 {
            continue;
        }
        for u in [(-bb - dd.sqrt()) / (2.0 * aa), (-bb + dd.sqrt()) / (2.0 * aa)] {
            if u < 0.0 || u > 1.0 || span == 0.0 {
                continue;
            }
            let mut d = (fy + dy * u).atan2(fx + dx * u) - a0;
            let turn = 2.0 * std::f64::consts::PI;
            if span > 0.0 {
                d = ((d % turn) + turn) % turn;
            } else {
                d = -(((-d % turn) + turn) % turn);
            }
            let t = d / span;
            if t > 0.0 && t < 1.0 {
                ts.push(t);
            }
        }
    }
    ts.sort_by(|p, q| p.partial_cmp(q).unwrap_or(std::cmp::Ordering::Equal));
    let mut runs: Vec<[f64; 2]> = Vec::new();
    for i in 0..ts.len() - 1 {
        if ts[i + 1] - ts[i] < 1e-9 {
            continue;
        }
        let m = at(a0 + span * (ts[i] + ts[i + 1]) / 2.0);
        if in_outline(m[0], m[1], poly) != keep_in {
            continue;
        }
        match runs.last_mut() {
            Some(last) if (last[1] - ts[i]).abs() < 1e-9 => last[1] = ts[i + 1],
            _ => runs.push([ts[i], ts[i + 1]]),
        }
    }
    runs.iter()
        .map(|[s, t]| {
            if *s == 0.0 && *t == 1.0 {
                a.clone()
            } else {
                let mut o = a.as_object().cloned().unwrap_or_default();
                o.insert("a0".into(), jnum(a0 + span * s));
                o.insert("a1".into(), jnum(a0 + span * t));
                J::Object(o)
            }
        })
        .collect()
}
fn clip_lines(lines: Option<&J>, poly: &[P2], keep_in: bool) -> Vec<J> {
    let mut out = Vec::new();
    if let Some(J::Array(ls)) = lines {
        for l in ls {
            let c = clip_segments(&flat_of(Some(l)), poly, keep_in);
            for ch in c.chunks(4) {
                out.push(jarr_f(ch));
            }
        }
    }
    out
}
/// `clipPath(path, poly, keepIn)`: the runs of a polyline inside (or outside) the outline.
pub fn clip_path(path: &[P2], poly: &[P2], keep_in: bool) -> Vec<Vec<P2>> {
    let mut runs: Vec<Vec<P2>> = Vec::new();
    // the vertex a run last ended on (JavaScript joins pieces by object identity)
    let mut ended_on: Option<usize> = None;
    for i in 0..path.len().saturating_sub(1) {
        for (p, q, s0, t1) in segment_pieces_flagged(path[i], path[i + 1], poly, keep_in) {
            if s0 && ended_on == Some(i) && !runs.is_empty() {
                if let Some(last) = runs.last_mut() {
                    last.push(q);
                }
            } else {
                runs.push(vec![p, q]);
            }
            ended_on = if t1 { Some(i + 1) } else { None };
        }
    }
    runs
}
fn poly_list(polys: &[Vec<P2>], poly: &[P2], keep_in: bool) -> Vec<Vec<P2>> {
    polys.iter().flat_map(|p| boolean_pieces(std::slice::from_ref(p), poly, if keep_in { "and" } else { "sub" }, 0)).collect()
}
fn polys_j(v: &[Vec<P2>]) -> J {
    J::Array(v.iter().map(|p| J::Array(p.iter().map(|q| jarr_f(q)).collect())).collect())
}
fn polys_of(v: Option<&J>) -> Vec<Vec<P2>> {
    match v {
        Some(J::Array(a)) => a.iter().map(|p| pts_of(Some(p))).collect(),
        _ => Vec::new(),
    }
}
fn obj(v: &J) -> Map<String, J> {
    v.as_object().cloned().unwrap_or_default()
}
fn clip_wall(w: &J, poly: &[P2], keep_in: bool) -> Option<J> {
    let src: Vec<Vec<P2>> = match get(w, "pieces").filter(|p| truthy(Some(p))) {
        Some(p) => polys_of(Some(p)),
        None => vec![pts_of(get(w, "poly"))],
    };
    let pieces = poly_list(&src, poly, keep_in);
    let layers: Option<Vec<J>> = match get(w, "layers") {
        Some(J::Array(ls)) => Some(
            ls.iter()
                .map(|l| {
                    let mut o = obj(l);
                    o.insert("polys".into(), polys_j(&poly_list(&polys_of(get(l, "polys")), poly, keep_in)));
                    o.insert("hatch".into(), jarr_f(&clip_segments(&flat_of(get(l, "hatch")), poly, keep_in)));
                    J::Object(o)
                })
                .collect(),
        ),
        _ => None,
    };
    let boundaries: Option<Vec<J>> = match get(w, "boundaries") {
        Some(J::Array(bs)) => Some(
            bs.iter()
                .map(|b| {
                    let mut o = obj(b);
                    let paths: Vec<J> = match get(b, "paths") {
                        Some(J::Array(ps)) => ps
                            .iter()
                            .flat_map(|p| clip_path(&pts_of(Some(p)), poly, keep_in))
                            .map(|r| J::Array(r.iter().map(|q| jarr_f(q)).collect()))
                            .collect(),
                        _ => Vec::new(),
                    };
                    o.insert("paths".into(), J::Array(paths));
                    J::Object(o)
                })
                .collect(),
        ),
        _ => None,
    };
    let any_layer = layers.as_ref().is_some_and(|ls| ls.iter().any(|l| matches!(get(l, "polys"), Some(J::Array(a)) if !a.is_empty())));
    if pieces.is_empty() && !any_layer {
        return None;
    }
    let mut o = obj(w);
    o.insert("pieces".into(), polys_j(&pieces));
    if let Some(l) = layers {
        o.insert("layers".into(), J::Array(l));
    }
    if let Some(b) = boundaries {
        o.insert("boundaries".into(), J::Array(b));
    }
    Some(J::Object(o))
}
fn clip_symbol(s: &J, poly: &[P2], keep_in: bool) -> Option<J> {
    let drawn = ["lines", "thin", "dashed", "arcs", "solid", "fill", "texts"]
        .iter()
        .any(|k| matches!(get(s, k), Some(J::Array(a)) if !a.is_empty()));
    if !drawn {
        let p = match get(s, "poly") {
            Some(J::Array(a)) if !a.is_empty() => {
                let q = pts_of(get(s, "poly"));
                Some([q.iter().fold(0.0, |n, x| n + x[0]) / q.len() as f64, q.iter().fold(0.0, |n, x| n + x[1]) / q.len() as f64])
            }
            _ => None,
        };
        return if p.is_none_or(|p| in_outline(p[0], p[1], poly) == keep_in) { Some(s.clone()) } else { None };
    }
    let mut out = obj(s);
    let mut left = 0usize;
    for k in ["lines", "thin", "dashed"] {
        if truthy(get(s, k)) {
            let l = clip_lines(get(s, k), poly, keep_in);
            left += l.len();
            out.insert(k.into(), J::Array(l));
        }
    }
    if let Some(J::Array(arcs)) = get(s, "arcs") {
        let l: Vec<J> = arcs.iter().flat_map(|a| clip_arc(a, poly, keep_in)).collect();
        left += l.len();
        out.insert("arcs".into(), J::Array(l));
    }
    for k in ["solid", "fill"] {
        if let Some(J::Array(_)) = get(s, k) {
            let l = poly_list(&polys_of(get(s, k)), poly, keep_in);
            left += l.len();
            out.insert(k.into(), polys_j(&l));
        }
    }
    if let Some(J::Array(ts)) = get(s, "texts") {
        let l: Vec<J> = ts
            .iter()
            .filter(|x| {
                let p = pt_of(get(x, "p").unwrap_or(&J::Null));
                in_outline(p[0], p[1], poly) == keep_in
            })
            .cloned()
            .collect();
        left += l.len();
        out.insert("texts".into(), J::Array(l));
    }
    if left > 0 { Some(J::Object(out)) } else { None }
}
fn clip_cut(c: &J, poly: &[P2], keep_in: bool) -> Option<J> {
    let loops: Vec<Vec<P2>> = match get(c, "loops") {
        Some(J::Array(ls)) => ls
            .iter()
            .map(|l| {
                let p = pairs(&flat_of(Some(l)));
                if p.len() > 1 && hyp(p[0][0] - p[p.len() - 1][0], p[0][1] - p[p.len() - 1][1]) < SNAP {
                    p[..p.len() - 1].to_vec()
                } else {
                    p
                }
            })
            .collect(),
        _ => Vec::new(),
    };
    let loops: Vec<J> = boolean_loops(&loops, poly, if keep_in { "and" } else { "sub" })
        .iter()
        .map(|l| {
            let mut f: Vec<f64> = l.iter().flat_map(|p| [p[0], p[1]]).collect();
            f.extend([l[0][0], l[0][1]]);
            jarr_f(&f)
        })
        .collect();
    let segs = clip_segments(&flat_of(get(c, "segs")), poly, keep_in);
    if loops.is_empty() && segs.is_empty() {
        return None;
    }
    let mut o = obj(c);
    o.insert("loops".into(), J::Array(loops));
    o.insert("segs".into(), jarr_f(&segs));
    Some(J::Object(o))
}
fn clip_flat(b: &J, poly: &[P2], keep_in: bool) -> Option<J> {
    let segs = clip_segments(&flat_of(get(b, "segs")), poly, keep_in);
    let pts: Option<Vec<J>> = match get(b, "pts") {
        Some(J::Array(a)) => Some(
            a.iter()
                .filter(|q| {
                    let p = pt_of(q);
                    in_outline(p[0], p[1], poly) == keep_in
                })
                .cloned()
                .collect(),
        ),
        _ => None,
    };
    if segs.is_empty() && pts.as_ref().is_none_or(Vec::is_empty) {
        return None;
    }
    let mut o = obj(b);
    o.insert("segs".into(), jarr_f(&segs));
    if let Some(p) = pts {
        o.insert("pts".into(), J::Array(p));
    }
    Some(J::Object(o))
}
fn clip_through(w: &J, poly: &[P2], keep_in: bool) -> Option<J> {
    let pieces = poly_list(&polys_of(get(w, "pieces")), poly, keep_in);
    if pieces.is_empty() {
        return None;
    }
    let mut o = obj(w);
    o.insert("pieces".into(), polys_j(&pieces));
    Some(J::Object(o))
}
type Clip = fn(&J, &[P2], bool) -> Option<J>;
const KINDS: [(&str, Clip); 6] = [
    ("walls", clip_wall),
    ("symbols", clip_symbol),
    ("cut", clip_cut),
    ("below", clip_flat),
    ("above", clip_flat),
    ("through", clip_through),
];

fn mask(items: Option<&J>, clip: Clip, masks: &[(Vec<P2>, bool)]) -> Vec<J> {
    let mut out: Vec<J> = match items {
        Some(J::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    for (poly, keep_in) in masks {
        let bx = box_of(poly);
        out = out
            .into_iter()
            .flat_map(|it| {
                let pts = points_of(&it);
                if pts.is_empty() || !meets(box_of(&pts), bx) {
                    return if *keep_in { vec![] } else { vec![it] };
                }
                match clip(&it, poly, *keep_in) {
                    Some(c) => vec![c],
                    None => vec![],
                }
            })
            .collect();
    }
    out
}
/// `mergeRegionScenes(base, parts)`: the plan's scene: the base outside every region, each region's scene inside its
/// own outline; where two overlap the one drawn last wins. `parts`: [{ pts, scene }].
pub fn merge_region_scenes(base: &J, parts: &[J]) -> J {
    let mut scene = obj(base);
    let outside: Vec<(Vec<P2>, bool)> = parts.iter().map(|p| (pts_of(get(p, "pts")), false)).collect();
    for (k, clip) in KINDS {
        scene.insert(k.into(), J::Array(mask(get(base, k), clip, &outside)));
    }
    for (i, part) in parts.iter().enumerate() {
        let mut masks = vec![(pts_of(get(part, "pts")), true)];
        masks.extend(outside.iter().skip(i + 1).cloned());
        for (k, clip) in KINDS {
            let mut cur: Vec<J> = match scene.get(k) {
                Some(J::Array(a)) => a.clone(),
                _ => Vec::new(),
            };
            cur.extend(mask(get(part, "scene").and_then(|s| get(s, k)), clip, &masks));
            scene.insert(k.into(), J::Array(cur));
        }
    }
    J::Object(scene)
}
#[allow(dead_code)]
fn _unused() -> (String, bool) {
    (sval(None), is_obj(None))
}
