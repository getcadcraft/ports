//! geom.js, 0.17.0 pieces the earlier port lacks: deferred perpendiculars and tangents (MW.200), the geometric centre and the
//! centre cue (MW.849), the loops a fill is drawn with, a SOLID's outline, the dimension extension-line test (s-3261), the
//! viewport view-centre turn (CAD-TWIST-SAVE) and a few small helpers. Names are the JS names in snake_case.
//!
//! Not ported here: `shadowOf` (ocs.js: an object on a tilted plane as the plan sees it), so an object with an `ext` is
//! treated as it stands.

#[allow(unused_imports)]
use crate::jsmath::JsMath;
use cc_cad::Block;
use cc_cad::entity::{Entity, Geo, Inf, Vertex};
use cc_cad::js;
use cc_geom::P2;
use serde_json::Value;

use crate::block_box::prims_near;
use crate::dims::dim_line_points;
use crate::geom::*;
use crate::pick::{Circ, TanOther, resolve_tangent, tangent_from};

/// The piece of an object a deferred snap was picked on: a straight one or a round one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    L { x1: f64, y1: f64, x2: f64, y2: f64 },
    A { cx: f64, cy: f64, r: f64 },
}

/// A deferred perpendicular `{ c, near }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Per {
    pub c: Piece,
    pub near: P2,
}

/// A deferred tangent `{ c, near }` (the circle it touches).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tan {
    pub c: Circ,
    pub near: P2,
}

/// A point that may carry a deferred tangent or perpendicular (`{ x, y, tan?, per? }`).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct End {
    pub x: f64,
    pub y: f64,
    pub tan: Option<Tan>,
    pub per: Option<Per>,
}

/// What `resolveDeferred` answers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Resolved {
    /// `null`
    Nothing,
    /// `{ no: 'parallel' }`: two lines that are not parallel
    NoParallel,
    /// the first end
    One(P2),
    /// the first and second ends (both were deferred)
    Two(P2, P2),
}

/// `footOnLine(p, c)`: the foot of the perpendicular from p on the line through c's two points.
pub fn foot_on_line(q: P2, c: &Piece) -> Option<P2> {
    let Piece::L { x1, y1, x2, y2 } = *c else { return None };
    let (dx, dy) = (x2 - x1, y2 - y1);
    let l2 = dx * dx + dy * dy;
    if !(l2 > 0.0) {
        return None;
    }
    let t = ((q.x - x1) * dx + (q.y - y1) * dy) / l2;
    Some(p(x1 + t * dx, y1 + t * dy))
}

/// `diameterEnds(c, ux, uy)`: the two ends of the circle's diameter along the direction (ux, uy).
pub fn diameter_ends(c: &Circ, ux: f64, uy: f64) -> Vec<P2> {
    let l = js::hypot(ux, uy);
    if !(l > EPS) {
        return Vec::new();
    }
    let x = (ux / l) * c.r;
    let y = (uy / l) * c.r;
    vec![p(c.cx + x, c.cy + y), p(c.cx - x, c.cy - y)]
}

/// `nearestTo(list, q)`: the point of the list nearest q (the first of equals), or None for an empty list.
pub fn nearest_to(list: &[P2], q: P2) -> Option<P2> {
    let mut it = list.iter().copied();
    let first = it.next()?;
    Some(it.fold(first, |m, x| if dist(x, q) < dist(m, q) { x } else { m }))
}

fn circ_of(a: &Piece) -> Circ {
    match *a {
        Piece::A { cx, cy, r } => Circ { cx, cy, r },
        Piece::L { .. } => Circ { cx: f64::NAN, cy: f64::NAN, r: f64::NAN },
    }
}

/// `perpFoot(per, p)`: the foot of the perpendicular from point p on the deferred piece (a round one: of its two feet, the one
/// nearer the pick).
pub fn perp_foot(per: &Per, q: P2) -> Option<P2> {
    match per.c {
        Piece::L { .. } => foot_on_line(q, &per.c),
        Piece::A { cx, cy, .. } => nearest_to(&diameter_ends(&circ_of(&per.c), q.x - cx, q.y - cy), per.near),
    }
}

