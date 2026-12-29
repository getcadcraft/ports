//! rim-round.js (0.17.0): fillets and chamfers on round rims, for the mesh kernel (MW.773).
//!
//! A rim is a full circle where a round wall (a cylinder) meets a flat face square to its axis: the mouth of a hole, the top of a round
//! boss, the foot of a boss, the bottom of a blind hole. In the radial plane (rho = distance from the axis, z = along the flat face's
//! outward normal, 0 on the face) the corner is at (R, 0). `uz`: which way the wall runs from the face (−1 below it, +1 above it);
//! `ur`: which side of the circle the flat face is (+1 outside, −1 inside). The tool is the corner region between the face, the wall
//! and the arc (or chamfer line), turned about the axis. A piece of a circle (MW.817) is built too when the edge carries on tangentially
//! at both ends: the section is then swept over the arc only.

use crate::vec::{self as v, V3};
use crate::{js, jv};
use serde_json::{Value, json};
use std::collections::HashMap;

fn p3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}
fn ty<'a>(f: Option<&'a Value>) -> &'a str {
    f.and_then(|f| f.get("type")).and_then(Value::as_str).unwrap_or("")
}

/// What `rimKind` answers: the rim is `ok`, or `why` it is not (`partial` | `faces`), with the plane and round faces for an arc.
#[derive(Clone, Debug, PartialEq)]
pub struct RimKind {
    pub ok: bool,
    pub why: Option<&'static str>,
    pub plane: Option<Value>,
    pub round: Option<Value>,
}
impl RimKind {
    pub fn to_json(&self) -> Value {
        let mut o = json!({"ok": self.ok});
        if let Some(w) = self.why {
            jv::set(&mut o, "why", w.into());
        }
        if let Some(p) = &self.plane {
            jv::set(&mut o, "plane", p.clone());
        }
        if let Some(r) = &self.round {
            jv::set(&mut o, "round", r.clone());
        }
        o
    }
}

/// `rimKind(e, fA, fB)`: is this edge a full circle between a flat face and a cylinder square to it? None when the edge is not round
/// at all.
pub fn rim_kind(e: &Value, fa: Option<&Value>, fb: Option<&Value>) -> Option<RimKind> {
    let et = ty(Some(e));
    if et != "circle" && et != "curve" {
        return None;
    }
    let plane = if ty(fa) == "plane" {
        fa
    } else if ty(fb) == "plane" {
        fb
    } else {
        None
    };
    let round = if ty(fa) == "cylinder" {
        fa
    } else if ty(fb) == "cylinder" {
        fb
    } else {
        None
    };
    let faces = RimKind { ok: false, why: Some("faces"), plane: None, round: None };
    let (Some(plane), Some(round)) = (plane, round) else { return Some(faces) };
    let circ = e.get("circ").filter(|c| jv::truthy(Some(c)));
    if et != "circle" || circ.is_none() {
        return Some(faces);
    }
    let circ = circ?;
    let (c, r) = (p3(circ.get("c")), jv::n(circ, "r"));
    let axis = round.get("axis")?;
    let (ao, ad) = (p3(axis.get("o")), p3(axis.get("d")));
    let rel = v::sub(c, ao);
    let off = v::sub(rel, v::mul(ad, v::dot(rel, ad)));
    let tol = 1e-4 * js::max(1.0, r);
    let (pn, po) = (p3(plane.get("n")), p3(plane.get("o")));
    if v::dot(pn, ad).abs() < 1.0 - 1e-7
        || v::len(off) > tol
        || v::dot(v::sub(c, po), pn).abs() > tol
        || (r - jv::n(round, "r")).abs() > tol
    {
        return Some(faces);
    }
    // closed: the edge starts where it ends (an arc does not)
    if v::len(v::sub(p3(e.get("a")), p3(e.get("b")))) > tol || !(jv::n(e, "len") > 4.0 * r) {
        return Some(RimKind { ok: false, why: Some("partial"), plane: Some(plane.clone()), round: Some(round.clone()) });
    }
    Some(RimKind { ok: true, why: None, plane: Some(plane.clone()), round: Some(round.clone()) })
}

/// The built body a rim is read from: `{ mesh: { positions, indices }, triFace, faces }`.
pub struct RimBody<'a> {
    pub positions: &'a [f64],
    pub indices: &'a [u32],
    pub tri_face: &'a [i32],
    pub faces: &'a [Value],
}

