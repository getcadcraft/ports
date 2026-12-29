//! sketch-round.js (0.17.0) — 0.16 MW.1526: a sketch on a cylinder or a cone, drawn on the face laid flat and shown wrapped.
//!
//! The flat view's x runs round the face and y along it (cylinder: arc length and axis; cone: the developed pattern round the apex),
//! lengths kept: the same map an Emboss wraps with, so what is drawn is where it is cut.

use crate::emboss::{WrapMap, angle_gap, ref_axes, up_flip, wrap_map};
use crate::vec::{self as v, V3};
use crate::{js, jv};
use serde_json::{Value, json};

const TAU: f64 = 2.0 * std::f64::consts::PI;
/// mm: how far a shown curve may stand off the true wrapped one.
pub const CHORD: f64 = 0.01;

fn wrap_pi(a: f64) -> f64 {
    a - TAU * js::round(a / TAU)
}

/// The part of a cylinder or cone face that is turned: `start` (rad) and `span` (rad).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    pub start: f64,
    pub span: f64,
}

/// What `measureRound` returns (and what `steady` turns): the face's shape and extent.
#[derive(Clone, Debug, PartialEq)]
pub struct Measured {
    pub ty: String,
    pub o: V3,
    pub d: V3,
    pub r: Option<f64>,
    pub k: Option<f64>,
    pub sn: f64,
    pub sigma: f64,
    pub h0: f64,
    pub h1: f64,
    pub s_a: f64,
    pub s_b: f64,
    pub arc: Option<Arc>,
}

fn arc_json(a: &Option<Arc>) -> Value {
    a.map_or(Value::Null, |a| json!({"start": jv::num(a.start), "span": jv::num(a.span)}))
}
fn opt_num(x: Option<f64>) -> Value {
    x.map_or(Value::Null, jv::num)
}
impl Measured {
    pub fn to_json(&self) -> Value {
        json!({"type": self.ty, "o": jv::pt3(self.o), "d": jv::pt3(self.d), "r": opt_num(self.r), "k": opt_num(self.k), "sn": jv::num(self.sn), "sigma": jv::num(self.sigma),
            "h0": jv::num(self.h0), "h1": jv::num(self.h1), "sA": jv::num(self.s_a), "sB": jv::num(self.s_b), "arc": arc_json(&self.arc)})
    }
}

