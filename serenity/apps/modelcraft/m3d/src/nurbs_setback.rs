//! nurbs/setback.js — cc-nurbs (MW.1330): a SET-BACK corner where three rounded (or bevelled) edges of three flat faces meet. Ported from
//! `modelcraft-v0.17.0/app/nurbs/setback.js`: `analyse` (the corners of the picked edges), `plan` (the lengths checked), `apply` (the
//! rounds cut at their planes, the flat faces trimmed along the face curves, the opening filled with six degree-11 patches or a
//! sphere octant or one flat face, an inside corner built directly) and the helpers `pairKey`, `flatNormal`, `frame`, `touch`,
//! `axisOffset`, `crossing`, `hidden`, `endPoint`, `limits`, `bern`, `bez`, `bezD`, `raise`, `splitHalf`, `fitBez`, `patchSurface`,
//! `solvePatch`, `fill`, `measure`, `bestFill`, `onePlane`, `sphereOctant`, `strip`, `segDist`, `onFace`, `springPoints`, `swap`,
//! `buildInside`, `clipV`, `bite`.
//!
//! A surface is "the same surface" as another when it is equal by value (the JS compares object identity).

use std::collections::HashMap;

use crate::js;
use crate::nurbs_blend as nb;
use crate::nurbs_blend_prep::{add, cross, dist, dot, len, lerp, mul, norm, sew_faces_of, sub};
use crate::nurbs_construct as k;
use crate::nurbs_curve as c;
use crate::nurbs_doc::{Doc, Item as DocItem, SolidRec};
use crate::nurbs_solid as so;
use crate::nurbs_solid::SewOpts;
use crate::nurbs_surface::{self as s, Surface};
use crate::nurbs_trim::{self as t, Fail, FailVar};
use crate::nurbs_vec as v;

type P3 = [f64; 3];
type R<T> = Result<T, Fail>;
type Uv = [f64; 2];
const DEG: f64 = 180.0 / std::f64::consts::PI;
/// The patches' degree.
pub const N: usize = 11;

fn r4(x: f64) -> f64 {
    js::round(x * 1e4) / 1e4
}
fn txt(x: &str) -> FailVar {
    FailVar::Text(x.to_string())
}
fn nm_of(name: &str, id: &str) -> String {
    if name.is_empty() { id.to_string() } else { name.to_string() }
}
fn f<T>(code: &'static str, vars: Vec<(&'static str, FailVar)>) -> R<T> {
    Err(Fail::with(code, vars))
}
fn kf(e: &'static str) -> Fail {
    Fail::new(e)
}

/// `pairKey(a, b)`: the two face ids sorted and joined.
pub fn pair_key(a: &str, b: &str) -> String {
    let mut l = [a, b];
    l.sort_unstable_by(|x, y| js_cmp(x, y));
    l.join("|")
}
/// JS's default sort compares UTF-16 code units.
fn js_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

/// One picked edge at a corner.
#[derive(Clone, Debug)]
pub struct Edge {
    pub a: String,
    pub b: String,
    pub ia: usize,
    pub ib: usize,
    pub r: f64,
    pub ends: [(u32, P3); 2],
    pub l: f64,
    pub convex: bool,
    pub flat: bool,
    pub straight: bool,
    pub far: P3,
    pub far_corner: Option<String>,
    pub far_use: f64,
    pub mitre: f64,
    pub least: f64,
    pub def: f64,
    pub most: f64,
}

/// A corner of the picked edges.
#[derive(Clone, Debug)]
pub struct Corner {
    pub point: P3,
    pub faces: Vec<String>,
    pub edges: Vec<Edge>,
    pub size: f64,
    pub why: Option<String>,
    pub chamfer: bool,
    pub key: String,
    pub d: [P3; 3],
    pub face_ids: [String; 3],
    pub m: [P3; 3],
    pub convex: bool,
    pub angle: Option<f64>,
    pub sphereable: bool,
}

/// What `analyse` returns.
#[derive(Clone, Debug)]
pub struct Analysis {
    pub corners: Vec<Corner>,
    /// `(id, name)` of the solid's faces.
    pub faces: Vec<(String, String)>,
    pub size: f64,
}

fn pos_of(sw: &so::Sew, vi: u32) -> P3 {
    let i = vi as usize * 3;
    [
        sw.positions.get(i).copied().unwrap_or(0.0),
        sw.positions.get(i + 1).copied().unwrap_or(0.0),
        sw.positions.get(i + 2).copied().unwrap_or(0.0),
    ]
}

fn mid_uv(sf: &Surface) -> (f64, f64) {
    let (a, b) = s::domain_u(sf);
    let (cc, d) = s::domain_v(sf);
    ((a + b) / 2.0, (cc + d) / 2.0)
}

/// The outward unit normal of a flat face (from the sewn mesh, which is oriented outward), or `None` when the face is not flat.
fn flat_normal(faces: &[&DocItem], sw: &so::Sew, fi: usize, size: f64) -> Option<P3> {
    let sf = faces[fi].surface()?;
    let (mu, mv) = mid_uv(sf);
    let n = s::normal(sf, mu, mv);
    let p0 = sf.cvs[0][0];
    if !sf.cvs.iter().all(|row| row.iter().all(|q| dot(sub(*q, p0), n).abs() <= 1e-7 * size)) {
        return None;
    }
    let mut sum = 0.0;
    for tt in 0..sw.triangles {
        if sw.tri_face[tt] as usize != fi {
            continue;
        }
        let p: Vec<P3> = (0..3).map(|j| pos_of(sw, sw.tris[tt * 3 + j])).collect();
        sum += dot(cross(sub(p[1], p[0]), sub(p[2], p[0])), n);
    }
    Some(if sum >= 0.0 { n } else { mul(n, -1.0) })
}

/// `analyse(doc, solidId, edges, { chamfer, tol })`: the corners of the picked edges: every point where picked edges end two or more
/// at a time. `edges` = `(a, b, r)` (face ids; r the radius, or the bevel distance with `chamfer`). A corner that cannot be set back
/// says why in `why` (two, four, mixed, curved, angle).
pub fn analyse(doc: &Doc, solid_id: &str, edges: &[(String, String, f64)], chamfer: bool, tol: f64) -> R<Analysis> {
    let faces = so::faces_of(doc, solid_id)?;
    let sol = so::solid(doc, solid_id).ok_or_else(|| Fail::with("nurbs.err.no_solid", vec![("id", txt(solid_id))]))?;
    let sw = so::sew(&sew_faces_of(&faces), &SewOpts { tol, ..SewOpts::default() })?;
    if !sw.closed {
        return f(
            "nurbs.err.solid_open",
            vec![
                ("name", txt(&nm_of(&sol.name, &sol.id))),
                ("edges", FailVar::Num((sw.open_edges + sw.non_manifold) as f64)),
                ("gap", FailVar::Num(r4(sw.gap))),
                ("tol", FailVar::Num(tol)),
            ],
        );
    }
    let pos = |vi: u32| pos_of(&sw, vi);
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for ch in sw.positions.as_chunks::<3>().0.iter() {
        for kk in 0..3 {
            lo[kk] = js::min(lo[kk], ch[kk]);
            hi[kk] = js::max(hi[kk], ch[kk]);
        }
    }
    let size = js::max(1e-9, dist(lo, hi));
    let eps = 1e-6 * size;
    let mut found: Vec<Edge> = Vec::new();
    for (ea, eb, er) in edges {
        let (Some(ia), Some(ib)) = (faces.iter().position(|x| x.id == *ea), faces.iter().position(|x| x.id == *eb)) else { continue };
        if ia == ib {
            continue;
        }
        let ch = nb::edge_chains(&sw.tris, &sw.tri_face, sw.triangles, ia, ib);
        if ch.len() != 1 || ch[0].closed {
            continue;
        }
        let segs = &ch[0].segs;
        let (v0, v1) = (segs[0].a, segs[segs.len() - 1].b);
        let (p0, p1) = (pos(v0), pos(v1));
        let mid = &segs[segs.len() / 2];
        let nbn = flat_normal(&faces, &sw, ib, size);
        let nan = flat_normal(&faces, &sw, ia, size);
        let convex = match nbn {
            Some(n) => dot(sub(pos(mid.third), lerp(pos(mid.a), pos(mid.b), 0.5)), n) < 0.0,
            None => true,
        };
        let l = dist(p0, p1);
        let dir = norm(sub(p1, p0));
        found.push(Edge {
            a: ea.clone(),
            b: eb.clone(),
            ia,
            ib,
            r: *er,
            ends: [(v0, p0), (v1, p1)],
            l,
            convex,
            flat: nan.is_some() && nbn.is_some(),
            straight: segs.iter().all(|sg| len(cross(sub(pos(sg.a), p0), dir)) <= eps),
            far: [0.0; 3],
            far_corner: None,
            far_use: 0.0,
            mitre: 0.0,
            least: 0.0,
            def: 0.0,
            most: 0.0,
        });
    }
    struct Group {
        p: P3,
        list: Vec<(usize, usize)>,
    }
    let mut groups: Vec<Group> = Vec::new();
    for (i, e) in found.iter().enumerate() {
        for (kk, q) in e.ends.iter().enumerate() {
            match groups.iter_mut().find(|x| dist(x.p, q.1) <= eps) {
                Some(g) => g.list.push((i, kk)),
                None => groups.push(Group { p: q.1, list: vec![(i, kk)] }),
            }
        }
    }
    let mut corners: Vec<Corner> = Vec::new();
    for g in &groups {
        if g.list.len() < 2 {
            continue;
        }
        let mut near: Vec<usize> = Vec::new();
        for tt in 0..sw.triangles {
            for j in 0..3 {
                if dist(pos(sw.tris[tt * 3 + j]), g.p) <= eps {
                    let fc = sw.tri_face[tt] as usize;
                    if !near.contains(&fc) {
                        near.push(fc);
                    }
                }
            }
        }
        let es: Vec<Edge> = g.list.iter().map(|(i, kk)| Edge { far: found[*i].ends[1 - *kk].1, ..found[*i].clone() }).collect();
        let mut fids: Vec<String> = near.iter().map(|i| faces[*i].id.clone()).collect();
        fids.sort_unstable_by(|a, b| js_cmp(a, b));
        let mut cr = Corner {
            point: g.p,
            key: fids.join("|"),
            faces: fids,
            edges: es,
            size,
            why: None,
            chamfer,
            d: [[0.0; 3]; 3],
            face_ids: [String::new(), String::new(), String::new()],
            m: [[0.0; 3]; 3],
            convex: true,
            angle: None,
            sphereable: false,
        };
        if near.len() > 3 || cr.edges.len() > 3 {
            cr.why = Some("four".into());
        } else if cr.edges.len() < 3 {
            cr.why = Some("two".into());
        } else if !cr.edges.iter().all(|e| e.flat && e.straight) {
            cr.why = Some("curved".into());
        } else if !cr.edges.iter().all(|e| e.convex == cr.edges[0].convex) {
            cr.why = Some("mixed".into());
        } else {
            frame(&mut cr);
        }
        corners.push(cr);
    }
    // what each edge leaves room for at its other end
    let snapshot = corners.clone();
    for (ci, cr) in corners.iter_mut().enumerate() {
        for e in cr.edges.iter_mut() {
            let other = snapshot.iter().enumerate().find(|(oi, o)| *oi != ci && dist(o.point, e.far) <= eps).map(|x| x.1);
            e.far_corner = other.map(|o| o.key.clone());
            e.far_use = match other {
                Some(o) => o.edges.iter().filter(|x| pair_key(&x.a, &x.b) != pair_key(&e.a, &e.b)).fold(0.0, |m, x| js::max(m, x.r)),
                None => 0.0,
            };
        }
    }
    for cr in corners.iter_mut() {
        if cr.why.is_none() {
            limits(cr);
        }
    }
    Ok(Analysis { corners, faces: faces.iter().map(|x| (x.id.clone(), x.name.clone())).collect(), size })
}