/// What `perpPair` answers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PerpPair {
    Nothing,
    NoParallel,
    Pair(P2, P2),
}

/// `perpPair(a, b)`: the line square to both deferred pieces: [on a, on b], null, or `{ no: 'parallel' }` for two lines that are
/// not parallel.
pub fn perp_pair(a: &Per, b: &Per) -> PerpPair {
    match (a.c, b.c) {
        (Piece::L { x1: ax1, y1: ay1, x2: ax2, y2: ay2 }, Piece::L { x1: bx1, y1: by1, x2: bx2, y2: by2 }) => {
            let (ux, uy, vx, vy) = (ax2 - ax1, ay2 - ay1, bx2 - bx1, by2 - by1);
            if (ux * vy - uy * vx).abs() > 1e-9 * js::hypot(ux, uy) * js::hypot(vx, vy) {
                return PerpPair::NoParallel;
            }
            let Some(pp) = foot_on_line(a.near, &a.c) else { return PerpPair::Nothing };
            let Some(qq) = foot_on_line(pp, &b.c) else { return PerpPair::Nothing };
            if dist(pp, qq) > EPS { PerpPair::Pair(pp, qq) } else { PerpPair::Nothing }
        }
        (Piece::L { x1, y1, x2, y2 }, Piece::A { cx, cy, .. }) => {
            // square to a line and to a circle: through the center
            let f = foot_on_line(p(cx, cy), &a.c);
            let q = nearest_to(&diameter_ends(&circ_of(&b.c), -(y2 - y1), x2 - x1), b.near);
            match (f, q) {
                (Some(f), Some(q)) if dist(f, q) > EPS => PerpPair::Pair(f, q),
                _ => PerpPair::Nothing,
            }
        }
        (Piece::A { .. }, Piece::L { .. }) => match perp_pair(b, a) {
            PerpPair::Pair(x, y) => PerpPair::Pair(y, x),
            o => o,
        },
        (Piece::A { cx: acx, cy: acy, .. }, Piece::A { cx: bcx, cy: bcy, .. }) => {
            // two circles: along the line of centers
            let (dx, dy) = (bcx - acx, bcy - acy);
            let pp = nearest_to(&diameter_ends(&circ_of(&a.c), dx, dy), a.near);
            let qq = nearest_to(&diameter_ends(&circ_of(&b.c), dx, dy), b.near);
            match (pp, qq) {
                (Some(pp), Some(qq)) if dist(pp, qq) > EPS => PerpPair::Pair(pp, qq),
                _ => PerpPair::Nothing,
            }
        }
    }
}

/// `tanPerp(tan, per)`: a line touching the tangent's circle and square to the perpendicular's piece: [touch point, foot], or None.
pub fn tan_perp(tan: &Tan, per: &Per) -> Option<(P2, P2)> {
    let t = tan.c;
    match per.c {
        Piece::L { x1, y1, x2, y2 } => {
            // the line runs along P's normal, so it touches where the radius runs along P
            let touches: Vec<(P2, P2)> = diameter_ends(&t, x2 - x1, y2 - y1)
                .into_iter()
                .filter_map(|q| foot_on_line(q, &per.c).map(|f| (q, f)))
                .filter(|(q, f)| dist(*q, *f) > EPS)
                .collect();
            let mut it = touches.into_iter();
            let first = it.next()?;
            Some(it.fold(first, |m, x| if dist(x.0, tan.near) < dist(m.0, tan.near) { x } else { m }))
        }
        Piece::A { cx, cy, .. } => {
            // square to a circle: through its center
            let pc = p(cx, cy);
            let touch = nearest_to(&tangent_from(pc, &t), tan.near)?;
            let foot = nearest_to(&diameter_ends(&circ_of(&per.c), touch.x - pc.x, touch.y - pc.y), per.near)?;
            if dist(touch, foot) > EPS { Some((touch, foot)) } else { None }
        }
    }
}

