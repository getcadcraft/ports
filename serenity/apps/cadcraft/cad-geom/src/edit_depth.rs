//! edit-depth.js (CadCraft 0.17.0, ORS.30): editing depth. No DOM. edit-depth-cmd.js has EXTRIM and OFFSETGAPTYPE.
//!
//! - [`side_of`]: which side of the cutting edge p is on (a closed edge: +1 outside, −1 inside)
//! - [`extrim_plan`]: everything crossing the edge, trimmed on the side of `side`
//! - [`offset_gap`]: `offset_entity` with a polyline's outer corners extended (0), filleted (1) or chamfered (2)
//! - [`offset_both`]: both sides at once; an open line, arc or polyline with cap `flat` / `round` becomes ONE closed polyline
//! - [`quick_measure`] / [`quick_ghosts`]: MEASUREGEOM › Quick
//!
//! `copyArrayOffsets`, `copyMeasureOffsets` and `copyDivideOffsets` are `cc_engine::cmd::modify` (`copy_array_offsets` …).

use cc_cad::entity::{Entity, Geo, Poly, Vertex};
use cc_cad::js;
use cc_geom::P2;
use serde_json::{Value, json};

use crate::edit::{offset_entity, path_of, piece_entity, trim_result, trim_split};
use crate::geom::{Blocks, Prim, TAU, bulge_arc, dist, dist_to_prim, intersect, poly_prims_of, prim_length, prim_param, prim_point, prims};
use crate::jsmath::JsMath;
use crate::pick::point_in_poly;

/// What an EXTRIM edge may be.
pub const EXTRIM_EDGES: [&str; 8] = ["line", "arc", "circle", "poly", "ellipse", "spline", "xline", "ray"];
const TRIMMABLE: [&str; 6] = ["line", "arc", "circle", "poly", "xline", "ray"];

fn unbounded(e: &Entity) -> bool {
    matches!(e.typ(), "xline" | "ray")
}
fn is_closed(e: &Entity) -> bool {
    match &e.geo {
        Geo::Circle(_) => true,
        Geo::Poly(p) => p.is_closed(),
        Geo::Ellipse(el) => el.t1 - el.t0 >= TAU - 1e-9,
        _ => e.typ() == "spline" && js::truthy(e.get("closed")),
    }
}
fn pieces_for(e: &Entity, blocks: Option<&Blocks>) -> Vec<Prim> {
    if matches!(e.geo, Geo::Poly(_)) { poly_prims_of(e) } else { prims(e, blocks) }
}

/// `sideOf(edge, p)`: which side of the edge p is on. Closed edge: −1 inside, +1 outside. Open edge: the side of its nearest piece,
/// +1 = left of the way it was drawn.
pub fn side_of(edge: &Entity, p: P2) -> i32 {
    if is_closed(edge) {
        return match path_of(edge) {
            Some((pts, _)) if point_in_poly(p, &pts) => -1,
            _ => 1,
        };
    }
    let ps = pieces_for(edge, None);
    let mut best: Option<&Prim> = None;
    let mut bd = f64::INFINITY;
    for q in &ps {
        let d = dist_to_prim(q, p);
        if d < bd {
            bd = d;
            best = Some(q);
        }
    }
    let Some(best) = best else { return 1 };
    let tt = prim_param(best, p, true);
    let at = prim_point(best, tt);
    let (mut dx, mut dy);
    if best.is_l() {
        dx = best.x2 - best.x1;
        dy = best.y2 - best.y1;
    } else {
        let a = best.a0 + (best.a1 - best.a0) * tt;
        dx = -a.jsin();
        dy = a.jcos();
        if best.rev == Some(true) {
            dx = -dx;
            dy = -dy;
        }
    }
    if dx * (p.y - at.y) - dy * (p.x - at.x) >= 0.0 { 1 } else { -1 }
}