/// The corner's own directions: d (edges from P), m (each face's normal towards the other edge), angles.
fn frame(cr: &mut Corner) {
    let p = cr.point;
    for (i, e) in cr.edges.iter().enumerate().take(3) {
        cr.d[i] = norm(sub(e.far, p));
    }
    for kk in 0..3 {
        let on_k = [cr.edges[kk].a.clone(), cr.edges[kk].b.clone()];
        if let Some(id) = cr.faces.iter().find(|x| !on_k.contains(x)) {
            cr.face_ids[kk] = id.clone();
        }
    }
    for kk in 0..3 {
        let rest: Vec<usize> = (0..3).filter(|x| *x != kk).collect();
        let mut m = norm(cross(cr.d[rest[0]], cr.d[rest[1]]));
        if dot(m, cr.d[kk]) < 0.0 {
            m = mul(m, -1.0);
        }
        cr.m[kk] = m;
    }
    cr.convex = cr.edges[0].convex;
    for (j, kk) in [(0, 1), (1, 2), (0, 2)] {
        let angle = 180.0 - js::max(-1.0, js::min(1.0, dot(cr.m[j], cr.m[kk]))).acos() * DEG;
        if angle < 30.0 - 1e-6 || angle > 150.0 + 1e-6 {
            cr.why = Some("angle".into());
            cr.angle = Some(r4(angle));
        }
    }
}

/// `axisOffset(c, i)`: the round's centre line: P + o + t d_i with o square to the edge and r away from both of its faces.
fn axis_offset(cr: &Corner, i: usize) -> P3 {
    let rest: Vec<usize> = (0..3).filter(|x| *x != i).collect();
    let r = cr.edges[i].r;
    let a: Vec<Vec<f64>> = vec![cr.m[rest[0]].to_vec(), cr.m[rest[1]].to_vec(), cr.d[i].to_vec()];
    match v::solve(&a, &[vec![r], vec![r], vec![0.0]]) {
        Some(x) => [x[0][0], x[1][0], x[2][0]],
        None => [f64::NAN; 3],
    }
}

/// `touch(c, i, k)`: the touch line of edge i on face k: a point of it beside P (its direction is d_i).
fn touch(cr: &Corner, i: usize, kk: usize) -> P3 {
    let e = &cr.edges[i];
    if cr.chamfer {
        let j = (0..3).find(|x| *x != i && *x != kk).unwrap_or(0);
        let w = norm(sub(cr.d[j], mul(cr.d[i], dot(cr.d[j], cr.d[i]))));
        return add(cr.point, mul(w, e.r));
    }
    add(cr.point, sub(axis_offset(cr, i), mul(cr.m[kk], e.r)))
}

/// Where the touch lines of the two edges of face k cross.
struct Crossing {
    i: usize,
    j: usize,
    x: P3,
    t: [f64; 3],
}
fn crossing(cr: &Corner, kk: usize) -> Crossing {
    let rest: Vec<usize> = (0..3).filter(|x| *x != kk).collect();
    let (i, j) = (rest[0], rest[1]);
    let a = touch(cr, i, kk);
    let b = touch(cr, j, kk);
    let (d, e) = (cr.d[i], cr.d[j]);
    let w = sub(b, a);
    let de = dot(d, e);
    let det = 1.0 - de * de;
    let tt = (dot(w, d) - de * dot(w, e)) / det;
    let u = (de * dot(w, d) - dot(w, e)) / det;
    let mut t3 = [0.0; 3];
    t3[i] = tt;
    t3[j] = u;
    Crossing { i, j, x: add(a, mul(d, tt)), t: t3 }
}

/// Is a point of round i's end section cut away (convex) or covered (concave) by round j?
fn hidden(cr: &Corner, j: usize, p: P3) -> bool {
    let rest: Vec<usize> = (0..3).filter(|x| *x != j).collect();
    let (ff, g) = (rest[0], rest[1]);
    let r = cr.edges[j].r;
    let q = sub(p, cr.point);
    let o = axis_offset(cr, j);
    let rad = sub(q, o);
    let across = sub(rad, mul(cr.d[j], dot(rad, cr.d[j])));
    let (h1, h2) = (dot(q, cr.m[ff]), dot(q, cr.m[g]));
    h1 < r - 1e-9 * r && h2 < r - 1e-9 * r && len(across) > r * (1.0 + 1e-9)
}

/// Point t (0 = on face j0, 1 = on face j1) of the end section of round i at distance s along its edge.
fn end_point(cr: &Corner, i: usize, sd: f64, tt: f64) -> P3 {
    let rest: Vec<usize> = (0..3).filter(|x| *x != i).collect();
    let (j, kk) = (rest[0], rest[1]);
    if cr.chamfer {
        return add(lerp(touch(cr, i, j), touch(cr, i, kk), tt), mul(cr.d[i], sd));
    }
    let u0 = mul(cr.m[j], -1.0);
    let u1 = mul(cr.m[kk], -1.0);
    let ang = v::angle(&u0, &u1);
    let sn = ang.sin();
    let u = add(mul(u0, ((1.0 - tt) * ang).sin() / sn), mul(u1, (tt * ang).sin() / sn));
    add(cr.point, add(axis_offset(cr, i), add(mul(cr.d[i], sd), mul(u, cr.edges[i].r))))
}

/// Each edge's least set-back, default, sphere distance.
fn limits(cr: &mut Corner) {
    let cross_ = [crossing(cr, 0), crossing(cr, 1), crossing(cr, 2)];
    let r_max = cr.edges.iter().fold(f64::NEG_INFINITY, |m, e| js::max(m, e.r));
    for i in 0..3 {
        let x = (0..3).filter(|kk| *kk != i).fold(f64::NEG_INFINITY, |m, kk| js::max(m, cross_[kk].t[i]));
        let (e_r, e_l) = (cr.edges[i].r, cr.edges[i].l);
        let mut least = x + 0.1 * e_r;
        let clear = |sd: f64| -> bool {
            if cr.chamfer {
                return true;
            }
            for q in 0..=16 {
                let p = end_point(cr, i, sd, q as f64 / 16.0);
                if (0..3).any(|j| j != i && hidden(cr, j, p)) {
                    return false;
                }
            }
            true
        };
        if !clear(least) {
            let (mut a, mut b) = (least, js::max(e_l, least * 4.0));
            for _ in 0..40 {
                let m = (a + b) / 2.0;
                if clear(m) {
                    b = m;
                } else {
                    a = m;
                }
            }
            least = b + 0.02 * e_r;
        }
        let e = &mut cr.edges[i];
        e.mitre = x;
        e.least = (least * 100.0 - 1e-6).ceil() / 100.0;
        e.def = js::max(e.least, ((e_r + r_max) * 100.0 - 1e-6).ceil() / 100.0);
        e.most = e_l - e.far_use;
    }
    let square = [(0, 1), (1, 2), (0, 2)].iter().all(|(j, kk)| dot(cr.m[*j], cr.m[*kk]).abs() < 1e-9);
    cr.sphereable = !cr.chamfer && square && cr.edges.iter().all(|e| (e.r - cr.edges[0].r).abs() <= 1e-9 * e.r);
}

