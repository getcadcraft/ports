//! walls/layerjoin.js — layer priority at wall junctions (0.9 WT.5): display clean-up only. A layer's priority, a wall's layer bands
//! across its thickness, and `cleanJunction`: where a wall END meets another wall each layer is carried on into the other wall through
//! weaker layers, and stops at the first as strong or stronger. [`subtract_convex`] and [`segment_outside`] are in section_cut_priority.rs.
//!
//! layer_priority, layer_bands, clean_junction (and its helpers carry, region_lines, band_at, same_seg, on_line).

use std::collections::HashSet;

use serde_json::Value as J;

use crate::draw::m::{self, V2, add, cross, dist, dot, left, mul, sub};

/// `LAYER_PRIORITY` by layer function: structure 800, substrate 600, insulation 400, membrane 300, finish 200; a cavity 100
pub fn default_priority(function: &str) -> Option<f64> {
    Some(match function {
        "structure" => 800.0,
        "substrate" => 600.0,
        "insulation" => 400.0,
        "membrane" => 300.0,
        "finish" => 200.0,
        "cavity" => 100.0,
        _ => return None,
    })
}
pub const PRIORITY_MAX: f64 = 999.0;
const EPS: f64 = 1e-7;
fn near_line() -> f64 {
    m::sin(5.0 * std::f64::consts::PI / 180.0)
}

/// `layerPriority(layer)`: its own `priority` when that is a whole number 0..999, else the default of its `kind` 'cavity' or its `function`;
/// an unknown function counts as finish.
pub fn layer_priority(layer: &J) -> f64 {
    if let Some(p) = layer.get("priority").and_then(J::as_f64)
        && p.fract() == 0.0
        && (0.0..=PRIORITY_MAX).contains(&p)
    {
        return p;
    }
    if layer.get("kind").and_then(|v| v.as_str()) == Some("cavity") {
        return 100.0;
    }
    layer.get("function").and_then(|v| v.as_str()).and_then(default_priority).unwrap_or(200.0)
}
/// One layer's stretch across the wall: `{ index, lo, hi, prio, mat }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Band {
    pub index: usize,
    pub lo: f64,
    pub hi: f64,
    pub prio: f64,
    pub mat: String,
}
fn num_or0(v: Option<&J>) -> f64 {
    match v {
        Some(J::Number(n)) => {
            let x = n.as_f64().unwrap_or(0.0);
            if x != 0.0 && !x.is_nan() { x } else { 0.0 }
        }
        _ => 0.0,
    }
}
/// `layerBands(layers, extSide)`: the bands from the EXTERIOR side inward, `lo..hi` = the layer's two offsets from the centre line, measured to
/// the wall's LEFT, sorted by `lo`. Layers of no thickness get no band.
pub fn layer_bands(layers: &[J], ext_side: &str) -> Vec<Band> {
    let total: f64 = layers.iter().fold(0.0, |s, l| s + num_or0(l.get("t")));
    let sign = if ext_side == "right" { -1.0 } else { 1.0 };
    let mut out = Vec::new();
    let mut off = sign * total / 2.0;
    for (index, l) in layers.iter().enumerate() {
        let t = num_or0(l.get("t"));
        let end = off - sign * t;
        if l.get("t").and_then(J::as_f64).is_some_and(|t| t > 0.0) {
            let mat = if l.get("kind").and_then(|v| v.as_str()) == Some("cavity") {
                "(cavity)".to_string()
            } else {
                let v = [l.get("materialId"), l.get("mat")].into_iter().flatten().find(|x| !x.is_null());
                v.map(|x| crate::draw::wall_dim_refs::js_str(Some(x))).unwrap_or_default()
            };
            out.push(Band { index, lo: m::min(off, end), hi: m::max(off, end), prio: layer_priority(l), mat });
        }
        off = end;
    }
    out.sort_by(|a, b| a.lo.partial_cmp(&b.lo).unwrap_or(std::cmp::Ordering::Equal));
    out
}

