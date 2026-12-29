//! weld-sheets.js — projection welds on sheets of any shape (MW.1521, DOM-free; 0.17.0): `sheetOverlaps`, `sheetContact`,
//! `sheetDepth`, `footOn` and `shapedTopo`. Faces here are [`crate::weld_joints::Face`]; a face with an exact NURBS surface
//! (`surf`) is not ported (there is no NURBS surface kernel in this crate): such a face is handled as a face with no exact
//! surface (the nearest triangle's plane, its normal smoothed over the triangles around), which is what the JS does for a face
//! without `surf`.

use crate::js;
use crate::vec::{V3, add, cross, dot, len, mul, norm as vnorm, sub};
use crate::weld_joints::{Body, ById, Face, Overlap, ProjSize, ProjWeld};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::collections::HashSet;
use std::rc::Rc;

pub const SHEET_ANGLE: f64 = 10.0;
const INTO: f64 = 0.05;
const TOL: f64 = 1e-3;

fn cos_limit() -> f64 {
    (SHEET_ANGLE * std::f64::consts::PI / 180.0).cos()
}

/// `norm` of this file: a zero vector divides by 1.
fn norm(a: V3) -> V3 {
    let l = len(a);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    mul(a, 1.0 / l)
}

#[derive(Clone, Debug)]
pub(crate) struct TriInfo {
    t: [V3; 3],
    n: V3,
    area: f64,
}

#[derive(Clone, Debug)]
pub struct FaceInfo {
    tris: Vec<TriInfo>,
    mn: V3,
    mx: V3,
    area: f64,
    size: f64,
}

fn info(f: &Face) -> &FaceInfo {
    f.info.get_or_init(|| {
        let mut tris = Vec::new();
        let mut mn = [f64::INFINITY; 3];
        let mut mx = [f64::NEG_INFINITY; 3];
        for t in &f.tris {
            let c = cross(sub(t[1], t[0]), sub(t[2], t[0]));
            let l = len(c);
            if !(l > 1e-12) {
                continue;
            }
            tris.push(TriInfo { t: *t, n: mul(c, 1.0 / l), area: l / 2.0 });
            for p in t {
                for k in 0..3 {
                    mn[k] = js::min(mn[k], p[k]);
                    mx[k] = js::max(mx[k], p[k]);
                }
            }
        }
        let area = tris.iter().fold(0.0, |s, x| s + x.area);
        let size = if tris.is_empty() { 0.0 } else { len(sub(mx, mn)) };
        FaceInfo { tris, mn, mx, area, size }
    })
}

fn slack(f: &Face) -> f64 {
    js::max(1.0, 1e-2 * info(f).size)
}

/// Where the line p + t·d (both ways) meets the triangle.
fn line_hit(p: V3, d: V3, t: &[V3; 3]) -> Option<f64> {
    let [a, b, c] = *t;
    let e1 = sub(b, a);
    let e2 = sub(c, a);
    let pv = cross(d, e2);
    let det = dot(e1, pv);
    if det.abs() < 1e-12 {
        return None;
    }
    let tv = sub(p, a);
    let u = dot(tv, pv) / det;
    if u < -1e-7 || u > 1.0 + 1e-7 {
        return None;
    }
    let qv = cross(tv, e1);
    let v = dot(d, qv) / det;
    if v < -1e-7 || u + v > 1.0 + 1e-7 {
        return None;
    }
    Some(dot(e2, qv) / det)
}

struct FaceHit {
    t: f64,
    n: V3,
}

fn face_hits(f: &Face, p: V3, d: V3) -> Vec<FaceHit> {
    let i = info(f);
    let mut out = Vec::new();
    let mut lo = f64::NEG_INFINITY;
    let mut hi = f64::INFINITY;
    for k in 0..3 {
        if d[k].abs() < 1e-12 {
            if p[k] < i.mn[k] - 1e-6 || p[k] > i.mx[k] + 1e-6 {
                return out;
            }
            continue;
        }
        let x = (i.mn[k] - 1e-6 - p[k]) / d[k];
        let y = (i.mx[k] + 1e-6 - p[k]) / d[k];
        lo = js::max(lo, js::min(x, y));
        hi = js::min(hi, js::max(x, y));
    }
    if lo > hi {
        return out;
    }
    for x in &i.tris {
        if let Some(t) = line_hit(p, d, &x.t) {
            out.push(FaceHit { t, n: x.n });
        }
    }
    out
}

