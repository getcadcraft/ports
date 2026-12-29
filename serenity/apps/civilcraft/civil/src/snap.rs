//! snap.js (0.17.0): snapping, picking and moving drawn objects. No page.
//!
//! The project is a JSON value. Where the JS compares vertex *objects* (`skip`, `ref`), a vertex here is named by its path in
//! the state: `alignments[0].pis[2]`, `pads[1].pts[3]`, `parcels[0].pts[1]`, `masses[0].pts[0]`, `features[2].pts[4]`,
//! `network.structures[1]`; `skip` is such a path and a [`Target`]'s `reference` is one (a curve joint's is its `{ x, y, id }`).
//! The results that hold a segment (`src`, `al`) hold its index in the list instead. A coordinate that is not a number is not
//! moved by [`translate`] / [`rotate`] (the JS would make NaN or join text).

use serde_json::Value;

use crate::alignment::Alignment;
use crate::featureline::flatten_bulged;
use crate::geo::{P2, P3};
use crate::js::{self, JsMath};

fn list(v: Option<&Value>) -> &[Value] {
    v.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}
fn finite(v: Option<&Value>) -> Option<f64> {
    js::fin(v)
}
fn xy(p: &Value) -> Option<(f64, f64)> {
    Some((finite(p.get("x"))?, finite(p.get("y"))?))
}

/// One place a new vertex can land on.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub x: f64,
    pub y: f64,
    /// pi, corner, vertex, structure or curveend.
    pub kind: &'static str,
    pub reference: Value,
    pub z: Option<f64>,
}

/// One line a point can snap to. `al` = the id of the alignment its chord belongs to.
#[derive(Clone, Debug, PartialEq)]
pub struct Seg {
    pub a: (f64, f64, Option<f64>),
    pub b: (f64, f64, Option<f64>),
    pub kind: String,
    pub al: Option<Value>,
    pub no_mid: bool,
}

/// `{ x, y, id }`: an element joint of an alignment.
#[derive(Clone, Debug, PartialEq)]
pub struct End {
    pub x: f64,
    pub y: f64,
    pub id: Value,
}
/// `alignmentSnaps(...)`: the centreline chords and the element joints.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AlignSnaps {
    pub segs: Vec<Seg>,
    pub ends: Vec<End>,
}
/// One `{ id, pis, al }` item of `alignmentSnaps`.
pub struct SnapItem<'a> {
    pub id: Value,
    /// The path of its PI list (`alignments[0].pis`), for `skip`.
    pub pis_path: String,
    /// Its PIs' places, for leaving out joints that sit on a PI.
    pub pis: Vec<(f64, f64)>,
    pub al: &'a Alignment,
}

/// `snapTargets(state, { skip, alignments })`.
pub fn snap_targets(state: &Value, skip: Option<&str>, alignments: Option<&AlignSnaps>) -> Vec<Target> {
    let mut out = Vec::new();
    let mut add = |v: &Value, kind: &'static str, path: String, z: Option<f64>| {
        if skip == Some(path.as_str()) {
            return;
        }
        if let Some((x, y)) = xy(v) {
            let z = if kind != "pi" && kind != "structure" { z.filter(|z| z.is_finite()) } else { None };
            out.push(Target { x, y, kind, reference: Value::String(path), z });
        }
    };
    for (i, a) in list(state.get("alignments")).iter().enumerate() {
        for (j, p) in list(a.get("pis")).iter().enumerate() {
            add(p, "pi", format!("alignments[{i}].pis[{j}]"), None);
        }
    }
    for (i, d) in list(state.get("pads")).iter().enumerate() {
        for (j, p) in list(d.get("pts")).iter().enumerate() {
            let z = finite(p.get("z")).unwrap_or_else(|| js::number(d.get("z")));
            add(p, "corner", format!("pads[{i}].pts[{j}]"), Some(z));
        }
    }
    for (name, kind) in [("parcels", "corner"), ("masses", "corner"), ("features", "vertex")] {
        for (i, c) in list(state.get(name)).iter().enumerate() {
            for (j, p) in list(c.get("pts")).iter().enumerate() {
                add(p, kind, format!("{name}[{i}].pts[{j}]"), finite(p.get("z")));
            }
        }
    }
    for (i, s) in list(state.get("network").and_then(|n| n.get("structures"))).iter().enumerate() {
        add(s, "structure", format!("network.structures[{i}]"), None);
    }
    if let Some(al) = alignments {
        for e in &al.ends {
            out.push(Target {
                x: e.x,
                y: e.y,
                kind: "curveend",
                reference: serde_json::json!({ "x": js::jnum(e.x), "y": js::jnum(e.y), "id": e.id }),
                z: None,
            });
        }
    }
    out
}

