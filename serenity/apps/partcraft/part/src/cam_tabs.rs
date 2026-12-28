//! cam-tabs.js — 0.14 MW.472: holding tabs placed by hand on a Contour's path (DOM-free). The whole module:
//!
//! A tab is `{ loop index, s }`: s = the share (0..1) of that path's length, measured along the path as the offset
//! makes it (before the climb / conventional turn and before the start point is chosen), so a saved job means the
//! same place whatever the cut order. No words here: a refusal is a code ('corner', 'overlap') the app words.
//!
//! [`point_at_share`], [`share_of_point`] and [`arc_of`] place a point on a loop; [`corner_spans`] finds the arc lengths
//! where the path turns a corner; [`check_share`] / [`check_tab`] refuse a tab on a corner or overlapping another;
//! [`zones_of`] and [`tab_pieces`] cut a loop into the pieces on and off the tabs, and [`clean_tab_at`] reads a saved
//! list. The triangular tabs of 0.16 MW.1753 ([`Tri`], [`tri_height`], [`follow_tri`], [`tangent_at_arc`], [`tri_floor`]) close the module.

use crate::cam_offset as o;
use crate::js;
use crate::jv;
use serde_json::Value;

/// `cleanTabAt(a)`: the list kept (only whole loop indexes 0..255 and shares 0..1), or None for none.
pub fn clean_tab_at(a: Option<&Value>) -> Option<Vec<Value>> {
    let a = a?.as_array()?;
    if a.len() > 256 {
        return None;
    }
    let mut out = Vec::with_capacity(a.len());
    for e in a {
        let Some(pair) = e.as_array().filter(|p| p.len() == 2) else { return None };
        let Some(lo) = pair[0].as_f64().filter(|x| js::is_integer(*x) && *x >= 0.0 && *x < 256.0) else { return None };
        let Some(hi) = pair[1].as_f64().filter(|x| x.is_finite() && *x >= 0.0 && *x <= 1.0) else { return None };
        out.push(Value::Array(vec![jv::num(js::round(lo)), jv::num(hi)]));
    }
    Some(out)
}

fn pt2_of(v: Option<&Value>) -> [f64; 2] {
    let a = jv::arr(v);
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1)]
}

fn wrap_share(s: f64) -> f64 {
    ((s % 1.0) + 1.0) % 1.0
}

/// `pointAtShare(loop, s)`: the point and the arc length of s along a closed loop.
pub fn point_at_share(loop_: &[Value], s: f64) -> [f64; 2] {
    let l = o::loop_length(loop_);
    let want = wrap_share(s) * l;
    let mut acc = 0.0;
    for p in loop_ {
        let pl = o::length_of(p);
        if want <= acc + pl + 1e-12 {
            return o::point_at(p, if pl > 0.0 { (want - acc) / pl } else { 0.0 });
        }
        acc += pl;
    }
    let last = loop_.last();
    pt2_of(last.and_then(|p| p.get("e")))
}

/// `shareOfPoint(loop, q)`: the share of a loop's length nearest a point (the point should be on or near the loop).
pub fn share_of_point(loop_: &[Value], q: [f64; 2]) -> f64 {
    let l = o::loop_length(loop_);
    let mut best: Option<(f64, f64)> = None;
    let mut acc = 0.0;
    for p in loop_ {
        let pl = o::length_of(p);
        let c = o::closest_on_prim(q, p);
        let d = jv::n(&c, "d");
        let t = jv::n(&c, "t");
        if best.is_none() || d < best.unwrap().0 - 1e-12 {
            best = Some((d, acc + t * pl));
        }
        acc += pl;
    }
    if l > 0.0 { best.map_or(0.0, |b| b.1 / l) } else { 0.0 }
}

/// `arcOf(loop, q)`: arc length along `loop` of the point nearest q.
pub fn arc_of(loop_: &[Value], q: [f64; 2]) -> f64 {
    let mut best: Option<(f64, f64)> = None;
    let mut acc = 0.0;
    for p in loop_ {
        let pl = o::length_of(p);
        let c = o::closest_on_prim(q, p);
        let d = jv::n(&c, "d");
        let t = jv::n(&c, "t");
        if best.is_none() || d < best.unwrap().0 - 1e-12 {
            best = Some((d, acc + t * pl));
        }
        acc += pl;
    }
    best.map_or(0.0, |b| b.1)
}

/// `cornerSpans(loop, deg)`: stretches [a, b] of arc length where the path turns a corner — a vertex that turns more
/// than `deg`, or an arc that sweeps more than that (not a whole circle).
pub fn corner_spans(loop_: &[Value], deg: f64) -> Vec<[f64; 2]> {
    let lim = (deg * std::f64::consts::PI) / 180.0;
    let mut out = Vec::new();
    let mut acc = 0.0;
    let n = loop_.len();
    for (i, p) in loop_.iter().enumerate() {
        let l = o::length_of(p);
        let sw = p.get("sw").and_then(|v| jv::as_num(Some(v))).unwrap_or(0.0);
        if p.get("k").and_then(Value::as_str) == Some("A") && sw.abs() > lim && sw.abs() < o::TAU - 1e-9 {
            out.push([acc, acc + l]);
        }
        if n == 0 {
            continue;
        }
        let nx = &loop_[(i + 1) % n];
        let t0 = o::tangent_at(p, 1.0);
        let t1 = o::tangent_at(nx, 0.0);
        let turn = js::atan2(t0[0] * t1[1] - t0[1] * t1[0], t0[0] * t1[0] + t0[1] * t1[1]).abs();
        if turn > lim {
            out.push([acc + l, acc + l]);
        }
        acc += l;
    }
    out
}