fn p3(x: Option<&Value>) -> V3 {
    let a = jv::arr(x);
    let g = |i: usize| jv::as_num(a.get(i)).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

/// `measureRound(fc, tris, vert)`: the extent of a cylinder or cone face (face record: type, axis, r or k; `tris`: its triangle
/// numbers; `vert(ti, k)` → point), or None.
pub fn measure_round(fc: &Value, tris: &[usize], vert: &dyn Fn(usize, usize) -> V3) -> Option<Measured> {
    let ty = fc.get("type").and_then(Value::as_str)?;
    if !jv::truthy(Some(fc)) || (ty != "cylinder" && ty != "cone") || tris.is_empty() {
        return None;
    }
    let axis = fc.get("axis")?;
    let o = p3(axis.get("o"));
    let d = v::norm(p3(axis.get("d")));
    let cone = ty == "cone";
    let k = if cone {
        match fc.get("surf").and_then(|s| s.get("k")).filter(|k| !k.is_null()) {
            Some(k) => jv::as_num(Some(k)).unwrap_or(f64::NAN),
            None => jv::as_num(fc.get("k")).unwrap_or(f64::NAN),
        }
    } else {
        0.0
    };
    let sn = if cone { k / js::sqrt(1.0 + k * k) } else { 1.0 };
    let cs = if cone { 1.0 / js::sqrt(1.0 + k * k) } else { 1.0 };
    let (x0, y0) = ref_axes(d);
    let (mut h0, mut h1, mut out) = (f64::INFINITY, f64::NEG_INFINITY, 0.0);
    let mut angs: Vec<f64> = Vec::new();
    for &ti in tris {
        let q = [vert(ti, 0), vert(ti, 1), vert(ti, 2)];
        for p in q {
            let vv = v::sub(p, o);
            let h = v::dot(vv, d);
            h0 = js::min(h0, h);
            h1 = js::max(h1, h);
            angs.push(js::atan2(v::dot(vv, y0), v::dot(vv, x0)));
        }
        let c = v::mul(v::add(v::add(q[0], q[1]), q[2]), 1.0 / 3.0);
        let nr = v::cross(v::sub(q[1], q[0]), v::sub(q[2], q[0]));
        let vv = v::sub(c, o);
        let rad = v::sub(vv, v::mul(d, v::dot(vv, d)));
        out += v::dot(nr, rad) / js::max(1e-30, v::len(rad));
    }
    if !(h1 > h0) {
        return None;
    }
    let gp = angle_gap(&angs);
    let (gap, start, median) = (jv::n(&gp, "gap"), jv::n(&gp, "start"), jv::n(&gp, "median"));
    let arc = if gap > 3.0 * median + 1e-6 && gap > 0.2 { Some(Arc { start, span: TAU - gap }) } else { None };
    Some(Measured {
        ty: ty.to_string(),
        o,
        d,
        r: if cone { None } else { jv::as_num(fc.get("r")) },
        k: if cone { Some(k) } else { None },
        sn,
        sigma: if out > 0.0 { 1.0 } else { -1.0 },
        h0,
        h1,
        s_a: if cone { h0 / cs } else { h0 },
        s_b: if cone { h1 / cs } else { h1 },
        arc,
    })
}

/// `steady(geom)`: a cylinder's axis has no sense of its own: the place's angle is measured about the one whose first component
/// that counts is positive. (A cone's axis runs from the apex and needs no such rule.)
pub fn steady(g: &Measured) -> Measured {
    let first = g.d.iter().find(|x| x.abs() > 1e-6);
    if g.ty != "cylinder" || !first.is_some_and(|x| *x < 0.0) {
        return g.clone();
    }
    Measured {
        d: [0.0 - g.d[0], 0.0 - g.d[1], 0.0 - g.d[2]],
        h0: -g.h1,
        h1: -g.h0,
        s_a: -g.s_b,
        s_b: -g.s_a,
        arc: g.arc.map(|a| Arc { start: -(a.start + a.span), span: a.span }),
        ..g.clone()
    }
}

/// `fitRound(type, axis, tris, vert)`: a face record for `measure_round` from the triangles alone and the axis line: an exact
/// kernel's cone names no apex, so radius and apex are fitted.
pub fn fit_round(ty: &str, axis: &Value, tris: &[usize], vert: &dyn Fn(usize, usize) -> V3) -> Option<Value> {
    if (ty != "cylinder" && ty != "cone") || !jv::truthy(Some(axis)) || tris.is_empty() {
        return None;
    }
    let ao = p3(axis.get("o"));
    let mut d = v::norm(p3(axis.get("d")));
    let (mut n, mut sz, mut sr, mut szz, mut szr) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for &ti in tris {
        for k in 0..3 {
            let vv = v::sub(vert(ti, k), ao);
            let z = v::dot(vv, d);
            let r = v::len(v::sub(vv, v::mul(d, z)));
            n += 1.0;
            sz += z;
            sr += r;
            szz += z * z;
            szr += z * r;
        }
    }
    if ty == "cylinder" {
        return Some(json!({"type": ty, "axis": {"o": jv::pt3(ao), "d": jv::pt3(d)}, "r": jv::num(sr / n)}));
    }
    let det = n * szz - sz * sz;
    if !(det.abs() > 1e-18) {
        return None;
    }
    let mut slope = (n * szr - sz * sr) / det;
    let r0 = (sr - slope * sz) / n;
    let apex = v::add(ao, v::mul(d, -r0 / slope));
    if !(slope.abs() > 1e-9) {
        return None;
    }
    if slope < 0.0 {
        d = [0.0 - d[0], 0.0 - d[1], 0.0 - d[2]];
        slope = -slope;
    }
    Some(json!({"type": ty, "axis": {"o": jv::pt3(apex), "d": jv::pt3(d)}, "k": jv::num(slope)}))
}

/// The data of a round sketch frame (`frame.round`): plain, so it is kept in the sketch's plane.
#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    pub ty: String,
    pub o: V3,
    pub d: V3,
    pub r: Option<f64>,
    pub k: Option<f64>,
    pub sn: f64,
    pub sigma: f64,
    pub th0: f64,
    pub s0: f64,
    pub flip: bool,
    pub s_a: f64,
    pub s_b: f64,
    pub arc: Option<Arc>,
    pub face: String,
    /// The opposite hand of a part (mirror-build.js).
    pub mirrored: bool,
}
impl Round {
    pub fn to_json(&self) -> Value {
        let mut o = json!({"type": self.ty, "o": jv::pt3(self.o), "d": jv::pt3(self.d), "r": opt_num(self.r), "k": opt_num(self.k), "sn": jv::num(self.sn), "sigma": jv::num(self.sigma),
            "th0": jv::num(self.th0), "s0": jv::num(self.s0), "flip": self.flip, "sA": jv::num(self.s_a), "sB": jv::num(self.s_b), "arc": arc_json(&self.arc), "face": self.face});
        if self.mirrored {
            jv::set(&mut o, "mirrored", Value::Bool(true));
        }
        o
    }
    /// Reads the data back (a `plane.round` of a kept sketch); None unless it names a cylinder or a cone with its numbers.
    pub fn from_json(x: &Value) -> Option<Round> {
        let ty = x.get("type").and_then(Value::as_str).filter(|t| *t == "cylinder" || *t == "cone")?;
        let arc = x.get("arc").filter(|a| jv::truthy(Some(a))).map(|a| Arc { start: jv::n(a, "start"), span: jv::n(a, "span") });
        Some(Round {
            ty: ty.to_string(),
            o: p3(x.get("o")),
            d: p3(x.get("d")),
            r: jv::as_num(x.get("r")),
            k: jv::as_num(x.get("k")),
            sn: jv::n(x, "sn"),
            sigma: jv::n(x, "sigma"),
            th0: jv::n(x, "th0"),
            s0: jv::n(x, "s0"),
            flip: x.get("flip") == Some(&Value::Bool(true)),
            s_a: jv::n(x, "sA"),
            s_b: jv::n(x, "sB"),
            arc,
            face: js::str_of(x.get("face")),
            mirrored: jv::truthy(x.get("mirrored")),
        })
    }
}