fn edge_dist(edge: &Entity, p: P2, blocks: Option<&Blocks>) -> f64 {
    prims(edge, blocks).iter().fold(f64::INFINITY, |d, q| js::min(d, dist_to_prim(q, p)))
}
/// A point a little way into a piece from one of its ends.
fn inward(piece: &Entity, from_end: bool) -> Option<P2> {
    let ps = pieces_for(piece, None);
    let first = ps.first()?;
    let last = ps.last()?;
    let total: f64 = ps.iter().map(|q| if q.inf { 1.0 } else { prim_length(q) }).sum();
    let q = if from_end { last } else { first };
    let l = if q.inf { 1.0 } else { prim_length(q) };
    let step = js::min(l / 2.0, total * 0.01) / (if l != 0.0 && !l.is_nan() { l } else { 1.0 });
    let mut tt = if from_end { 1.0 - step } else { step };
    if q.rev == Some(true) {
        tt = 1.0 - tt;
    }
    if q.inf {
        let far = js::hypot(q.x2 - q.x1, q.y2 - q.y1);
        tt = if from_end { 1.0 - 1.0 / far } else { 1.0 / far };
    }
    Some(prim_point(q, tt))
}
fn ends_of(piece: &Entity) -> Option<[P2; 2]> {
    let ps = pieces_for(piece, None);
    let a = ps.first()?;
    let b = ps.last()?;
    Some([prim_point(a, if a.rev == Some(true) { 1.0 } else { 0.0 }), prim_point(b, if b.rev == Some(true) { 0.0 } else { 1.0 })])
}

/// One object EXTRIM changes: what stays of it and the pieces that go.
#[derive(Clone, Debug, PartialEq)]
pub struct ExtrimItem {
    pub id: Option<u64>,
    pub keep: Vec<Entity>,
    pub cut: Vec<Entity>,
}

/// `extrimPlan(entities, edge, side, blocks)`: every object that crosses the cutting edge loses its pieces on the side of `side` (those
/// that start at the edge there). Objects that do not cross the edge are left alone.
pub fn extrim_plan(entities: &[Entity], edge: &Entity, side: P2, blocks: Option<&Blocks>) -> Vec<ExtrimItem> {
    if !EXTRIM_EDGES.contains(&edge.typ()) {
        return Vec::new();
    }
    let want = side_of(edge, side);
    let mut out = Vec::new();
    let mut scale: f64 = 1.0;
    for q in prims(edge, blocks) {
        if !q.inf {
            scale = js::max(js::max(scale, (if q.is_l() { q.x1 } else { q.cx }).abs()), (if q.is_l() { q.y1 } else { q.cy }).abs());
        }
    }
    let tol = scale * 1e-7;
    for e in entities {
        if (e.id.is_some() && e.id == edge.id) || !TRIMMABLE.contains(&e.typ()) {
            continue;
        }
        let Some(split) = trim_split(e, std::slice::from_ref(edge), blocks, false) else { continue };
        if split.pieces.len() < 2 && !(split.closed && !split.pieces.first().is_some_and(|p| p.whole)) {
            continue;
        }
        let mut gone: Vec<usize> = Vec::new();
        for i in 0..split.pieces.len() {
            let Some(piece) = piece_entity(&split, i) else { continue };
            let Some(ends) = ends_of(&piece) else { continue };
            let [e0, e1] = ends;
            for from_end in [false, true] {
                let end = if from_end { e1 } else { e0 };
                if !unbounded(e) && edge_dist(edge, end, blocks) > tol {
                    continue; // this end is the object's own end, not a cut
                }
                if unbounded(e) && edge_dist(edge, end, blocks) > 1e-3 {
                    continue;
                }
                if inward(&piece, from_end).is_some_and(|q| side_of(edge, q) == want) {
                    gone.push(i);
                    break;
                }
            }
        }
        if gone.is_empty() {
            continue;
        }
        if let Some(keep) = trim_result(&split, &gone) {
            let cut = gone.iter().filter_map(|&i| piece_entity(&split, i)).collect();
            out.push(ExtrimItem { id: e.id, keep, cut });
        }
    }
    out
}