fn circ(a: f64, b: f64, l: f64) -> f64 {
    let d = (a - b).abs() % l;
    js::min(d, l - d)
}

/// `checkShare(L, spans, s, w, others)`: the same corner/overlap test on numbers alone (what the view keeps of a path)
/// → None | Some("corner") | Some("overlap").
pub fn check_share(l: f64, spans: &[[f64; 2]], s: f64, w: f64, others: &[f64]) -> Option<&'static str> {
    if !(l > 0.0) {
        return Some("corner");
    }
    let c = wrap_share(s) * l;
    let h = w / 2.0;
    for sp in spans {
        let (a, b) = (sp[0], sp[1]);
        if (c >= a && c <= b) || circ(c, a, l) < h - 1e-9 || circ(c, b, l) < h - 1e-9 {
            return Some("corner");
        }
    }
    for o in others {
        if circ(c, wrap_share(*o) * l, l) < w - 1e-9 {
            return Some("overlap");
        }
    }
    if w >= l { Some("overlap") } else { None }
}

/// `checkTab(loop, s, w, others)`: is a tab of path width w at share s allowed on this loop, given the other tabs'
/// shares? → None | Some("corner") | Some("overlap").
pub fn check_tab(loop_: &[Value], s: f64, w: f64, others: &[f64]) -> Option<&'static str> {
    check_share(o::loop_length(loop_), &corner_spans(loop_, 30.0), s, w, others)
}

/// `zonesOf(centres, w, L)`: tabs' zones on a loop of arc length L from centre arc lengths: `[{a, b}]` sorted, a < b,
/// clipped to [0, L] (a zone that wraps the start becomes two).
pub fn zones_of(centres: &[f64], w: f64, l: f64) -> Vec<Value> {
    let mut z: Vec<(f64, f64)> = Vec::new();
    for &c in centres {
        let a = c - w / 2.0;
        let b = c + w / 2.0;
        if a < 0.0 {
            z.push((0.0, b));
            z.push((l + a, l));
        } else if b > l {
            z.push((a, l));
            z.push((0.0, b - l));
        } else {
            z.push((a, b));
        }
    }
    z.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
    z.into_iter().map(|(a, b)| jv::obj(vec![("a", jv::num(a)), ("b", jv::num(b))])).collect()
}

/// `tabPieces(loop, zones)`: a loop cut at the zones' edges → `[{prims, onTab}]` in travel order.
pub fn tab_pieces(loop_: &[Value], zones: &[Value]) -> Vec<Value> {
    let l = o::loop_length(loop_);
    let mut cuts: Vec<f64> = Vec::new();
    for z in zones {
        for k in ["a", "b"] {
            let x = jv::n(z, k);
            if x > 1e-6 && x < l - 1e-6 {
                cuts.push(x);
            }
        }
    }
    cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    cuts.dedup();
    let pieces: Vec<Vec<Value>> = o::split_at_lengths(loop_, &cuts).into_iter().filter(|p| !p.is_empty()).collect();
    let mut acc = 0.0;
    pieces
        .into_iter()
        .map(|prims| {
            let pl = o::loop_length(&prims);
            let m = acc + pl / 2.0;
            acc += pl;
            let on_tab = zones.iter().any(|z| m > jv::n(z, "a") && m < jv::n(z, "b"));
            jv::obj(vec![("prims", Value::Array(prims)), ("onTab", Value::Bool(on_tab))])
        })
        .collect()
}

// ---------------------------------------------------------------- 0.16 MW.1753: triangular tabs

/// A triangular tab set for a flat cutter of diameter `flat`: `centres` are arc lengths along the loop (length `l`), `tw`
/// the width at `base`, `peak` the height of the top. (`tri` in cam-tabs.js.)
#[derive(Clone, Debug)]
pub struct Tri {
    pub centres: Vec<f64>,
    pub l: f64,
    pub tw: f64,
    pub flat: f64,
    pub base: f64,
    pub peak: f64,
}

/// One stretch of [`follow_tri`]: the prims, the depth at both ends, and whether it rides a tab.
#[derive(Clone, Debug)]
pub struct TriPiece {
    pub prims: Vec<Value>,
    pub z0: f64,
    pub z1: f64,
    pub lifted: bool,
}

