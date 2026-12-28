//! walls/shape.js — the Shape block of the wall tool (attach top / base, edit profile, slanted wall): host-free plan millimetres. The
//! host gives a wall's joined plan outline and its heights; [`shape_body`] answers the shaped body as a closed shell of planar faces.
//! `parseShape` / `formatShape` (the wall's shape settings), `hasShape`, `profileAt`, `checkProfile`, `inPoly`, `lineBreaks`,
//! `shapeBody` (straight and curved walls), `arcFrame` and `cutOutline`.

use serde_json::Value as J;

use crate::api::R;
use crate::draw::m::{self, V2, cross, dist, dot, sub};
use crate::draw::writer::{D2R, key_err};

/// no part of a shaped wall lower than this (mm)
pub const MIN_H: f64 = 10.0;
const TAU: f64 = 2.0 * std::f64::consts::PI;

/// A wall as the shape code sees it: `a`, `b`, `t`, `height`, `bulge` (tan(theta / 4); 0 = straight).
#[derive(Clone, Copy, Debug, Default)]
pub struct GWall {
    pub a: V2,
    pub b: V2,
    pub t: f64,
    pub height: Option<f64>,
    pub bulge: f64,
}

/// `{ top, bottom }` of a profile.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub top: Option<Vec<[f64; 2]>>,
    pub bottom: Option<Vec<[f64; 2]>>,
}

/// The wall's shape settings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub profile: Option<Profile>,
    pub slant: Option<Vec<f64>>,
    pub attach_top: String,
    pub attach_base: String,
}

fn finite_num(v: &J) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}

/// `parseShape(json)`
pub fn parse_shape(json: &str) -> Shape {
    let o: Option<J> = if json.is_empty() { None } else { serde_json::from_str(json).ok() };
    let line = |x: Option<&J>| -> Option<Vec<[f64; 2]>> {
        let a = x?.as_array()?;
        if a.len() < 2 {
            return None;
        }
        let mut out = Vec::new();
        for q in a {
            let q = q.as_array()?;
            if q.len() != 2 {
                return None;
            }
            out.push([finite_num(&q[0])?, finite_num(&q[1])?]);
        }
        Some(out)
    };
    let truthy = |v: &J| match v {
        J::Null => false,
        J::Bool(b) => *b,
        J::Number(n) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        J::String(s) => !s.is_empty(),
        _ => true,
    };
    let obj = o.as_ref().and_then(|v| v.as_object());
    let profile = obj.and_then(|o| o.get("profile")).filter(|p| truthy(p)).and_then(|p| {
        let (t, b) = (line(p.get("top")), line(p.get("bottom")));
        if t.is_some() || b.is_some() { Some(Profile { top: t, bottom: b }) } else { None }
    });
    let slant = obj.and_then(|o| o.get("slant")).and_then(|s| s.as_array()).and_then(|a| {
        if a.is_empty() || a.len() > 2 {
            return None;
        }
        let mut v = Vec::new();
        for x in a {
            let n = finite_num(x)?;
            if n.abs() >= 60.0 {
                return None;
            }
            v.push(n);
        }
        if v.iter().any(|x| x.abs() > 1e-9) { Some(v) } else { None }
    });
    let s = |k: &str| obj.and_then(|o| o.get(k)).and_then(|v| v.as_str()).map(str::to_string).unwrap_or_default();
    Shape { profile, slant, attach_top: s("attachTop"), attach_base: s("attachBase") }
}

/// `hasShape(s)`
pub fn has_shape(s: &Shape) -> bool {
    s.profile.as_ref().is_some_and(|p| p.top.is_some() || p.bottom.is_some())
        || s.slant.as_ref().is_some_and(|v| v.iter().any(|x| x.abs() > 1e-9))
        || !s.attach_top.is_empty()
        || !s.attach_base.is_empty()
}

fn js_num(n: f64) -> J {
    if n.is_finite() && n.fract() == 0.0 && n.abs() < 9.0e15 {
        J::from(n as i64)
    } else {
        serde_json::Number::from_f64(n).map_or(J::Null, J::Number)
    }
}