/// What the caller wants at a corner: a distance for every edge, or one per edge (by `pairKey`).
#[derive(Clone, Debug, Default)]
pub struct Want {
    pub distance: Option<f64>,
    pub each: Vec<(String, f64)>,
}

/// What `plan` returns.
#[derive(Clone, Debug)]
pub struct Plan {
    pub s: [f64; 3],
    pub sphere: bool,
}

/// `plan(c, want, names, farSet)`: the set-back lengths of one corner, checked. `far_set(edge)` = the set-back already asked for at the
/// other end of an edge.
pub fn plan(cr: &Corner, want: &Want, names: &dyn Fn(&str) -> String, far_set: &dyn Fn(&Edge) -> Option<f64>) -> R<Plan> {
    let nm = cr.faces.iter().map(|x| names(x)).collect::<Vec<_>>().join(", ");
    if let Some(why) = &cr.why {
        let code: &'static str = match why.as_str() {
            "four" => "nurbs.err.setback_four",
            "two" => "nurbs.err.setback_two",
            "curved" => "nurbs.err.setback_curved",
            "mixed" => "nurbs.err.setback_mixed",
            _ => "nurbs.err.setback_angle",
        };
        let mut vars = vec![("name", txt(&nm))];
        if let Some(a) = cr.angle {
            vars.push(("angle", FailVar::Num(a)));
        }
        return f(code, vars);
    }
    let mut sv = [0.0; 3];
    for (i, e) in cr.edges.iter().enumerate().take(3) {
        let key = pair_key(&e.a, &e.b);
        let x = want.each.iter().find(|q| q.0 == key).map(|q| q.1);
        let val = x.or(want.distance).unwrap_or(e.def);
        if !val.is_finite() || val < 0.0 {
            return f("nurbs.err.setback_value", vec![("name", txt(&nm))]);
        }
        sv[i] = val;
    }
    if cr.sphereable && (sv.iter().all(|x| *x == 0.0) || sv.iter().enumerate().all(|(i, x)| (x - cr.edges[i].r).abs() <= 1e-9 * x)) {
        return Ok(Plan { s: sv, sphere: true });
    }
    for (i, e) in cr.edges.iter().enumerate().take(3) {
        let far = far_set(e);
        let most = match far {
            None => e.most,
            Some(x) => e.l - x,
        };
        let max = ((most - 0.001 * e.l) * 100.0).floor() / 100.0;
        let en = format!("{}, {}", names(&e.a), names(&e.b));
        if e.least > max {
            return f(
                "nurbs.err.setback_room",
                vec![("name", txt(&en)), ("least", FailVar::Num(e.least)), ("max", FailVar::Num(js::max(0.0, max)))],
            );
        }
        if sv[i] < e.least - 1e-9 {
            return f("nurbs.err.setback_least", vec![("name", txt(&en)), ("least", FailVar::Num(e.least))]);
        }
        if sv[i] > max + 1e-9 {
            return f("nurbs.err.setback_long", vec![("name", txt(&en)), ("max", FailVar::Num(max))]);
        }
    }
    Ok(Plan { s: sv, sphere: false })
}

// ------------------------------------------------------------------------------------------------ curves and patches

/// `bern(n, t)`: the Bernstein basis.
pub fn bern(n: usize, tt: f64) -> Vec<f64> {
    let mut b = vec![0.0; n + 1];
    b[0] = 1.0;
    for j in 1..=n {
        let mut prev = 0.0;
        for kk in 0..j {
            let x = b[kk];
            b[kk] = prev + (1.0 - tt) * x;
            prev = tt * x;
        }
        b[j] = prev;
    }
    b
}
/// `bez(Q, t)`: a Bézier point.
pub fn bez(q: &[P3], tt: f64) -> P3 {
    let b = bern(q.len() - 1, tt);
    [0, 1, 2].map(|kk| q.iter().enumerate().fold(0.0, |x, (i, p)| x + p[kk] * b[i]))
}
/// `bezD(Q, t)`: a Bézier derivative.
pub fn bez_d(q: &[P3], tt: f64) -> P3 {
    let d: Vec<P3> = q.windows(2).map(|w| sub(w[1], w[0])).collect();
    mul(bez(&d, tt), (q.len() - 1) as f64)
}
/// `raise(Q, n)`: degree elevation to n.
pub fn raise(q: &[P3], n: usize) -> Vec<P3> {
    let mut cc = q.to_vec();
    while cc.len() - 1 < n {
        let m = cc.len();
        cc = (0..=m)
            .map(|i| {
                if i == 0 {
                    cc[0]
                } else if i == m {
                    cc[m - 1]
                } else {
                    lerp(cc[i], cc[i - 1], i as f64 / m as f64)
                }
            })
            .collect();
    }
    cc
}
/// `splitHalf(Q)`: de Casteljau at the middle.
pub fn split_half(q: &[P3]) -> (Vec<P3>, Vec<P3>) {
    let (mut left, mut right) = (Vec::new(), Vec::new());
    let mut cc = q.to_vec();
    while !cc.is_empty() {
        left.push(cc[0]);
        right.insert(0, cc[cc.len() - 1]);
        cc = cc[1..].iter().enumerate().map(|(i, p)| lerp(cc[i], *p, 0.5)).collect();
    }
    (left, right)
}

/// `fitBez(f)`: a degree N Bézier with the given ends through f(t), t in 0..1 (least squares at 48 places).
fn fit_bez(fun: &dyn Fn(f64) -> P3) -> R<Vec<P3>> {
    let (a, b) = (fun(0.0), fun(1.0));
    let mut m = vec![vec![0.0; N - 1]; N - 1];
    let mut r = vec![vec![0.0; 3]; N - 1];
    for sd in 1..48 {
        let tt = sd as f64 / 48.0;
        let w = bern(N, tt);
        let p = fun(tt);
        let rest = [0, 1, 2].map(|kk| p[kk] - w[0] * a[kk] - w[N] * b[kk]);
        for i in 1..N {
            for j in 1..N {
                m[i - 1][j - 1] += w[i] * w[j];
            }
            for kk in 0..3 {
                r[i - 1][kk] += w[i] * rest[kk];
            }
        }
    }
    let x = v::solve(&m, &r).ok_or_else(|| kf("nurbs.err.setback_fill"))?;
    let mut out = vec![a];
    out.extend(x.iter().map(|row| [row[0], row[1], row[2]]));
    out.push(b);
    Ok(out)
}

fn patch_surface(g: &[Vec<P3>]) -> Surface {
    let mut kn = vec![0.0; N + 1];
    kn.extend(vec![1.0; N + 1]);
    Surface { deg_u: N, deg_v: N, knots_u: kn.clone(), knots_v: kn, cvs: g.to_vec(), w: None }
}

/// A solved four-sided face.
#[derive(Clone, Debug)]
pub struct PatchOut {
    pub surface: Surface,
    pub energy: f64,
    pub i: usize,
    pub k: usize,
}

type NormalFn<'a> = Option<&'a dyn Fn(f64) -> P3>;