#[derive(Clone, Copy, Debug)]
pub struct Foot {
    pub p: V3,
    pub n: V3,
}

/// The exact point of the face nearest p and the normal out of the solid there.
pub fn foot_on(f: &Face, p: V3) -> Option<Foot> {
    if f.flat {
        return Some(Foot { p: sub(p, mul(f.n, dot(f.n, sub(p, f.o)))), n: f.n });
    }
    let i = info(f);
    if f.ball.is_some() || f.round.is_some() {
        let (from, r, out) = match (&f.ball, &f.round) {
            (Some((c, r)), _) => {
                let t = i.tris.first()?;
                (*c, *r, dot(t.n, sub(t.t[0], *c)) > 0.0)
            }
            (None, Some(rd)) => (add(rd.o, mul(rd.d, dot(sub(p, rd.o), rd.d))), rd.r, rd.out),
            _ => return None,
        };
        let way = norm(sub(p, from));
        return Some(Foot { p: add(from, mul(way, r)), n: if out { way } else { mul(way, -1.0) } });
    }
    let centroid = |x: &TriInfo| mul(add(add(x.t[0], x.t[1]), x.t[2]), 1.0 / 3.0);
    let mut best: Option<&TriInfo> = None;
    let mut bd = f64::INFINITY;
    for x in &i.tris {
        let d = len(sub(p, centroid(x)));
        if d < bd {
            bd = d;
            best = Some(x);
        }
    }
    let best = best?;
    let mut n = [0.0; 3];
    for x in &i.tris {
        if dot(x.n, best.n) > 0.9 && len(sub(p, centroid(x))) <= bd + 5.0 {
            n = add(n, mul(x.n, x.area));
        }
    }
    n = norm(n);
    Some(Foot { p: sub(p, mul(best.n, dot(best.n, sub(p, best.t[0])))), n })
}

#[derive(Clone, Copy, Debug)]
pub struct Met {
    pub t: f64,
    pub p: V3,
    pub n: V3,
}

/// Where the line p + t·d meets the exact face, starting from the mesh's t.
fn meet(f: &Face, p: V3, d: V3, t0: f64) -> Option<Met> {
    let mut t = t0;
    let mut q = add(p, mul(d, t));
    for _ in 0..20 {
        let ft = foot_on(f, q)?;
        let k = dot(ft.n, d);
        if k.abs() < 0.05 {
            return None;
        }
        let step = dot(ft.n, sub(ft.p, q)) / k;
        t += step;
        q = add(p, mul(d, t));
        if step.abs() < 1e-9 {
            return Some(Met { t, p: q, n: ft.n });
        }
    }
    let ft = foot_on(f, q)?;
    if len(sub(ft.p, q)) < 1e-3 { Some(Met { t, p: q, n: ft.n }) } else { None }
}

/// From the exact point q of one face (normal n): the other face straight ahead.
fn across(g: &Face, q: V3, n: V3, gap: f64) -> Option<Met> {
    let pad = slack(g);
    let mut best: Option<f64> = None;
    for h in face_hits(g, q, n) {
        if h.t > -pad && h.t < gap + pad && dot(h.n, n) < -0.7 && best.map_or(true, |b| h.t.abs() < b.abs()) {
            best = Some(h.t);
        }
    }
    let best = best?;
    let m = meet(g, q, n, best)?;
    if m.t >= -INTO && m.t <= gap + TOL { Some(m) } else { None }
}

struct Sample {
    p: V3,
    n: V3,
}

fn samples(f: &Face, step: f64) -> Vec<Sample> {
    let tris = &info(f).tris;
    let stride = js::max(1.0, js::trunc(tris.len() as f64 / 150.0)) as usize;
    let mut out = Vec::new();
    let mut at = 0;
    while at < tris.len() {
        let Some(ti) = tris.get(at) else { break };
        let [a, b, c] = ti.t;
        let k = js::min(8.0, js::max(1.0, (js::max(js::max(len(sub(b, a)), len(sub(c, b))), len(sub(a, c))) / step).ceil())) as usize;
        for i in 0..k {
            for j in 0..(k - i) {
                let u = (i as f64 + 1.0 / 3.0) / k as f64;
                let v = (j as f64 + 1.0 / 3.0) / k as f64;
                out.push(Sample { p: add(a, add(mul(sub(b, a), u), mul(sub(c, a), v))), n: ti.n });
            }
        }
        at += stride;
    }
    out
}

