//! sketch-shapes.js (0.17.0) — more ways to draw the plain shapes of a sketch: centre / three-point / rounded rectangles, circles through
//! two or three points and tangent to three picks, polygons and slots in other spellings, an arc slot, a line from its middle, chamfers of
//! a corner, endless construction lines, bisectors and tangents, the ellipse that fills a box, and the rectangle the sketch knows by
//! its shape (`find_rect`, `rect_state`, `rect_relations`). Every shape is made of the entities the sketch already has, on the JSON
//! sketch of [`crate::sketch`]. `reachOf` of sketch-sizes.js is here as `reach_of` (the one helper this module needs of it).
//!
//! Where the JS throws, the Rust returns `Err(message)` (the catalog text). A point given by id that is not in the sketch reads as NaN
//! (the JS would throw on `undefined[0]`).

use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::sketch::{self as s, At, Ent, ORIGIN};
use crate::sketch_tools as tl;
use crate::solver::solve_sketch;
use crate::spline::P2;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

type Res<T> = Result<T, String>;

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}
fn add(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}
fn mul(a: P2, k: f64) -> P2 {
    [a[0] * k, a[1] * k]
}
fn len(a: P2) -> f64 {
    js::hypot2(a[0], a[1])
}
fn dist(a: P2, b: P2) -> f64 {
    js::hypot2(a[0] - b[0], a[1] - b[1])
}
fn unit(a: P2) -> Option<P2> {
    let l = len(a);
    if l > 0.0 { Some([a[0] / l, a[1] / l]) } else { None }
}
fn left(u: P2) -> P2 {
    [-u[1], u[0]]
}
fn dot(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cross(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn xy(sk: &Value, v: &At) -> P2 {
    match v {
        At::Xy(p) => *p,
        At::Id(id) => s::pxy(sk, id),
    }
}
fn tol_of(sk: &Value) -> f64 {
    1e-9 * js::max(1.0, s::extent(sk))
}
fn err<T>(key: &str) -> Res<T> {
    Err(t(&format!("model.sketch_shapes.{key}"), &[]))
}
fn pi() -> f64 {
    std::f64::consts::PI
}
fn jstr(v: &Value, k: &str) -> String {
    jv::s(v, k).to_string()
}
fn ids_of(v: &Value, k: &str) -> Vec<String> {
    jv::arr(v.get(k)).iter().map(|x| js::str_of(Some(x))).collect()
}
fn push_entity(sk: &mut Value, e: Value) {
    if let Some(v) = s::entities_mut(sk) {
        v.push(e);
    }
}
fn add_c(sk: &mut Value, ty: &str, refs: &[String]) -> Res<Value> {
    s::add_constraint(sk, ty, refs, None, None)
}
fn point_of(sk: &Value, id: &str) -> P2 {
    s::pxy(sk, id)
}
fn made_with(first: &[String], rest: &[String]) -> Value {
    let mut v: Vec<String> = first.to_vec();
    v.extend(rest.iter().cloned());
    jv::strs(&v)
}

/// Join four lines into a closed ring at their corners (line i's end = line i+1's start).
fn ring(sk: &mut Value, lines: &[Value]) -> Res<()> {
    for i in 0..lines.len() {
        let next = &lines[js::rem(i + 1, lines.len())];
        add_c(sk, "coincident", &[jstr(&lines[i], "p2"), jstr(next, "p1")])?;
    }
    Ok(())
}

// ---------------------------------------------------------------- rectangles

pub fn add_center_rect(sk: &mut Value, c: &At, corner: &At) -> Res<Value> {
    let cx = xy(sk, c);
    let k = xy(sk, corner);
    if !(js::abs(k[0] - cx[0]) > 0.0 && js::abs(k[1] - cx[1]) > 0.0) {
        return err("rect_size");
    }
    let a = [2.0 * cx[0] - k[0], 2.0 * cx[1] - k[1]];
    let r = s::add_rect(sk, a, k, false)?;
    let lines = ids_of(&r, "lines");
    let p1 = |sk: &Value, id: &str| s::by_id(sk, id).map(|e| e.str("p1").to_string()).unwrap_or_default();
    let (l0, l2) = (p1(sk, &lines[0]), p1(sk, &lines[2]));
    let diag = s::add_line(sk, &At::Id(l0), &At::Id(l2), true)?;
    let centre = s::add_point(sk, cx[0], cx[1], false);
    add_c(sk, "midpoint", &[centre.clone(), jstr(&diag, "id")])?;
    let mut made = lines.clone();
    made.push(jstr(&diag, "id"));
    Ok(jv::obj(vec![
        ("lines", jv::strs(&lines)),
        ("diagonal", jstr(&diag, "id").into()),
        ("centre", centre.into()),
        ("made", jv::strs(&made)),
    ]))
}

pub fn add_3point_rect(sk: &mut Value, a: &At, b: &At, p: &At) -> Res<Value> {
    let (pa, pb, pp) = (xy(sk, a), xy(sk, b), xy(sk, p));
    let Some(u) = unit(sub(pb, pa)) else { return err("rect_side") };
    let n = left(u);
    let h = dot(sub(pp, pa), n);
    if !(js::abs(h) > tol_of(sk)) {
        return err("rect_size");
    }
    let c = add(pb, mul(n, h));
    let d = add(pa, mul(n, h));
    let pts = [pa, pb, c, d];
    let mut lines = Vec::new();
    for i in 0..4 {
        lines.push(s::add_line(sk, &At::Xy(pts[i]), &At::Xy(pts[(i + 1) % 4]), false)?);
    }
    ring(sk, &lines)?;
    let id = |i: usize| jstr(&lines[i], "id");
    add_c(sk, "perpendicular", &[id(0), id(1)])?;
    add_c(sk, "parallel", &[id(0), id(2)])?;
    add_c(sk, "parallel", &[id(1), id(3)])?;
    let ids: Vec<String> = (0..4).map(id).collect();
    let corners: Vec<String> = lines.iter().map(|l| jstr(l, "p1")).collect();
    Ok(jv::obj(vec![("lines", jv::strs(&ids)), ("corners", jv::strs(&corners)), ("made", jv::strs(&ids))]))
}

pub fn add_rounded_rect(sk: &mut Value, a: &At, b: &At, r: f64) -> Res<Value> {
    let (pa, pb) = (xy(sk, a), xy(sk, b));
    let w = js::abs(pb[0] - pa[0]);
    let h = js::abs(pb[1] - pa[1]);
    if !(w > 0.0 && h > 0.0) {
        return err("rect_size");
    }
    if !(r > 0.0) {
        return err("round_radius");
    }
    if !(2.0 * r < js::min(w, h)) {
        return err("round_too_big");
    }
    let rect = s::add_rect(sk, pa, pb, false)?;
    let lines = ids_of(&rect, "lines");
    let corners: Vec<String> = lines.iter().map(|id| s::by_id(sk, id).map(|e| e.str("p1").to_string()).unwrap_or_default()).collect();
    let mut arcs = Vec::new();
    for pid in &corners {
        let f = s::fillet_corner(sk, pid, r)?;
        arcs.push(jstr(&f, "arc"));
    }
    // one radius drives all four: the other three become Equal
    let radii: Vec<String> = s::constraints(sk)
        .iter()
        .filter(|k| jv::s(k, "type") == "radius" && ids_of(k, "refs").first().is_some_and(|r0| arcs.contains(r0)))
        .map(|k| jstr(k, "id"))
        .collect();
    let drop: Vec<String> = radii.iter().skip(1).cloned().collect();
    s::remove_constraints(sk, &drop);
    for id in arcs.iter().skip(1) {
        add_c(sk, "equal", &[arcs[0].clone(), id.clone()])?;
    }
    Ok(jv::obj(vec![("lines", jv::strs(&lines)), ("arcs", jv::strs(&arcs)), ("made", made_with(&lines, &arcs))]))
}

// ---------------------------------------------------------------- circles

/// `circle2P(a, b)`: (centre, radius) through two points (a diameter), None when they are the same.
pub fn circle_2p(a: P2, b: P2) -> Option<(P2, f64)> {
    let r = dist(a, b) / 2.0;
    if r > 0.0 { Some(([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], r)) } else { None }
}

/// `circle3P(a, b, c)`: the circle through three points (None when they are in one line or two are the same).
pub fn circle_3p(a: P2, b: P2, c: P2) -> Option<(P2, f64)> {
    let d = 2.0 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
    let scale = js::max(js::max(dist(a, b), dist(b, c)), dist(a, c));
    if !(scale > 0.0) || js::abs(d) <= 1e-12 * scale * scale {
        return None;
    }
    let (a2, b2, c2) = (a[0] * a[0] + a[1] * a[1], b[0] * b[0] + b[1] * b[1], c[0] * c[0] + c[1] * c[1]);
    let ux = (a2 * (b[1] - c[1]) + b2 * (c[1] - a[1]) + c2 * (a[1] - b[1])) / d;
    let uy = (a2 * (c[0] - b[0]) + b2 * (a[0] - c[0]) + c2 * (b[0] - a[0])) / d;
    Some(([ux, uy], dist([ux, uy], a)))
}

/// What a tangent pick touches: a line through `a` along `u`, or the circle (`c`, `r`) of a circle or arc.
#[derive(Debug, Clone, Copy)]
pub enum Shape {
    L { a: P2, u: P2 },
    R { c: P2, r: f64 },
}

fn shape_of(sk: &Value, id: &str) -> Option<Shape> {
    let e = s::by_id(sk, id)?;
    match e.ty() {
        "line" => {
            let a = point_of(sk, e.str("p1"));
            let u = unit(sub(point_of(sk, e.str("p2")), a))?;
            Some(Shape::L { a, u })
        }
        "circle" | "arc" => Some(Shape::R { c: point_of(sk, e.str("c")), r: s::radius_of(sk, &e) }),
        _ => None,
    }
}

/// Where a circle (c, r) touches a shape: the foot on a line, the point on a circle along the centres' line.
fn touch_point(sh: &Shape, c: P2, _r: f64) -> P2 {
    match sh {
        Shape::L { a, u } => {
            let t = dot(sub(c, *a), *u);
            add(*a, mul(*u, t))
        }
        Shape::R { c: sc, r } => {
            let d = unit(sub(c, *sc)).unwrap_or([1.0, 0.0]);
            add(*sc, mul(d, *r))
        }
    }
}

/// Solve a 3 × 3 system J x = b (Cramer; None when singular).
fn solve3(j: &[[f64; 3]; 3], b: [f64; 3]) -> Option<[f64; 3]> {
    let det = |m: &[[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det(j);
    if !(js::abs(d) > 1e-300) {
        return None;
    }
    let mut out = [0.0; 3];
    for k in 0..3 {
        let mut m = *j;
        for i in 0..3 {
            m[i][k] = b[i];
        }
        out[k] = det(&m) / d;
    }
    Some(out)
}

/// A circle tangent to three picked lines / circles / arcs: `picks` = (id, where it was clicked). Every way of touching is solved by
/// Newton's method from the circle through the three clicks, and the circle whose touching points are nearest the clicks wins.
pub fn tangent_circle(sk: &Value, picks: &[(String, P2)]) -> Option<(P2, f64)> {
    if picks.len() != 3 {
        return None;
    }
    let mut sh: Vec<Shape> = Vec::new();
    for (id, _) in picks {
        sh.push(shape_of(sk, id)?);
    }
    let at: Vec<P2> = picks.iter().map(|p| p.1).collect();
    let mut scale = 1.0;
    for p in &at {
        scale = js::max(scale, len(*p));
    }
    for x in &sh {
        scale = js::max(
            scale,
            match x {
                Shape::R { c, r } => r + len(*c),
                Shape::L { a, .. } => len(*a),
            },
        );
    }
    let start = circle_3p(at[0], at[1], at[2])
        .unwrap_or(([(at[0][0] + at[1][0] + at[2][0]) / 3.0, (at[0][1] + at[1][1] + at[2][1]) / 3.0], scale / 4.0));
    // residual of one shape for a sign k: line: signed distance − k·r; circle: |c − ci| − (ri + k·r) (k = +1 outside, −1 inside)
    let res = |sh: &Shape, k: f64, x: [f64; 3]| -> (f64, [f64; 3]) {
        let c = [x[0], x[1]];
        let r = x[2];
        match sh {
            Shape::L { a, u } => {
                let n = left(*u);
                (dot(sub(c, *a), n) - k * r, [n[0], n[1], -k])
            }
            Shape::R { c: sc, r: sr } => {
                let d = sub(c, *sc);
                let l = if len(d) != 0.0 { len(d) } else { 1e-300 };
                if k > 0.0 {
                    (l - (sr + r), [d[0] / l, d[1] / l, -1.0])
                } else {
                    (l - js::abs(sr - r), [d[0] / l, d[1] / l, if r > *sr { -1.0 } else { 1.0 }])
                }
            }
        }
    };
    let mut best: Option<(P2, f64, f64)> = None;
    for mask in 0..8u32 {
        let signs: Vec<f64> = (0..3).map(|i| if (mask >> i) & 1 == 1 { 1.0 } else { -1.0 }).collect();
        let mut x = [start.0[0], start.0[1], start.1];
        let mut ok_run = false;
        for _ in 0..60 {
            let rows: Vec<(f64, [f64; 3])> = (0..3).map(|i| res(&sh[i], signs[i], x)).collect();
            let f = [rows[0].0, rows[1].0, rows[2].0];
            let j = [rows[0].1, rows[1].1, rows[2].1];
            if js::max_of(f.iter().map(|v| js::abs(*v))) <= 1e-12 * scale {
                ok_run = true;
                break;
            }
            let Some(dx) = solve3(&j, [-f[0], -f[1], -f[2]]) else { break };
            let mut k = 1.0;
            let step = js::max(js::max(js::abs(dx[0]), js::abs(dx[1])), js::abs(dx[2]));
            if step > scale {
                k = scale / step;
            }
            x = [x[0] + k * dx[0], x[1] + k * dx[1], x[2] + k * dx[2]];
        }
        if !ok_run || !(x[2] > 1e-9 * scale) {
            continue;
        }
        let c = [x[0], x[1]];
        let r = x[2];
        let mut score = 0.0;
        for i in 0..3 {
            score += dist(touch_point(&sh[i], c, r), at[i]);
        }
        if best.is_none_or(|b| score < b.2 - 1e-12 * scale) {
            best = Some((c, r, score));
        }
    }
    best.map(|b| (b.0, b.1))
}

/// Add a circle (c, r) and a tangent relation to each picked entity.
pub fn add_tangent_circle(sk: &mut Value, picks: &[(String, P2)]) -> Res<Value> {
    let Some((c, r)) = tangent_circle(sk, picks) else { return err("tangent_none") };
    let m = s::add_circle(sk, &At::Xy(c), r, false)?;
    let mid = jstr(&m, "id");
    for p in picks {
        // the geometry may already hold it: a refusal is not an error here
        let _ = add_c(sk, "tangent", &[p.0.clone(), mid.clone()]);
    }
    Ok(jv::obj(vec![("circle", mid.clone().into()), ("c", jv::pt2(c)), ("r", jv::num(r)), ("made", jv::strs(&[mid]))]))
}

// ---------------------------------------------------------------- polygons

/// Centre and first corner of a regular n-gon whose first side runs a → b, the polygon on the left of that side.
pub fn polygon_on_edge(a: P2, b: P2, n: f64) -> Option<(P2, P2)> {
    let sd = dist(a, b);
    let u = unit(sub(b, a));
    let u = u?;
    if !js::is_integer(n) || n < 3.0 {
        return None;
    }
    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let apothem = sd / 2.0 / js::tan(pi() / n);
    Some((add(mid, mul(left(u), apothem)), a))
}

pub fn add_polygon_on_edge(sk: &mut Value, a: &At, b: &At, n: f64) -> Res<Value> {
    let g = polygon_on_edge(xy(sk, a), xy(sk, b), n);
    let Some((c, v)) = g else { return err("polygon_side") };
    tl::add_polygon(sk, c, v, n)
}

/// Regular n-gon around a construction circle of centre c: m = the middle of one side (the circle's radius = |m − c|).
pub fn add_polygon_around(sk: &mut Value, c: &At, m: &At, n: f64) -> Res<Value> {
    if !js::is_integer(n) || n < 3.0 || n > 64.0 {
        return Err(t("model.sketch_tools.polygon_sides", &[]));
    }
    let (pc, pm) = (xy(sk, c), xy(sk, m));
    let ap = dist(pc, pm);
    if !(ap > 0.0) {
        return Err(t("model.sketch_tools.polygon_size", &[]));
    }
    let rr = ap / js::cos(pi() / n);
    let a0 = js::atan2(pm[1] - pc[1], pm[0] - pc[0]) - pi() / n;
    let r = tl::add_polygon(sk, pc, [pc[0] + rr * js::cos(a0), pc[1] + rr * js::sin(a0)], n)?;
    let inner = s::add_circle(sk, &At::Xy(pc), ap, true)?;
    let iid = jstr(&inner, "id");
    let circle = jstr(&r, "circle");
    let lines = ids_of(&r, "lines");
    add_c(sk, "concentric", &[circle.clone(), iid.clone()])?;
    add_c(sk, "tangent", &[lines[0].clone(), iid.clone()])?;
    Ok(jv::obj(vec![
        ("circle", iid.clone().into()),
        ("outer", circle.into()),
        ("lines", jv::strs(&lines)),
        ("made", made_with(&[iid], &ids_of(&r, "made"))),
    ]))
}

// ---------------------------------------------------------------- slots

/// The two centres of a slot whose tips are a and b (overall length |ab|), width w.
pub fn slot_overall(a: P2, b: P2, w: f64) -> Option<[P2; 2]> {
    let l = dist(a, b);
    let u = unit(sub(b, a))?;
    if !(w > 0.0) || !(l > w) {
        return None;
    }
    Some([add(a, mul(u, w / 2.0)), add(b, mul(u, -w / 2.0))])
}

/// The two centres of a slot from its middle c and one centre b.
pub fn slot_centre(c: P2, b: P2) -> [P2; 2] {
    [[2.0 * c[0] - b[0], 2.0 * c[1] - b[1]], b]
}

pub fn add_slot_overall(sk: &mut Value, a: &At, b: &At, w: f64) -> Res<Value> {
    let Some(cs) = slot_overall(xy(sk, a), xy(sk, b), w) else { return err("slot_overall") };
    tl::add_slot(sk, cs[0], cs[1], w)
}

/// A straight slot drawn from its middle: the centres' construction line carries the middle point (midpoint relation).
pub fn add_slot_from_centre(sk: &mut Value, c: &At, b: &At, w: f64) -> Res<Value> {
    let pc = xy(sk, c);
    let [pa, pb] = slot_centre(pc, xy(sk, b));
    let mut r = tl::add_slot(sk, pa, pb, w)?;
    let centres = ids_of(&r, "centres");
    let axis = s::add_line(sk, &At::Id(centres[0].clone()), &At::Id(centres[1].clone()), true)?;
    let aid = jstr(&axis, "id");
    let mid = s::add_point(sk, pc[0], pc[1], false);
    add_c(sk, "midpoint", &[mid.clone(), aid.clone()])?;
    let made = made_with(&ids_of(&r, "made"), std::slice::from_ref(&aid));
    jv::set(&mut r, "axis", aid.into());
    jv::set(&mut r, "middle", mid.into());
    jv::set(&mut r, "made", made);
    Ok(r)
}

/// A slot bent along an arc: centre c, the slot's middle line from s to e (counter-clockwise, or clockwise when `ccw` is false),
/// width w. Two concentric arcs and two half-circle ends, each end tangent to both long sides at the points they share.
pub fn add_arc_slot(sk: &mut Value, c: &At, st: &At, e: &At, w: f64, ccw: bool) -> Res<Value> {
    let (pc, ps, pe) = (xy(sk, c), xy(sk, st), xy(sk, e));
    let rr = dist(pc, ps);
    if !(rr > 0.0) || !(dist(pc, pe) > 0.0) {
        return err("slot_arc");
    }
    if !(w > 0.0) || !(w / 2.0 < rr) {
        return err("slot_arc_width");
    }
    let mut t0 = js::atan2(ps[1] - pc[1], ps[0] - pc[0]);
    let mut t1 = js::atan2(pe[1] - pc[1], pe[0] - pc[0]);
    if !ccw {
        std::mem::swap(&mut t0, &mut t1);
    }
    let mut sweep = t1 - t0;
    while sweep <= 0.0 {
        sweep += 2.0 * pi();
    }
    while sweep > 2.0 * pi() {
        sweep -= 2.0 * pi();
    }
    if sweep * rr <= 1e-9 * js::max(1.0, rr) || sweep >= 2.0 * pi() - 1e-9 {
        return err("slot_arc");
    }
    // the ends' half circles must not meet across the slot
    if 2.0 * rr * js::sin(sweep / 2.0) <= w {
        return err("slot_arc_short");
    }
    let at = |r: f64, t: f64| [pc[0] + r * js::cos(t), pc[1] + r * js::sin(t)];
    let ro = rr + w / 2.0;
    let ri = rr - w / 2.0;
    let cid = s::add_point(sk, pc[0], pc[1], false);
    let mut pt = |sk: &mut Value, p: P2| s::add_point(sk, p[0], p[1], false);
    let os = pt(sk, at(ro, t0));
    let oe = pt(sk, at(ro, t0 + sweep));
    let is = pt(sk, at(ri, t0));
    let ie = pt(sk, at(ri, t0 + sweep));
    let cs = pt(sk, at(rr, t0));
    let ce = pt(sk, at(rr, t0 + sweep));
    let arc = |sk: &mut Value, c: &str, a: &str, b: &str| {
        let id = s::next_id(sk, "a");
        let v = jv::obj(vec![("id", id.as_str().into()), ("type", "arc".into()), ("c", c.into()), ("s", a.into()), ("e", b.into())]);
        (id, v)
    };
    let (outer, v_outer) = arc(sk, &cid, &os, &oe);
    let (inner, v_inner) = arc(sk, &cid, &is, &ie);
    let (cap_s, v_cap_s) = arc(sk, &cs, &is, &os);
    let (cap_e, v_cap_e) = arc(sk, &ce, &oe, &ie);
    for v in [v_outer, v_inner, v_cap_s, v_cap_e] {
        push_entity(sk, v);
    }
    for (cap, side) in [(&cap_s, &outer), (&cap_s, &inner), (&cap_e, &outer), (&cap_e, &inner)] {
        add_c(sk, "tangent", &[cap.clone(), side.clone()])?;
    }
    Ok(jv::obj(vec![
        ("made", jv::strs(&[outer.clone(), inner.clone(), cap_s.clone(), cap_e.clone()])),
        ("centre", cid.into()),
        ("arcs", jv::strs(&[outer, inner])),
        ("caps", jv::strs(&[cap_s, cap_e])),
        ("ends", jv::strs(&[cs, ce])),
    ]))
}

// ---------------------------------------------------------------- midpoint line

pub fn add_mid_line(sk: &mut Value, m: &At, e: &At) -> Res<Value> {
    let (pm, pe) = (xy(sk, m), xy(sk, e));
    if !(dist(pm, pe) > 0.0) {
        return err("line_short");
    }
    let l = s::add_line(sk, &At::Xy([2.0 * pm[0] - pe[0], 2.0 * pm[1] - pe[1]]), &At::Xy(pe), false)?;
    let mid = s::add_point(sk, pm[0], pm[1], false);
    add_c(sk, "midpoint", &[mid.clone(), jstr(&l, "id")])?;
    Ok(jv::obj(vec![
        ("id", jstr(&l, "id").into()),
        ("p1", jstr(&l, "p1").into()),
        ("p2", jstr(&l, "p2").into()),
        ("middle", mid.into()),
        ("made", jv::strs(&[jstr(&l, "id")])),
    ]))
}

// ---------------------------------------------------------------- chamfer

/// One line that ends at a corner: its id, the end at the corner (`mine`) and the far end (`other`).
#[derive(Debug, Clone, PartialEq)]
pub struct CornerEnd {
    pub line: String,
    pub mine: String,
    pub other: String,
}

/// The two lines that end at the corner point (empty when there are not exactly two distinct lines).
pub fn corner_lines(sk: &Value, point_id: &str) -> Vec<CornerEnd> {
    let Some(at) = s::point_xy(sk, point_id) else { return vec![] };
    let tol = 1e-6 * js::max(1.0, s::extent(sk));
    let mut ends = Vec::new();
    for e in s::entities(sk) {
        if jv::s(e, "type") != "line" || jv::truthy(e.get("construction")) {
            continue;
        }
        let (p1, p2) = (jstr(e, "p1"), jstr(e, "p2"));
        for (mine, other) in [(p1.clone(), p2.clone()), (p2, p1)] {
            if dist(point_of(sk, &mine), at) <= tol {
                ends.push(CornerEnd { line: jstr(e, "id"), mine, other });
            }
        }
    }
    if ends.len() == 2 && ends[0].line != ends[1].line { ends } else { vec![] }
}

/// The corner's angle between its two lines (radians, 0..π).
pub fn corner_angle(sk: &Value, point_id: &str) -> Option<f64> {
    let ends = corner_lines(sk, point_id);
    if ends.is_empty() {
        return None;
    }
    let p = point_of(sk, point_id);
    let u1 = unit(sub(point_of(sk, &ends[0].other), p));
    let u2 = unit(sub(point_of(sk, &ends[1].other), p));
    match (u1, u2) {
        (Some(a), Some(b)) => Some(js::acos(js::max(-1.0, js::min(1.0, dot(a, b))))),
        _ => None,
    }
}

/// Cut a corner of two lines with a straight line: d1 along the first line (`first_line` id, else the first found), d2 along the other.
pub fn chamfer_corner(sk: &mut Value, point_id: &str, d1: f64, d2: f64, first_line: Option<&str>) -> Res<Value> {
    if !(d1 > 0.0) || !(d2 > 0.0) {
        return err("chamfer_size");
    }
    let mut ends = corner_lines(sk, point_id);
    if ends.is_empty() {
        return Err(t("model.sketch.fillet_two_lines", &[]));
    }
    if first_line.is_some_and(|f| ends[1].line == f) {
        ends.swap(0, 1);
    }
    let p = point_of(sk, point_id);
    let (a, b) = (ends[0].clone(), ends[1].clone());
    let (fa, fb) = (point_of(sk, &a.other), point_of(sk, &b.other));
    let (la, lb) = (dist(fa, p), dist(fb, p));
    let u1 = unit(sub(fa, p));
    let u2 = unit(sub(fb, p));
    let (Some(u1), Some(u2)) = (u1, u2) else { return Err(t("model.sketch.fillet_in_line", &[])) };
    if js::abs(cross(u1, u2)) < 1e-9 {
        return Err(t("model.sketch.fillet_in_line", &[]));
    }
    let tol = tol_of(sk);
    if d1 >= la - tol || d2 >= lb - tol {
        return err("chamfer_too_big");
    }
    let t1 = add(p, mul(u1, d1));
    let t2 = add(p, mul(u2, d2));
    let ida = a.mine.clone();
    let mut idb = b.mine.clone();
    if ida == idb {
        idb = s::add_point(sk, p[0], p[1], false);
        if let Some(l) = s::by_id_mut(sk, &b.line) {
            if jv::s(l, "p1") == ida {
                jv::set(l, "p1", idb.as_str().into());
            } else {
                jv::set(l, "p2", idb.as_str().into());
            }
        }
    }
    let removed: Vec<String> = s::constraints(sk)
        .iter()
        .filter(|k| {
            let r = ids_of(k, "refs");
            r.contains(&ida) || r.contains(&idb)
        })
        .map(|k| jstr(k, "id"))
        .collect();
    s::remove_constraints(sk, &removed);
    for (id, t_) in [(&ida, t1), (&idb, t2)] {
        if let Some(e) = s::by_id_mut(sk, id) {
            jv::set(e, "x", jv::num(t_[0]));
            jv::set(e, "y", jv::num(t_[1]));
        }
    }
    let seq = jv::n(sk, "seq");
    jv::set(sk, "seq", jv::num(seq + 1.0));
    let cut_id = format!("l{}", js::num_str(seq));
    push_entity(
        sk,
        jv::obj(vec![("id", cut_id.as_str().into()), ("type", "line".into()), ("p1", ida.as_str().into()), ("p2", idb.as_str().into())]),
    );
    Ok(jv::obj(vec![
        ("line", cut_id.clone().into()),
        ("removed", jv::unum(removed.len())),
        ("made", jv::strs(&[cut_id])),
        ("d1", jv::num(d1)),
        ("d2", jv::num(d2)),
    ]))
}

/// Second distance of a chamfer d along the first line at `angle_deg` to it (sine rule in the corner's triangle).
pub fn chamfer_second(sk: &Value, point_id: &str, d: f64, angle_deg: f64) -> Res<f64> {
    let th = corner_angle(sk, point_id);
    let al = angle_deg * pi() / 180.0;
    let Some(th) = th else { return Err(t("model.sketch.fillet_two_lines", &[])) };
    let rest = pi() - al - th;
    if !(al > 0.0) || !(rest > 1e-9) {
        return err("chamfer_angle");
    }
    Ok(d * js::sin(al) / js::sin(rest))
}

pub fn chamfer_angle(sk: &mut Value, point_id: &str, d: f64, angle_deg: f64, first_line: Option<&str>) -> Res<Value> {
    let mut ends = corner_lines(sk, point_id);
    if first_line.is_some_and(|f| !ends.is_empty() && ends[1].line == f) {
        ends.swap(0, 1);
    }
    let second = chamfer_second(sk, point_id, d, angle_deg)?;
    let first = ends.first().map(|e| e.line.clone());
    chamfer_corner(sk, point_id, d, second, first.as_deref())
}

// ---------------------------------------------------------------- endless construction lines

/// How long the stored part of an endless line is: its second point only gives the direction.
pub fn xline_length(sk: &Value) -> f64 {
    js::max(10.0, s::extent(sk) / 4.0)
}

/// An endless construction line through p (a position or a point id) along dir.
pub fn add_xline(sk: &mut Value, p: &At, dir: P2) -> Res<Value> {
    let Some(u) = unit(dir) else { return err("xline_dir") };
    let pp = xy(sk, p);
    let l = xline_length(sk);
    let line = s::add_line(sk, p, &At::Xy(add(pp, mul(u, l))), true)?;
    let id = jstr(&line, "id");
    if let Some(e) = s::by_id_mut(sk, &id) {
        jv::set(e, "endless", true.into());
    }
    let mut out = line;
    jv::set(&mut out, "made", jv::strs(&[id]));
    Ok(out)
}

/// The bisector of two lines that cross: through the crossing, the half pointing toward `toward`. → (point, direction).
pub fn bisector(sk: &Value, line_a: &str, line_b: &str, toward: Option<P2>) -> Option<(P2, Option<P2>)> {
    let (Some(Shape::L { a: aa, u: au }), Some(Shape::L { a: ba, u: bu })) = (shape_of(sk, line_a), shape_of(sk, line_b)) else {
        return None;
    };
    let den = cross(au, bu);
    if js::abs(den) < 1e-12 {
        return None;
    }
    let ta = cross(sub(ba, aa), bu) / den;
    let x = add(aa, mul(au, ta));
    let sum = unit(add(au, bu));
    let diff = unit(sub(au, bu));
    let want = toward.and_then(|t| unit(sub(t, x)));
    let pick = match (want, sum, diff) {
        (None, s_, _) => s_,
        (_, s_, None) => s_,
        (_, None, d) => d,
        (Some(w), Some(s_), Some(d)) => Some(if js::abs(dot(s_, w)) >= js::abs(dot(d, w)) { s_ } else { d }),
    };
    Some((x, pick))
}

/// The tangent of a circle or arc at the point nearest `at`. → (point, direction).
pub fn tangent_at(sk: &Value, round: &str, at: P2) -> Option<(P2, P2)> {
    let Some(Shape::R { c, r }) = shape_of(sk, round) else { return None };
    let d = unit(sub(at, c))?;
    Some((add(c, mul(d, r)), left(d)))
}

/// Clip an endless line through a, b (any two of its points) to the box [x0, y0, x1, y1]; None when it misses.
pub fn clip_endless(a: P2, b: P2, bx: [f64; 4]) -> Option<[P2; 2]> {
    let u = unit(sub(b, a))?;
    let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
    for (k, mn, mx) in [(0, bx[0], bx[2]), (1, bx[1], bx[3])] {
        if js::abs(u[k]) < 1e-15 {
            if a[k] < mn || a[k] > mx {
                return None;
            }
            continue;
        }
        let mut t0 = (mn - a[k]) / u[k];
        let mut t1 = (mx - a[k]) / u[k];
        if t0 > t1 {
            std::mem::swap(&mut t0, &mut t1);
        }
        lo = js::max(lo, t0);
        hi = js::min(hi, t1);
    }
    if lo <= hi { Some([add(a, mul(u, lo)), add(a, mul(u, hi))]) } else { None }
}

// ---------------------------------------------------------------- 0.16 MW.1251: an ellipse from its box; a rectangle free to turn

/// The ellipse that fills the box with opposite corners a and b: (centre, major axis end on the longer side, minor radius).
pub fn ellipse_box(a: P2, b: P2) -> Res<(P2, P2, f64)> {
    let w = js::abs(b[0] - a[0]);
    let h = js::abs(b[1] - a[1]);
    let tiny = 1e-9 * js::max(js::max(1.0, w), h);
    if !(w > tiny && h > tiny) {
        return err("ellipse_box");
    }
    let c = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    Ok(if w >= h { (c, [c[0] + w / 2.0, c[1]], h / 2.0) } else { (c, [c[0], c[1] + h / 2.0], w / 2.0) })
}

/// `reachOf(sk, ids)` of sketch-sizes.js: the picked ids, the points of the picked pieces and the points tied to them by Coincident.
pub fn reach_of(sk: &Value, ids: &[String]) -> HashSet<String> {
    let mut out: HashSet<String> = HashSet::new();
    for id in ids {
        out.insert(id.clone());
        if id != ORIGIN {
            if let Some(e) = s::by_id(sk, id) {
                if e.ty() != "point" {
                    for p in s::points_of(&e) {
                        if p != ORIGIN {
                            out.insert(p);
                        }
                    }
                }
            }
        }
    }
    let mut grew = true;
    while grew {
        grew = false;
        for c in s::constraints(sk) {
            if jv::s(c, "type") != "coincident" {
                continue;
            }
            let refs = ids_of(c, "refs");
            if refs.iter().any(|r| r != ORIGIN && s::by_id(sk, r).is_none_or(|e| e.ty() != "point")) {
                continue;
            }
            let (Some(a), Some(b)) = (refs.first(), refs.get(1)) else { continue };
            for (x, y) in [(a, b), (b, a)] {
                if out.contains(x) && x != ORIGIN && !out.contains(y) && y != ORIGIN {
                    out.insert(y.clone());
                    grew = true;
                }
            }
        }
    }
    out
}

/// The four lines that close with square corners, one of which is (or ends at) one of `ids`: in order round the rectangle, or None.
pub fn find_rect(sk: &Value, ids: &[String]) -> Option<Vec<String>> {
    let lines: Vec<&Value> = s::entities(sk)
        .iter()
        .filter(|e| jv::s(e, "type") == "line" && !jv::truthy(e.get("endless")) && !jv::truthy(e.get("derived")))
        .collect();
    let mut reach: HashMap<String, HashSet<String>> = HashMap::new();
    let picked: HashSet<&String> = ids.iter().collect();
    let dir = |l: &Value| unit(sub(point_of(sk, jv::s(l, "p2")), point_of(sk, jv::s(l, "p1"))));
    let square = |a: &Value, b: &Value| match (dir(a), dir(b)) {
        (Some(u), Some(v)) => js::abs(dot(u, v)) < 2e-3,
        _ => false,
    };
    let id = |l: &Value| jstr(l, "id");
    let mut starts: Vec<&Value> = lines.iter().copied().filter(|l| picked.contains(&id(l))).collect();
    starts.extend(
        lines.iter().copied().filter(|l| !picked.contains(&id(l)) && (picked.contains(&jstr(l, "p1")) || picked.contains(&jstr(l, "p2")))),
    );
    #[allow(clippy::too_many_arguments)]
    fn walk<'a>(
        sk: &Value,
        lines: &[&'a Value],
        reach: &mut HashMap<String, HashSet<String>>,
        first: &'a Value,
        path: &mut Vec<&'a Value>,
        end: &str,
        square: &dyn Fn(&Value, &Value) -> bool,
    ) -> bool {
        let last = *path.last().unwrap_or(&first);
        let at = reach.entry(end.to_string()).or_insert_with(|| reach_of(sk, &[end.to_string()])).clone();
        if path.len() == 4 {
            return at.contains(jv::s(first, "p1")) && square(last, first);
        }
        for &l in lines {
            if path.iter().any(|p| jv::s(p, "id") == jv::s(l, "id"))
                || jv::truthy(l.get("construction")) != jv::truthy(first.get("construction"))
                || !square(last, l)
            {
                continue;
            }
            let other = if at.contains(jv::s(l, "p1")) {
                Some(jstr(l, "p2"))
            } else if at.contains(jv::s(l, "p2")) {
                Some(jstr(l, "p1"))
            } else {
                None
            };
            if let Some(o) = other {
                path.push(l);
                if walk(sk, lines, reach, first, path, &o, square) {
                    return true;
                }
                path.pop();
            }
        }
        false
    }
    for first in starts {
        let mut path = vec![first];
        let end = jstr(first, "p2");
        if walk(sk, &lines, &mut reach, first, &mut path, &end, &square) {
            return Some(path.iter().map(|l| jstr(l, "id")).collect());
        }
    }
    None
}

/// The relations of the given types among the rectangle's own sides and corners.
fn rect_own(sk: &Value, lines: &[String], types: &[&str]) -> Vec<Value> {
    let mut own: HashSet<String> = lines.iter().cloned().collect();
    for id in lines {
        if let Some(l) = s::by_id(sk, id) {
            for p in reach_of(sk, &[l.str("p1").to_string(), l.str("p2").to_string()]) {
                own.insert(p);
            }
        }
    }
    s::constraints(sk)
        .iter()
        .filter(|c| types.contains(&jv::s(c, "type")) && ids_of(c, "refs").iter().all(|r| own.contains(r)))
        .cloned()
        .collect()
}

/// The rectangle at `ids` and whether it is held level (by Horizontal / Vertical): (lines, level), or None.
pub fn rect_state(sk: &Value, ids: &[String]) -> Option<(Vec<String>, bool)> {
    let lines = find_rect(sk, ids)?;
    let level = !rect_own(sk, &lines, &["horizontal", "vertical"]).is_empty();
    Some((lines, level))
}

/// `describe(c, fmt)` of sketch.js with its own number format (tolerance and decimals, reference sizes, edge sides).
fn describe_with(c: &Value, fmt: &dyn Fn(f64) -> String) -> String {
    let ty = jv::s(c, "type");
    match s::def_of(ty) {
        None => return ty.to_string(),
        Some(Err(())) => return "undefined".to_string(),
        Some(Ok(d)) if !d.dim => return t(d.label_key, &[]),
        Some(Ok(_)) => {}
    }
    let label = s::label_of(ty).unwrap_or_default();
    if jv::truthy(c.get("tol")) || c.get("dec").is_some() {
        let mut bare = c.clone();
        jv::del(&mut bare, "tol");
        jv::del(&mut bare, "dec");
        let dec = jv::as_num(c.get("dec")).filter(|x| *x >= 0.0).map(|x| x as usize);
        let text =
            if c.get("dec").is_none() { describe_with(&bare, fmt) } else { describe_with(&bare, &|v| crate::dim_figures::fmt_num(v, dec)) };
        let words =
            if jv::truthy(c.get("tol")) { crate::dim_figures::tol_words(c.get("tol").unwrap_or(&Value::Null)) } else { String::new() };
        return if words.is_empty() { text } else { format!("{text} {words}") };
    }
    if jv::truthy(c.get("driven")) {
        let mut plain = c.clone();
        jv::set(&mut plain, "driven", false.into());
        return t("model.sketch.describe.driven", &[("text", F::S(describe_with(&plain, fmt)))]);
    }
    let value = fmt(jv::n(c, "value"));
    match ty {
        "angle" | "diameter" | "radius" | "offset" => return t(&format!("model.sketch.describe.{ty}"), &[("value", F::S(value))]),
        _ => {}
    }
    let ends: Vec<String> = jv::arr(c.get("side")).iter().map(|x| js::str_of(Some(x))).filter(|x| x != "center").collect();
    if ends.len() == 1 {
        return t(
            if ends[0] == "far" { "model.sketch.describe.far" } else { "model.sketch.describe.near" },
            &[("label", F::S(label)), ("value", F::S(value))],
        );
    }
    if ends.len() == 2 {
        return t(
            "model.sketch.describe.edges",
            &[
                ("label", F::S(label)),
                ("value", F::S(value)),
                ("first", F::S(t(&format!("model.sketch.edge.{}", ends[0]), &[]))),
                ("second", F::S(t(&format!("model.sketch.edge.{}", ends[1]), &[]))),
            ],
        );
    }
    t("model.sketch.describe.dim", &[("label", F::S(label)), ("value", F::S(value))])
}

/// mode "free": the rectangle at `ids` loses its Horizontal and Vertical relations and gets one Perpendicular and two Parallels
/// (five degrees of freedom: place, turn, width, height; a level one has four). mode "level": back again, turned to the nearer level.
/// Refuses in words, changing nothing, when there is no rectangle or when something on it would fight.
pub fn rect_relations(sk: &mut Value, ids: &[String], mode: &str) -> Res<Value> {
    let Some(lines) = find_rect(sk, ids) else { return err("not_rect") };
    let add_rel = |sk: &mut Value, ty: &str, refs: &[String]| -> Res<String> { Ok(jstr(&add_c(sk, ty, refs)?, "id")) };
    let ctypes = ["horizontal", "vertical", "perpendicular", "parallel"];
    if mode == "free" {
        let drop: Vec<String> = rect_own(sk, &lines, &ctypes).iter().map(|c| jstr(c, "id")).collect();
        s::remove_constraints(sk, &drop);
        let c1 = add_rel(sk, "perpendicular", &[lines[0].clone(), lines[1].clone()])?;
        let c2 = add_rel(sk, "parallel", &[lines[0].clone(), lines[2].clone()])?;
        let c3 = add_rel(sk, "parallel", &[lines[1].clone(), lines[3].clone()])?;
        return Ok(jv::obj(vec![("lines", jv::strs(&lines)), ("constraints", jv::strs(&[c1, c2, c3]))]));
    }
    let (p1, p2) = {
        let l0 = s::by_id(sk, &lines[0]);
        let l0 = l0.as_ref();
        (l0.map(|l| l.str("p1").to_string()).unwrap_or_default(), l0.map(|l| l.str("p2").to_string()).unwrap_or_default())
    };
    let (a, b) = (point_of(sk, &p1), point_of(sk, &p2));
    let angle = js::atan2(b[1] - a[1], b[0] - a[0]);
    let q = js::round(angle / (pi() / 2.0));
    let turn = angle - q * pi() / 2.0;
    let flat = q % 2.0 == 0.0;
    let level = |sv: &mut Value| -> Res<Vec<String>> {
        let drop: Vec<String> = rect_own(sv, &lines, &ctypes).iter().map(|c| jstr(c, "id")).collect();
        s::remove_constraints(sv, &drop);
        let mut corners: Vec<String> = Vec::new();
        for id in &lines {
            let (q1, q2) = s::by_id(sv, id).map(|l| (l.str("p1").to_string(), l.str("p2").to_string())).unwrap_or_default();
            let mut reach: Vec<String> = reach_of(sv, &[q1.clone(), q2.clone()]).into_iter().collect();
            // a Set keeps insertion order in the JS (the picked ids first); the order only matters for ties, none here: points move independently
            reach.sort();
            for p in reach {
                if p != ORIGIN && !corners.contains(&p) {
                    corners.push(p);
                }
            }
        }
        let at: Vec<P2> = lines.iter().map(|id| s::by_id(sv, id).map(|l| point_of(sv, l.str("p1"))).unwrap_or([f64::NAN; 2])).collect();
        let c = [at.iter().map(|p| p[0]).sum::<f64>() / 4.0, at.iter().map(|p| p[1]).sum::<f64>() / 4.0];
        let (cs, sn) = (js::cos(-turn), js::sin(-turn));
        for id in &corners {
            let Some(e) = s::by_id_mut(sv, id) else { continue };
            if jv::s(e, "type") != "point" {
                continue;
            }
            let (dx, dy) = (jv::n(e, "x") - c[0], jv::n(e, "y") - c[1]);
            jv::set(e, "x", jv::num(c[0] + dx * cs - dy * sn));
            jv::set(e, "y", jv::num(c[1] + dx * sn + dy * cs));
        }
        let mut made = Vec::new();
        for (i, id) in lines.iter().enumerate() {
            made.push(add_rel(sv, if (i % 2 == 0) == flat { "horizontal" } else { "vertical" }, std::slice::from_ref(id))?);
        }
        Ok(made)
    };
    let mut trial = sk.clone();
    let mut before_sk = sk.clone();
    let before = solve_sketch(&mut before_sk, None, None);
    let made = level(&mut trial)?;
    let res = solve_sketch(&mut trial, None, None);
    let had: HashSet<&String> = before.conflicts.iter().chain(before.redundant.iter()).collect();
    let new_bad: Vec<String> = res.conflicts.iter().chain(res.redundant.iter()).filter(|id| !had.contains(id)).cloned().collect();
    if !res.ok || !new_bad.is_empty() {
        let mut own: HashSet<String> = lines.iter().cloned().collect();
        for id in &lines {
            if let Some(l) = s::by_id(sk, id) {
                own.insert(l.str("p1").to_string());
                own.insert(l.str("p2").to_string());
            }
        }
        let cons: Vec<&Value> = s::constraints(sk).iter().collect();
        let there = |c: &Value| ids_of(c, "refs").iter().any(|r| own.contains(r)) && !made.contains(&jstr(c, "id"));
        let mut fight: Vec<&Value> =
            cons.iter().copied().filter(|c| new_bad.contains(&jstr(c, "id")) && !made.contains(&jstr(c, "id"))).collect();
        if fight.is_empty() {
            fight = cons
                .iter()
                .copied()
                .filter(|c| there(c) && ["angle", "hdistance", "vdistance", "fix"].contains(&jv::s(c, "type")))
                .collect();
        }
        if fight.is_empty() {
            fight = cons.iter().copied().filter(|c| there(c) && s::is_dim(jv::s(c, "type"))).collect();
        }
        let fmt = |v: f64| js::num_str(js::round(v * 1000.0) / 1000.0);
        let list = fight.iter().take(4).map(|c| describe_with(c, &fmt)).collect::<Vec<_>>().join(", ");
        return Err(if list.is_empty() {
            t("model.sketch_shapes.level_cannot", &[])
        } else {
            t("model.sketch_shapes.level_fights", &[("list", F::S(list))])
        });
    }
    let constraints = level(sk)?;
    Ok(jv::obj(vec![
        ("lines", jv::strs(&lines)),
        ("constraints", jv::strs(&constraints)),
        ("turned", jv::num(js::abs(turn) * 180.0 / pi())),
    ]))
}