/// `resolveDeferred(first, other)`: answers a line whose first end is a deferred snap (`first.tan` or `first.per`) once the other
/// end is known: the first end, or both when both ends were deferred, or nothing / not-parallel when no line fits.
pub fn resolve_deferred(first: &End, other: &End) -> Resolved {
    let pair = |r: Option<(P2, P2)>| r.map_or(Resolved::Nothing, |(a, b)| Resolved::Two(a, b));
    if let Some(ft) = &first.tan {
        if let Some(op) = &other.per {
            return pair(tan_perp(ft, op));
        }
        let o = match &other.tan {
            Some(ot) => TanOther::Tan(ot.c, ot.near),
            None => TanOther::Point(p(other.x, other.y)),
        };
        return match resolve_tangent(&ft.c, ft.near, o) {
            None => Resolved::Nothing,
            Some(v) => match (v.first(), v.get(1)) {
                (Some(a), Some(b)) => Resolved::Two(*a, *b),
                (Some(a), None) => Resolved::One(*a),
                _ => Resolved::Nothing,
            },
        };
    }
    let Some(fp) = &first.per else { return Resolved::Nothing };
    if let Some(op) = &other.per {
        return match perp_pair(fp, op) {
            PerpPair::Pair(a, b) => Resolved::Two(a, b),
            PerpPair::NoParallel => Resolved::NoParallel,
            PerpPair::Nothing => Resolved::Nothing,
        };
    }
    if let Some(ot) = &other.tan {
        return match tan_perp(ot, fp) {
            Some((a, b)) => Resolved::Two(b, a),
            None => Resolved::Nothing,
        };
    }
    match perp_foot(fp, p(other.x, other.y)) {
        Some(f) if dist(f, p(other.x, other.y)) > EPS => Resolved::One(f),
        _ => Resolved::Nothing,
    }
}

/// One snap candidate `{ kind: 'perp', x, y, defer, pr }` that `deferPerp` adds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeferSnap {
    pub kind: &'static str,
    pub x: f64,
    pub y: f64,
    pub defer: Piece,
    pub pr: f64,
}

/// `deferPerp(out, p, q, r, line)`: the pointer on a piece with nothing to measure from yet: a deferred perpendicular at the
/// nearest point of it. `line`: a construction line or ray itself (its prim is a very long stand-in segment: the foot is worked
/// from its own point and direction instead).
pub fn defer_perp(out: &mut Vec<DeferSnap>, pr: &Prim, q: P2, r: f64, line: Option<&Inf>) {
    let n = prim_point(pr, prim_param(pr, q, true));
    if !(dist(n, q) <= r) {
        return;
    }
    let piece = match line {
        Some(l) => Piece::L { x1: l.x, y1: l.y, x2: l.x + l.dx, y2: l.y + l.dy },
        None if pr.is_l() => Piece::L { x1: pr.x1, y1: pr.y1, x2: pr.x2, y2: pr.y2 },
        None => Piece::A { cx: pr.cx, cy: pr.cy, r: pr.r },
    };
    out.push(DeferSnap { kind: "perp", x: n.x, y: n.y, defer: piece, pr: 8.0 });
}

// ---------------------------------------------------------------------------------------------------------------
// Geometric centre