fn lies_on(fa: &Face, fb: &Face, gap: f64) -> bool {
    let (s, t) = if info(fa).area <= info(fb).area { (fa, fb) } else { (fb, fa) };
    let (si, ti) = (info(s), info(t));
    let pad = slack(s) + slack(t) + gap;
    if si.tris.is_empty() || ti.tris.is_empty() {
        return false;
    }
    for k in 0..3 {
        if si.mn[k] > ti.mx[k] + pad || ti.mn[k] > si.mx[k] + pad {
            return false;
        }
    }
    let mut tried = 0;
    for x in samples(s, js::max(0.5, (si.area / 100.0).sqrt())) {
        if !face_hits(t, x.p, x.n).iter().any(|h| h.t.abs() <= pad && dot(h.n, x.n) < -0.7) {
            continue;
        }
        let Some(tri) = foot_on(s, x.p) else { continue };
        if let Some(m) = across(t, tri.p, tri.n, gap) {
            if dot(m.n, tri.n) <= -cos_limit() {
                return true;
            }
        }
        tried += 1;
        if tried >= 60 {
            break;
        }
    }
    false
}

/// The pair of faces of an overlap found by [`sheet_overlaps`].
#[derive(Clone, Debug)]
pub struct SheetPair {
    pub a: Rc<Face>,
    pub b: Rc<Face>,
}

/// The overlaps of the bodies that no lap edge is needed for. `skip`: the keys found already. `most`: how many to list at most.
pub fn sheet_overlaps(bodies: &[Rc<Body>], gap: f64, skip: &HashSet<String>, most: usize) -> Vec<Overlap> {
    let mut out: Vec<Overlap> = Vec::new();
    struct B {
        mn: V3,
        mx: V3,
        pad: f64,
    }
    let boxes: Vec<B> = bodies
        .iter()
        .map(|b| {
            let mut mn = [0.0; 3];
            let mut mx = [0.0; 3];
            for k in 0..3 {
                mn[k] = b.faces.iter().fold(f64::INFINITY, |m, f| js::min(m, info(f).mn[k]));
                mx[k] = b.faces.iter().fold(f64::NEG_INFINITY, |m, f| js::max(m, info(f).mx[k]));
            }
            B { mn, mx, pad: gap + 2.0 * b.faces.iter().fold(f64::NEG_INFINITY, |m, f| js::max(m, slack(f))) }
        })
        .collect();
    let apart = |a: &B, b: &B| (0..3).any(|k| a.mn[k] > b.mx[k] + a.pad || b.mn[k] > a.mx[k] + a.pad);
    for (i, bi) in bodies.iter().enumerate() {
        for (j, bj) in bodies.iter().enumerate().skip(i + 1) {
            let (Some(x), Some(y)) = (boxes.get(i), boxes.get(j)) else { continue };
            if apart(x, y) {
                continue;
            }
            for fa in &bi.faces {
                for fb in &bj.faces {
                    let key = format!("overlap|{}|{}|{}|{}", bi.id, fa.name, bj.id, fb.name);
                    if skip.contains(&key) || out.len() >= most || !lies_on(fa, fb, gap) {
                        continue;
                    }
                    out.push(Overlap {
                        key,
                        bodies: [bi.id.clone(), bj.id.clone()],
                        faces: [fa.name.clone(), fb.name.clone()],
                        round: false,
                        joints: Vec::new(),
                        sheet: Some(SheetPair { a: fa.clone(), b: fb.clone() }),
                    });
                }
            }
        }
    }
    out
}

/// How thick the body is behind the exact point p, going `into`.
pub fn sheet_depth(body: &Body, p: V3, into: V3) -> Option<f64> {
    let mut found: Vec<(&Rc<Face>, f64)> = Vec::new();
    for f in &body.faces {
        for h in face_hits(f, p, into) {
            if dot(h.n, into) > 0.3 && h.t > -slack(f) {
                found.push((f, h.t));
            }
        }
    }
    found.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    for (f, t) in found {
        if let Some(m) = meet(f, p, into, t) {
            if m.t > 1e-3 {
                return Some(m.t);
            }
        }
    }
    None
}

#[derive(Clone, Debug)]
pub struct SheetHit {
    pub at: V3,
    pub n: V3,
    pub far: f64,
    pub gap: f64,
    pub ta: f64,
    pub tb: f64,
    pub a: Rc<Face>,
    pub b: Rc<Face>,
}