/// `formatShape(s)`: `JSON.stringify` of the settings that count (key order: profile, slant, attachTop, attachBase).
pub fn format_shape(s: &Shape) -> String {
    if !has_shape(s) {
        return String::new();
    }
    let pts = |l: &Vec<[f64; 2]>| J::Array(l.iter().map(|p| J::Array(vec![js_num(p[0]), js_num(p[1])])).collect());
    let mut out = serde_json::Map::new();
    if let Some(p) = s.profile.as_ref().filter(|p| p.top.is_some() || p.bottom.is_some()) {
        let mut o = serde_json::Map::new();
        if let Some(t) = &p.top {
            o.insert("top".into(), pts(t));
        }
        if let Some(b) = &p.bottom {
            o.insert("bottom".into(), pts(b));
        }
        out.insert("profile".into(), J::Object(o));
    }
    if let Some(v) = &s.slant {
        out.insert("slant".into(), J::Array(v.iter().map(|x| js_num(*x)).collect()));
    }
    if !s.attach_top.is_empty() {
        out.insert("attachTop".into(), J::String(s.attach_top.clone()));
    }
    if !s.attach_base.is_empty() {
        out.insert("attachBase".into(), J::String(s.attach_base.clone()));
    }
    J::Object(out).to_string()
}

/// `profileAt(line, s)`: a profile line's height at `s` (None for no line).
pub fn profile_at(line: Option<&[[f64; 2]]>, s: f64) -> Option<f64> {
    let line = line.filter(|l| !l.is_empty())?;
    if s <= line[0][0] {
        return Some(line[0][1]);
    }
    for i in 1..line.len() {
        let ([s0, z0], [s1, z1]) = (line[i - 1], line[i]);
        if s <= s1 {
            return Some(if s1 - s0 < 1e-9 { z1 } else { z0 + (z1 - z0) * (s - s0) / (s1 - s0) });
        }
    }
    Some(line[line.len() - 1][1])
}

/// `checkProfile(line, L, over)`: an error `wshape.err.profile` unless the points run along the wall once.
pub fn check_profile(line: Option<&[[f64; 2]]>, len: f64, over: [f64; 2]) -> R<()> {
    let Some(line) = line else { return Ok(()) };
    if line.len() < 2 {
        return Err(key_err("wshape.err.profile"));
    }
    for i in 0..line.len() {
        let [s, z] = line[i];
        if !s.is_finite() || !z.is_finite() || s < -1.0 - over[0] || s > len + 1.0 + over[1] {
            return Err(key_err("wshape.err.profile"));
        }
        if i > 0 && s <= line[i - 1][0] {
            return Err(key_err("wshape.err.profile"));
        }
    }
    Ok(())
}

/// `inPoly(p, poly)`
pub fn in_poly(p: V2, poly: &[V2]) -> bool {
    let mut c = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (m::at(poly, i), m::at(poly, j));
        let (xi, yi, xj, yj) = (a[0], a[1], b[0], b[1]);
        if (yi > p[1]) != (yj > p[1]) && p[0] < (xj - xi) * (p[1] - yi) / (yj - yi) + xi {
            c = !c;
        }
        j = i;
    }
    c
}

/// `lineBreaks(wall, polys)`: the s values where the wall's two faces and centre line cross the edges of these plan polygons.
pub fn line_breaks(wall: &GWall, polys: &[Vec<V2>]) -> Vec<f64> {
    if let Some(f) = arc_frame(wall) {
        return arc_breaks(wall, &f, polys);
    }
    let l = dist(wall.a, wall.b);
    let u = [(wall.b[0] - wall.a[0]) / l, (wall.b[1] - wall.a[1]) / l];
    let n = [-u[1], u[0]];
    let mut out = Vec::new();
    for off in [wall.t / 2.0, 0.0, -wall.t / 2.0] {
        let p0 = [wall.a[0] + n[0] * off, wall.a[1] + n[1] * off];
        for poly in polys {
            for i in 0..poly.len() {
                let q = poly[i];
                let r = sub(poly[(i + 1) % poly.len()], q);
                let c = cross(u, r);
                if c.abs() < 1e-9 {
                    continue;
                }
                let d = sub(q, p0);
                let s = cross(d, r) / c;
                let k = cross(d, u) / c;
                if k >= -1e-9 && k <= 1.0 + 1e-9 {
                    out.push(s);
                }
            }
        }
    }
    out
}