// ------------------------------------------------------------------------------------------------------------- polygons
fn area(p: &[V2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        s += cross(p[i], p[(i + 1) % p.len()]);
    }
    s / 2.0
}
fn tidy(p: &[V2]) -> Vec<V2> {
    let mut out: Vec<V2> = Vec::new();
    for q in p {
        if out.last().is_none_or(|l| dist(*l, *q) > 1e-9) {
            out.push(*q);
        }
    }
    if out.len() > 1 && dist(out[0], out[out.len() - 1]) <= 1e-9 {
        out.pop();
    }
    out
}
fn ccw(p: &[V2]) -> Vec<V2> {
    if area(p) < 0.0 { p.iter().rev().copied().collect() } else { p.to_vec() }
}
fn lerp(a: V2, b: V2, k: f64) -> V2 {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k]
}
fn clip_half(poly: &[V2], a: V2, b: V2, keep: f64) -> Vec<V2> {
    let d = sub(b, a);
    let mut out = Vec::new();
    let side = |q: V2| keep * cross(d, sub(q, a));
    for i in 0..poly.len() {
        let (p, q) = (poly[i], poly[(i + 1) % poly.len()]);
        let (sp, sq) = (side(p), side(q));
        if sp >= -1e-9 {
            out.push(p);
        }
        if (sp > 1e-9 && sq < -1e-9) || (sp < -1e-9 && sq > 1e-9) {
            out.push(lerp(p, q, sp / (sp - sq)));
        }
    }
    tidy(&out)
}
fn clip_convex(poly: &[V2], clip: &[V2]) -> Vec<V2> {
    let mut p = poly.to_vec();
    let c = ccw(clip);
    let mut i = 0;
    while i < c.len() && p.len() >= 3 {
        p = clip_half(&p, c[i], c[(i + 1) % c.len()], 1.0);
        i += 1;
    }
    if p.len() >= 3 && area(&p).abs() > 1e-6 { p } else { vec![] }
}
fn inside(q: V2, poly: &[V2]) -> bool {
    let mut c = false;
    let mut j = poly.len().wrapping_sub(1);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}