/// `nearestSnap(targets, toScreen, s, px)`: the index of the closest target within `px` screen pixels of `s`.
pub fn nearest_snap(targets: &[Target], to_screen: &dyn Fn(f64, f64) -> (f64, f64), s: (f64, f64), px: f64) -> Option<usize> {
    let mut best = None;
    let mut bd = px;
    for (i, t) in targets.iter().enumerate() {
        let q = to_screen(t.x, t.y);
        let d = js::hypot(q.0 - s.0, q.1 - s.1);
        if d <= bd {
            bd = d;
            best = Some(i);
        }
    }
    best
}

/// `snapSegments(state, { skip, alignments })`: pad, parcel and mass edges and feature lines (arcs as their pieces), then the
/// alignments' chords.
pub fn snap_segments(state: &Value, skip: Option<&str>, alignments: Option<&AlignSnaps>) -> Vec<Seg> {
    let mut out = Vec::new();
    #[allow(clippy::type_complexity)]
    let mut ring = |pts: &[(f64, f64, Option<f64>)], kind: &str, closed: bool| {
        let n = pts.len();
        let m = if closed { n } else { n.saturating_sub(1) };
        for i in 0..m {
            let (Some(a), Some(b)) = (pts.get(i), pts.get((i + 1) % n)) else { continue };
            if js::hypot(b.0 - a.0, b.1 - a.1) > 1e-12 {
                out.push(Seg { a: *a, b: *b, kind: kind.to_string(), al: None, no_mid: false });
            }
        }
    };
    let take = |pts: &[Value], path: String, z_of: &dyn Fn(&Value) -> Option<f64>| -> Option<Vec<(f64, f64, Option<f64>)>> {
        if pts.len() < 2 {
            return None;
        }
        let all: Option<Vec<(f64, f64)>> = pts.iter().map(xy).collect();
        let all = all?;
        if skip.is_some_and(|s| s.starts_with(&format!("{path}["))) {
            return None;
        }
        Some(pts.iter().zip(all).map(|(p, (x, y))| (x, y, z_of(p).filter(|z| z.is_finite()))).collect())
    };
    for (i, d) in list(state.get("pads")).iter().enumerate() {
        let dz = js::number(d.get("z"));
        let z_of = move |p: &Value| Some(finite(p.get("z")).unwrap_or(dz));
        if let Some(pts) = take(list(d.get("pts")), format!("pads[{i}].pts"), &z_of) {
            ring(&pts, "pad", true);
        }
    }
    for (name, kind) in [("parcels", "parcel"), ("masses", "mass")] {
        for (i, c) in list(state.get(name)).iter().enumerate() {
            if let Some(pts) = take(list(c.get("pts")), format!("{name}[{i}].pts"), &|_| None) {
                ring(&pts, kind, true);
            }
        }
    }
    for (i, f) in list(state.get("features")).iter().enumerate() {
        let raw = list(f.get("pts"));
        if take(raw, format!("features[{i}].pts"), &|_| None).is_none() {
            continue;
        }
        let p3: Vec<P3> =
            raw.iter().map(|p| P3 { x: js::number(p.get("x")), y: js::number(p.get("y")), z: js::number(p.get("z")) }).collect();
        let bulges: Vec<f64> = raw.iter().map(|p| finite(p.get("b")).unwrap_or(0.0)).collect();
        let closed = js::truthy(f.get("closed"));
        let flat = flatten_bulged(&p3, &bulges, closed);
        let pts: Vec<(f64, f64, Option<f64>)> = flat.iter().map(|p| (p.x, p.y, Some(p.z).filter(|z| z.is_finite()))).collect();
        // a closed line's pieces already end back at its start
        ring(&pts, "feature", false);
    }
    if let Some(al) = alignments {
        out.extend(al.segs.iter().cloned());
    }
    out
}