/// What `rimShape` returns.
#[derive(Clone, Debug, PartialEq)]
pub struct RimShape {
    pub r: f64,
    pub c: V3,
    pub n: V3,
    pub ur: f64,
    pub uz: f64,
    /// How far the round wall reaches from the flat face.
    pub wall: f64,
    /// How far the flat face reaches from the circle (side ur).
    pub room: f64,
    pub wall_face: i32,
    pub plane_face: i32,
    /// The direction of a corner of the wall's facets (for an arc: where it starts).
    pub phase: V3,
    /// An arc: the angles to sweep to (a piece of a circle), else None.
    pub angles: Option<Vec<f64>>,
}
impl RimShape {
    pub fn to_json(&self) -> Value {
        let mut o = json!({"R": jv::num(self.r), "c": jv::pt3(self.c), "n": jv::pt3(self.n), "ur": self.ur, "uz": self.uz, "wall": jv::num(self.wall), "room": jv::num(self.room),
            "wallFace": self.wall_face, "planeFace": self.plane_face, "phase": jv::pt3(self.phase)});
        if let Some(a) = &self.angles {
            jv::set(&mut o, "partial", Value::Bool(true));
            jv::set(&mut o, "angles", jv::nums(a));
        }
        o
    }
}

/// The sides on the border of a set of face pieces (used by one of their triangles only), in the order the JS's `Map` keeps them.
fn border(b: &RimBody, set: &[i32]) -> Vec<[V3; 2]> {
    let pt = |i: u32| {
        let k = i as usize * 3;
        [
            b.positions.get(k).copied().unwrap_or(f64::NAN),
            b.positions.get(k + 1).copied().unwrap_or(f64::NAN),
            b.positions.get(k + 2).copied().unwrap_or(f64::NAN),
        ]
    };
    let mut slot: HashMap<(u32, u32), usize> = HashMap::new();
    let mut list: Vec<Option<[V3; 2]>> = Vec::new();
    for t in 0..b.indices.len() / 3 {
        if !set.contains(&b.tri_face.get(t).copied().unwrap_or(-1)) {
            continue;
        }
        for q in 0..3 {
            let (u, w) = (b.indices[t * 3 + q], b.indices[t * 3 + (q + 1) % 3]);
            let k = if u < w { (u, w) } else { (w, u) };
            match slot.remove(&k) {
                Some(i) => list[i] = None,
                None => {
                    slot.insert(k, list.len());
                    list.push(Some([pt(u), pt(w)]));
                }
            }
        }
    }
    list.into_iter().flatten().collect()
}