/// A round sketch's frame: the tangent frame at the flat view's origin, with the map in `round`.
#[derive(Clone, Debug, PartialEq)]
pub struct RoundFrame {
    pub o: V3,
    pub x: V3,
    pub y: V3,
    pub n: V3,
    pub round: Round,
}
impl RoundFrame {
    pub fn to_json(&self) -> Value {
        json!({"o": jv::pt3(self.o), "x": jv::pt3(self.x), "y": jv::pt3(self.y), "n": jv::pt3(self.n), "round": self.round.to_json()})
    }
}

/// `roundFrame(measured, place, faceName)`: `place`: `{ angle (°), shift (mm), flip }`.
pub fn round_frame(measured: &Measured, place: &Value, face_name: &str) -> RoundFrame {
    let g = steady(measured);
    let flip = up_flip(g.d) != (place.get("flip") == Some(&Value::Bool(true)));
    let num = |k: &str| if jv::truthy(place.get(k)) { jv::n(place, k) } else { 0.0 };
    let s0 = (g.s_a + g.s_b) / 2.0 + num("shift");
    let th0 = num("angle") * std::f64::consts::PI / 180.0;
    let round = Round {
        ty: g.ty.clone(),
        o: g.o,
        d: g.d,
        r: g.r,
        k: g.k,
        sn: g.sn,
        sigma: g.sigma,
        th0,
        s0,
        flip,
        s_a: g.s_a,
        s_b: g.s_b,
        arc: g.arc,
        face: face_name.to_string(),
        mirrored: false,
    };
    let map = round_map(&round);
    let o = map.at(0.0, 0.0, 0.0);
    let n = v::norm(map.normal(0.0, 0.0));
    let h = 1e-4;
    let mut y = v::sub(map.at(0.0, h, 0.0), map.at(0.0, -h, 0.0));
    y = v::norm(v::sub(y, v::mul(n, v::dot(y, n))));
    RoundFrame { o, x: v::cross(y, n), y, n, round }
}

/// The map of a round frame, both ways (`roundMap`).
pub struct RoundMap {
    w: Option<WrapMap>,
    round: Round,
    x0: V3,
    y0: V3,
    d: V3,
}