/// `alignmentSnaps(items, { skip })`: the chords (of 0.1 degree of turn) and the element joints of the built alignments.
pub fn alignment_snaps(items: &[SnapItem<'_>], skip: Option<&str>) -> AlignSnaps {
    let mut out = AlignSnaps::default();
    for it in items {
        let al = it.al;
        if !al.ok() || al.elements.is_empty() || skip.is_some_and(|s| s.starts_with(&format!("{}[", it.pis_path))) {
            continue;
        }
        let p = al.polyline(f64::INFINITY, std::f64::consts::PI / 1800.0);
        for w in p.windows(2) {
            let (Some(a), Some(b)) = (w.first(), w.get(1)) else { continue };
            if js::hypot(b.0 - a.0, b.1 - a.1) > 1e-12 {
                out.segs.push(Seg {
                    a: (a.0, a.1, None),
                    b: (b.0, b.1, None),
                    kind: "alignment".into(),
                    al: Some(it.id.clone()),
                    no_mid: true,
                });
            }
        }
        let mut seen: Vec<(f64, f64)> = Vec::new();
        let mut joint = |p: P2, ends: &mut Vec<End>| {
            if !p.x.is_finite() || !p.y.is_finite() {
                return;
            }
            let near = |q: &(f64, f64)| js::hypot(q.0 - p.x, q.1 - p.y) < 1e-9;
            if seen.iter().any(near) || it.pis.iter().any(near) {
                return;
            }
            seen.push((p.x, p.y));
            ends.push(End { x: p.x, y: p.y, id: it.id.clone() });
        };
        for e in &al.elements {
            joint(e.p0(), &mut out.ends);
            joint(e.p1(), &mut out.ends);
        }
    }
    out
}

/// What `segmentSnap` found: the point, its kind (`cross`, `mid`, `perp`, `near`) and the index of the line it is on.
#[derive(Clone, Debug, PartialEq)]
pub struct SnapHit {
    pub x: f64,
    pub y: f64,
    pub z: Option<f64>,
    pub kind: &'static str,
    pub src: usize,
}

struct Near {
    i: usize,
    u: f64,
    d: f64,
    dx: f64,
    dy: f64,
    l2: f64,
}

/// `segmentSnap(segs, w, tol, { from })`: the best snap within `tol` (project units) of `w`: where two lines cross, the middle
/// of a segment, the foot of the perpendicular from `from`, else the closest place on a line.
pub fn segment_snap(segs: &[Seg], w: Option<(f64, f64)>, tol: f64, from: Option<(f64, f64)>) -> Option<SnapHit> {
    let w = w?;
    if !(tol > 0.0) {
        return None;
    }
    let mut near: Vec<Near> = Vec::new();
    for (i, s) in segs.iter().enumerate() {
        let (dx, dy) = (s.b.0 - s.a.0, s.b.1 - s.a.1);
        let l2 = dx * dx + dy * dy;
        if !(l2 > 0.0) {
            continue;
        }
        let u = js::max(0.0, js::min(1.0, ((w.0 - s.a.0) * dx + (w.1 - s.a.1) * dy) / l2));
        let d = js::hypot(w.0 - s.a.0 - dx * u, w.1 - s.a.1 - dy * u);
        if d <= tol {
            near.push(Near { i, u, d, dx, dy, l2 });
        }
    }
    if near.is_empty() {
        return None;
    }
    let at = |c: &Near, u: f64, kind: &'static str| -> SnapHit {
        let s = &segs[c.i];
        let z = match (s.a.2, s.b.2) {
            (Some(za), Some(zb)) => Some(za + (zb - za) * u),
            _ => None,
        };
        SnapHit { x: s.a.0 + c.dx * u, y: s.a.1 + c.dy * u, z, kind, src: c.i }
    };
    let dist = |p: &SnapHit| js::hypot(p.x - w.0, p.y - w.1);
    let mut best: Option<SnapHit> = None;
    let mut take = |p: SnapHit, best: &mut Option<SnapHit>| {
        if dist(&p) <= tol && best.as_ref().is_none_or(|b| dist(&p) < dist(b)) {
            *best = Some(p);
        }
    };
    for i in 0..near.len() {
        for j in (i + 1)..near.len() {
            let (a, b) = (&near[i], &near[j]);
            let (sa, sb) = (&segs[a.i], &segs[b.i]);
            let den = a.dx * b.dy - a.dy * b.dx;
            if den.abs() < 1e-12 * (a.l2 * b.l2).sqrt() {
                continue;
            }
            let (ex, ey) = (sb.a.0 - sa.a.0, sb.a.1 - sa.a.1);
            let u = (ex * b.dy - ey * b.dx) / den;
            let v = (ex * a.dy - ey * a.dx) / den;
            if u < -1e-9 || u > 1.0 + 1e-9 || v < -1e-9 || v > 1.0 + 1e-9 {
                continue;
            }
            // two ends meeting is a vertex, found by the vertex snap
            if (u < 1e-9 || u > 1.0 - 1e-9) && (v < 1e-9 || v > 1.0 - 1e-9) {
                continue;
            }
            take(at(a, js::max(0.0, js::min(1.0, u)), "cross"), &mut best);
        }
    }
    if best.is_some() {
        return best;
    }
    for c in &near {
        if !segs[c.i].no_mid {
            take(at(c, 0.5, "mid"), &mut best);
        }
    }
    if best.is_some() {
        return best;
    }
    if let Some(f) = from.filter(|f| f.0.is_finite() && f.1.is_finite()) {
        for c in &near {
            let s = &segs[c.i];
            let u = ((f.0 - s.a.0) * c.dx + (f.1 - s.a.1) * c.dy) / c.l2;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let p = at(c, u, "perp");
            // a point already on the line has no perpendicular to it
            if js::hypot(p.x - f.0, p.y - f.1) > 1e-9 {
                take(p, &mut best);
            }
        }
        if best.is_some() {
            return best;
        }
    }
    near.sort_by(|p, q| p.d.partial_cmp(&q.d).unwrap_or(std::cmp::Ordering::Equal));
    near.first().map(|c| at(c, c.u, "near"))
}