/// `centreOfRing(v)`: the area centroid of a closed polyline, arc segments included; None when it encloses no area. Summed about
/// the first vertex, so a drawing far from 0,0 loses no digits.
pub fn centre_of_ring(v: &[Vertex]) -> Option<P2> {
    let n = v.len();
    let v0 = v.first()?;
    let (ox, oy) = (v0.x, v0.y);
    let (mut area, mut mx, mut my, mut around) = (0.0, 0.0, 0.0, 0.0);
    for i in 0..n {
        let (pp, qq) = (v.get(i)?, v.get((i + 1) % n)?);
        let (px, py, qx, qy) = (pp.x - ox, pp.y - oy, qq.x - ox, qq.y - oy);
        let cross = px * qy - qx * py;
        area += cross / 2.0;
        mx += (px + qx) * cross / 6.0;
        my += (py + qy) * cross / 6.0;
        let b = pp.b.filter(|x| truthy(*x)).unwrap_or(0.0);
        let chord = js::hypot(qx - px, qy - py);
        around += chord;
        if b.abs() <= 1e-12 || !(chord > EPS) {
            continue;
        }
        // the circular segment between the chord and the arc; a positive bulge lies to the right of p -> q and adds area
        let (rx, ry) = ((qy - py) / chord, -(qx - px) / chord);
        let (midx, midy) = ((px + qx) / 2.0, (py + qy) / 2.0);
        let (a, x, y);
        if b.abs() < 1e-3 {
            // a very flat arc: a parabola to within b^2 (the circle's own formulas would cancel)
            let h = b * chord / 2.0;
            a = (2.0 / 3.0) * chord * h;
            x = midx + 0.4 * h * rx;
            y = midy + 0.4 * h * ry;
        } else {
            let th = 4.0 * b.abs().jatan();
            let r = chord / (2.0 * (th / 2.0).jsin().abs());
            let k = th - th.jsin();
            let (ux, uy) = if b > 0.0 { (rx, ry) } else { (-rx, -ry) }; // from the arc's centre towards its middle
            let sag = b.abs() * chord / 2.0;
            let (cx, cy) = (midx + ux * (sag - r), midy + uy * (sag - r));
            let d = 4.0 * r * (th / 2.0).jsin().jpow(3.0) / (3.0 * k);
            a = js::sign(b) * r * r * k / 2.0;
            x = cx + d * ux;
            y = cy + d * uy;
        }
        area += a;
        mx += a * x;
        my += a * y;
    }
    if !(area.abs() > 1e-12 * around * around) {
        return None;
    }
    Some(p(ox + mx / area, oy + my / area))
}

/// `geometricCentre(e)`: the area centroid of a closed polyline, arc segments included; None for an open one or one that encloses
/// no area.
pub fn geometric_centre(e: &Entity) -> Option<P2> {
    let Geo::Poly(pl) = &e.geo else { return None };
    if !pl.is_closed() || pl.pts.len() < 2 {
        return None;
    }
    centre_of_ring(&pl.pts)
}

/// What `centreCue` answers: `{ kind: 'gcen' | 'cen', x, y, d }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CentreCue {
    pub kind: &'static str,
    pub x: f64,
    pub y: f64,
    pub d: f64,
}