// ------------------------------------------------------------------------------------------------------------- the junction
/// A wall of a junction: `{ key, a, b, bands, body, end, face }`.
#[derive(Clone, Debug, PartialEq)]
pub struct JWall {
    pub key: String,
    pub a: V2,
    pub b: V2,
    pub bands: Vec<Band>,
    /// its outline near the junction (optional)
    pub body: Option<Vec<V2>>,
    /// `'a' | 'b'` = the end that is at this junction
    pub end: Option<char>,
    /// the two points where that end is cut: `[onItsLeftFace, onItsRightFace]`
    pub face: Option<[V2; 2]>,
}
#[derive(Clone, Debug)]
struct Frame {
    w: JWall,
    u: V2,
    n: V2,
    lo: f64,
    hi: f64,
}
impl Frame {
    fn of(w: &JWall) -> Frame {
        let l = dist(w.a, w.b);
        let l = if l != 0.0 && !l.is_nan() { l } else { 1.0 };
        let u = [(w.b[0] - w.a[0]) / l, (w.b[1] - w.a[1]) / l];
        let (lo, hi) = (w.bands.first().map_or(0.0, |b| b.lo), w.bands.last().map_or(0.0, |b| b.hi));
        Frame { w: w.clone(), u, n: left(u), lo, hi }
    }
    fn lat(&self, q: V2) -> f64 {
        dot(sub(q, self.w.a), self.n)
    }
}
fn band_at(f: &Frame, v: f64) -> Option<&Band> {
    f.w.bands.iter().find(|k| v >= k.lo && v <= k.hi)
}
/// What `adds` holds: a piece of `wall`'s layer `band` carried into wall `into`.
#[derive(Clone, Debug, PartialEq)]
pub struct Add {
    pub wall: String,
    pub band: usize,
    pub mat: String,
    pub poly: Vec<V2>,
    pub into: String,
}
/// What `cuts` holds: a region taken out of every layer of `wall`.
#[derive(Clone, Debug, PartialEq)]
pub struct CutRegion {
    pub wall: String,
    pub poly: Vec<V2>,
}
/// `{ adds, cuts, lines }`
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Junction {
    pub adds: Vec<Add>,
    pub cuts: Vec<CutRegion>,
    pub lines: Vec<[V2; 2]>,
}
struct Region {
    poly: Vec<V2>,
    mat: String,
    v: Frame,
    contact: [V2; 2],
}
#[derive(Default)]
struct Out {
    adds: Vec<Add>,
    cuts: Vec<CutRegion>,
    regions: Vec<Region>,
    contacts: Vec<[V2; 2]>,
}
/// Wall W's layers carried across `contact` along `dir` into wall V.
fn carry(w: &Frame, v: &Frame, contact: [V2; 2], dir: V2, shared: bool, out: &mut Out, mut done: Option<&mut HashSet<usize>>) {
    let g = dot(dir, v.n); // how fast the carried layer crosses V's layers
    if g.abs() < near_line() {
        return;
    }
    let (l0, l1) = (w.lat(contact[0]), w.lat(contact[1]));
    if (l1 - l0).abs() < 1e-9 {
        return;
    }
    let at = |l: f64| lerp(contact[0], contact[1], (l - l0) / (l1 - l0));
    let nudge = EPS * m::sign(g);
    for mb in &w.w.bands {
        let lo = m::max(mb.lo, m::min(l0, l1));
        let hi = m::min(mb.hi, m::max(l0, l1));
        if hi - lo < 1e-9 {
            continue;
        }
        let (e0, e1) = (at(lo), at(hi));
        let (v0, v1) = (v.lat(e0), v.lat(e1));
        for (i, k) in v.w.bands.iter().enumerate() {
            // the stretch of this layer's end that faces V's layer k (an end that lies along V's layers faces the one just past it: nudge)
            let (s0, s1);
            if (v1 - v0).abs() < 1e-6 {
                let val = (v0 + v1) / 2.0 + nudge;
                if !(val >= k.lo && val <= k.hi) {
                    continue;
                }
                s0 = e0;
                s1 = e1;
            } else {
                let from = m::max(k.lo, m::min(v0, v1));
                let to = m::min(k.hi, m::max(v0, v1));
                if to - from < 1e-6 {
                    continue;
                }
                s0 = lerp(e0, e1, (from - v0) / (v1 - v0));
                s1 = lerp(e0, e1, (to - v0) / (v1 - v0));
            }
            if dist(s0, s1) < 1e-9 {
                continue;
            }
            if mb.prio > k.prio {
                if done.as_ref().is_some_and(|d| d.contains(&mb.index)) {
                    continue; // an X: this layer already went right through from the other side
                }
                // on through V's layers while they are weaker; stop at the first that is as strong (its near edge), else V's far face
                let step: i64 = if g > 0.0 { 1 } else { -1 };
                let mut j = i as i64;
                while j >= 0 && (j as usize) < v.w.bands.len() && v.w.bands[j as usize].prio < mb.prio {
                    j += step;
                }
                let through = j < 0 || (j as usize) >= v.w.bands.len();
                let stop = if through {
                    if g > 0.0 { v.hi } else { v.lo }
                } else if g > 0.0 {
                    v.w.bands[j as usize].lo
                } else {
                    v.w.bands[j as usize].hi
                };
                let f0 = add(s0, mul(dir, m::max(0.0, (stop - v.lat(s0)) / g)));
                let f1 = add(s1, mul(dir, m::max(0.0, (stop - v.lat(s1)) / g)));
                let mut poly = tidy(&[s0, s1, f1, f0]);
                if poly.len() < 3 || area(&poly).abs() <= 1e-6 {
                    continue;
                }
                poly = ccw(&poly);
                if let Some(body) = v.w.body.as_ref().filter(|b| b.len() >= 3) {
                    poly = clip_convex(&poly, body);
                }
                if poly.len() < 3 {
                    continue;
                }
                out.adds.push(Add {
                    wall: w.w.key.clone(),
                    band: mb.index,
                    mat: mb.mat.clone(),
                    poly: poly.clone(),
                    into: v.w.key.clone(),
                });
                out.cuts.push(CutRegion { wall: v.w.key.clone(), poly: poly.clone() });
                out.regions.push(Region { poly, mat: mb.mat.clone(), v: v.clone(), contact });
                if through && let Some(d) = done.as_mut() {
                    d.insert(mb.index);
                }
            } else if mb.mat != k.mat && (mb.prio == k.prio || !shared) {
                out.contacts.push([s0, s1]);
            }
        }
    }
}
fn same_seg(s: &[V2; 2], t: &[V2; 2]) -> bool {
    (dist(s[0], t[0]) < 1e-6 && dist(s[1], t[1]) < 1e-6) || (dist(s[0], t[1]) < 1e-6 && dist(s[1], t[0]) < 1e-6)
}
fn on_line(q: V2, s: &[V2; 2]) -> bool {
    let d = sub(s[1], s[0]);
    let l = m::hypot(d[0], d[1]);
    let l = if l != 0.0 && !l.is_nan() { l } else { 1.0 };
    (cross(d, sub(q, s[0])) / l).abs() < 1e-6
}
/// The lines of the carried pieces: each edge (not the one it came in through), cut at V's layer edges, kept where the far side is another material.
fn region_lines(out: &Out) -> Vec<[V2; 2]> {
    let mut lines: Vec<[V2; 2]> = Vec::new();
    let mut push = |s: [V2; 2], lines: &mut Vec<[V2; 2]>| {
        if dist(s[0], s[1]) > 1e-6 && !lines.iter().any(|x| same_seg(x, &s)) {
            lines.push(s);
        }
    };
    for (ri, r) in out.regions.iter().enumerate() {
        let p = &r.poly;
        let v = &r.v;
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            if on_line(a, &r.contact) && on_line(b, &r.contact) {
                continue;
            }
            // cut the edge where it crosses V's layer edges
            let (va, vb) = (v.lat(a), v.lat(b));
            let mut cuts = vec![0.0, 1.0];
            if (vb - va).abs() > 1e-9 {
                for k in &v.w.bands {
                    for val in [k.lo, k.hi] {
                        let t = (val - va) / (vb - va);
                        if t > 1e-9 && t < 1.0 - 1e-9 {
                            cuts.push(t);
                        }
                    }
                }
            }
            cuts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
            let d = sub(b, a);
            let l = m::hypot(d[0], d[1]);
            let l = if l != 0.0 && !l.is_nan() { l } else { 1.0 };
            let outward = [d[1] / l, -d[0] / l]; // anticlockwise polygon: outside is on the right
            for c in 0..cuts.len() - 1 {
                if cuts[c + 1] - cuts[c] < 1e-9 {
                    continue;
                }
                let s = [lerp(a, b, cuts[c]), lerp(a, b, cuts[c + 1])];
                let q = add(lerp(s[0], s[1], 0.5), mul(outward, 1e-4));
                let other = out.regions.iter().enumerate().find(|(xi, x)| *xi != ri && inside(q, &x.poly)).map(|(_, x)| x);
                let mut mat: Option<String> = None;
                if let Some(o) = other {
                    mat = Some(o.mat.clone());
                } else {
                    let in_body = match v.w.body.as_ref().filter(|b| b.len() >= 3) {
                        Some(b) => inside(q, b),
                        None => v.lat(q) > v.lo && v.lat(q) < v.hi,
                    };
                    if in_body {
                        mat = band_at(v, v.lat(q)).map(|b| b.mat.clone());
                    }
                }
                if mat.as_ref().is_some_and(|mm| *mm != r.mat) {
                    push(s, &mut lines);
                }
            }
        }
    }
    for s in &out.contacts {
        push(*s, &mut lines);
    }
    lines
}
/// `cleanJunction({ kind, walls, through })`: kind `'L' | 'T' | 'X'`; `walls` are the two walls (`through`: X only: the key of the wall that
/// is continuous, default the first). A junction it does not handle comes back empty.
pub fn clean_junction(kind: &str, walls: &[JWall], through: Option<&str>) -> Junction {
    let mut out = Out::default();
    let finish = |out: Out| -> Junction {
        let lines = region_lines(&out);
        Junction { adds: out.adds, cuts: out.cuts, lines }
    };
    let empty = Junction::default();
    if walls.len() != 2 || walls.iter().any(|w| w.bands.is_empty() || !(dist(w.a, w.b) > 0.0)) {
        return empty;
    }
    let (a, b) = (Frame::of(&walls[0]), Frame::of(&walls[1]));
    if cross(a.u, b.u).abs() < near_line() {
        return empty;
    }
    let out_of = |f: &Frame| if f.w.end == Some('b') { f.u } else { mul(f.u, -1.0) }; // on past the wall's end
    if kind == "X" {
        let t_is_b = through.is_some_and(|k| b.w.key == k);
        let (t, o) = if t_is_b { (&b, &a) } else { (&a, &b) };
        // O's own layers stop where T crosses: the parallelogram of the two walls' thicknesses
        let corner = |to: f64, tt: f64| -> V2 {
            let p = add(t.w.a, mul(t.n, tt));
            let q = add(o.w.a, mul(o.n, to));
            let c = cross(t.u, o.u);
            add(p, mul(t.u, cross(sub(q, p), o.u) / c))
        };
        let slab = ccw(&tidy(&[corner(o.hi, t.lo), corner(o.lo, t.lo), corner(o.lo, t.hi), corner(o.hi, t.hi)]));
        out.cuts.push(CutRegion { wall: o.w.key.clone(), poly: slab });
        let up = if dot(o.u, t.n) > 0.0 { o.u } else { mul(o.u, -1.0) };
        let mut gone: HashSet<usize> = HashSet::new();
        carry(o, t, [corner(o.hi, t.lo), corner(o.lo, t.lo)], up, false, &mut out, Some(&mut gone));
        carry(o, t, [corner(o.hi, t.hi), corner(o.lo, t.hi)], mul(up, -1.0), false, &mut out, Some(&mut gone));
    } else {
        let shared = matches!((&a.w.face, &b.w.face), (Some(x), Some(y)) if same_seg(x, y));
        if a.w.end.is_some()
            && let Some(f) = a.w.face
        {
            carry(&a, &b, f, out_of(&a), shared, &mut out, None);
        }
        if b.w.end.is_some()
            && let Some(f) = b.w.face
        {
            carry(&b, &a, f, out_of(&b), shared, &mut out, None);
        }
    }
    finish(out)
}