fn with_pts(e: &Entity, pts: Vec<Vertex>) -> Entity {
    let mut o = e.clone();
    if let Geo::Poly(p) = &mut o.geo {
        p.pts = pts;
    }
    o
}

/// `offsetGap(e, d, side, gapType)`: OFFSET with the gap setting: where a polyline's two straight segments move apart at a corner, 0
/// extends them to meet (what `offset_entity` does), 1 joins them with an arc round the old corner, 2 with a straight cut.
pub fn offset_gap(e: &Entity, d: f64, side: P2, gap_type: i32) -> Option<Entity> {
    let r = offset_entity(e, d, side)?;
    let (Geo::Poly(pl), Geo::Poly(rp)) = (&e.geo, &r.geo) else { return Some(r) };
    if gap_type != 1 && gap_type != 2 {
        return Some(r);
    }
    let p = &pl.pts;
    let n = p.len();
    let straight = |i: usize| p.get(i).is_some_and(|v| v.bulge().abs() < 1e-12);
    let closed = pl.is_closed();
    let segs = if closed { n } else { n.saturating_sub(1) };
    let dir = |i: usize| -> Option<P2> {
        let a = p.get(i)?;
        let b = p.get((i + 1) % n)?;
        let l = js::hypot(b.x - a.x, b.y - a.y);
        (l > 1e-12).then(|| P2::new((b.x - a.x) / l, (b.y - a.y) / l))
    };
    // which way the copy went: from a straight segment's start to the same vertex of the copy, against the segment's left normal
    let mut sgn = 0.0;
    let mut i = 0;
    while i < segs && sgn == 0.0 {
        if straight(i)
            && let (Some(u), Some(pi), Some(ri)) = (dir(i), p.get(i), rp.pts.get(i))
        {
            let s = -u.y * (ri.x - pi.x) + u.x * (ri.y - pi.y);
            if s.abs() > 1e-12 {
                sgn = if s > 0.0 { 1.0 } else { -1.0 };
            }
        }
        i += 1;
    }
    if sgn == 0.0 {
        return Some(r);
    }
    let mut pts: Vec<Vertex> = Vec::new();
    for (i, ri) in rp.pts.iter().enumerate() {
        let has_prev = closed || i > 0;
        let has_next = i < segs || closed;
        let ip = (i + n - 1) % n;
        let u = if has_prev && straight(ip) { dir(ip) } else { None };
        let v = if has_next && i < n && straight(i % n) { dir(i % n) } else { None };
        let (Some(u), Some(v)) = (u, v) else {
            pts.push(ri.clone());
            continue;
        };
        if i >= n {
            pts.push(ri.clone());
            continue;
        }
        let z = u.x * v.y - u.y * v.x;
        if !(sgn * z < -1e-12) {
            pts.push(ri.clone()); // an inner corner (or no corner): the segments already meet
            continue;
        }
        let Some(vv) = p.get(i) else {
            pts.push(ri.clone());
            continue;
        };
        let (p1x, p1y) = (vv.x - u.y * d * sgn, vv.y + u.x * d * sgn);
        let (p2x, p2y) = (vv.x - v.y * d * sgn, vv.y + v.x * d * sgn);
        let turn = (z).jatan2(u.x * v.x + u.y * v.y);
        let mut a = Vertex::new(p1x, p1y, if gap_type == 1 { (turn / 4.0).jtan() } else { 0.0 });
        a.extra = Default::default();
        let b = Vertex::new(p2x, p2y, ri.bulge());
        pts.push(a);
        pts.push(b);
    }
    Some(with_pts(&r, pts))
}