/// `solvePatch(v0, u1, v1, u0, normals)`: one four-sided face: sides v0 (u), u1 (v), v1 (u), u0 (v) as degree N control rows, and the
/// normal wanted along each side (or none: position only). `normals` = [u0, u1, v0, v1].
fn solve_patch(v0: &[P3], u1: &[P3], v1: &[P3], u0: &[P3], normals: [NormalFn; 4]) -> R<(Vec<Vec<P3>>, Surface, f64)> {
    let mut g: Vec<Vec<P3>> = vec![vec![[0.0; 3]; N + 1]; N + 1];
    for i in 0..=N {
        g[i][0] = v0[i];
        g[i][N] = v1[i];
    }
    for j in 0..=N {
        g[0][j] = u0[j];
        g[N][j] = u1[j];
    }
    let inner = N - 1;
    let n = inner * inner * 3;
    let mut mm = vec![vec![0.0; n]; n];
    let mut rr = vec![vec![0.0; 1]; n];
    let id = |i: usize, j: usize| -> Option<usize> {
        if i > 0 && i < N && j > 0 && j < N { Some(((i - 1) * inner + (j - 1)) * 3) } else { None }
    };
    let mut addq = |terms: &[(usize, usize, f64)], dir: P3, w: f64, g: &Vec<Vec<P3>>| {
        let mut vars: Vec<usize> = Vec::new();
        let mut cf: Vec<f64> = Vec::new();
        let mut rhs = 0.0;
        for (i, j, cc) in terms {
            let at = id(*i, *j);
            for kk in 0..3 {
                let x = cc * dir[kk] * w;
                if x == 0.0 {
                    continue;
                }
                match at {
                    None => rhs -= x * g[*i][*j][kk],
                    Some(a) => {
                        vars.push(a + kk);
                        cf.push(x);
                    }
                }
            }
        }
        for a in 0..vars.len() {
            rr[vars[a]][0] += cf[a] * rhs;
            for b in 0..vars.len() {
                mm[vars[a]][vars[b]] += cf[a] * cf[b];
            }
        }
    };
    let ax: [P3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for i in 0..=N {
        for j in 0..=N {
            for a in &ax {
                if i > 0 && i < N {
                    addq(&[(i - 1, j, 1.0), (i, j, -2.0), (i + 1, j, 1.0)], *a, 1.0, &g);
                }
                if j > 0 && j < N {
                    addq(&[(i, j - 1, 1.0), (i, j, -2.0), (i, j + 1, 1.0)], *a, 1.0, &g);
                }
                if i < N && j < N {
                    addq(&[(i, j, 1.0), (i + 1, j, -1.0), (i, j + 1, -1.0), (i + 1, j + 1, 1.0)], *a, std::f64::consts::SQRT_2, &g);
                }
            }
        }
    }
    let sides = |side: usize, q: usize| -> [(usize, usize); 2] {
        match side {
            0 => [(1, q), (0, q)],
            1 => [(N, q), (N - 1, q)],
            2 => [(q, 1), (q, 0)],
            _ => [(q, N), (q, N - 1)],
        }
    };
    for (side, nf) in normals.iter().enumerate() {
        let Some(nf) = nf else { continue };
        for sd in 1..24 {
            let tt = sd as f64 / 24.0;
            let b = bern(N, tt);
            let nn = nf(tt);
            let mut terms: Vec<(usize, usize, f64)> = Vec::new();
            for q in 0..=N {
                let [hi, lo] = sides(side, q);
                terms.push((hi.0, hi.1, N as f64 * b[q]));
                terms.push((lo.0, lo.1, -(N as f64) * b[q]));
            }
            addq(&terms, nn, 200.0, &g);
        }
    }
    for a in 0..n {
        mm[a][a] += 1e-12;
    }
    let x = v::solve(&mm, &rr).ok_or_else(|| kf("nurbs.err.setback_fill"))?;
    for i in 1..N {
        for j in 1..N {
            let at = ((i - 1) * inner + (j - 1)) * 3;
            g[i][j] = [x[at][0], x[at + 1][0], x[at + 2][0]];
        }
    }
    let mut energy = 0.0;
    for i in 0..=N {
        for j in 0..=N {
            if i > 0 && i < N {
                energy += len(add(sub(g[i - 1][j], mul(g[i][j], 2.0)), g[i + 1][j])).powi(2);
            }
            if j > 0 && j < N {
                energy += len(add(sub(g[i][j - 1], mul(g[i][j], 2.0)), g[i][j + 1])).powi(2);
            }
        }
    }
    let surface = patch_surface(&g);
    Ok((g, surface, energy))
}

struct Spring {
    i: usize,
    m: P3,
    half_i: Vec<P3>,
    half_j: Vec<P3>,
    tan_m: P3,
}

struct Seam {
    cub: Vec<P3>,
    n0: P3,
    nc: P3,
    ctl: Vec<P3>,
}
impl Seam {
    fn normal(&self, tt: f64) -> P3 {
        let u = tt * tt * (3.0 - 2.0 * tt);
        let n = lerp(self.n0, self.nc, u);
        let d = norm(bez_d(&self.cub, tt));
        norm(planar(n, d))
    }
    fn reversed_normal(&self, tt: f64) -> P3 {
        self.normal(1.0 - tt)
    }
}
fn planar(vv: P3, n: P3) -> P3 {
    sub(vv, mul(n, dot(vv, n)))
}

/// A filled corner (`fill`'s result).
pub struct Fill {
    pub patches: Vec<PatchOut>,
    pub mid_n: [P3; 3],
    pub centre: P3,
    pub position: bool,
}

fn cyl_n(cr: &Corner, i: usize, x: P3) -> P3 {
    let axis = add(cr.point, axis_offset(cr, i));
    let q = sub(x, axis);
    norm(sub(q, mul(cr.d[i], dot(q, cr.d[i]))))
}
fn bevel_n(cr: &Corner, i: usize) -> P3 {
    let rest: Vec<usize> = (0..3).filter(|x| *x != i).collect();
    let (j, kk) = (rest[0], rest[1]);
    let mut n = norm(cross(cr.d[i], sub(touch(cr, i, kk), touch(cr, i, j))));
    if dot(n, add(cr.m[j], cr.m[kk])) > 0.0 {
        n = mul(n, -1.0);
    }
    n
}

/// `fill(c, s, lambda, position)`: the corner's curves and faces for the lengths s and the centre at `lambda` of the way from P to
/// the mean of the three arc middles.
fn fill(cr: &Corner, sv: [f64; 3], lambda: f64, position: bool) -> R<Fill> {
    let p = cr.point;
    let t3: Vec<[P3; 3]> = (0..3)
        .map(|kk| {
            let mut o = [[0.0; 3]; 3];
            for i in 0..3 {
                if i != kk {
                    o[i] = add(touch(cr, i, kk), mul(cr.d[i], sv[i]));
                }
            }
            o
        })
        .collect();
    let springs: Vec<Spring> = (0..3)
        .map(|kk| {
            let x = crossing(cr, kk);
            let (i, j) = (x.i, x.j);
            let (a, b) = (t3[kk][i], t3[kk][j]);
            let full: Vec<P3> = if cr.chamfer { vec![a, b] } else { vec![a, lerp(a, x.x, 0.6), lerp(b, x.x, 0.6), b] };
            let cubic = raise(&full, 3);
            let (h0, h1) = split_half(&cubic);
            let mut h1r = h1.clone();
            h1r.reverse();
            Spring { i, m: h0[h0.len() - 1], half_i: raise(&h0, N), half_j: raise(&h1r, N), tan_m: norm(bez_d(&cubic, 0.5)) }
        })
        .collect();
    let arc_mid: Vec<P3> = (0..3).map(|i| end_point(cr, i, sv[i], 0.5)).collect();
    let mean = mul(arc_mid.iter().fold([0.0; 3], |a, b| add(a, *b)), 1.0 / 3.0);
    let cp = lerp(p, mean, lambda);
    let mid_n: Vec<P3> = (0..3).map(|i| if cr.chamfer { bevel_n(cr, i) } else { cyl_n(cr, i, arc_mid[i]) }).collect();
    let nc = norm(mid_n.iter().fold([0.0; 3], |a, b| add(a, *b)));
    let seam = |q: P3, n0: P3, tau: P3| -> Seam {
        let h = dist(q, cp) / 3.0;
        let out = norm(planar(sub(q, cp), nc));
        let cub = vec![q, add(q, mul(tau, h)), add(cp, mul(out, h)), cp];
        let ctl = raise(&cub, N);
        Seam { cub, n0, nc, ctl }
    };
    let m_seam: Vec<Seam> = springs
        .iter()
        .enumerate()
        .map(|(kk, sp)| {
            let n0 = mul(cr.m[kk], -1.0);
            let mut tau = norm(cross(cr.m[kk], sp.tan_m));
            if dot(tau, sub(cp, sp.m)) < 0.0 {
                tau = mul(tau, -1.0);
            }
            seam(sp.m, n0, tau)
        })
        .collect();
    let n_seam: Vec<Seam> = (0..3)
        .map(|i| {
            let mut tau = mul(cr.d[i], -1.0);
            if cr.chamfer {
                tau = norm(planar(sub(cp, arc_mid[i]), mid_n[i]));
            }
            seam(arc_mid[i], mid_n[i], tau)
        })
        .collect();
    let mut patches: Vec<PatchOut> = Vec::new();
    for i in 0..3 {
        for kk in 0..3 {
            if kk == i {
                continue;
            }
            let j0 = (0..3).find(|x| *x != i).unwrap_or(0);
            let end = if kk == j0 { 0.0 } else { 1.0 };
            let at_arc = |tt: f64| end_point(cr, i, sv[i], 0.5 + (end - 0.5) * tt);
            let v0 = fit_bez(&at_arc)?;
            let sp = &springs[kk];
            let u1 = if sp.i == i { sp.half_i.clone() } else { sp.half_j.clone() };
            let mut v1 = m_seam[kk].ctl.clone();
            v1.reverse();
            let u0 = n_seam[i].ctl.clone();
            let mid_i = mid_n[i];
            let mk = mul(cr.m[kk], -1.0);
            let f_v0 = |tt: f64| if cr.chamfer { mid_i } else { cyl_n(cr, i, at_arc(tt)) };
            let f_u1 = |_: f64| mk;
            let ms = &m_seam[kk];
            let f_v1 = |tt: f64| ms.reversed_normal(tt);
            let ns = &n_seam[i];
            let f_u0 = |tt: f64| ns.normal(tt);
            let normals: [NormalFn; 4] =
                if position { [None, None, None, None] } else { [Some(&f_u0), Some(&f_u1), Some(&f_v0), Some(&f_v1)] };
            let (_, surface, energy) = solve_patch(&v0, &u1, &v1, &u0, normals)?;
            patches.push(PatchOut { surface, energy, i, k: kk });
        }
    }
    Ok(Fill { patches, mid_n: [mid_n[0], mid_n[1], mid_n[2]], centre: cp, position })
}

/// What `measure` finds on a filled corner.
#[derive(Clone, Copy, Debug)]
pub struct Measure {
    pub gap: f64,
    pub angle: f64,
    pub outer: f64,
    pub inner: f64,
    pub folded: bool,
}

fn ang_between(a: P3, b: P3) -> f64 {
    len(cross(a, b)).atan2(dot(a, b).abs()) * DEG
}

/// `measure(c, f)`: gap (mm) and angle (degrees) across the twelve seams.
fn measure(cr: &Corner, fl: &Fill, sv: [f64; 3]) -> Measure {
    let (mut gap, mut angle, mut inner, mut folded) = (0.0f64, 0.0f64, 0.0f64, false);
    const KK: usize = 32;
    let n_at = |p: &PatchOut, u: f64, vv: f64| s::normal(&p.surface, u, vv);
    for p in &fl.patches {
        for q in 1..KK {
            let tt = q as f64 / KK as f64;
            let a = s::point(&p.surface, tt, 0.0);
            if cr.chamfer {
                let i = p.i;
                let j = (0..3).find(|x| *x != i).unwrap_or(0);
                gap = js::max(gap, dot(sub(a, touch(cr, i, j)), fl.mid_n[i]).abs());
                if !fl.position {
                    angle = js::max(angle, ang_between(n_at(p, tt, 0.0), fl.mid_n[i]));
                }
            } else {
                let x = sub(a, add(cr.point, axis_offset(cr, p.i)));
                let rad = sub(x, mul(cr.d[p.i], dot(x, cr.d[p.i])));
                gap = js::max(gap, js::max((len(rad) - cr.edges[p.i].r).abs(), (dot(sub(a, cr.point), cr.d[p.i]) - sv[p.i]).abs()));
                angle = js::max(angle, ang_between(n_at(p, tt, 0.0), norm(rad)));
            }
            let b = s::point(&p.surface, 1.0, tt);
            gap = js::max(gap, dot(sub(b, cr.point), cr.m[p.k]).abs());
            if !fl.position {
                angle = js::max(angle, ang_between(n_at(p, 1.0, tt), cr.m[p.k]));
            }
        }
    }
    // the inner seams: each is shared by two faces
    struct Sh {
        key: String,
        pi: usize,
        n_side: bool,
    }
    let mut shared: Vec<Sh> = Vec::new();
    for (pi, p) in fl.patches.iter().enumerate() {
        shared.push(Sh { key: format!("n{}", p.i), pi, n_side: true });
        shared.push(Sh { key: format!("m{}", p.k), pi, n_side: false });
    }
    let at = |x: &Sh, tt: f64| -> [f64; 2] { if x.n_side { [0.0, tt] } else { [1.0 - tt, 1.0] } };
    for a in &shared {
        for b in &shared {
            if a.key != b.key || a.pi >= b.pi {
                continue;
            }
            for q in 0..=KK {
                let tt = q as f64 / KK as f64;
                let (ua, ub) = (at(a, tt), at(b, tt));
                gap = js::max(
                    gap,
                    dist(s::point(&fl.patches[a.pi].surface, ua[0], ua[1]), s::point(&fl.patches[b.pi].surface, ub[0], ub[1])),
                );
                if !fl.position && q > 0 {
                    inner = js::max(inner, ang_between(n_at(&fl.patches[a.pi], ua[0], ua[1]), n_at(&fl.patches[b.pi], ub[0], ub[1])));
                }
            }
        }
    }
    for p in &fl.patches {
        'u: for u in 1..8 {
            if folded {
                break;
            }
            for vv in 1..8 {
                let n = n_at(p, u as f64 / 8.0, vv as f64 / 8.0);
                let m = n_at(p, (u as f64 - 0.5) / 8.0, (vv as f64 - 0.5) / 8.0);
                if dot(n, m) < 0.5 {
                    folded = true;
                    break 'u;
                }
            }
        }
    }
    Measure { gap, angle: js::max(angle, inner), outer: angle, inner, folded }
}