/// Ear clipping of a simple polygon (either winding) into index triples, anticlockwise.
fn triangulate(p: &[V2]) -> Vec<[usize; 3]> {
    let n = p.len();
    if n < 3 {
        return Vec::new();
    }
    let mut area = 0.0;
    for i in 0..n {
        area += cross(p[i], p[(i + 1) % n]);
    }
    let mut idx: Vec<usize> = (0..n).collect();
    if area < 0.0 {
        idx.reverse();
    }
    let mut tris = Vec::new();
    let in_tri = |q: V2, a: V2, b: V2, c: V2| {
        cross(sub(b, a), sub(q, a)) >= -1e-9 && cross(sub(c, b), sub(q, b)) >= -1e-9 && cross(sub(a, c), sub(q, c)) >= -1e-9
    };
    let mut guard = 0;
    while idx.len() > 3 && guard < 10000 {
        guard += 1;
        let mut cut = false;
        for k in 0..idx.len() {
            let i0 = idx[(k + idx.len() - 1) % idx.len()];
            let i1 = idx[k];
            let i2 = idx[(k + 1) % idx.len()];
            let (a, b, c) = (p[i0], p[i1], p[i2]);
            let z = cross(sub(b, a), sub(c, b));
            if z <= 1e-9 {
                if z.abs() <= 1e-9 && dist(a, c) > 1e-9 {
                    idx.remove(k);
                    cut = true;
                    break;
                }
                continue;
            }
            if idx.iter().any(|&j| {
                j != i0
                    && j != i1
                    && j != i2
                    && in_tri(p[j], a, b, c)
                    && dist(p[j], a) > 1e-9
                    && dist(p[j], b) > 1e-9
                    && dist(p[j], c) > 1e-9
            }) {
                continue;
            }
            tris.push([i0, i1, i2]);
            idx.remove(k);
            cut = true;
            break;
        }
        if !cut {
            break;
        }
    }
    if idx.len() == 3 {
        tris.push([idx[0], idx[1], idx[2]]);
    }
    tris
}

/// Clip a polygon on `side(p) >= k - 1e-7` (above) or `<= k + 1e-7`, the way `clipS` / `clipLocal` do.
fn clip_by(pts: &[V2], k: f64, above: bool, side: &dyn Fn(V2) -> f64, cut_at: &dyn Fn(V2, V2, f64, f64) -> V2) -> Vec<V2> {
    let mut out = Vec::new();
    for i in 0..pts.len() {
        let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
        let (sp, sq) = (side(p), side(q));
        let ip = if above { sp >= k - 1e-7 } else { sp <= k + 1e-7 };
        let iq = if above { sq >= k - 1e-7 } else { sq <= k + 1e-7 };
        if ip {
            out.push(p);
        }
        if ip != iq {
            out.push(cut_at(p, q, sp, sq));
        }
    }
    out
}

fn clip_s(poly: &[V2], a: V2, u: V2, lo: f64, hi: f64) -> Vec<V2> {
    let side = |p: V2| dot(sub(p, a), u);
    let cut = |k: f64| {
        move |p: V2, q: V2, sp: f64, sq: f64| {
            let t = (k - sp) / (sq - sp);
            [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]
        }
    };
    let first = clip_by(poly, lo, true, &side, &cut(lo));
    clip_by(&first, hi, false, &side, &cut(hi))
}