/// `asPoints(e)`: a line, arc or polyline as polyline points `(x, y, b)` (an arc becomes one bulge segment).
pub fn as_points(e: &Entity) -> Vec<(f64, f64, f64)> {
    match &e.geo {
        Geo::Poly(pl) => pl.pts.iter().map(|p| (p.x, p.y, p.bulge())).collect(),
        Geo::Line(l) => vec![(l.x1, l.y1, 0.0), (l.x2, l.y2, 0.0)],
        _ => {
            let ps = prims(e, None);
            let Some(p) = ps.first() else { return Vec::new() };
            let a = prim_point(p, 0.0);
            let z = prim_point(p, 1.0);
            vec![(a.x, a.y, ((p.a1 - p.a0) / 4.0).jtan()), (z.x, z.y, 0.0)]
        }
    }
}

/// Direction of travel at the start (`at_end` false) or end of the segment p → q with bulge b.
fn tangent_at(p: (f64, f64), q: (f64, f64), b: f64, at_end: bool) -> P2 {
    let (mut tx, mut ty);
    if b.abs() < 1e-12 {
        tx = q.0 - p.0;
        ty = q.1 - p.1;
    } else {
        let a = bulge_arc(P2::new(p.0, p.1), P2::new(q.0, q.1), b);
        let at = if at_end { q } else { p };
        let (rx, ry) = (at.0 - a.cx, at.1 - a.cy);
        tx = -ry;
        ty = rx; // counter-clockwise
        if b < 0.0 {
            tx = -tx;
            ty = -ty;
        }
    }
    let l = js::hypot(tx, ty);
    let l = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    P2::new(tx / l, ty / l)
}

/// What `offsetBoth` answers: `{ ok, entities, why, capsIgnored }`.
#[derive(Clone, Debug, PartialEq)]
pub struct OffsetBoth {
    pub ok: bool,
    pub entities: Vec<Entity>,
    /// `"object"` | `"far"` when not ok
    pub why: Option<&'static str>,
    pub caps_ignored: bool,
}

/// `offsetBoth(e, d, gapType, cap)`: the copies on each side of e, d away. cap `none` gives the two copies; `flat` / `round` on an OPEN
/// line, arc or polyline give one closed polyline (side one forward, an end, side two back, the other end; a round end is a half circle,
/// bulge ±1, bulging away from the object). A closed polyline or a circle gives its inside and outside copy, no caps (`caps_ignored`).
pub fn offset_both(e: &Entity, d: f64, gap_type: i32, cap: &str) -> OffsetBoth {
    let ps = prims(e, None);
    let no = |why| OffsetBoth { ok: false, entities: Vec::new(), why: Some(why), caps_ignored: false };
    if !matches!(e.typ(), "line" | "arc" | "circle" | "poly") || ps.is_empty() || !(d > 0.0) {
        return no("object");
    }
    let Some(p) = ps.first() else { return no("object") };
    let m = prim_point(p, 0.5);
    let n = if p.is_l() { P2::new(-(p.y2 - p.y1), p.x2 - p.x1) } else { P2::new(m.x - p.cx, m.y - p.cy) };
    let nl0 = js::hypot(n.x, n.y);
    let nl = if nl0 == 0.0 || nl0.is_nan() { 1.0 } else { nl0 };
    let h = 1e-4 * js::max(1.0, d);
    let sa = P2::new(m.x + n.x / nl * h, m.y + n.y / nl * h);
    let sb = P2::new(m.x - n.x / nl * h, m.y - n.y / nl * h);
    let (Some(a_ent), Some(b_ent)) = (offset_gap(e, d, sa, gap_type), offset_gap(e, d, sb, gap_type)) else { return no("far") };
    let closed_obj = matches!(e.geo, Geo::Circle(_)) || matches!(&e.geo, Geo::Poly(pl) if pl.is_closed());
    if cap == "none" || closed_obj {
        return OffsetBoth { ok: true, entities: vec![a_ent, b_ent], why: None, caps_ignored: closed_obj && cap != "none" };
    }
    let a = as_points(&a_ent);
    let b = as_points(&b_ent);
    let (na, nb) = (a.len(), b.len());
    if na < 2 || nb < 1 {
        return no("far");
    }
    let at = |v: &[(f64, f64, f64)], i: usize| v.get(i).copied().unwrap_or((f64::NAN, f64::NAN, f64::NAN));
    // end tangents of the object itself, from the first copy's own segments (same directions as the object's)
    let (a2, a1, a0) = (at(&a, na - 2), at(&a, na - 1), at(&a, 0));
    let t_end = tangent_at((a2.0, a2.1), (a1.0, a1.1), a2.2, true);
    let t_start = tangent_at((a0.0, a0.1), (at(&a, 1).0, at(&a, 1).1), a0.2, false);
    let cap_b = |from: (f64, f64, f64), to: (f64, f64, f64), t: P2| -> f64 {
        // bulge of the end from→to, bulging along t
        if cap == "flat" {
            return 0.0;
        }
        if (to.0 - from.0) * t.y - (to.1 - from.1) * t.x < 0.0 { 1.0 } else { -1.0 }
    };
    let mut pts: Vec<(f64, f64, f64)> = a.clone();
    if let Some(last) = pts.last_mut() {
        last.2 = cap_b(a1, at(&b, nb - 1), t_end);
    }
    for j in 0..nb {
        let i = nb - 1 - j;
        let bi = at(&b, i);
        let bb = if i > 0 { -at(&b, i - 1).2 } else { cap_b(at(&b, 0), a0, P2::new(-t_start.x, -t_start.y)) };
        pts.push((bi.0, bi.1, bb));
    }
    let mut out = a_ent.clone();
    out.geo = Geo::Poly(Poly { pts: pts.iter().map(|q| Vertex::new(q.0, q.1, q.2)).collect(), closed: Some(true) });
    // the shape fields of a line or arc do not belong on a polyline
    for k in ["x1", "y1", "x2", "y2", "cx", "cy", "r", "a0", "a1"] {
        out.extra.remove(k);
    }
    OffsetBoth { ok: true, entities: vec![out], why: None, caps_ignored: false }
}