/// A fill tried at one centre.
pub struct Tried {
    pub l: f64,
    pub f: Fill,
    pub m: Measure,
    pub energy: f64,
}

/// `bestFill(c, s, position)`: the centre's place: from half way, moved to the least angle error (ties within 0.05 degree go to the
/// fairer patches).
fn best_fill(cr: &Corner, sv: [f64; 3], position: bool) -> R<Tried> {
    let mut tried: Vec<Tried> = Vec::new();
    fn good(tried: &[Tried]) -> usize {
        let ok: Vec<usize> = (0..tried.len()).filter(|i| !tried[*i].m.folded).collect();
        let list: Vec<usize> = if ok.is_empty() { (0..tried.len()).collect() } else { ok };
        let least = list.iter().fold(f64::INFINITY, |m, i| js::min(m, tried[*i].m.angle));
        let mut cand: Vec<usize> = list.into_iter().filter(|i| tried[*i].m.angle <= least + 0.05).collect();
        js::sort_by(&mut cand, |a, b| tried[*a].energy - tried[*b].energy);
        cand[0]
    }
    let run = |l: f64, tried: &mut Vec<Tried>| -> R<()> {
        if tried.iter().any(|x| (x.l - l).abs() < 1e-9) {
            return Ok(());
        }
        let fl = fill(cr, sv, l, position)?;
        let m = measure(cr, &fl, sv);
        let energy = fl.patches.iter().fold(0.0, |a, p| a + p.energy);
        tried.push(Tried { l, f: fl, m, energy });
        Ok(())
    };
    for l in [0.5, 0.65, 0.8, 0.95] {
        run(l, &mut tried)?;
    }
    for d in [0.07, 0.035] {
        let at = tried[good(&tried)].l;
        run(at - d, &mut tried)?;
        run(at + d, &mut tried)?;
    }
    let g = good(&tried);
    Ok(tried.swap_remove(g))
}

/// `onePlane(c, s)`: the six touch points in one plane? → its normal and the loop, else `None`.
fn one_plane(cr: &Corner, sv: [f64; 3]) -> Option<(P3, Vec<P3>)> {
    let mut pts: Vec<(P3, usize, usize)> = Vec::new();
    for kk in 0..3 {
        for i in 0..3 {
            if i != kk {
                pts.push((add(touch(cr, i, kk), mul(cr.d[i], sv[i])), i, kk));
            }
        }
    }
    let at = |i: usize, kk: usize| pts.iter().find(|x| x.1 == i && x.2 == kk).map(|x| x.0).unwrap_or([0.0; 3]);
    let n = norm(cross(sub(at(1, 2), at(0, 2)), sub(at(2, 0), at(0, 2))));
    if !pts.iter().all(|x| dot(sub(x.0, at(0, 2)), n).abs() <= 1e-9 * cr.size) {
        return None;
    }
    Some((n, vec![at(0, 2), at(1, 2), at(1, 0), at(2, 0), at(2, 1), at(0, 1)]))
}

/// `sphereOctant(c)`: the eighth of the sphere at a square corner of one radius.
fn sphere_octant(cr: &Corner) -> R<Surface> {
    let r = cr.edges[0].r;
    let centre = add(cr.point, mul(add(add(cr.d[0], cr.d[1]), cr.d[2]), r));
    let arc = c::arc(centre, mul(cr.d[0], -1.0), mul(cr.d[2], -1.0), r, 0.0, std::f64::consts::PI / 2.0).map_err(kf)?;
    let turn = if dot(cross(cr.d[2], mul(cr.d[0], -1.0)), mul(cr.d[1], -1.0)) > 0.0 { 1.0 } else { -1.0 };
    k::revolve(&arc, centre, mul(cr.d[2], turn), std::f64::consts::PI / 2.0).map_err(kf)
}

/// `strip(c, i, from, to)`: the exact cylinder strip of round i between two distances along its edge.
fn strip(cr: &Corner, i: usize, from: f64, to: f64) -> R<Surface> {
    let rest: Vec<usize> = (0..3).filter(|x| *x != i).collect();
    let (j, kk) = (rest[0], rest[1]);
    let r = cr.edges[i].r;
    let u0 = mul(cr.m[j], -1.0);
    let u1 = mul(cr.m[kk], -1.0);
    let y = norm(sub(u1, mul(u0, dot(u0, u1))));
    let centre = add(cr.point, add(axis_offset(cr, i), mul(cr.d[i], from)));
    let arc = c::arc(centre, u0, y, r, 0.0, v::angle(&u0, &u1)).map_err(kf)?;
    Ok(k::extrude(&arc, mul(cr.d[i], to - from)))
}