/// `rimShape(B, e, rim, segments, partial)`: the corner at a rim, read from the built mesh; None when the faces cannot be read.
pub fn rim_shape(b: &RimBody, e: &Value, rim: &RimKind, segments: f64, partial: bool) -> Option<RimShape> {
    let circ = e.get("circ")?;
    let (c, r) = (p3(circ.get("c")), jv::n(circ, "r"));
    let plane = rim.plane.as_ref()?;
    let round = rim.round.as_ref()?;
    let n = p3(plane.get("n"));
    let nt = b.indices.len() / 3;
    let pt = |i: u32| {
        let k = i as usize * 3;
        [
            b.positions.get(k).copied().unwrap_or(f64::NAN),
            b.positions.get(k + 1).copied().unwrap_or(f64::NAN),
            b.positions.get(k + 2).copied().unwrap_or(f64::NAN),
        ]
    };
    let zt = 2e-5 * js::max(js::max(1.0, r), v::len(c));
    let rt = r * (1.0 - js::cos(std::f64::consts::PI / js::max(8.0, segments))) * 1.6 + zt;
    struct At {
        z: f64,
        rho: f64,
        w: V3,
    }
    let at = |p: V3| {
        let vv = v::sub(p, c);
        let z = v::dot(vv, n);
        let w = v::sub(vv, v::mul(n, z));
        At { z, rho: v::len(w), w }
    };
    let on_rim = |q: &At| q.z.abs() <= zt && (q.rho - r).abs() <= rt;
    let name_of = |fi: i32| if fi >= 0 { b.faces.get(fi as usize).map(|f| js::str_of(f.get("name"))) } else { None };
    // the face pieces (two faces can share a name) that have a side on the rim
    let touching = |name: &str| -> Vec<i32> {
        let mut out: Vec<i32> = Vec::new();
        for t in 0..nt {
            let fi = b.tri_face.get(t).copied().unwrap_or(-1);
            if fi < 0 || name_of(fi).as_deref() != Some(name) || out.contains(&fi) {
                continue;
            }
            if (0..3).filter(|&q| on_rim(&at(pt(b.indices[t * 3 + q])))).count() >= 2 {
                out.push(fi);
            }
        }
        out
    };
    let wall_set = touching(&js::str_of(round.get("name")));
    let plane_set = touching(&js::str_of(plane.get("name")));
    if wall_set.is_empty() || plane_set.is_empty() {
        return None;
    }
    // an arc (MW.817): where it starts and how far it turns about the flat face's normal, counter-clockwise
    struct Span {
        d0: V3,
        sweep: f64,
    }
    let turn = |from: V3, to: V3| {
        let x = js::atan2(v::dot(v::cross(from, to), n), v::dot(from, to));
        if x < 0.0 { x + 2.0 * std::f64::consts::PI } else { x }
    };
    let mut span: Option<Span> = None;
    if partial {
        let dir = |p: V3| v::norm(at(p).w);
        let (mut d0, mut d1) = (dir(p3(e.get("a"))), dir(p3(e.get("b"))));
        if turn(d0, dir(p3(e.get("at")))) > turn(d0, d1) {
            std::mem::swap(&mut d0, &mut d1);
        }
        span = Some(Span { d0, sweep: turn(d0, d1) });
    }
    let of = |sp: &Span, w: V3| {
        let x = turn(sp.d0, v::norm(w));
        if x > 2.0 * std::f64::consts::PI - 1e-3 { 0.0 } else { x }
    };
    let (mut zsum, mut facing, mut phase, mut best): (f64, f64, Option<V3>, f64) = (0.0, 0.0, None, -1.0);
    for t in 0..nt {
        if !wall_set.contains(&b.tri_face.get(t).copied().unwrap_or(-1)) {
            continue;
        }
        let ps = [pt(b.indices[t * 3]), pt(b.indices[t * 3 + 1]), pt(b.indices[t * 3 + 2])];
        let qs = [at(ps[0]), at(ps[1]), at(ps[2])];
        let cr = v::cross(v::sub(ps[1], ps[0]), v::sub(ps[2], ps[0]));
        for q in &qs {
            zsum += q.z;
            if on_rim(q) && q.rho > best {
                best = q.rho;
                phase = Some(v::norm(q.w));
            }
        }
        facing += v::dot(cr, at(v::mul(v::add(v::add(ps[0], ps[1]), ps[2]), 1.0 / 3.0)).w);
    }
    let phase = phase?;
    if facing == 0.0 || zsum == 0.0 || facing.is_nan() || zsum.is_nan() {
        return None;
    }
    let uz = if zsum > 0.0 { 1.0 } else { -1.0 };
    let sigma = if facing > 0.0 { 1.0 } else { -1.0 };
    let ur = sigma * uz;
    // the wall: the nearest thing that ends or interrupts it, away from the rim
    let mut wall = f64::INFINITY;
    for seg in border(b, &wall_set) {
        for p in seg {
            let q = at(p);
            if q.z.abs() > zt {
                wall = js::min(wall, uz * q.z);
            }
        }
    }
    // the flat face: the nearest other boundary, seen from the circle
    let mut room = if ur < 0.0 { r } else { f64::INFINITY };
    // (an arc of a run goes over a hole or notch as its straight pieces do: only the faces' reach and the radius limit it)
    let sides = if span.is_some() { Vec::new() } else { border(b, &plane_set) };
    for [a, bb] in sides {
        let (qa, qb) = (at(a), at(bb));
        if on_rim(&qa) && on_rim(&qb) {
            continue;
        }
        if ur < 0.0 {
            for q in [&qa, &qb] {
                if q.rho < r - rt {
                    room = js::min(room, r - q.rho);
                }
            }
            continue;
        }
        if qa.rho < r - rt && qb.rho < r - rt {
            continue;
        }
        let d = v::sub(qb.w, qa.w);
        let l2 = v::dot(d, d);
        let k = if l2 > 0.0 { js::max(0.0, js::min(1.0, -v::dot(qa.w, d) / l2)) } else { 0.0 };
        room = js::min(room, v::len(v::add(qa.w, v::mul(d, k))) - r);
    }
    let mut out =
        RimShape { r, c, n, ur, uz, wall, room: js::max(0.0, room), wall_face: wall_set[0], plane_face: plane_set[0], phase, angles: None };
    let Some(sp) = span else { return Some(out) };
    out.wall = 0.0;
    for seg in border(b, &wall_set) {
        for p in seg {
            out.wall = js::max(out.wall, uz * at(p).z);
        }
    }
    // the sweep stops on the corners of the wall's facets, so tool and wall line up
    let mut angles = vec![0.0, sp.sweep];
    for t in 0..nt {
        if !wall_set.contains(&b.tri_face.get(t).copied().unwrap_or(-1)) {
            continue;
        }
        for k in 0..3 {
            let q = at(pt(b.indices[t * 3 + k]));
            if on_rim(&q) {
                let x = of(&sp, q.w);
                if x < sp.sweep {
                    angles.push(x);
                }
            }
        }
    }
    angles.sort_by(|x, y| (x - y).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    let kept: Vec<f64> = (0..angles.len())
        .filter(|&i| i == 0 || (angles[i] - angles[i - 1] > 1e-3 && (sp.sweep - angles[i] > 1e-3 || angles[i] == sp.sweep)))
        .map(|i| angles[i])
        .collect();
    out.phase = sp.d0;
    out.angles = Some(kept);
    Some(out)
}

/// The geometry `sweptSection` returns: float32 points (flat) and triangle corners.
#[derive(Clone, Debug, PartialEq)]
pub struct Swept {
    pub vert_properties: Vec<f32>,
    pub tri_verts: Vec<u32>,
}

/// `sweptSection(sh, section, triangulate)`: the section swept over an arc: a closed solid's points and triangles (x = `sh.phase`,
/// z = `sh.n`, about `sh.c`). `triangulate` cuts the section's two end faces.
pub fn swept_section(sh: &RimShape, section: &[[f64; 2]], triangulate: &dyn Fn(&[Vec<[f64; 2]>]) -> Vec<[usize; 3]>) -> Swept {
    let lp: Vec<[f64; 2]> = section.iter().map(|p| [js::max(0.0, p[0]), p[1]]).collect();
    let m = lp.len();
    let y = v::cross(sh.n, sh.phase);
    let angles = sh.angles.clone().unwrap_or_default();
    let mut verts: Vec<f32> = Vec::new();
    let mut tris: Vec<u32> = Vec::new();
    for &a in &angles {
        for &[rho, z] in &lp {
            let p = v::add(sh.c, v::add(v::add(v::mul(sh.phase, rho * js::cos(a)), v::mul(y, rho * js::sin(a))), v::mul(sh.n, z)));
            verts.extend(p.iter().map(|x| *x as f32));
        }
    }
    let last = angles.len().saturating_sub(1) * m;
    // the section runs counter-clockwise in (rho, z), and turning goes from rho into y: these windings face outward
    let mut s = 0;
    while s < last {
        for i in 0..m {
            let j = (i + 1) % m;
            tris.extend([s + i, s + m + j, s + j, s + i, s + m + i, s + m + j].map(|x| x as u32));
        }
        s += m;
    }
    for [a, b, c] in triangulate(std::slice::from_ref(&lp)) {
        tris.extend([a as u32, b as u32, c as u32]);
        tris.extend([(last + a) as u32, (last + c) as u32, (last + b) as u32]);
    }
    Swept { vert_properties: verts, tri_verts: tris }
}

/// `rimSection(sh, ds, dw, arc, segments)`: the corner section in (rho, z): `ds` back along the flat face, `dw` along the wall, `arc`
/// points between them. It reaches a little past both faces so the boolean never meets them face to face.
pub fn rim_section(sh: &RimShape, ds: f64, dw: f64, arc: &[[f64; 2]], segments: f64) -> Vec<[f64; 2]> {
    let (r, ur, uz) = (sh.r, sh.ur, sh.uz);
    let pad = r * (1.0 - js::cos(std::f64::consts::PI / js::max(8.0, segments))) * 1.5 + 0.01 * js::min(ds, dw);
    let eps = 0.01 * js::min(ds, dw);
    let mut out: Vec<[f64; 2]> = vec![[js::max(0.0, r - ur * pad), -uz * eps], [r + ur * ds, -uz * eps], [r + ur * ds, 0.0]];
    out.extend_from_slice(arc);
    out.push([r, uz * dw]);
    out.push([js::max(0.0, r - ur * pad), uz * dw]);
    let mut area = 0.0;
    for i in 0..out.len() {
        let (a, b) = (out[i], out[(i + 1) % out.len()]);
        area += a[0] * b[1] - b[0] * a[1];
    }
    if area < 0.0 {
        out.reverse();
    }
    out
}

/// `rimArc(sh, s, segments)`: the quarter circle of radius `s` between the two tangent points, in (rho, z), from the face to the wall
/// (ends left out).
pub fn rim_arc(sh: &RimShape, s: f64, segments: f64) -> Vec<[f64; 2]> {
    let n = js::max(2.0, f64::ceil(js::max(8.0, segments) / 4.0)) as usize;
    let (cr, cz) = (sh.r + sh.ur * s, sh.uz * s);
    (1..n)
        .map(|i| {
            let a = (std::f64::consts::PI / 2.0) * i as f64 / n as f64;
            [cr - sh.ur * s * js::sin(a), cz - sh.uz * s * js::cos(a)]
        })
        .collect()
}