/// `roundMap(round)`.
pub fn round_map(round: &Round) -> RoundMap {
    let shape = if round.ty == "cone" {
        json!({"type": "cone", "axis": {"o": jv::pt3(round.o), "d": jv::pt3(round.d)}, "k": opt_num(round.k)})
    } else {
        json!({"type": "cylinder", "axis": {"o": jv::pt3(round.o), "d": jv::pt3(round.d)}, "r": opt_num(round.r)})
    };
    let w = wrap_map(&shape, round.sigma, round.th0, round.s0, round.flip);
    let d = v::norm(round.d);
    let (x0, y0) = ref_axes(d);
    RoundMap { w, round: round.clone(), x0, y0, d }
}

impl RoundMap {
    fn m(&self, p: V3) -> V3 {
        if self.round.mirrored { [-p[0], p[1], p[2]] } else { p }
    }
    /// `at(u, v, t)`: flat (u, v) and height t → the point on the face.
    pub fn at(&self, u: f64, vv: f64, t: f64) -> V3 {
        self.m(self.w.as_ref().map_or([f64::NAN; 3], |w| w.at(u, vv, t)))
    }
    pub fn normal(&self, u: f64, vv: f64) -> V3 {
        self.m(self.w.as_ref().map_or([f64::NAN; 3], |w| w.normal(u, vv)))
    }
    pub fn angle_of(&self, u: f64, vv: f64) -> f64 {
        self.w.as_ref().map_or(f64::NAN, |w| w.angle_of(u, vv))
    }
    /// `toFlat(p)`: a point of the face → (u, v).
    pub fn to_flat(&self, p: V3) -> [f64; 2] {
        let r = &self.round;
        let q = v::sub(self.m(p), r.o);
        let h = v::dot(q, self.d);
        let th = wrap_pi(js::atan2(v::dot(q, self.y0), v::dot(q, self.x0)) - r.th0) * r.sigma;
        let f = if r.flip { -1.0 } else { 1.0 };
        if r.ty == "cylinder" {
            return [f * th * r.r.unwrap_or(f64::NAN), f * (h - r.s0)];
        }
        let k = r.k.unwrap_or(f64::NAN);
        let rho = h * js::sqrt(1.0 + k * k);
        let phi = th * r.sn;
        [f * rho * js::sin(phi), f * (rho * js::cos(phi) - r.s0)]
    }
}

/// What `roundOutline` returns: the unrolled outline and seams of the face, flat.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    pub loops: Vec<Vec<[f64; 2]>>,
    pub seams: Vec<[[f64; 2]; 2]>,
    pub info: Value,
}
impl Outline {
    pub fn to_json(&self) -> Value {
        let pt = |p: &[f64; 2]| json!([jv::num(p[0]), jv::num(p[1])]);
        json!({"loops": self.loops.iter().map(|l| l.iter().map(pt).collect::<Vec<_>>()).collect::<Vec<_>>(),
            "seams": self.seams.iter().map(|s| json!([pt(&s[0]), pt(&s[1])])).collect::<Vec<_>>(), "info": self.info})
    }
}

/// `roundOutline(round)`: cylinder: a rectangle, info `{ width, height }`. Cone: a ring sector round the apex, info
/// `{ inner, outer, angle (°), apex }`. A face that is all of a turn has a seam where it was cut open (opposite the origin).
pub fn round_outline(r: &Round) -> Outline {
    let f = if r.flip { -1.0 } else { 1.0 };
    let ff = |x: f64, y: f64| [f * x, f * y];
    let mut seams: Vec<[[f64; 2]; 2]> = Vec::new();
    let mid = r.arc.map_or(0.0, |a| r.sigma * wrap_pi(a.start + a.span / 2.0 - r.th0));
    let span = r.arc.map_or(TAU, |a| a.span);
    if r.ty == "cylinder" {
        let rr = r.r.unwrap_or(f64::NAN);
        let (x0, x1) = ((mid - span / 2.0) * rr, (mid + span / 2.0) * rr);
        let (y0, y1) = (r.s_a - r.s0, r.s_b - r.s0);
        let lp = vec![ff(x0, y0), ff(x1, y0), ff(x1, y1), ff(x0, y1)];
        if r.arc.is_none() {
            seams.push([ff(x0, y0), ff(x0, y1)]);
            seams.push([ff(x1, y0), ff(x1, y1)]);
        }
        let mut l = lp.clone();
        l.push(lp[0]);
        return Outline { loops: vec![l], seams, info: json!({"width": jv::num(x1 - x0), "height": jv::num(y1 - y0)}) };
    }
    let sn = r.sn;
    let (a0, a1) = ((mid - span / 2.0) * sn, (mid + span / 2.0) * sn);
    let (inner, outer) = (js::max(0.0, r.s_a), r.s_b);
    let at = |rho: f64, a: f64| ff(rho * js::sin(a), rho * js::cos(a) - r.s0);
    let steps =
        |rho: f64| js::max(8.0, (f64::ceil)((a1 - a0) / (2.0 * js::acos(1.0 - js::min(1.0, CHORD / js::max(rho, CHORD)))))) as usize;
    let arc = |rho: f64, from: f64, to: f64| -> Vec<[f64; 2]> {
        let n = steps(rho);
        (0..=n).map(|i| at(rho, from + (to - from) * (i as f64) / (n as f64))).collect()
    };
    let mut lp = arc(outer, a0, a1);
    if inner > 1e-9 {
        lp.extend(arc(inner, a1, a0));
    } else {
        lp.push(at(0.0, 0.0));
    }
    if r.arc.is_none() {
        seams.push([at(inner, a0), at(outer, a0)]);
        seams.push([at(inner, a1), at(outer, a1)]);
    }
    let first = lp[0];
    lp.push(first);
    Outline {
        loops: vec![lp],
        seams,
        info: json!({"inner": jv::num(inner), "outer": jv::num(outer), "angle": jv::num((a1 - a0) * 180.0 / std::f64::consts::PI), "apex": json!(ff(0.0, -r.s0).map(jv::num))}),
    }
}