fn seg_dist(p: P3, a: P3, b: P3) -> f64 {
    let d = sub(b, a);
    let tt = js::max(0.0, js::min(1.0, dot(sub(p, a), d) / js::max(1e-300, dot(d, d))));
    dist(p, add(a, mul(d, tt)))
}
fn on_face(sf: &Surface, p: P3) -> R<Uv> {
    let r = s::closest_point(sf, p, None);
    if r.3 > 1e-6 * js::max(1.0, s::size(sf)) {
        return Err(kf("nurbs.err.setback_far"));
    }
    Ok([r.0, r.1])
}
fn spring_points(cr: &Corner, kk: usize, sv: [f64; 3]) -> Vec<P3> {
    let x = crossing(cr, kk);
    let (i, j) = (x.i, x.j);
    let a = add(touch(cr, i, kk), mul(cr.d[i], sv[i]));
    let b = add(touch(cr, j, kk), mul(cr.d[j], sv[j]));
    let q = [a, lerp(a, x.x, 0.6), lerp(b, x.x, 0.6), b];
    (0..97).map(|qq| bez(&q, qq as f64 / 96.0)).collect()
}

/// A corner of a loop to be replaced (`swaps` of `swap`).
struct Swap<'a> {
    at: P3,
    later: bool,
    drop: Box<dyn Fn(P3) -> bool + 'a>,
    put: Box<dyn Fn(P3) -> Vec<P3> + 'a>,
}

/// `swap(s, loop, swaps, near)`: a loop with a corner replaced; `None` when the vertex is not on the loop.
fn swap_loop(sf: &Surface, lp: &[Uv], w: &Swap, near: f64) -> R<Option<Vec<Uv>>> {
    let mut pts: Vec<(Uv, P3)> = lp.iter().map(|q| (*q, s::point(sf, q[0], q[1]))).collect();
    let mut hit: Option<usize> = pts.iter().position(|q| dist(q.1, w.at) <= near);
    if hit.is_none() {
        for q in 0..pts.len() {
            if seg_dist(w.at, pts[q].1, pts[(q + 1) % pts.len()].1) <= near {
                let uv = on_face(sf, w.at)?;
                pts.insert(q + 1, (uv, w.at));
                hit = Some(q + 1);
                break;
            }
        }
    }
    let Some(hit) = hit else { return Ok(None) };
    let turned: Vec<(Uv, P3)> = pts[hit + 1..].iter().chain(pts[..hit].iter()).filter(|q| dist(q.1, w.at) > near).copied().collect();
    let kept: Vec<(Uv, P3)> = turned.iter().filter(|q| !(w.drop)(q.1)).copied().collect();
    let Some(prev) = turned.last() else { return Ok(None) };
    let mut out: Vec<Uv> = kept.iter().map(|q| q.0).collect();
    for p in (w.put)(prev.1) {
        out.push(on_face(sf, p)?);
    }
    Ok(Some(out))
}

/// A corner's job: the plan applied to the corner (`jobs` of `apply`).
#[derive(Clone, Debug)]
pub struct Job {
    pub corner: Corner,
    pub s: [f64; 3],
    pub sphere: bool,
    pub build: bool,
    pub face_surfaces: Vec<Surface>,
    pub rounds: Vec<Surface>,
}

/// The loops of the faces as they stand (`loops` / `trimOf`).
struct Loops {
    map: HashMap<String, (Vec<Uv>, Vec<Vec<Uv>>)>,
}
fn rect_of(sf: &Surface) -> Vec<Uv> {
    let (a, b) = s::domain_u(sf);
    let (cc, d) = s::domain_v(sf);
    vec![[a, cc], [b, cc], [b, d], [a, d]]
}
impl Loops {
    fn trim_of(&mut self, fc: &DocItem) -> (Vec<Uv>, Vec<Vec<Uv>>) {
        if !self.map.contains_key(&fc.id) {
            let sf = fc.surface().cloned().unwrap_or_else(|| Surface {
                deg_u: 1,
                deg_v: 1,
                knots_u: vec![],
                knots_v: vec![],
                cvs: vec![],
                w: None,
            });
            let v = match &fc.trim {
                Some(tr) if tr.outer.is_some() => (tr.outer.clone().unwrap_or_default(), tr.holes.clone()),
                Some(tr) => (rect_of(&sf), tr.holes.clone()),
                None => (rect_of(&sf), Vec::new()),
            };
            self.map.insert(fc.id.clone(), v);
        }
        self.map.get(&fc.id).cloned().unwrap_or_default()
    }
}

/// What `buildInside` returns: the new loops and the strips.
struct Built {
    loops: Vec<(String, (Vec<Uv>, Vec<Vec<Uv>>))>,
    surfaces: Vec<(Surface, usize)>,
}