/// `triHeight(tri, u)`: the lowest the tool's centre may be at arc length u so that the tabs stay standing.
pub fn tri_height(tri: &Tri, u: f64) -> f64 {
    let slope = (tri.peak - tri.base) / (tri.tw / 2.0);
    let w = tri.tw + tri.flat;
    let mut best = f64::NEG_INFINITY;
    for &c in &tri.centres {
        let mut d = (u - c).abs() % tri.l;
        d = js::min(d, tri.l - d);
        best = js::max(best, js::min(tri.peak, tri.base + slope * (w / 2.0 - d)));
    }
    best
}

/// `followTri(prims, z0, z1, tri)`: cut `prims` with the depth running from z0 to z1 along it, never under the tabs'
/// profile, in travel order.
pub fn follow_tri(prims: &[Value], z0: f64, z1: f64, tri: &Tri) -> Vec<TriPiece> {
    let len = o::loop_length(prims);
    if !(len > 1e-9) {
        return Vec::new();
    }
    let slope = (tri.peak - tri.base) / (tri.tw / 2.0);
    let w = tri.tw + tri.flat;
    let l = tri.l;
    let at = |u: f64| z0 + (z1 - z0) * (u / len);
    let mut knots = vec![0.0, len];
    let add = |knots: &mut Vec<f64>, u: f64| {
        let v = ((u % l) + l) % l;
        if v > 1e-6 && v < len - 1e-6 {
            knots.push(v);
        }
    };
    let mut sorted = tri.centres.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    for (i, &c) in sorted.iter().enumerate() {
        for d in [-tri.flat / 2.0, 0.0, tri.flat / 2.0, l / 2.0] {
            add(&mut knots, c + d);
        }
        let next = if i + 1 < sorted.len() { sorted[i + 1] } else { sorted[0] + l };
        add(&mut knots, (c + next) / 2.0);
        if z0 == z1 {
            let d = w / 2.0 - (z0 - tri.base) / slope;
            if d > 0.0 {
                add(&mut knots, c - d);
                add(&mut knots, c + d);
            }
        }
    }
    knots.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mut all = Vec::new();
    for i in 0..knots.len().saturating_sub(1) {
        let a = knots[i];
        let b = knots[i + 1];
        if b - a < 1e-7 {
            continue;
        }
        all.push(a);
        let fa = tri_height(tri, a) - at(a);
        let fb = tri_height(tri, b) - at(b);
        if (fa > 1e-9 && fb < -1e-9) || (fa < -1e-9 && fb > 1e-9) {
            let u = a + (b - a) * (fa / (fa - fb));
            if u - a > 1e-6 && b - u > 1e-6 {
                all.push(u);
            }
        }
    }
    all.push(len);
    let cuts: Vec<f64> = if all.len() >= 2 { all[1..all.len() - 1].to_vec() } else { Vec::new() };
    let pieces: Vec<Vec<Value>> = o::split_at_lengths(prims, &cuts).into_iter().filter(|p| !p.is_empty()).collect();
    let mut acc = 0.0;
    pieces
        .into_iter()
        .map(|pc| {
            let a = acc;
            acc += o::loop_length(&pc);
            let b = acc;
            let pa = tri_height(tri, a);
            let pb = tri_height(tri, b);
            TriPiece { prims: pc, z0: js::max(at(a), pa), z1: js::max(at(b), pb), lifted: (pa + pb) / 2.0 > at((a + b) / 2.0) + 1e-9 }
        })
        .collect()
}

/// `tangentAtArc(loop, u)`: the unit tangent of a closed loop at arc length u.
pub fn tangent_at_arc(loop_: &[Value], u: f64) -> [f64; 2] {
    let l = o::loop_length(loop_);
    let mut want = ((u % l) + l) % l;
    for p in loop_ {
        let len = o::length_of(p);
        if want <= len + 1e-12 {
            return o::tangent_at(p, if len > 0.0 { js::min(1.0, want / len) } else { 0.0 });
        }
        want -= len;
    }
    loop_.last().map(|p| o::tangent_at(p, 1.0)).unwrap_or([f64::NAN, f64::NAN])
}

/// A triangular tab the main cutter left, as [`tri_floor`] reads it: `c` its point, `t` the tangent of the main path
/// there, `tw`, `base`, `peak`, and `reach` (beyond it the tab has no say).
#[derive(Clone, Copy, Debug)]
pub struct TriTab {
    pub c: [f64; 2],
    pub t: [f64; 2],
    pub tw: f64,
    pub base: f64,
    pub peak: f64,
    pub reach: f64,
}

/// `triFloor(tabs, q, R)`: the lowest a smaller cutter of radius R may go at q beside triangular tabs the main cutter
/// left; -Infinity away from every tab.
pub fn tri_floor(tabs: &[TriTab], q: [f64; 2], r: f64) -> f64 {
    let mut z = f64::NEG_INFINITY;
    for k in tabs {
        let dx = q[0] - k.c[0];
        let dy = q[1] - k.c[1];
        if js::hypot2(dx, dy) >= k.reach {
            continue;
        }
        let along = js::max(0.0, (dx * k.t[0] + dy * k.t[1]).abs() - r);
        let h = js::min(k.peak, k.base + ((k.peak - k.base) / (k.tw / 2.0)) * (k.tw / 2.0 - along));
        z = js::max(z, h);
    }
    z
}
