//! pad-edit.js (0.17.0): a pad's corners edited from its table.
//!
//! A pad is `{ pts: [{ x, y, z? }], z, cut, fill, sides? }`. A corner may carry its own elevation (`z`); a corner without
//! one sits at the pad's elevation. The side settings (`sides.edges[k]` = the side from corner k to corner k + 1) follow the
//! corners when one is added or taken out. Pads are JSON values; edits return a changed copy.

use serde_json::{Map, Value};

use crate::js::{self, fin, numf};
use cc_cad::js::{hypot, max, min};

fn pts_of(pad: &Value) -> &[Value] {
    js::arr(pad.get("pts"))
}

/// `cornerZ(pad, i)`: the elevation corner `i` is graded at (its own, else the pad's).
pub fn corner_z(pad: &Value, i: usize) -> f64 {
    match fin(pts_of(pad).get(i).and_then(|p| p.get("z"))) {
        Some(z) => z,
        None => js::number(pad.get("z")),
    }
}
/// `hasCornerZ(pad)`: true when any corner carries its own elevation.
pub fn has_corner_z(pad: &Value) -> bool {
    pts_of(pad).iter().any(|p| fin(p.get("z")).is_some())
}

fn without_z(p: &Value) -> Map<String, Value> {
    let mut q = p.as_object().cloned().unwrap_or_default();
    q.shift_remove("z");
    q
}

/// `setCornerZ(pad, i, z)`: `z` null = back to the pad's elevation; anything else that is not a finite number leaves the
/// pad as it was.
pub fn set_corner_z(pad: &Value, i: usize, z: &Value) -> Value {
    if pts_of(pad).get(i).is_none_or(|p| !js::truthy(Some(p))) || (!z.is_null() && fin(Some(z)).is_none()) {
        return pad.clone();
    }
    let pts: Vec<Value> = pts_of(pad)
        .iter()
        .enumerate()
        .map(|(k, p)| {
            if k != i {
                return p.clone();
            }
            let mut q = without_z(p);
            if !z.is_null() {
                q.insert("z".into(), z.clone());
            }
            Value::Object(q)
        })
        .collect();
    let mut out = pad.as_object().cloned().unwrap_or_default();
    out.insert("pts".into(), Value::Array(pts));
    Value::Object(out)
}

/// `levelPad(pad)`: the pad with no corner elevations (flat at `pad.z`).
pub fn level_pad(pad: &Value) -> Value {
    let mut out = pad.as_object().cloned().unwrap_or_default();
    out.insert("pts".into(), Value::Array(pts_of(pad).iter().map(|p| Value::Object(without_z(p))).collect()));
    Value::Object(out)
}

/// `edgeGrades(pad)`: rise over run from corner k to the next, per side; None for a side with no length.
pub fn edge_grades(pad: &Value) -> Vec<Option<f64>> {
    let pts = pts_of(pad);
    let n = pts.len();
    pts.iter()
        .enumerate()
        .map(|(k, a)| {
            let b = &pts[(k + 1) % n];
            let l = hypot(numf(b.get("x")) - numf(a.get("x")), numf(b.get("y")) - numf(a.get("y")));
            if l > 1e-12 { Some((corner_z(pad, (k + 1) % n) - corner_z(pad, k)) / l) } else { None }
        })
        .collect()
}

/// `withEdges(pad, edges)`: the pad's `sides` carrying the edges (trailing empty ones dropped), or nothing when it has none.
fn with_edges(pad: &Value, mut edges: Vec<Value>) -> Option<Value> {
    let sides = pad.get("sides").filter(|s| js::truthy(Some(s)))?;
    while edges.last().is_some_and(Value::is_null) {
        edges.pop();
    }
    let mut s = sides.as_object().cloned().unwrap_or_default();
    s.insert("edges".into(), Value::Array(edges));
    Some(Value::Object(s))
}
fn edges_of(pad: &Value, n: usize) -> Vec<Value> {
    let mut edges: Vec<Value> = js::arr(pad.get("sides").and_then(|s| s.get("edges"))).to_vec();
    while edges.len() < n {
        edges.push(Value::Null);
    }
    edges
}
fn with_pts_and_sides(pad: &Value, pts: Vec<Value>, edges: Vec<Value>) -> Value {
    let mut out = pad.as_object().cloned().unwrap_or_default();
    out.insert("pts".into(), Value::Array(pts));
    if let Some(s) = with_edges(pad, edges) {
        out.insert("sides".into(), s);
    }
    Value::Object(out)
}