#[derive(Clone, Debug)]
pub enum SheetContact {
    Bent,
    Hit(SheetHit),
}

/// The point p dropped along `way` (the sketch normal) onto the nearer face of one overlap from [`sheet_overlaps`].
pub fn sheet_contact(sheet: &SheetPair, bodies: &[String; 2], p: V3, way: V3, gap: f64, by_id: &ById) -> Option<SheetContact> {
    let (a, b) = (&sheet.a, &sheet.b);
    let d = norm(way);
    let mut hits: Vec<(&Rc<Face>, f64)> = Vec::new();
    for f in [a, b] {
        for h in face_hits(f, p, d) {
            hits.push((f, h.t));
        }
    }
    hits.sort_by(|x, y| x.1.abs().partial_cmp(&y.1.abs()).unwrap_or(std::cmp::Ordering::Equal));
    let mut found: Option<(&Rc<Face>, Met)> = None;
    for (f, t) in &hits {
        if let Some(m) = meet(f, p, d, *t) {
            found = Some((f, m));
            break;
        }
    }
    let (x, q) = found?;
    let a_first = Rc::ptr_eq(x, a);
    let y = if a_first { b } else { a };
    let Some(other) = across(y, q.p, q.n, gap) else {
        let wide = across(y, q.p, q.n, gap + slack(y));
        return match wide {
            Some(w) if dot(w.n, q.n) > -cos_limit() => Some(SheetContact::Bent),
            _ => None,
        };
    };
    if dot(other.n, q.n) > -cos_limit() {
        return Some(SheetContact::Bent);
    }
    let at = if a_first { q.p } else { other.p };
    let n = if a_first { q.n } else { mul(q.n, -1.0) };
    let far = q.t.abs();
    let to = if a_first { other.p } else { q.p };
    let b0 = by_id.get(&bodies[0])?;
    let b1 = by_id.get(&bodies[1])?;
    let ta = sheet_depth(b0, at, mul(n, -1.0))?;
    let tb = sheet_depth(b1, to, n)?;
    Some(SheetContact::Hit(SheetHit { at, n, far, gap: dot(sub(to, at), n), ta, tb, a: a.clone(), b: b.clone() }))
}

// ---------------------------------------------------------------- the weld with shaped ends
const AROUND: usize = 32;
const RINGS: f64 = 8.0;

struct Outlines {
    outer: Vec<[f64; 2]>,
    hole: Option<Vec<[f64; 2]>>,
}

fn outlines(size: &ProjSize) -> Outlines {
    let circle = |r: f64| -> Vec<[f64; 2]> {
        (0..AROUND)
            .map(|i| {
                [
                    r * js::cos(2.0 * std::f64::consts::PI * i as f64 / AROUND as f64),
                    r * js::sin(2.0 * std::f64::consts::PI * i as f64 / AROUND as f64),
                ]
            })
            .collect()
    };
    if size.shape == "oval" && size.length - size.width > 1e-6 {
        let h = (size.length - size.width) / 2.0;
        let r = size.width / 2.0;
        let k = AROUND / 2;
        let line = js::max(2.0, ((size.length - size.width) / (std::f64::consts::PI * r / k as f64)).ceil()) as usize;
        let mut out = Vec::new();
        for i in 0..line {
            out.push([-h + 2.0 * h * i as f64 / line as f64, -r]);
        }
        for i in 0..k {
            let a = -std::f64::consts::PI / 2.0 + std::f64::consts::PI * i as f64 / k as f64;
            out.push([h + r * js::cos(a), r * js::sin(a)]);
        }
        for i in 0..line {
            out.push([h - 2.0 * h * i as f64 / line as f64, r]);
        }
        for i in 0..k {
            let a = std::f64::consts::PI / 2.0 + std::f64::consts::PI * i as f64 / k as f64;
            out.push([-h + r * js::cos(a), r * js::sin(a)]);
        }
        return Outlines { outer: out, hole: None };
    }
    let r = (if size.shape == "oval" { size.width } else { size.diameter }) / 2.0;
    Outlines { outer: circle(r), hole: if size.shape == "ring" { Some(circle(size.diameter / 2.0 - size.ring_width)) } else { None } }
}