/// `centreCue(e, q, r, kinds, blocks)`: the centre a pointer resting on this object's outline brings up. A closed polyline gives its
/// geometric centre; a circle, arc or ellipse (also an arc of a polyline or a block) its centre.
pub fn centre_cue(e: &Entity, q: P2, r: f64, kinds: &[&str], blocks: Option<&Blocks>) -> Option<CentreCue> {
    let has = |k: &str| kinds.contains(&k);
    if matches!(e.geo, Geo::Text(_) | Geo::Point(_) | Geo::Xline(_) | Geo::Ray(_)) {
        return None;
    }
    let is_ellipse = matches!(e.geo, Geo::Ellipse(_));
    let closed_poly = matches!(&e.geo, Geo::Poly(pl) if pl.is_closed());
    let whole = is_ellipse && has("cen");
    let area = has("gcen") && closed_poly;
    let round = matches!(e.geo, Geo::Circle(_) | Geo::Arc(_) | Geo::Poly(_) | Geo::Insert(_));
    if !whole && !area && !(has("cen") && round) {
        return None;
    }
    let mut d = f64::INFINITY;
    let mut arc: Option<Prim> = None;
    let mut arc_d = f64::INFINITY;
    for pr in prims_near(e, blocks, q, r, 0) {
        if pr.boxed {
            continue;
        }
        let n = prim_point(&pr, prim_param(&pr, q, true));
        let dn = dist(n, q);
        if dn < d {
            d = dn;
        }
        if !pr.is_l() && dn < arc_d {
            arc_d = dn;
            arc = Some(pr);
        }
    }
    if !(d <= r) {
        return None;
    }
    if area && let Some(c) = geometric_centre(e) {
        return Some(CentreCue { kind: "gcen", x: c.x, y: c.y, d });
    }
    if whole && let Geo::Ellipse(el) = &e.geo {
        return Some(CentreCue { kind: "cen", x: el.cx, y: el.cy, d });
    }
    match arc {
        Some(a) if has("cen") && arc_d <= r => Some(CentreCue { kind: "cen", x: a.cx, y: a.cy, d: arc_d }),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Fills: loops and a SOLID's outline

/// `loopArea2(l)`: twice the signed area of a flat x,y loop.
pub fn loop_area2(l: &[f64]) -> f64 {
    let n = l.len();
    let g = |i: usize| l.get(i).copied().unwrap_or(f64::NAN);
    let mut a = 0.0;
    let mut i = 0;
    while i < n {
        let j = (i + 2) % n;
        a += g(i) * g(j + 1) - g(j) * g(i + 1);
        i += 2;
    }
    a
}

/// `loopInside(l, x, y)`: is the point inside the flat loop (even-odd)?
pub fn loop_inside(l: &[f64], x: f64, y: f64) -> bool {
    let g = |i: usize| l.get(i).copied().unwrap_or(f64::NAN);
    let mut c = false;
    let n = l.len();
    if n < 2 {
        return false;
    }
    let (mut i, mut j) = (0usize, n - 2);
    while i < n {
        if (g(i + 1) > y) != (g(j + 1) > y) && x < (g(j) - g(i)) * (y - g(i + 1)) / (g(j + 1) - g(i + 1)) + g(i) {
            c = !c;
        }
        j = i;
        i += 2;
    }
    c
}

fn reverse_loop(l: &[f64]) -> Vec<f64> {
    let n = l.len();
    let mut r = vec![f64::NAN; n];
    let mut i = 0;
    while i + 1 < n {
        if let Some(a) = r.get_mut(n - 2 - i) {
            *a = l.get(i).copied().unwrap_or(f64::NAN);
        }
        if let Some(b) = r.get_mut(n - 1 - i) {
            *b = l.get(i + 1).copied().unwrap_or(f64::NAN);
        }
        i += 2;
    }
    r
}

/// `nonzeroLoops(loops)`: a fill's loops (flat x,y arrays) turned so that the non-zero rule fills what the even-odd rule fills for
/// this one object: outer loops counter-clockwise, a loop inside one other clockwise, and so on by depth.
pub fn nonzero_loops(loops: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let ls: Vec<&Vec<f64>> = loops.iter().filter(|l| l.len() >= 6).collect();
    if ls.len() < 2 {
        return ls.iter().map(|l| if loop_area2(l) < 0.0 { reverse_loop(l) } else { (*l).clone() }).collect();
    }
    let boxes: Vec<[f64; 4]> = ls
        .iter()
        .map(|l| {
            let (mut a, mut b, mut c, mut d) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
            let mut i = 0;
            while i + 1 < l.len() {
                let (x, y) = (l.get(i).copied().unwrap_or(f64::NAN), l.get(i + 1).copied().unwrap_or(f64::NAN));
                a = js::min(a, x);
                b = js::min(b, y);
                c = js::max(c, x);
                d = js::max(d, y);
                i += 2;
            }
            [a, b, c, d]
        })
        .collect();
    ls.iter()
        .enumerate()
        .map(|(i, l)| {
            let (x, y) = (l.first().copied().unwrap_or(f64::NAN), l.get(1).copied().unwrap_or(f64::NAN));
            let mut depth = 0;
            for (j, bx) in boxes.iter().enumerate() {
                if j != i && x >= bx[0] && x <= bx[2] && y >= bx[1] && y <= bx[3] && ls.get(j).is_some_and(|lj| loop_inside(lj, x, y)) {
                    depth += 1;
                }
            }
            let ccw = loop_area2(l) > 0.0;
            if ccw == (depth % 2 == 0) { (*l).clone() } else { reverse_loop(l) }
        })
        .collect()
}

fn seg_x(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let o = |u: [f64; 2], v: [f64; 2], w: [f64; 2]| js::sign((v[0] - u[0]) * (w[1] - u[1]) - (v[1] - u[1]) * (w[0] - u[0]));
    o(a, b, c) * o(a, b, d) < 0.0 && o(c, d, a) * o(c, d, b) < 0.0
}

/// `solidOutline(p)`: the outline of a SOLID / TRACE from its four corners as the file lists them (the 3rd and 4th may be missing).
/// The format draws them 1, 2, 4, 3; some files hold them in outline order (1, 2, 3, 4) instead: the order that does not cross
/// itself is taken, 1, 2, 4, 3 when both don't.
pub fn solid_outline(a: [f64; 2], b: [f64; 2], c: Option<[f64; 2]>, d: Option<[f64; 2]>) -> Vec<[f64; 2]> {
    let (Some(c), Some(d)) = (c, d) else {
        let mut v = vec![a, b];
        if let Some(t) = c.or(d) {
            v.push(t);
        }
        return v;
    };
    if d[0] == c[0] && d[1] == c[1] {
        return vec![a, b, c];
    }
    let std = [a, b, d, c];
    let crosses = |q: [[f64; 2]; 4]| seg_x(q[0], q[1], q[2], q[3]) || seg_x(q[1], q[2], q[3], q[0]);
    if crosses(std) && !crosses([a, b, c, d]) { vec![a, b, c, d] } else { std.to_vec() }
}

// ---------------------------------------------------------------------------------------------------------------
// Small helpers

/// `vpModelCentre(dc, t, tw)`: a viewport's stored view centre (display coordinates, `dcx`, `dcy`) plus its target (`tx`, `ty`) ->
/// the model point at the viewport's centre. Each argument is what `Number(v) || 0` gives in the JS (a missing one is 0).
pub fn vp_model_centre(dcx: f64, dcy: f64, tx: f64, ty: f64, tw: f64) -> P2 {
    let z = |v: f64| if v.is_nan() { 0.0 } else { v };
    let (dx, dy, tx, ty) = (z(dcx), z(dcy), z(tx), z(ty));
    if !truthy(tw) {
        return p(tx + dx, ty + dy);
    }
    let (c, s) = (tw.jcos(), tw.jsin());
    p(tx + c * dx + s * dy, ty - s * dx + c * dy)
}

/// `vpDcsCentre(cx, cy, tw)`: the reverse of [`vp_model_centre`] (target 0).
pub fn vp_dcs_centre(cx: f64, cy: f64, tw: f64) -> P2 {
    if !truthy(tw) {
        return p(cx, cy);
    }
    let (c, s) = (tw.jcos(), tw.jsin());
    p(c * cx - s * cy, s * cx + c * cy)
}

fn truthy(v: f64) -> bool {
    v != 0.0 && !v.is_nan()
}

/// `attdefHidden(blk, j)`: is a block's j-th attribute definition hidden by the visibility state the block shows? A dynamic block
/// keeps each file object's shown flag in `dyn.shown`, and `dyn.ad` names the file object each attribute definition is.
pub fn attdef_hidden(blk: Option<&Block>, j: usize) -> bool {
    let Some(d) = blk.and_then(|b| b.dyn_.as_ref()) else { return false };
    let (Some(ad), Some(shown)) = (d.get("ad").and_then(Value::as_array), d.get("shown").and_then(Value::as_array)) else { return false };
    let Some(i) = ad.get(j).and_then(Value::as_f64).filter(|v| v.fract() == 0.0 && v.is_finite() && *v >= 0.0 && *v < 1e15) else {
        return false;
    };
    shown.get(i as usize) == Some(&Value::Bool(false))
}

/// `similarityScale(m)`: the scale of a matrix that only turns, mirrors, moves and scales evenly; None for any other.
pub fn similarity_scale(m: &M) -> Option<f64> {
    let sx = js::hypot(m[0], m[1]);
    let sy = js::hypot(m[2], m[3]);
    if !(sx > 0.0) || (sx - sy).abs() > 1e-9 * sx || (m[0] * m[2] + m[1] * m[3]).abs() > 1e-9 * sx * sx {
        return None;
    }
    Some(sx)
}

/// `minStretch(m)`: the smallest stretch of m's linear part (its smaller singular value): no distance shrinks by more through m.
pub fn min_stretch(m: &M) -> f64 {
    let [a, b, c, d, ..] = *m;
    let e = (a * a + b * b + c * c + d * d) / 2.0;
    let det = (a * d - b * c).abs();
    js::max(0.0, e - js::max(0.0, e * e - det * det).sqrt()).sqrt()
}

/// What `dimExtTest(e)` keeps between parts of one dimension: the lines from a measured point to the dimension line.
pub struct DimExtTest {
    legs: Option<Vec<(P2, P2)>>,
    kind: String,
    base: Option<(P2, P2, P2)>,
    ends: Option<(P2, P2)>,
    ang: Option<(P2, P2, P2)>,
}

/// `dimExtTest(e)` (s-3261): is this part of a dimension one of its extension lines? Its own geometry says so (`role`); an imported
/// dimension block's line is one when it lies on the line from a measured point to the dimension line. Call [`DimExtTest::test`]
/// for each part.
pub fn dim_ext_test(e: &Entity) -> DimExtTest {
    let d = match &e.geo {
        Geo::Dim(d) => Some(d),
        _ => None,
    };
    let kind = d.map(|d| d.kind().to_string()).unwrap_or_default();
    let base = d.and_then(|d| Some((d.p1?, d.p2?, d.loc?)));
    let ang = d.and_then(|d| Some((d.c?, d.p1?, d.p2?)));
    DimExtTest { legs: None, kind, base, ends: if base.is_some() { dim_line_points(e) } else { None }, ang }
}

impl DimExtTest {
    pub fn test(&mut self, c: &Entity) -> bool {
        if !matches!(c.geo, Geo::Line(_)) && c.typ() != "line" {
            return false;
        }
        if let Some(role) = c.get("role").filter(|v| js::truthy(Some(v))) {
            return js::to_js_string(role).starts_with("ext");
        }
        if self.legs.is_none() {
            let mut legs = Vec::new();
            if self.kind == "linear" || self.kind == "aligned" {
                if let (Some((p1, p2, _)), Some((q1, q2))) = (self.base, self.ends) {
                    legs.push((p1, q1));
                    legs.push((p2, q2));
                }
            } else if self.kind == "angular"
                && let Some((cc, p1, p2)) = self.ang
            {
                legs.push((cc, p1));
                legs.push((cc, p2));
            }
            self.legs = Some(legs);
        }
        let Geo::Line(l) = &c.geo else { return false };
        self.legs.as_ref().is_some_and(|legs| {
            legs.iter().any(|(a, b)| {
                let len = dist(*a, *b);
                if !(len > EPS) {
                    return false;
                }
                let off = |x: f64, y: f64| ((x - a.x) * (b.y - a.y) - (y - a.y) * (b.x - a.x)).abs() / len;
                js::max(off(l.x1, l.y1), off(l.x2, l.y2)) <= 1e-6 * js::max(1.0, len)
            })
        })
    }
}