fn clip_local(poly: &[V2], lo: f64, hi: f64) -> Vec<V2> {
    let side = |p: V2| p[0];
    let cut = |k: f64| {
        move |p: V2, q: V2, _sp: f64, _sq: f64| {
            let t = (k - p[0]) / (q[0] - p[0]);
            [k, p[1] + (q[1] - p[1]) * t]
        }
    };
    let first = clip_by(poly, lo, true, &side, &cut(lo));
    clip_by(&first, hi, false, &side, &cut(hi))
}

/// The shaped body: a closed shell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Body {
    pub verts: Vec<[f64; 3]>,
    pub faces: Vec<Vec<usize>>,
    pub volume: f64,
    pub side_area: f64,
    pub foot_area: f64,
    pub ring: usize,
}

/// `topAt(p, s)` / `baseAt(p, s)`
pub type HeightAt<'a> = &'a dyn Fn(V2, f64) -> f64;

fn det3(a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0])
}
fn planar(p: &[[f64; 3]; 4]) -> bool {
    let v1 = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
    let v2 = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    let nn = [v1[1] * v2[2] - v1[2] * v2[1], v1[2] * v2[0] - v1[0] * v2[2], v1[0] * v2[1] - v1[1] * v2[0]];
    let mm = m::hypot3(nn[0], nn[1], nn[2]);
    if mm < 1e-9 {
        return false;
    }
    let v3 = [p[3][0] - p[0][0], p[3][1] - p[0][1], p[3][2] - p[0][2]];
    (nn[0] * v3[0] + nn[1] * v3[1] + nn[2] * v3[2]).abs() / mm < 0.01
}
fn key2(p: V2) -> String {
    let f = |x: f64| {
        let r = m::round(x * 1000.0);
        if r.is_nan() {
            "NaN".to_string()
        } else if r.is_infinite() {
            if r > 0.0 { "Infinity".into() } else { "-Infinity".into() }
        } else if r == 0.0 {
            "0".to_string()
        } else {
            format!("{r}")
        }
    };
    format!("{},{}", f(p[0]), f(p[1]))
}
fn clamp1(x: f64) -> f64 {
    m::max(-1.0, m::min(1.0, x))
}
fn slant_pair(slant: Option<&[f64]>) -> [f64; 2] {
    match slant {
        Some(s) if s.len() == 1 => [s[0], s[0]],
        Some(s) if s.len() >= 2 => [s[0], s[1]],
        _ => [0.0, 0.0],
    }
}
fn nearest(ring_pts: &[V2], p: V2) -> Option<usize> {
    let (mut best, mut bd) = (None, 1.0);
    for (j, q) in ring_pts.iter().enumerate() {
        let d = dist(p, *q);
        if d < bd {
            bd = d;
            best = Some(j);
        }
    }
    best
}
fn dedup_idx(v: Vec<Option<usize>>) -> Vec<usize> {
    let mut out: Vec<usize> = Vec::new();
    for i in v.into_iter().flatten() {
        if !out.contains(&i) {
            out.push(i);
        }
    }
    out
}

/// The faces of the body from the ring: strips for the top and bottom, quads for the sides; returns (faces, side-area terms done by caller).
fn close_shell(n: usize, verts: &[[f64; 3]], strips: &[Vec<usize>], ring_pts: &[V2], faces: &mut Vec<Vec<usize>>) {
    for strip in strips {
        for [i, j, mm] in triangulate(&strip.iter().map(|&k| ring_pts[k]).collect::<Vec<_>>()) {
            let (a, b, c) = (strip[i], strip[j], strip[mm]);
            faces.push(vec![n + a, n + b, n + c]);
            faces.push(vec![c, b, a]);
        }
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let q = [i, j, n + j, n + i];
        if planar(&[verts[q[0]], verts[q[1]], verts[q[2]], verts[q[3]]]) {
            faces.push(q.to_vec());
        } else {
            faces.push(vec![i, j, n + j]);
            faces.push(vec![i, n + j, n + i]);
        }
    }
}
fn volume_of(verts: &[[f64; 3]], faces: &[Vec<usize>]) -> f64 {
    let mut v = 0.0;
    for f in faces {
        for k in 1..f.len().saturating_sub(1) {
            v += det3(verts[f[0]], verts[f[k]], verts[f[k + 1]]) / 6.0;
        }
    }
    v.abs()
}