/// The height t along the weld's axis where the line (q + t·n) is `depth` inside the sheet of `end`.
fn end_at(end: &crate::weld_joints::End, q: V3, n: V3, side: f64, start: f64) -> Option<f64> {
    let mut face: Option<Rc<Face>> = end.face.clone();
    let mut best: Option<f64> = None;
    let out = mul(n, side);
    for g in &end.body.faces {
        for h in face_hits(g, q, n) {
            let off = (h.t - start).abs();
            if dot(h.n, out) > 0.7 && off < best.unwrap_or(slack(g) + 1.0) {
                best = Some(off);
                face = Some(g.clone());
            }
        }
    }
    let f = face?;
    let mut t = start;
    for _ in 0..40 {
        let p = add(q, mul(n, t));
        let ft = foot_on(&f, p)?;
        let k = dot(ft.n, n);
        if k.abs() < 0.2 {
            return None;
        }
        let step = (dot(ft.n, sub(p, ft.p)) + end.depth) / k;
        t -= step;
        if step.abs() < 1e-8 {
            return Some(t);
        }
    }
    Some(t)
}

#[derive(Clone, Debug)]
pub struct TopoEdge {
    pub p: V3,
    pub d: V3,
    pub l: f64,
    pub v: [usize; 2],
}

#[derive(Clone, Debug)]
pub struct TopoFace {
    pub name: String,
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub n: V3,
    pub loops: Vec<Vec<i64>>,
}

/// `{ vertices, edges, faces, box }` (krn.topo) of a weld with shaped ends.
#[derive(Clone, Debug)]
pub struct Topo {
    pub vertices: Vec<V3>,
    pub edges: Vec<TopoEdge>,
    pub faces: Vec<TopoFace>,
    pub min: V3,
    pub max: V3,
}

impl Topo {
    pub fn json(&self) -> Value {
        let p3 = |a: V3| json!([crate::jv::num(a[0]), crate::jv::num(a[1]), crate::jv::num(a[2])]);
        json!({
            "vertices": self.vertices.iter().map(|v| p3(*v)).collect::<Vec<_>>(),
            "edges": self.edges.iter().map(|e| json!({"c": {"kind": "line", "p": p3(e.p), "d": p3(e.d)}, "t": [0, crate::jv::num(e.l)], "v": [e.v[0], e.v[1]]})).collect::<Vec<_>>(),
            "faces": self.faces.iter().map(|f| json!({"name": f.name, "s": {"kind": "plane", "o": p3(f.o), "x": p3(f.x), "y": p3(f.y), "n": p3(f.n)}, "out": 1, "loops": f.loops})).collect::<Vec<_>>(),
            "box": {"min": p3(self.min), "max": p3(self.max)},
        })
    }
}