/// `arcSteps(r, sweep)`: points of a flat circle or arc close enough that the flat chords stay within half of CHORD.
pub fn arc_steps(r: f64, sweep: f64) -> f64 {
    js::max(8.0, (f64::ceil)(sweep / (2.0 * js::acos(1.0 - js::min(1.0, CHORD / 2.0 / js::max(r, CHORD))))))
}

fn off(p: V3, a: V3, b: V3) -> f64 {
    let ab = v::sub(b, a);
    let l2 = v::dot(ab, ab);
    let s = if l2 > 0.0 { js::max(0.0, js::min(1.0, v::dot(v::sub(p, a), ab) / l2)) } else { 0.0 };
    v::len(v::sub(p, v::add(a, v::mul(ab, s))))
}

#[allow(clippy::too_many_arguments)]
fn seg(map: &RoundMap, a: [f64; 2], b: [f64; 2], pa: V3, pb: V3, depth: u32, tol: f64, out: &mut Vec<V3>) {
    let uv_at = |s: f64| {
        let u = a[0] + (b[0] - a[0]) * s;
        let w = a[1] + (b[1] - a[1]) * s;
        ([u, w], map.at(u, w, 0.0))
    };
    let (muv, mp) = uv_at(0.5);
    let turn = wrap_pi(map.angle_of(b[0], b[1]) - map.angle_of(muv[0], muv[1])).abs()
        + wrap_pi(map.angle_of(muv[0], muv[1]) - map.angle_of(a[0], a[1])).abs();
    if depth < 18 && (turn > 0.5 || off(mp, pa, pb) > tol || off(uv_at(0.25).1, pa, pb) > tol || off(uv_at(0.75).1, pa, pb) > tol) {
        seg(map, a, muv, pa, mp, depth + 1, tol, out);
        seg(map, muv, b, mp, pb, depth + 1, tol, out);
    } else {
        out.push(pb);
    }
}

/// `wrapPolyline(map, pts, tol)`: a flat polyline laid on the face: each segment halved until the straight chord stands within
/// `tol` (CHORD / 2 by default) of the wrapped curve.
pub fn wrap_polyline(map: &RoundMap, pts: &[[f64; 2]], tol: f64) -> Vec<V3> {
    let Some(first) = pts.first() else { return Vec::new() };
    let mut out = vec![map.at(first[0], first[1], 0.0)];
    for i in 1..pts.len() {
        let last = out[out.len() - 1];
        let pb = map.at(pts[i][0], pts[i][1], 0.0);
        seg(map, pts[i - 1], pts[i], last, pb, 0, tol, &mut out);
    }
    out
}

/// `isRoundSketch(f)`.
pub fn is_round_sketch(f: &Value) -> bool {
    jv::is_str(f.get("type"), "sketch") && f.get("plane").is_some_and(|p| jv::is_str(p.get("kind"), "round"))
}
/// `usesRoundSketch(part)`.
pub fn uses_round_sketch(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(is_round_sketch)
}