/// `shapeBody(wall, outline, { topAt, baseAt, breaks, slant })`
pub fn shape_body(
    wall: &GWall,
    outline: &[V2],
    top_at: HeightAt<'_>,
    base_at: HeightAt<'_>,
    breaks: &[f64],
    slant: Option<&[f64]>,
) -> R<Body> {
    if let Some(f) = arc_frame(wall) {
        return arc_body(wall, outline, &f, top_at, base_at, breaks, slant);
    }
    let l = dist(wall.a, wall.b);
    let u = [(wall.b[0] - wall.a[0]) / l, (wall.b[1] - wall.a[1]) / l];
    let n = [-u[1], u[0]];
    let s_of = |p: V2| dot(sub(p, wall.a), u);
    let off_of = |p: V2| dot(sub(p, wall.a), n);
    let ss: Vec<f64> = outline.iter().map(|p| s_of(*p)).collect();
    let (lo, hi) = (m::min_of(ss.iter().copied()), m::max_of(ss.iter().copied()));
    let mut cuts: Vec<f64> = Vec::new();
    for s in breaks.iter().filter(|&&s| s > lo + 0.5 && s < hi - 0.5) {
        let r = m::round(s * 1000.0) / 1000.0;
        if !cuts.contains(&r) {
            cuts.push(r);
        }
    }
    cuts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    let mut ring: Vec<V2> = Vec::new();
    for i in 0..outline.len() {
        let (p, q) = (outline[i], outline[(i + 1) % outline.len()]);
        let (sp, sq) = (s_of(p), s_of(q));
        ring.push(p);
        let mut inner: Vec<f64> =
            cuts.iter().copied().filter(|&s| (s - sp) * (s - sq) < 0.0 && (s - sp).abs() > 0.5 && (s - sq).abs() > 0.5).collect();
        inner.sort_by(|x, y| if sq > sp { x.partial_cmp(y) } else { y.partial_cmp(x) }.unwrap_or(std::cmp::Ordering::Equal));
        for s in inner {
            let t = (s - sp) / (sq - sp);
            ring.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]);
        }
    }
    let mut index = std::collections::HashMap::new();
    for (i, p) in ring.iter().enumerate() {
        index.insert(key2(*p), i);
    }
    let idx_of = |p: V2| index.get(&key2(p)).copied().or_else(|| nearest(&ring, p));
    let nn = ring.len();
    let half = wall.t / 2.0;
    let sl = slant_pair(slant);
    let (tan_l, tan_r) = (m::tan(sl[0] * D2R), m::tan(sl[1] * D2R));
    let zb: Vec<f64> = ring.iter().map(|p| base_at(*p, s_of(*p))).collect();
    let zt: Vec<f64> = ring.iter().map(|p| top_at(*p, s_of(*p))).collect();
    for i in 0..nn {
        if !(zt[i] - zb[i] >= MIN_H) {
            return Err(key_err("wshape.err.low"));
        }
    }
    let mut verts: Vec<[f64; 3]> = ring.iter().enumerate().map(|(i, p)| [p[0], p[1], zb[i]]).collect();
    for i in 0..nn {
        let off = off_of(ring[i]);
        let f = if half > 0.0 { clamp1(off / half) } else { 0.0 };
        let tn = (tan_l * (1.0 + f) + tan_r * (1.0 - f)) / 2.0;
        let h = zt[i] - zb[i];
        verts.push([ring[i][0] + n[0] * tn * h, ring[i][1] + n[1] * tn * h, zt[i]]);
    }
    let mut edges = vec![lo - 1.0];
    edges.extend(cuts.iter().copied());
    edges.push(hi + 1.0);
    let mut strips = Vec::new();
    for k in 1..edges.len() {
        let strip = dedup_idx(clip_s(&ring, wall.a, u, edges[k - 1], edges[k]).into_iter().map(idx_of).collect());
        if strip.len() >= 3 {
            strips.push(strip);
        }
    }
    let mut faces = Vec::new();
    close_shell(nn, &verts, &strips, &ring, &mut faces);
    let mut side_area = 0.0;
    for i in 0..nn {
        let j = (i + 1) % nn;
        if off_of(ring[i]) > half - 0.5 && off_of(ring[j]) > half - 0.5 {
            side_area += (s_of(ring[j]) - s_of(ring[i])).abs() * ((zt[i] - zb[i]) + (zt[j] - zb[j])) / 2.0;
        }
    }
    let volume = volume_of(&verts, &faces);
    let mut foot = 0.0;
    for i in 0..nn {
        foot += cross(ring[i], ring[(i + 1) % nn]) / 2.0;
    }
    Ok(Body { verts, faces, volume, side_area, foot_area: foot.abs(), ring: nn })
}