// ---------------------------------------------------------------------------
// MEASUREGEOM › Quick

/// The four directions a quick measure looks in.
pub const DIRS: [&str; 4] = ["right", "up", "left", "down"];

/// The nearest object along one direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub x: f64,
    pub y: f64,
    pub d: f64,
    pub id: Option<u64>,
}
/// A corner angle between two straight neighbours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuickAngle {
    pub at: P2,
    pub a: f64,
    pub between: [&'static str; 2],
}
/// `quickMeasure` answer.
#[derive(Clone, Debug, PartialEq)]
pub struct QuickMeasure {
    pub hits: [Option<Hit>; 4],
    pub span_x: Option<f64>,
    pub span_y: Option<f64>,
    pub angles: Vec<QuickAngle>,
}

/// A hit with the primitive it was found on and that primitive's identity (entity index, primitive index).
type Found = (Hit, Prim, (usize, usize));

/// `quickMeasure(entities, cur, { blocks, ang, reach })`: what lies round the cursor: the nearest object along each of the four axis
/// directions (the axes turned by `ang`, the UCS), the clear width and height between them, and the angle between two straight neighbours
/// that meet.
pub fn quick_measure(entities: &[Entity], cur: P2, blocks: Option<&Blocks>, ang: f64, reach: f64) -> QuickMeasure {
    // per direction: the hit, the primitive it was found on and that primitive's identity (entity index, primitive index)
    let mut slots: Vec<Option<Found>> = vec![None; 4];
    let far = 1e7;
    let rays: Vec<Prim> = (0..4)
        .map(|i| {
            let a = ang + f64::from(i) * std::f64::consts::PI / 2.0;
            Prim::l(cur.x, cur.y, cur.x + a.jcos() * far, cur.y + a.jsin() * far)
        })
        .collect();
    for (ei, e) in entities.iter().enumerate() {
        if matches!(e.typ(), "text" | "point" | "hatch" | "dim" | "mleader" | "viewport") {
            continue;
        }
        for (qi, q) in prims(e, blocks).iter().enumerate() {
            if q.boxed {
                continue;
            }
            for (r, slot) in rays.iter().zip(slots.iter_mut()) {
                for x in intersect(r, q, false, false) {
                    let d = dist(cur, x);
                    if d < 1e-9 || d > reach {
                        continue;
                    }
                    if slot.as_ref().is_none_or(|s| d < s.0.d) {
                        *slot = Some((Hit { x: x.x, y: x.y, d, id: e.id }, *q, (ei, qi)));
                    }
                }
            }
        }
    }
    let hits: [Option<Hit>; 4] = [0, 1, 2, 3].map(|i| slots.get(i).and_then(|s| s.as_ref()).map(|s| s.0));
    let h = |i: usize| hits.get(i).copied().flatten();
    let span_x = match (h(2), h(0)) {
        (Some(l), Some(r)) => Some(l.d + r.d),
        _ => None,
    };
    let span_y = match (h(1), h(3)) {
        (Some(u), Some(dn)) => Some(u.d + dn.d),
        _ => None,
    };
    let mut angles = Vec::new();
    for (i, name_a) in DIRS.iter().enumerate() {
        let j = (i + 1) % 4;
        let Some(name_b) = DIRS.get(j) else { continue };
        let (Some(Some((a, pa, sa))), Some(Some((b, pb, sb)))) = (slots.get(i), slots.get(j)) else { continue };
        if !pa.is_l() || !pb.is_l() || sa == sb {
            continue;
        }
        let Some(x) = intersect(pa, pb, true, true).first().copied() else { continue };
        let (ua, ub) = (P2::new(a.x - x.x, a.y - x.y), P2::new(b.x - x.x, b.y - x.y));
        let (la, lb) = (js::hypot(ua.x, ua.y), js::hypot(ub.x, ub.y));
        if la < 1e-9 || lb < 1e-9 {
            continue;
        }
        let c = js::max(-1.0, js::min(1.0, (ua.x * ub.x + ua.y * ub.y) / (la * lb)));
        angles.push(QuickAngle { at: x, a: c.jacos(), between: [name_a, name_b] });
    }
    QuickMeasure { hits, span_x, span_y, angles }
}