/// `insertCorner(pad, k, u)`: a new corner on side `k` at fraction `u` (0.5 in the JS when not given); its elevation is the
/// side's there when either end carries one; the new side keeps side k's settings. Returns the pad unchanged when it cannot.
pub fn insert_corner(pad: &Value, k: f64, u: f64) -> Value {
    let pts = pts_of(pad);
    let n = pts.len();
    if !js::is_integer(k) || k < 0.0 || k >= n as f64 || n < 2 || !(u > 1e-9) || !(u < 1.0 - 1e-9) {
        return pad.clone();
    }
    let k = k as usize;
    let (a, b) = (&pts[k], &pts[(k + 1) % n]);
    let (ax, ay, bx, by) = (numf(a.get("x")), numf(a.get("y")), numf(b.get("x")), numf(b.get("y")));
    if !(hypot(bx - ax, by - ay) > 1e-12) {
        return pad.clone();
    }
    let mut q = Map::new();
    q.insert("x".into(), js::jnum(ax + (bx - ax) * u));
    q.insert("y".into(), js::jnum(ay + (by - ay) * u));
    if fin(a.get("z")).is_some() || fin(b.get("z")).is_some() {
        let (za, zb) = (corner_z(pad, k), corner_z(pad, (k + 1) % n));
        q.insert("z".into(), js::jnum(za + (zb - za) * u));
    }
    let mut new_pts = pts.to_vec();
    new_pts.insert(k + 1, Value::Object(q));
    let mut edges = edges_of(pad, n);
    let e = if js::truthy(edges.get(k)) { edges[k].clone() } else { Value::Null };
    edges.insert(k + 1, e);
    with_pts_and_sides(pad, new_pts, edges)
}

/// `removeCorner(pad, k)`: the pad without corner `k` (a pad keeps at least 3 corners, else None); the side before it runs on
/// to the next corner.
pub fn remove_corner(pad: &Value, k: usize) -> Option<Value> {
    let pts = pts_of(pad);
    let n = pts.len();
    if pts.get(k).is_none_or(|p| !js::truthy(Some(p))) || n < 4 {
        return None;
    }
    let mut new_pts = pts.to_vec();
    new_pts.remove(k);
    let mut edges = edges_of(pad, n);
    edges.remove(k);
    Some(with_pts_and_sides(pad, new_pts, edges))
}

/// `nearestSide(pad, x, y)`: the side closest to a plan point, `{ k, u, x, y, d }`.
pub fn nearest_side(pad: &Value, x: f64, y: f64) -> Option<Value> {
    let pts = pts_of(pad);
    let n = pts.len();
    let mut best: Option<(usize, f64, f64, f64, f64)> = None;
    for k in 0..n {
        let (a, b) = (&pts[k], &pts[(k + 1) % n]);
        let (ax, ay) = (numf(a.get("x")), numf(a.get("y")));
        let (dx, dy) = (numf(b.get("x")) - ax, numf(b.get("y")) - ay);
        let l2 = dx * dx + dy * dy;
        if !(l2 > 0.0) {
            continue;
        }
        let u = max(0.0, min(1.0, ((x - ax) * dx + (y - ay) * dy) / l2));
        let (px, py) = (ax + dx * u, ay + dy * u);
        let d = hypot(px - x, py - y);
        if best.is_none_or(|b| d < b.4) {
            best = Some((k, u, px, py, d));
        }
    }
    best.map(|(k, u, px, py, d)| crate::jo! { "k" => k, "u" => u, "x" => px, "y" => py, "d" => d })
}