// ------------------------------------------------------------------------------------------ curved walls

fn wrap_pi(x: f64) -> f64 {
    let mut y = (x + std::f64::consts::PI) % TAU;
    if y <= 0.0 {
        y += TAU;
    }
    y - std::f64::consts::PI
}

/// A curved wall's own coordinates (`arcFrame`).
#[derive(Clone, Copy, Debug)]
pub struct ArcFrame {
    pub c: V2,
    pub r: f64,
    pub sg: f64,
    pub theta: f64,
    pub l: f64,
    a0: f64,
}
impl ArcFrame {
    /// `toL(p)` → `[s, off]`
    pub fn to_l(&self, p: V2) -> V2 {
        let half = self.theta.abs() / 2.0;
        [
            self.r * (wrap_pi((m::atan2(p[1] - self.c[1], p[0] - self.c[0]) - self.a0) * self.sg - half) + half),
            (self.r - dist(p, self.c)) * self.sg,
        ]
    }
    /// `toW([s, off])`
    pub fn to_w(&self, q: V2) -> V2 {
        let f = self.a0 + self.sg * q[0] / self.r;
        let r = self.r - q[1] * self.sg;
        [self.c[0] + r * m::cos(f), self.c[1] + r * m::sin(f)]
    }
    /// `normal(s)`
    pub fn normal(&self, s: f64) -> V2 {
        let f = self.a0 + self.sg * s / self.r;
        [-self.sg * m::cos(f), -self.sg * m::sin(f)]
    }
}

/// `arcFrame(wall)`: None for a straight wall.
pub fn arc_frame(wall: &GWall) -> Option<ArcFrame> {
    let bg = if wall.bulge.is_nan() { 0.0 } else { wall.bulge };
    let (a, b) = (wall.a, wall.b);
    let c = dist(a, b);
    if !(bg.abs() > 1e-9) || c < 1e-9 {
        return None;
    }
    let theta = 4.0 * m::atan(bg);
    let nl = [-(b[1] - a[1]) / c, (b[0] - a[0]) / c];
    let h = bg * c / 2.0;
    let mid = [(a[0] + b[0]) / 2.0 - nl[0] * h, (a[1] + b[1]) / 2.0 - nl[1] * h];
    let r = ((c / 2.0).powi(2) + h * h) / (2.0 * h.abs());
    let sg = m::sign(theta);
    let cc = [mid[0] + nl[0] * r * sg, mid[1] + nl[1] * r * sg];
    let a0 = m::atan2(a[1] - cc[1], a[0] - cc[0]);
    Some(ArcFrame { c: cc, r, sg, theta, l: r * theta.abs(), a0 })
}