/// `quickGhosts(m, cur, { fmt, fmtAngle, h, ang })`: preview objects for a quick measure: a ray to each neighbour with its length, and each
/// corner angle (text height h). `fmt` and `fmt_angle` default to the JavaScript's `String(Number(v.toFixed(4)))` and
/// `String(Number((a * 180 / π).toFixed(2))) + '°'` when None.
pub fn quick_ghosts(
    m: &QuickMeasure,
    cur: P2,
    fmt: Option<&dyn Fn(f64) -> String>,
    fmt_angle: Option<&dyn Fn(f64) -> String>,
    h: f64,
    ang: f64,
) -> Vec<Value> {
    let dflt = |v: f64, k: usize| js::num_to_string(js::str_to_number(&js::to_fixed(v, k)));
    let f = |v: f64| fmt.map_or_else(|| dflt(v, 4), |f| f(v));
    let fa = |a: f64| fmt_angle.map_or_else(|| format!("{}°", dflt(a * 180.0 / std::f64::consts::PI, 2)), |f| f(a));
    let mut out = Vec::new();
    for hit in m.hits.iter().flatten() {
        out.push(json!({"type": "line", "x1": cur.x, "y1": cur.y, "x2": hit.x, "y2": hit.y, "ghost": true}));
        out.push(json!({"type": "text", "x": (cur.x + hit.x) / 2.0, "y": (cur.y + hit.y) / 2.0, "h": h, "rot": ang, "s": f(hit.d),
            "ha": "center", "va": "bottom", "ghost": true}));
    }
    for a in &m.angles {
        out.push(json!({"type": "text", "x": a.at.x, "y": a.at.y, "h": h, "rot": ang, "s": fa(a.a), "ha": "left", "va": "bottom", "ghost": true}));
    }
    out
}