/// `translate(pts, dx, dy)`: move a list of `{ x, y }` in place (other keys stay, arcs `b` are unchanged).
pub fn translate(pts: &mut [Value], dx: f64, dy: f64) {
    for p in pts {
        if let (Some(x), Some(y)) = (p.get("x").and_then(Value::as_f64), p.get("y").and_then(Value::as_f64)) {
            p["x"] = js::jnum(x + dx);
            p["y"] = js::jnum(y + dy);
        }
    }
}

/// `rotate(pts, cx, cy, angle)`: turn a list of `{ x, y }` in place.
pub fn rotate(pts: &mut [Value], cx: f64, cy: f64, angle: f64) {
    let (c, s) = (angle.jcos(), angle.jsin());
    for p in pts {
        if let (Some(px), Some(py)) = (p.get("x").and_then(Value::as_f64), p.get("y").and_then(Value::as_f64)) {
            let (x, y) = (px - cx, py - cy);
            p["x"] = js::jnum(cx + x * c - y * s);
            p["y"] = js::jnum(cy + x * s + y * c);
        }
    }
}

/// `bearingBetween(a, b)`: the direction a to b in radians (atan2(dy, dx), the angle the alignment code uses).
pub fn bearing_between(a: P2, b: P2) -> f64 {
    (b.y - a.y).jatan2(b.x - a.x)
}

/// `setTangent(pis, k, dir)`: point tangent `k` (PI k to PI k+1) along `dir`, keeping its length; PI k+1 moves, later PIs keep
/// their place. False when the tangent has no length or `k` is out of range.
pub fn set_tangent(pis: &mut [Value], k: f64, dir: f64) -> bool {
    if k.fract() != 0.0 || !k.is_finite() || k < 0.0 || k + 1.0 >= pis.len() as f64 || !dir.is_finite() {
        return false;
    }
    let k = k as usize;
    let (Some(a), Some(b)) = (pis.get(k), pis.get(k + 1)) else { return false };
    let (ax, ay) = (js::number(a.get("x")), js::number(a.get("y")));
    let (bx, by) = (js::number(b.get("x")), js::number(b.get("y")));
    let l = js::hypot(bx - ax, by - ay);
    if !(l > 1e-9) {
        return false;
    }
    if let Some(b) = pis.get_mut(k + 1) {
        b["x"] = js::jnum(ax + l * dir.jcos());
        b["y"] = js::jnum(ay + l * dir.jsin());
    }
    true
}

/// `copyOf(obj, id, name, dx, dy)`: a deep copy with a new id and name, moved by dx, dy (alignment pis, pad / parcel / feature pts).
pub fn copy_of(obj: &Value, id: &str, name: &str, dx: f64, dy: f64) -> Value {
    let mut c = obj.clone();
    if let Some(o) = c.as_object_mut() {
        o.insert("id".into(), Value::String(id.into()));
        o.insert("name".into(), Value::String(name.into()));
        let key = if js::truthy(o.get("pis")) { "pis" } else { "pts" };
        if let Some(Value::Array(a)) = o.get_mut(key) {
            translate(a, dx, dy);
        }
    }
    c
}