fn arc_breaks(wall: &GWall, f: &ArcFrame, polys: &[Vec<V2>]) -> Vec<f64> {
    let mut out = Vec::new();
    for off in [wall.t / 2.0, 0.0, -wall.t / 2.0] {
        let r = f.r - off * f.sg;
        if !(r > 0.0) {
            continue;
        }
        for poly in polys {
            for i in 0..poly.len() {
                let q = poly[i];
                let d = sub(poly[(i + 1) % poly.len()], q);
                let mm = sub(q, f.c);
                let (a, b, cc) = (dot(d, d), 2.0 * dot(mm, d), dot(mm, mm) - r * r);
                let disc = b * b - 4.0 * a * cc;
                if a < 1e-12 || disc < 0.0 {
                    continue;
                }
                let sq = disc.sqrt();
                for k in [(-b - sq) / (2.0 * a), (-b + sq) / (2.0 * a)] {
                    if k < -1e-9 || k > 1.0 + 1e-9 {
                        continue;
                    }
                    let s = f.to_l([q[0] + d[0] * k, q[1] + d[1] * k])[0];
                    if s > -1.0 && s < f.l + 1.0 {
                        out.push(s);
                    }
                }
            }
        }
    }
    out
}

fn arc_body(
    wall: &GWall,
    outline: &[V2],
    f: &ArcFrame,
    top_at: HeightAt<'_>,
    base_at: HeightAt<'_>,
    breaks: &[f64],
    slant: Option<&[f64]>,
) -> R<Body> {
    let half = wall.t / 2.0;
    let rl: Vec<V2> = outline.iter().map(|p| f.to_l(*p)).collect();
    let ss: Vec<f64> = rl.iter().map(|q| q[0]).collect();
    let (lo, hi) = (m::min_of(ss.iter().copied()), m::max_of(ss.iter().copied()));
    let mut want: Vec<(f64, u8)> = breaks.iter().map(|&s| (s, 0u8)).chain(ss.iter().map(|&s| (s, 1u8))).collect();
    want.retain(|&(s, _)| s > lo + 0.5 && s < hi - 0.5);
    for w in want.iter_mut() {
        w.0 = m::round(w.0 * 1000.0) / 1000.0;
    }
    want.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal).then(x.1.cmp(&y.1)));
    let mut cuts: Vec<f64> = Vec::new();
    for (s, k) in want {
        if let Some(&last) = cuts.last()
            && s - last < (if k == 1 { 1.0 } else { 1e-6 })
        {
            continue;
        }
        cuts.push(s);
    }
    let (mut ring_l, mut ring): (Vec<V2>, Vec<V2>) = (Vec::new(), Vec::new());
    for i in 0..rl.len() {
        let (p, q) = (rl[i], rl[(i + 1) % rl.len()]);
        ring_l.push(p);
        ring.push(outline[i]);
        let mut inner: Vec<f64> =
            cuts.iter().copied().filter(|&s| (s - p[0]) * (s - q[0]) < 0.0 && (s - p[0]).abs() > 0.5 && (s - q[0]).abs() > 0.5).collect();
        inner.sort_by(|x, y| if q[0] > p[0] { x.partial_cmp(y) } else { y.partial_cmp(x) }.unwrap_or(std::cmp::Ordering::Equal));
        for s in inner {
            let t = (s - p[0]) / (q[0] - p[0]);
            let v = [s, p[1] + (q[1] - p[1]) * t];
            ring_l.push(v);
            ring.push(f.to_w(v));
        }
    }
    let mut index = std::collections::HashMap::new();
    for (i, q) in ring_l.iter().enumerate() {
        index.insert(key2(*q), i);
    }
    let idx_of = |q: V2| index.get(&key2(q)).copied().or_else(|| nearest(&ring_l, q));
    let nn = ring.len();
    let sl = slant_pair(slant);
    let (tan_l, tan_r) = (m::tan(sl[0] * D2R), m::tan(sl[1] * D2R));
    let zb: Vec<f64> = ring.iter().enumerate().map(|(i, p)| base_at(*p, ring_l[i][0])).collect();
    let zt: Vec<f64> = ring.iter().enumerate().map(|(i, p)| top_at(*p, ring_l[i][0])).collect();
    for i in 0..nn {
        if !(zt[i] - zb[i] >= MIN_H) {
            return Err(key_err("wshape.err.low"));
        }
    }
    let mut verts: Vec<[f64; 3]> = ring.iter().enumerate().map(|(i, p)| [p[0], p[1], zb[i]]).collect();
    for i in 0..nn {
        let [s, off] = ring_l[i];
        let fr = if half > 0.0 { clamp1(off / half) } else { 0.0 };
        let tn = (tan_l * (1.0 + fr) + tan_r * (1.0 - fr)) / 2.0;
        let h = zt[i] - zb[i];
        let p = if tn != 0.0 { f.to_w([s, off + tn * h]) } else { ring[i] };
        verts.push([p[0], p[1], zt[i]]);
    }
    let mut edges = vec![lo - 1.0];
    edges.extend(cuts.iter().copied());
    edges.push(hi + 1.0);
    let mut strips = Vec::new();
    for k in 1..edges.len() {
        let strip = dedup_idx(clip_local(&ring_l, edges[k - 1], edges[k]).into_iter().map(idx_of).collect());
        if strip.len() >= 3 {
            strips.push(strip);
        }
    }
    let mut faces = Vec::new();
    // the strips are triangulated in the wall's own [s, off] coordinates
    close_shell(nn, &verts, &strips, &ring_l, &mut faces);
    let mut side_area = 0.0;
    for i in 0..nn {
        let j = (i + 1) % nn;
        if ring_l[i][1] > half * 0.5 && ring_l[j][1] > half * 0.5 {
            side_area += (ring_l[j][0] - ring_l[i][0]).abs() * ((zt[i] - zb[i]) + (zt[j] - zb[j])) / 2.0;
        }
    }
    let volume = volume_of(&verts, &faces);
    let mut foot = 0.0;
    for i in 0..nn {
        foot += cross(ring[i], ring[(i + 1) % nn]) / 2.0;
    }
    Ok(Body { verts, faces, volume, side_area, foot_area: foot.abs(), ring: nn })
}