fn build_inside(jobs: &[Job], faces: &[&DocItem], loops: &mut Loops, tol: f64) -> R<Built> {
    let mut out: Vec<(Surface, usize)> = Vec::new();
    let near = js::max(10.0 * tol, 1e-5);
    let mut done: Vec<String> = Vec::new();
    // the swaps own their closures' data (cloned), so they are 'static
    fn push_swap(by: &mut Vec<(String, Vec<Swap<'static>>)>, id: &str, w: Swap<'static>) {
        match by.iter_mut().find(|e| e.0 == id) {
            Some(e) => e.1.push(w),
            None => by.push((id.to_string(), vec![w])),
        }
    }
    let mut by: Vec<(String, Vec<Swap<'static>>)> = Vec::new();
    for (jn, job) in jobs.iter().enumerate() {
        if !job.build {
            continue;
        }
        let cr = &job.corner;
        let sv = job.s;
        let springs: Option<Vec<Vec<P3>>> = if job.sphere { None } else { Some((0..3).map(|kk| spring_points(cr, kk, sv)).collect()) };
        // the far end of each edge: another built corner, or the face there
        let far: Vec<(f64, bool)> = cr
            .edges
            .iter()
            .map(|e| {
                let other =
                    jobs.iter().enumerate().find(|(on, o)| *on != jn && o.build && dist(o.corner.point, e.far) <= near).map(|x| x.1);
                match other {
                    None => (e.l, false),
                    Some(o) => {
                        let oi = o.corner.edges.iter().position(|x| pair_key(&x.a, &x.b) == pair_key(&e.a, &e.b)).unwrap_or(0);
                        (e.l - o.s[oi], true)
                    }
                }
            })
            .collect();
        for kk in 0..3 {
            let rest: Vec<usize> = (0..3).filter(|x| *x != kk).collect();
            let (i, j) = (rest[0], rest[1]);
            let chain: Vec<P3> = match &springs {
                Some(sp) => sp[kk].clone(),
                None => vec![crossing(cr, kk).x],
            };
            let (p0, fi, fj) = (cr.point, cr.edges[i].far, cr.edges[j].far);
            let on_edge =
                move |q: P3| (seg_dist(q, p0, fi) <= near && dist(q, fi) > near) || (seg_dist(q, p0, fj) <= near && dist(q, fj) > near);
            let ch2 = chain.clone();
            push_swap(
                &mut by,
                &cr.face_ids[kk],
                Swap {
                    at: cr.point,
                    later: false,
                    drop: Box::new(on_edge),
                    put: Box::new(move |prev| {
                        if seg_dist(prev, p0, fi) < seg_dist(prev, p0, fj) {
                            ch2.clone()
                        } else {
                            let mut r = ch2.clone();
                            r.reverse();
                            r
                        }
                    }),
                },
            );
            for x in [i, j] {
                if !far[x].1 {
                    let t0 = add(touch(cr, x, kk), mul(cr.d[x], cr.edges[x].l));
                    let ff = cr.edges[x].far;
                    let shift = sub(t0, ff);
                    push_swap(
                        &mut by,
                        &cr.face_ids[kk],
                        Swap {
                            at: ff,
                            later: true,
                            drop: Box::new(move |q| seg_dist(q, ff, t0) <= near),
                            put: Box::new(move |_| vec![add(ff, shift)]),
                        },
                    );
                }
            }
        }
        for i in 0..3 {
            let e = &cr.edges[i];
            let key = pair_key(&e.a, &e.b);
            if !far[i].1 {
                let ff = e.far;
                let rest: Vec<usize> = (0..3).filter(|x| *x != i).collect();
                let (j, kk) = (rest[0], rest[1]);
                let mut end: Option<&DocItem> = None;
                for fc in faces {
                    if fc.id == e.a || fc.id == e.b {
                        continue;
                    }
                    let Some(s0) = fc.surface() else { continue };
                    let p0 = s0.cvs[0][0];
                    let (mu, mv) = mid_uv(s0);
                    let n = s::normal(s0, mu, mv);
                    if !(dot(n, cr.d[i]).abs() > 0.999999
                        && s0.cvs.iter().all(|row| row.iter().all(|q| dot(sub(*q, p0), n).abs() <= near))
                        && dot(sub(ff, p0), n).abs() <= near)
                    {
                        continue;
                    }
                    let tr = loops.trim_of(fc);
                    let hit = std::iter::once(&tr.0).chain(tr.1.iter()).any(|uv| {
                        let lp: Vec<P3> = uv.iter().map(|q| s::point(s0, q[0], q[1])).collect();
                        lp.iter().enumerate().any(|(x, q)| seg_dist(ff, *q, lp[(x + 1) % lp.len()]) <= near)
                    });
                    if hit {
                        end = Some(fc);
                        break;
                    }
                }
                let Some(end) = end else { return Err(kf("nurbs.err.setback_far")) };
                let arc: Vec<P3> = (0..49).map(|q| add(end_point(cr, i, 0.0, q as f64 / 48.0), mul(cr.d[i], e.l))).collect();
                let (tj, tk) = (arc[0], arc[arc.len() - 1]);
                let (cp, mj, mk) = (cr.point, cr.m[j], cr.m[kk]);
                let arc2 = arc.clone();
                push_swap(
                    &mut by,
                    &end.id,
                    Swap {
                        at: ff,
                        later: false,
                        drop: Box::new(move |q| seg_dist(q, ff, tj) <= near || seg_dist(q, ff, tk) <= near),
                        put: Box::new(move |prev| {
                            if dot(sub(prev, cp), mj).abs() < dot(sub(prev, cp), mk).abs() {
                                arc2.clone()
                            } else {
                                let mut r = arc2.clone();
                                r.reverse();
                                r
                            }
                        }),
                    },
                );
            }
            if !done.contains(&key) {
                done.push(key.clone());
                if !(far[i].0 - sv[i] > 1e-6) {
                    return f(
                        "nurbs.err.setback_long",
                        vec![("name", txt(&key)), ("max", FailVar::Num(js::max(0.0, (far[i].0 * 100.0).floor() / 100.0)))],
                    );
                }
                let from = if job.sphere { cr.edges[i].r } else { sv[i] };
                out.push((strip(cr, i, from, far[i].0)?, jn));
            }
        }
    }
    let mut res: Vec<(String, (Vec<Uv>, Vec<Vec<Uv>>))> = Vec::new();
    for (id, list) in &by {
        let Some(face) = faces.iter().find(|x| x.id == *id) else { continue };
        let Some(sf) = face.surface() else { continue };
        let tr = loops.trim_of(face);
        let mut all: Vec<Vec<Uv>> = vec![tr.0.clone()];
        all.extend(tr.1.iter().cloned());
        let order: Vec<&Swap> = list.iter().filter(|x| !x.later).chain(list.iter().filter(|x| x.later)).collect();
        for w in order {
            let mut next: Option<Vec<Uv>> = None;
            let mut at = 0;
            while at < all.len() && next.is_none() {
                next = swap_loop(sf, &all[at], w, near)?;
                at += 1;
            }
            let Some(nx) = next else { return f("nurbs.err.setback_face", vec![("name", txt(&nm_of(&face.name, &face.id)))]) };
            all[at - 1] = nx;
        }
        res.push((id.clone(), (all[0].clone(), all[1..].to_vec())));
    }
    for (id, t2) in &res {
        loops.map.insert(id.clone(), t2.clone());
    }
    Ok(Built { loops: res, surfaces: out })
}

fn uv_in(sf: &Surface, p: P3) -> Uv {
    let r = s::closest_point(sf, p, None);
    [r.0, r.1]
}

/// `clipV(loop, at, sign)`: keep the part of a uv loop with sign · (v − at) ≥ 0.
fn clip_v(lp: &[Uv], at: f64, sign: f64) -> Vec<Uv> {
    let inside = |p: &Uv| sign * (p[1] - at) >= 0.0;
    let mut out = Vec::new();
    for i in 0..lp.len() {
        let a = lp[i];
        let b = lp[(i + 1) % lp.len()];
        if inside(&a) {
            out.push(a);
        }
        if inside(&a) != inside(&b) {
            out.push([a[0] + (b[0] - a[0]) * (at - a[1]) / (b[1] - a[1]), at]);
        }
    }
    out
}

#[derive(Clone)]
struct Lq {
    uv: Uv,
    p: P3,
    t: f64,
    tag: Option<char>,
}

/// `bite(face, loop, a, b, X, curve, reach)`: in a face's loop, the part from one touch point to the other that runs round the corner
/// is replaced by the face curve. `None` when the touch points are not on the loop.
fn bite(sf: &Surface, lp: &[Uv], a: P3, b: P3, x: P3, curve: &[P3], reach: f64) -> Option<Vec<Uv>> {
    let pts: Vec<P3> = lp.iter().map(|q| s::point(sf, q[0], q[1])).collect();
    let n = lp.len();
    let nearest = |p: P3| -> (usize, f64, f64) {
        let mut best: Option<(usize, f64, f64)> = None;
        for i in 0..n {
            let (u, vv) = (pts[i], pts[(i + 1) % n]);
            let d = sub(vv, u);
            let l2 = dot(d, d);
            let tt = if l2 > 0.0 { js::max(0.0, js::min(1.0, dot(sub(p, u), d) / l2)) } else { 0.0 };
            let ds = dist(p, add(u, mul(d, tt)));
            if best.is_none_or(|bb| ds < bb.2) {
                best = Some((i, tt, ds));
            }
        }
        best.unwrap_or((0, 0.0, f64::INFINITY))
    };
    let na = nearest(a);
    let nbb = nearest(b);
    if na.2 > reach || nbb.2 > reach {
        return None;
    }
    let mut list: Vec<Lq> = Vec::new();
    for i in 0..n {
        list.push(Lq { uv: lp[i], p: pts[i], t: 0.0, tag: None });
        let mut here: Vec<Lq> = Vec::new();
        if na.0 == i {
            here.push(Lq { uv: uv_in(sf, a), p: a, t: na.1, tag: Some('a') });
        }
        if nbb.0 == i {
            here.push(Lq { uv: uv_in(sf, b), p: b, t: nbb.1, tag: Some('b') });
        }
        js::sort_by(&mut here, |p, q| p.t - q.t);
        list.extend(here);
    }
    let ia = list.iter().position(|q| q.tag == Some('a'))?;
    let ib = list.iter().position(|q| q.tag == Some('b'))?;
    let chain = |from: usize, to: usize| -> Vec<Lq> {
        let mut out = Vec::new();
        let mut i = from;
        loop {
            out.push(list[i].clone());
            if i == to {
                return out;
            }
            i = (i + 1) % list.len();
        }
    };
    let ab = chain(ia, ib);
    let ba = chain(ib, ia);
    let to_x = |ch: &[Lq]| -> f64 {
        ch.iter().enumerate().fold(f64::INFINITY, |m, (i, q)| {
            let d = if i == 0 {
                dist(q.p, x)
            } else {
                let u = ch[i - 1].p;
                let dd = sub(q.p, u);
                let l2 = dot(dd, dd);
                let tt = if l2 > 0.0 { js::max(0.0, js::min(1.0, dot(sub(x, u), dd) / l2)) } else { 0.0 };
                dist(x, add(u, mul(dd, tt)))
            };
            js::min(m, d)
        })
    };
    let drop_ab = to_x(&ab) < to_x(&ba);
    let keep = if drop_ab { &ba } else { &ab };
    let inner: Vec<Uv> = curve.iter().map(|p| uv_in(sf, *p)).collect();
    let mid: Vec<Uv> = if inner.len() >= 2 { inner[1..inner.len() - 1].to_vec() } else { Vec::new() };
    let add_: Vec<Uv> = if drop_ab { mid } else { mid.into_iter().rev().collect() };
    let gapped = |p: Uv, q: Uv| js::hypot(&sub(s::point(sf, p[0], p[1]), s::point(sf, q[0], q[1]))) > reach / 50.0;
    let mut res: Vec<(Uv, Option<char>)> = Vec::new();
    let all: Vec<(Uv, Option<char>)> = keep.iter().map(|x| (x.uv, x.tag)).chain(add_.iter().map(|uv| (*uv, None))).collect();
    for q in all {
        if let Some(last) = res.last().copied() {
            if !gapped(last.0, q.0) {
                if q.1.is_some() {
                    let li = res.len() - 1;
                    res[li] = q;
                }
                continue;
            }
        }
        res.push(q);
    }
    while res.len() > 3 && !gapped(res[0].0, res[res.len() - 1].0) {
        if res[res.len() - 1].1.is_some() {
            res.remove(0);
        } else {
            res.pop();
        }
    }
    Some(res.into_iter().map(|q| q.0).collect())
}

/// What `apply` says about one corner.
#[derive(Clone, Debug)]
pub struct CornerReport {
    pub point: P3,
    pub s: [f64; 3],
    pub gap: f64,
    pub angle: Option<f64>,
    pub flat: bool,
    pub count: usize,
    pub centre: Option<f64>,
    pub folded: Option<bool>,
    pub faces: Vec<String>,
    pub rounds: Vec<String>,
}

/// What `apply` returns.
#[derive(Clone, Debug)]
pub struct Applied {
    pub doc: Doc,
    pub corners: Vec<CornerReport>,
    pub volume: f64,
    pub area: f64,
}

/// `apply(doc, solidId, jobs, { tol })`: cut the filleted solid's corner and fill it. A face curve runs tangent into its touch lines,
/// so at some sizes the loop's tessellation leaves a sliver open: the curve is then taken at another number of points.
pub fn apply(doc: &Doc, solid_id: &str, jobs: &[Job], tol: f64) -> R<Applied> {
    let mut last: Option<Fail> = None;
    for samples in [96usize, 48, 40, 64, 24, 128] {
        match apply_at(doc, solid_id, jobs, tol, samples) {
            Ok(x) => return Ok(x),
            Err(e) if e.code == "nurbs.err.setback_open" => last = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| kf("nurbs.err.setback_open")))
}

fn clean_sf(sf: &Surface) -> R<Surface> {
    s::clean_surface(
        sf.deg_u as i64,
        sf.deg_v as i64,
        &sf.knots_u,
        &sf.knots_v,
        &sf.cvs,
        sf.w.as_deref(),
        crate::nurbs_curve::MAX_CVS,
        crate::nurbs_curve::MAX_DEG,
    )
    .map_err(kf)
}

struct Added {
    surface: Surface,
    trim: Option<t::Trim>,
    job: usize,
    round: bool,
}

fn apply_at(doc: &Doc, solid_id: &str, jobs: &[Job], tol: f64, samples: usize) -> R<Applied> {
    let sol: SolidRec = so::solid(doc, solid_id).ok_or_else(|| Fail::with("nurbs.err.no_solid", vec![("id", txt(solid_id))]))?.clone();
    let faces = so::faces_of(doc, solid_id)?;
    let mut loops = Loops { map: HashMap::new() };
    let mut gone: Vec<String> = Vec::new();
    let mut added: Vec<Added> = Vec::new();
    let mut reports: Vec<CornerReport> = Vec::new();
    let reach = js::max(20.0 * tol, 1e-4);
    let built = build_inside(jobs, &faces, &mut loops, tol)?;
    let _ = &built.loops;
    for job in jobs {
        let cr = &job.corner;
        let sv = job.s;
        let flat = if cr.chamfer { one_plane(cr, sv) } else { None };
        let mut best: Option<Tried> = None;
        if flat.is_none() && !job.sphere {
            best = Some(best_fill(cr, sv, cr.chamfer)?);
        }
        // the rounds are cut at their planes
        for i in 0..(if job.build { 0 } else { 3 }) {
            let rs = &job.rounds[i];
            let mut hit = 0;
            for face in &faces {
                if face.surface() != Some(rs) || gone.contains(&face.id) {
                    continue;
                }
                let at = uv_in(rs, end_point(cr, i, sv[i], 0.5));
                let inward = uv_in(rs, end_point(cr, i, sv[i] + 0.02 * cr.edges[i].r, 0.5));
                let sg = js::sign(inward[1] - at[1]);
                let sign = if sg == 0.0 || sg.is_nan() { 1.0 } else { sg };
                let tr = loops.trim_of(face);
                let outer = clip_v(&tr.0, at[1], sign);
                if outer.len() < 3 {
                    gone.push(face.id.clone());
                    continue;
                }
                loops.map.insert(face.id.clone(), (outer, tr.1));
                hit += 1;
            }
            if hit == 0 {
                return f("nurbs.err.setback_open", vec![("edges", FailVar::Num(0.0))]);
            }
        }
        // the flat faces lose the piece between the two touch points and the corner
        for kk in 0..(if job.sphere || job.build { 0 } else { 3 }) {
            let x = crossing(cr, kk);
            let (i, j) = (x.i, x.j);
            let a = add(touch(cr, i, kk), mul(cr.d[i], sv[i]));
            let b = add(touch(cr, j, kk), mul(cr.d[j], sv[j]));
            let cubic: Vec<P3> = if cr.chamfer { vec![a, b] } else { vec![a, lerp(a, x.x, 0.6), lerp(b, x.x, 0.6), b] };
            let curve: Vec<P3> = if cr.chamfer {
                (0..9).map(|q| lerp(a, b, q as f64 / 8.0)).collect()
            } else {
                (0..=samples).map(|q| bez(&cubic, q as f64 / samples as f64)).collect()
            };
            let mut done = false;
            for face in &faces {
                if face.surface() != Some(&job.face_surfaces[kk]) || gone.contains(&face.id) {
                    continue;
                }
                let Some(sf) = face.surface() else { continue };
                let tr = loops.trim_of(face);
                let Some(next) = bite(sf, &tr.0, a, b, x.x, &curve, reach) else { continue };
                loops.map.insert(face.id.clone(), (next, tr.1));
                done = true;
                break;
            }
            if !done {
                return f("nurbs.err.setback_face", vec![("name", txt(&cr.faces.join(", ")))]);
            }
        }
        for (sfc, jn) in &built.surfaces {
            if std::ptr::eq(&jobs[*jn], job) {
                added.push(Added { surface: sfc.clone(), trim: None, job: reports.len(), round: true });
            }
        }
        if job.sphere {
            added.push(Added { surface: sphere_octant(cr)?, trim: None, job: reports.len(), round: false });
            reports.push(CornerReport {
                point: cr.point,
                s: sv,
                gap: 0.0,
                angle: Some(0.0),
                flat: false,
                count: 1,
                centre: None,
                folded: None,
                faces: vec![],
                rounds: vec![],
            });
        } else if let Some((n, lp)) = flat {
            let p0 = lp[0];
            let ux = norm(sub(lp[1], p0));
            let uy = cross(n, ux);
            let xy: Vec<[f64; 2]> = lp.iter().map(|p| [dot(sub(*p, p0), ux), dot(sub(*p, p0), uy)]).collect();
            let x0 = xy.iter().fold(f64::INFINITY, |m, q| js::min(m, q[0]));
            let x1 = xy.iter().fold(f64::NEG_INFINITY, |m, q| js::max(m, q[0]));
            let y0 = xy.iter().fold(f64::INFINITY, |m, q| js::min(m, q[1]));
            let y1 = xy.iter().fold(f64::NEG_INFINITY, |m, q| js::max(m, q[1]));
            let atp = |xx: f64, yy: f64| add(p0, add(mul(ux, xx), mul(uy, yy)));
            let surface = Surface {
                deg_u: 1,
                deg_v: 1,
                knots_u: vec![0.0, 0.0, 1.0, 1.0],
                knots_v: vec![0.0, 0.0, 1.0, 1.0],
                cvs: vec![vec![atp(x0, y0), atp(x0, y1)], vec![atp(x1, y0), atp(x1, y1)]],
                w: None,
            };
            let outer: Vec<Uv> = xy.iter().map(|q| [(q[0] - x0) / (x1 - x0), (q[1] - y0) / (y1 - y0)]).collect();
            added.push(Added { surface, trim: Some(t::Trim { outer: Some(outer), holes: vec![] }), job: reports.len(), round: false });
            reports.push(CornerReport {
                point: cr.point,
                s: sv,
                gap: 0.0,
                angle: None,
                flat: true,
                count: 1,
                centre: None,
                folded: None,
                faces: vec![],
                rounds: vec![],
            });
        } else if let Some(b) = best {
            for p in &b.f.patches {
                added.push(Added { surface: p.surface.clone(), trim: None, job: reports.len(), round: false });
            }
            reports.push(CornerReport {
                point: cr.point,
                s: sv,
                gap: b.m.gap,
                angle: if cr.chamfer { None } else { Some(b.m.angle) },
                flat: false,
                count: b.f.patches.len(),
                centre: Some(b.l),
                folded: Some(b.m.folded),
                faces: vec![],
                rounds: vec![],
            });
        }
    }
    let mut items: Vec<DocItem> = Vec::new();
    for i in doc.items.iter().filter(|i| !gone.contains(&i.id)) {
        match loops.map.get(&i.id) {
            None => items.push(i.clone()),
            Some(tr) => {
                let mut it = i.clone();
                if let Some(sf) = i.surface() {
                    it.trim = t::clean_trim(Some(&tr.0), Some(&tr.1), sf)?;
                }
                items.push(it);
            }
        }
    }
    let mut used: std::collections::HashSet<String> =
        doc.items.iter().map(|i| i.id.clone()).chain(so::solids(doc).iter().map(|x| x.id.clone())).collect();
    let mut news: Vec<DocItem> = Vec::new();
    for a in &added {
        let id = so::next_item_id(doc, &mut used);
        let sf = clean_sf(&a.surface)?;
        let mut it = DocItem::new(&id, &sol.name, crate::nurbs_doc::Geom::Surface(sf.clone()));
        if let Some(tr) = &a.trim {
            it.trim = t::clean_trim(tr.outer.as_deref(), Some(&tr.holes), &sf)?;
        }
        if !a.round {
            reports[a.job].faces.push(id.clone());
        } else {
            reports[a.job].rounds.push(id.clone());
        }
        news.push(it);
    }
    let ids: Vec<String> = sol.faces.iter().filter(|x| !gone.contains(x)).cloned().chain(news.iter().map(|x| x.id.clone())).collect();
    let solids: Vec<SolidRec> = so::solids(doc)
        .iter()
        .map(|x| {
            if x.id == solid_id {
                SolidRec { id: x.id.clone(), name: x.name.clone(), faces: ids.clone(), brep: None, brep_json: None }
            } else {
                x.clone()
            }
        })
        .collect();
    let links = doc.links.iter().filter(|l| !gone.contains(&l.a) && !gone.contains(&l.b)).cloned().collect();
    let mut out = doc.clone();
    out.items = items.into_iter().chain(news).collect();
    out.links = links;
    out.solids = Some(solids);
    let fo = so::faces_of(&out, solid_id)?;
    let sw = so::sew(&sew_faces_of(&fo), &SewOpts { tol, ..SewOpts::default() })?;
    if !sw.closed {
        return f("nurbs.err.setback_open", vec![("edges", FailVar::Num((sw.open_edges + sw.non_manifold) as f64))]);
    }
    Ok(Applied { doc: out, corners: reports, volume: sw.volume, area: sw.area })
}