/// One projection weld with ends that follow the sheets, as a closed solid of flat faces. `w`: a weld from
/// `place_projections` with `ends`. `name(tag, index)` names a face. → `None` when a sheet turns away inside the outline.
pub fn shaped_topo(w: &ProjWeld, size: &ProjSize, name: &dyn Fn(&str, usize) -> String) -> Option<Topo> {
    let ends = w.ends.as_ref()?;
    let Outlines { outer, hole } = outlines(size);
    let n_pts = outer.len();
    let rings: usize = match &hole {
        Some(_) => js::max(2.0, (RINGS * size.ring_width / (size.diameter / 2.0)).ceil()) as usize,
        None => RINGS as usize,
    };
    let y = cross(w.n, w.x);
    let mut vertices: Vec<V3> = Vec::new();
    let mut edges: Vec<TopoEdge> = Vec::new();
    let mut faces: Vec<TopoFace> = Vec::new();
    let mut seen: HashMap<String, (usize, usize)> = HashMap::new();
    let origin = w.at;
    let failed = std::cell::Cell::new(false);
    let point = |a: f64, b: f64, vertices: &mut Vec<V3>| -> [usize; 2] {
        let q = add(origin, add(mul(w.x, a), mul(y, b)));
        let lo = end_at(&ends.lo, q, w.n, 1.0, 0.0);
        let hi = end_at(&ends.hi, q, w.n, -1.0, w.gap);
        match (lo, hi) {
            (Some(lo), Some(hi)) if hi - lo > 1e-4 => {
                vertices.push(add(q, mul(w.n, lo)));
                vertices.push(add(q, mul(w.n, hi)));
                [vertices.len() - 2, vertices.len() - 1]
            }
            _ => {
                failed.set(true);
                [0, 0]
            }
        }
    };
    let mut grid: Vec<Vec<[usize; 2]>> = Vec::new();
    let middle = if hole.is_none() { Some(point(0.0, 0.0, &mut vertices)) } else { None };
    let k_start = if hole.is_some() { 0 } else { 1 };
    for k in k_start..=rings {
        let s = k as f64 / rings as f64;
        let mut row = Vec::with_capacity(n_pts);
        for (i, [a, b]) in outer.iter().enumerate() {
            let pt = match &hole {
                Some(h) => {
                    let hh = h.get(i)?;
                    point(hh[0] + s * (a - hh[0]), hh[1] + s * (b - hh[1]), &mut vertices)
                }
                None => point(s * a, s * b, &mut vertices),
            };
            row.push(pt);
        }
        grid.push(row);
        if failed.get() {
            return None;
        }
    }
    let mut edge = |a: usize, b: usize, vertices: &Vec<V3>, edges: &mut Vec<TopoEdge>| -> i64 {
        let key = if a < b { format!("{a}:{b}") } else { format!("{b}:{a}") };
        let (id, from) = match seen.get(&key) {
            Some(e) => *e,
            None => {
                let va = vertices.get(a).copied().unwrap_or([0.0; 3]);
                let vb = vertices.get(b).copied().unwrap_or([0.0; 3]);
                let d = sub(vb, va);
                let l = len(d);
                edges.push(TopoEdge { p: va, d: mul(d, 1.0 / l), l, v: [a, b] });
                let e = (edges.len(), a);
                seen.insert(key, e);
                e
            }
        };
        if from == a { id as i64 } else { -(id as i64) }
    };
    let mut flat = |ids: &[usize], tag: &str, vertices: &Vec<V3>, edges: &mut Vec<TopoEdge>, faces: &mut Vec<TopoFace>| {
        let p: Vec<V3> = ids.iter().map(|i| vertices.get(*i).copied().unwrap_or([0.0; 3])).collect();
        let (Some(o), Some(p1)) = (p.first().copied(), p.get(1).copied()) else { return };
        let x = norm(sub(p1, o));
        let mut m = [0.0; 3];
        for i in 1..p.len().saturating_sub(1) {
            m = add(m, cross(sub(p.get(i).copied().unwrap_or(o), o), sub(p.get(i + 1).copied().unwrap_or(o), o)));
        }
        let n = norm(m);
        let lp: Vec<i64> =
            ids.iter().enumerate().map(|(i, v)| edge(*v, ids.get((i + 1) % ids.len()).copied().unwrap_or(*v), vertices, edges)).collect();
        faces.push(TopoFace { name: name(tag, faces.len()), o, x, y: cross(n, x), n, loops: vec![lp] });
    };
    for (z, tag) in [(1usize, "end"), (0usize, "start")] {
        let mut tri = |a: usize, b: usize, c: usize, vertices: &Vec<V3>, edges: &mut Vec<TopoEdge>, faces: &mut Vec<TopoFace>| {
            if z == 1 { flat(&[a, b, c], tag, vertices, edges, faces) } else { flat(&[a, c, b], tag, vertices, edges, faces) }
        };
        for i in 0..n_pts {
            let j = (i + 1) % n_pts;
            if let Some(m) = &middle {
                tri(m[z], grid.first()?.get(i)?[z], grid.first()?.get(j)?[z], &vertices, &mut edges, &mut faces);
            }
            for k in 0..grid.len().saturating_sub(1) {
                let (r0, r1) = (grid.get(k)?, grid.get(k + 1)?);
                tri(r0.get(i)?[z], r1.get(i)?[z], r1.get(j)?[z], &vertices, &mut edges, &mut faces);
                tri(r0.get(i)?[z], r1.get(j)?[z], r0.get(j)?[z], &vertices, &mut edges, &mut faces);
            }
        }
    }
    let rim = grid.last()?;
    for i in 0..n_pts {
        let j = (i + 1) % n_pts;
        flat(&[rim.get(i)?[0], rim.get(j)?[0], rim.get(j)?[1], rim.get(i)?[1]], "side", &vertices, &mut edges, &mut faces);
        if hole.is_some() {
            let g0 = grid.first()?;
            flat(&[g0.get(i)?[0], g0.get(i)?[1], g0.get(j)?[1], g0.get(j)?[0]], "hole", &vertices, &mut edges, &mut faces);
        }
    }
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for p in &vertices {
        for k in 0..3 {
            min[k] = js::min(min[k], p[k]);
            max[k] = js::max(max[k], p[k]);
        }
    }
    Some(Topo { vertices, edges, faces, min, max })
}