/// `cutOutline(wall, outline, { slant, cut, topAt, baseAt })`: a slanted wall's outline where a level plane `cut` above its base cuts it.
pub fn cut_outline(
    wall: &GWall,
    outline: &[V2],
    slant: Option<&[f64]>,
    cut: f64,
    top_at: Option<HeightAt<'_>>,
    base_at: Option<HeightAt<'_>>,
) -> Vec<V2> {
    let Some(slant) = slant.filter(|s| s.iter().any(|v| v.abs() > 1e-9)) else { return outline.to_vec() };
    let sl = slant_pair(Some(slant));
    let (tan_l, tan_r) = (m::tan(sl[0] * D2R), m::tan(sl[1] * D2R));
    let half = wall.t / 2.0;
    let f = arc_frame(wall);
    let d0 = dist(wall.a, wall.b);
    let l = if d0 == 0.0 || d0.is_nan() { 1.0 } else { d0 };
    let u = [(wall.b[0] - wall.a[0]) / l, (wall.b[1] - wall.a[1]) / l];
    let n = [-u[1], u[0]];
    outline
        .iter()
        .map(|&p| {
            let [s, off] = match &f {
                Some(f) => f.to_l(p),
                None => [dot(sub(p, wall.a), u), dot(sub(p, wall.a), n)],
            };
            let zb = base_at.map_or(0.0, |g| g(p, s));
            let zt = match top_at {
                Some(g) => g(p, s),
                None => wall.height.unwrap_or(f64::INFINITY),
            };
            let h = m::max(0.0, m::min(cut, zt) - zb);
            let fr = if half > 0.0 { clamp1(off / half) } else { 0.0 };
            let d = (tan_l * (1.0 + fr) + tan_r * (1.0 - fr)) / 2.0 * h;
            if d == 0.0 || d.is_nan() {
                return [p[0], p[1]];
            }
            match &f {
                Some(f) => f.to_w([s, off + d]),
                None => [p[0] + n[0] * d, p[1] + n[1] * d],
            }
        })
        .collect()
}
