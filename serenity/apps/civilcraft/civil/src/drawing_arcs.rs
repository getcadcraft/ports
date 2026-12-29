//! drawing-arcs.js (0.17.0): the geometry behind the Drawing tab's tangent arc, arc between elements (fillet), arcs by start / end /
//! radius or by center, the conic arc and circles by radius or by two or three places. No drawing: points in, points out.
//! Arcs are the feature line's own bulge (b = tan(sweep / 4), + = counter-clockwise). A problem comes back as its catalog key
//! (`dw.ta.bad`, ...), the text is the page's. Trigonometry is V8's (`JsMath`), as everywhere in this crate.

use crate::featureline::{arc_of, point_on_seg};
use crate::geo::P3;
use crate::js::{self, JsMath};
use serde_json::{Map, Value, json};
use std::f64::consts::PI;

const TAU: f64 = PI * 2.0;
const EPS: f64 = 1e-9;
pub const CONIC_TOL: f64 = 1.0 / 2000.0;

/// A place.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct P {
    pub x: f64,
    pub y: f64,
}
/// A vertex with the bulge of the segment after it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pb {
    pub x: f64,
    pub y: f64,
    pub b: Option<f64>,
}
/// Where a line or arc continues from: the place and the travel direction (radians).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dir {
    pub x: f64,
    pub y: f64,
    pub dir: f64,
}
/// What the arc functions make: the two vertices, the end with its direction, and (when it has them) the center, radius and signed sweep.
#[derive(Clone, Debug, PartialEq)]
pub struct ArcGeom {
    pub pts: [Pb; 2],
    pub end: Dir,
    pub c: Option<P>,
    pub r: Option<f64>,
    pub sweep: Option<f64>,
}
impl ArcGeom {
    /// The JS object (`{ pts, end, c?, r?, sweep? }`).
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("pts".into(), json!(self.pts.iter().map(pb_value).collect::<Vec<_>>()));
        m.insert("end".into(), json!({ "x": js::jnum(self.end.x), "y": js::jnum(self.end.y), "dir": js::jnum(self.end.dir) }));
        if let Some(c) = self.c {
            m.insert("c".into(), p_value(c));
        }
        if let Some(r) = self.r {
            m.insert("r".into(), js::jnum(r));
        }
        if let Some(s) = self.sweep {
            m.insert("sweep".into(), js::jnum(s));
        }
        Value::Object(m)
    }
}
pub fn p_value(p: P) -> Value {
    json!({ "x": js::jnum(p.x), "y": js::jnum(p.y) })
}
pub fn pb_value(p: &Pb) -> Value {
    let mut m = Map::new();
    m.insert("x".into(), js::jnum(p.x));
    m.insert("y".into(), js::jnum(p.y));
    if let Some(b) = p.b {
        m.insert("b".into(), js::jnum(b));
    }
    Value::Object(m)
}

fn fin(v: f64) -> bool {
    v.is_finite()
}
fn d2(a: P, b: P) -> f64 {
    js::hypot(b.x - a.x, b.y - a.y)
}
/// `wrap(a, centre)`: a into [centre - pi, centre + pi).
fn wrap(a: f64, centre: f64) -> f64 {
    let mut v = (a - centre + PI) % TAU;
    if v < 0.0 {
        v += TAU;
    }
    v - PI + centre
}
fn norm(a: f64) -> f64 {
    wrap(a, 0.0)
}
fn rot90(v: P) -> P {
    P { x: -v.y, y: v.x }
}
fn p3(x: f64, y: f64) -> P3 {
    P3 { x, y, z: 0.0 }
}
fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        x
    }
}
/// `Math.sign(v) || 1`.
fn sign_or1(x: f64) -> f64 {
    let s = sign(x);
    if s == 0.0 || s.is_nan() { 1.0 } else { s }
}

// ---- the free ends

/// A free end of an open line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct End {
    pub x: f64,
    pub y: f64,
    pub dir: f64,
    /// "start" or "end"
    pub end: &'static str,
    pub i: usize,
}
fn vf(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(f64::NAN)
}
fn pb_of(v: &Value) -> Pb {
    Pb { x: vf(v.get("x")), y: vf(v.get("y")), b: v.get("b").and_then(Value::as_f64) }
}
fn dir_at(pts: &[Pb], i: usize, u: f64) -> f64 {
    let j = (i + 1) % pts.len();
    let (a, b) = (pts[i], pts[j]);
    point_on_seg(p3(a.x, a.y), p3(b.x, b.y), a.b.unwrap_or(0.0), u).dir
}
/// `endsOf(f)`: the free ends of an OPEN line, arc, polyline or feature line (a feature `{ pts: [{x, y, b?}], closed? }`).
pub fn ends_of(f: &Value) -> Vec<End> {
    let pts: Vec<Pb> = js::arr(f.get("pts")).iter().map(pb_of).collect();
    if f.get("closed").is_some_and(|c| js::truthy(Some(c))) || !f.get("pts").is_some_and(Value::is_array) || pts.len() < 2 {
        return Vec::new();
    }
    let n = pts.len();
    let mut out = Vec::new();
    let (s, e) = (pts[0], pts[n - 1]);
    if fin(s.x) && fin(s.y) {
        out.push(End { x: s.x, y: s.y, dir: dir_at(&pts, 0, 0.0) + PI, end: "start", i: 0 });
    }
    if fin(e.x) && fin(e.y) {
        out.push(End { x: e.x, y: e.y, dir: dir_at(&pts, n - 2, 1.0), end: "end", i: n - 1 });
    }
    out
}
/// `nearestEnd(features, x, y, tol)`: the index of the feature, its end and the distance.
pub fn nearest_end(features: &[Value], x: f64, y: f64, tol: f64) -> Option<(usize, End, f64)> {
    let mut best: Option<(usize, End, f64)> = None;
    for (k, f) in features.iter().enumerate() {
        for e in ends_of(f) {
            let d = js::hypot(e.x - x, e.y - y);
            if d <= tol && best.as_ref().is_none_or(|b| d < b.2) {
                best = Some((k, e, d));
            }
        }
    }
    best
}

// ---- the tangent arc

/// `tangentArcTo(p, dir, q)`: an arc leaving p along dir, ending on q.
pub fn tangent_arc_to(p: P, dir: f64, q: P) -> Result<ArcGeom, &'static str> {
    if !fin(dir) || !fin(p.x) || !fin(q.x) {
        return Err("dw.ta.bad");
    }
    let chord = d2(p, q);
    if !(chord > EPS) {
        return Err("dw.ta.bad");
    }
    let th = norm((q.y - p.y).jatan2(q.x - p.x) - dir);
    if th.abs() < 1e-9 {
        return Err("dw.ta.straight");
    }
    if th.abs() > PI - 1e-6 {
        return Err("dw.ta.behind");
    }
    let b = (th / 2.0).jtan();
    Ok(ArcGeom {
        pts: [Pb { x: p.x, y: p.y, b: Some(b) }, Pb { x: q.x, y: q.y, b: None }],
        end: Dir { x: q.x, y: q.y, dir: dir + 2.0 * th },
        c: None,
        r: None,
        sweep: None,
    })
}
/// `tangentArcBy(p, dir, r, { length | deflection }, left)`: a radius, then a length (units) or a deflection angle (radians).
pub fn tangent_arc_by(
    p: Option<P>,
    dir: f64,
    r: f64,
    length: Option<f64>,
    deflection: Option<f64>,
    left: bool,
) -> Result<ArcGeom, &'static str> {
    let Some(p) = p else { return Err("dw.ta.radius") };
    if !fin(dir) || !(r > EPS) || !fin(r) {
        return Err("dw.ta.radius");
    }
    let sweep = match (deflection.filter(|d| fin(*d) && *d > 0.0), length.filter(|l| fin(*l) && *l > 0.0)) {
        (Some(d), _) => d,
        (None, Some(l)) => l / r,
        _ => return Err("dw.ta.size"),
    };
    if sweep > TAU - 1e-6 {
        return Err("dw.ta.full");
    }
    let sg = if left { 1.0 } else { -1.0 };
    let (nx, ny) = ((dir + sg * PI / 2.0).jcos(), (dir + sg * PI / 2.0).jsin());
    let c = P { x: p.x + r * nx, y: p.y + r * ny };
    let a0 = (p.y - c.y).jatan2(p.x - c.x);
    let a1 = a0 + sg * sweep;
    let q = P { x: c.x + r * a1.jcos(), y: c.y + r * a1.jsin() };
    let b = sg * (sweep / 4.0).jtan();
    Ok(ArcGeom {
        pts: [Pb { x: p.x, y: p.y, b: Some(b) }, Pb { x: q.x, y: q.y, b: None }],
        end: Dir { x: q.x, y: q.y, dir: dir + sg * sweep },
        c: Some(c),
        r: Some(r),
        sweep: Some(sweep),
    })
}
/// `circleFromRadius(text)`: "12.5", "R 12.5" (a radius), "D 25" (a diameter) → the radius.
pub fn circle_from_radius(text: &str) -> Result<f64, &'static str> {
    let s = js::trim(text).replace(',', "");
    let g = js::exec(crate::re!("^(?:([rd])\\s*)?([+-]?(?:\\d+\\.?\\d*|\\.\\d+))$", i), &s).ok_or("dw.cr.bad")?;
    let v = js::str_to_number(g.get(2).cloned().flatten().as_deref().unwrap_or(""));
    if !(v > 0.0) || !fin(v) {
        return Err("dw.cr.bad");
    }
    Ok(if g.get(1).cloned().flatten().is_some_and(|m| js::lower(&m) == "d") { v / 2.0 } else { v })
}

// ---- elements

/// A segment as a line or an arc element (a to b in the feature's direction of travel).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Element {
    pub arc: bool,
    pub a: P,
    pub b: P,
    pub c: P,
    pub r: f64,
    pub sg: f64,
    pub sa: f64,
    pub a0: f64,
}
impl Element {
    pub fn to_value(&self) -> Value {
        if !self.arc {
            return json!({ "kind": "line", "a": p_value(self.a), "b": p_value(self.b) });
        }
        json!({ "kind": "arc", "a": p_value(self.a), "b": p_value(self.b), "c": p_value(self.c), "r": js::jnum(self.r), "sg": self.sg, "sa": js::jnum(self.sa), "a0": js::jnum(self.a0) })
    }
}
/// `segElement(f, i)`: segment i of a line-like feature (`{ pts: [{x, y, b?}] }`) as one element.
pub fn seg_element(f: &Value, i: usize) -> Option<Element> {
    let pts: Vec<Pb> = js::arr(f.get("pts")).iter().map(pb_of).collect();
    let n = pts.len();
    if n == 0 {
        return None;
    }
    let (a, b) = (*pts.get(i)?, pts[(i + 1) % n]);
    Some(match arc_of(p3(a.x, a.y), p3(b.x, b.y), a.b.unwrap_or(0.0)) {
        None => {
            Element { arc: false, a: P { x: a.x, y: a.y }, b: P { x: b.x, y: b.y }, c: P::default(), r: 0.0, sg: 0.0, sa: 0.0, a0: 0.0 }
        }
        Some(ar) => Element {
            arc: true,
            a: P { x: a.x, y: a.y },
            b: P { x: b.x, y: b.y },
            c: P { x: ar.cx, y: ar.cy },
            r: ar.r,
            sg: if ar.sweep > 0.0 { 1.0 } else { -1.0 },
            sa: ar.sweep.abs(),
            a0: ar.a0,
        },
    })
}
/// Position of a point along an arc element (angle travelled from its start, extended past the ends).
fn phi(e: &Element, p: P) -> f64 {
    e.sg * wrap((p.y - e.c.y).jatan2(p.x - e.c.x) - e.a0, e.sg * e.sa / 2.0)
}

// ---- circle-circle / line-circle helpers

fn circle_circle(c1: P, r1: f64, c2: P, r2: f64) -> Vec<P> {
    let d = d2(c1, c2);
    if d < EPS || d > r1 + r2 + 1e-9 || d < (r1 - r2).abs() - 1e-9 {
        return Vec::new();
    }
    let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
    let h2 = r1 * r1 - a * a;
    let h = js::max(0.0, h2).sqrt();
    let (ux, uy) = ((c2.x - c1.x) / d, (c2.y - c1.y) / d);
    let (mx, my) = (c1.x + ux * a, c1.y + uy * a);
    if h < 1e-9 { vec![P { x: mx, y: my }] } else { vec![P { x: mx - uy * h, y: my + ux * h }, P { x: mx + uy * h, y: my - ux * h }] }
}
fn unit(a: P, b: P) -> P {
    let l = d2(a, b);
    P { x: (b.x - a.x) / l, y: (b.y - a.y) / l }
}
/// Points on the line through e.a with unit direction, offset to the side s * R, that lie on the circle (c, rr).
fn offset_line_circle(e: &Element, s: f64, big_r: f64, c: P, rr: f64) -> Vec<P> {
    let u = unit(e.a, e.b);
    let n = rot90(u);
    let p = P { x: e.a.x + n.x * s * big_r, y: e.a.y + n.y * s * big_r };
    let (fx, fy) = (p.x - c.x, p.y - c.y);
    let b = fx * u.x + fy * u.y;
    let cc = fx * fx + fy * fy - rr * rr;
    let disc = b * b - cc;
    if disc < -1e-9 {
        return Vec::new();
    }
    let sq = js::max(0.0, disc).sqrt();
    let ts = if sq < 1e-9 { vec![-b] } else { vec![-b - sq, -b + sq] };
    ts.into_iter().map(|t| P { x: p.x + u.x * t, y: p.y + u.y * t }).collect()
}
/// Centers of every circle of radius R tangent to both carriers (a line extends forever, an arc is its whole circle).
fn centers(e1: &Element, e2: &Element, big_r: f64) -> Vec<P> {
    let mut out = Vec::new();
    let radii = |e: &Element| [e.r + big_r, (e.r - big_r).abs()];
    if !e1.arc && !e2.arc {
        let (u1, u2) = (unit(e1.a, e1.b), unit(e2.a, e2.b));
        let cr = u1.x * u2.y - u1.y * u2.x;
        if cr.abs() < 1e-9 {
            return out;
        }
        let (n1, n2) = (rot90(u1), rot90(u2));
        for s1 in [1.0, -1.0] {
            for s2 in [1.0, -1.0] {
                let p1 = P { x: e1.a.x + n1.x * s1 * big_r, y: e1.a.y + n1.y * s1 * big_r };
                let p2 = P { x: e2.a.x + n2.x * s2 * big_r, y: e2.a.y + n2.y * s2 * big_r };
                let t = ((p2.x - p1.x) * u2.y - (p2.y - p1.y) * u2.x) / cr;
                out.push(P { x: p1.x + u1.x * t, y: p1.y + u1.y * t });
            }
        }
    } else if !e1.arc || !e2.arc {
        let (l, c) = if !e1.arc { (e1, e2) } else { (e2, e1) };
        for s in [1.0, -1.0] {
            for rr in radii(c) {
                if rr > EPS {
                    out.extend(offset_line_circle(l, s, big_r, c.c, rr));
                }
            }
        }
    } else {
        for r1 in radii(e1) {
            for r2 in radii(e2) {
                if r1 > EPS && r2 > EPS {
                    out.extend(circle_circle(e1.c, r1, e2.c, r2));
                }
            }
        }
    }
    out
}
/// Where the fillet circle (center P, radius R) touches the element's carrier.
fn touch(e: &Element, p: P, big_r: f64) -> Option<P> {
    if !e.arc {
        let u = unit(e.a, e.b);
        let t = (p.x - e.a.x) * u.x + (p.y - e.a.y) * u.y;
        return Some(P { x: e.a.x + u.x * t, y: e.a.y + u.y * t });
    }
    let d = d2(p, e.c);
    if d < EPS {
        return None;
    }
    let (ux, uy) = ((p.x - e.c.x) / d, (p.y - e.c.y) / d);
    let toward = (d - (e.r + big_r)).abs() < 1e-6 * js::max(1.0, e.r + big_r) || big_r < e.r;
    let sgn = if toward { 1.0 } else { -1.0 };
    Some(P { x: e.c.x + sgn * ux * e.r, y: e.c.y + sgn * uy * e.r })
}

/// What `fillet` makes.
#[derive(Clone, Debug, PartialEq)]
pub struct Fillet {
    pub c: P,
    pub r: f64,
    pub t1: P,
    pub t2: P,
    pub tau1: f64,
    pub tau2: f64,
    pub sweep: f64,
    pub pts: [Pb; 2],
}
impl Fillet {
    pub fn to_value(&self) -> Value {
        json!({ "ok": true, "c": p_value(self.c), "r": js::jnum(self.r), "T1": p_value(self.t1), "T2": p_value(self.t2), "tau1": js::jnum(self.tau1), "tau2": js::jnum(self.tau2),
            "sweep": js::jnum(self.sweep), "pts": self.pts.iter().map(pb_value).collect::<Vec<_>>() })
    }
}
/// `fillet(e1, e2, R, pick1, pick2)`: the arc of radius R tangent to both carriers, on the side where the two were picked.
pub fn fillet(e1: &Element, e2: &Element, big_r: f64, pick1: P, pick2: P) -> Result<Fillet, &'static str> {
    if !(big_r > EPS) || !fin(big_r) {
        return Err("radius");
    }
    let mut best: Option<(P, P, P, f64)> = None;
    for p in centers(e1, e2, big_r) {
        let (Some(t1), Some(t2)) = (touch(e1, p, big_r), touch(e2, p, big_r)) else { continue };
        if d2(t1, t2) < 1e-9 * js::max(1.0, big_r) {
            continue;
        }
        let score = d2(t1, pick1) + d2(t2, pick2);
        if best.is_none_or(|b| score < b.3 - 1e-12) {
            best = Some((p, t1, t2, score));
        }
    }
    let Some((p, t1, t2, _)) = best else { return Err("nofit") };
    let a1 = (t1.y - p.y).jatan2(t1.x - p.x);
    let a2 = (t2.y - p.y).jatan2(t2.x - p.x);
    let sweep = norm(a2 - a1);
    if sweep.abs() < 1e-9 {
        return Err("nofit");
    }
    let sg = if sweep > 0.0 { 1.0 } else { -1.0 };
    let tau = |a: f64| a + sg * PI / 2.0;
    Ok(Fillet {
        c: p,
        r: big_r,
        t1,
        t2,
        tau1: tau(a1),
        tau2: tau(a2),
        sweep,
        pts: [Pb { x: t1.x, y: t1.y, b: Some((sweep / 4.0).jtan()) }, Pb { x: t2.x, y: t2.y, b: None }],
    })
}

/// What `trimElement` makes: which end stays, and the new element's ends (and bulge for an arc).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trim {
    /// 'a' or 'b'
    pub keep_end: char,
    pub a: P,
    pub b: P,
    pub bulge: Option<f64>,
}
impl Trim {
    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("ok".into(), json!(true));
        m.insert("keepEnd".into(), json!(self.keep_end.to_string()));
        m.insert("a".into(), p_value(self.a));
        m.insert("b".into(), p_value(self.b));
        if let Some(b) = self.bulge {
            m.insert("bulge".into(), js::jnum(b));
        }
        Value::Object(m)
    }
}
/// `trimElement(e, T, k)`: cut (or lengthen) the element to T. k = the direction toward the side to keep. None = `{ ok: false }`.
pub fn trim_element(e: &Element, t: P, k: P) -> Option<Trim> {
    if !e.arc {
        let len = d2(e.a, e.b);
        let u = unit(e.a, e.b);
        let sg = sign_or1(u.x * k.x + u.y * k.y);
        let tt = ((t.x - e.a.x) * u.x + (t.y - e.a.y) * u.y) / len;
        if sg > 0.0 {
            if tt > 1.0 - 1e-9 {
                return None;
            }
            return Some(Trim { keep_end: 'b', a: t, b: e.b, bulge: None });
        }
        if tt < 1e-9 {
            return None;
        }
        return Some(Trim { keep_end: 'a', a: e.a, b: t, bulge: None });
    }
    let ph_t = phi(e, t);
    let tc = rot90(P { x: t.x - e.c.x, y: t.y - e.c.y });
    let travel = P { x: tc.x * e.sg, y: tc.y * e.sg };
    let sg = sign_or1(travel.x * k.x + travel.y * k.y);
    let bulge = |sweep_abs: f64| e.sg * (sweep_abs / 4.0).jtan();
    if sg > 0.0 {
        let sa = e.sa - ph_t;
        if !(sa > 1e-9) || sa > TAU - 1e-6 {
            return None;
        }
        return Some(Trim { keep_end: 'b', a: t, b: e.b, bulge: Some(bulge(sa)) });
    }
    let sa = ph_t;
    if !(sa > 1e-9) || sa > TAU - 1e-6 {
        return None;
    }
    Some(Trim { keep_end: 'a', a: e.a, b: t, bulge: Some(bulge(sa)) })
}

/// What `applyFillet` asks for.
#[derive(Clone, Debug)]
pub struct FilletJob<'a> {
    pub f1: &'a str,
    pub i1: usize,
    pub f2: &'a str,
    pub i2: usize,
    pub r: f64,
    /// "none" (the default), "both" or "first"
    pub trim: &'a str,
    pub pick1: P,
    pub pick2: P,
}
/// What `applyFillet` makes: the arc, the new point lists of the features it changed, and which of the two it left alone.
#[derive(Clone, Debug)]
pub struct Applied {
    pub arc: Fillet,
    pub edits: Vec<(String, Vec<Value>)>,
    pub skipped: Vec<u8>,
}
impl Applied {
    pub fn to_value(&self) -> Value {
        let a = &self.arc;
        json!({ "ok": true,
            "arc": { "pts": a.pts.iter().map(pb_value).collect::<Vec<_>>(), "c": p_value(a.c), "r": js::jnum(a.r), "sweep": js::jnum(a.sweep), "T1": p_value(a.t1), "T2": p_value(a.t2) },
            "edits": self.edits.iter().map(|(id, pts)| json!({ "id": id, "pts": pts })).collect::<Vec<_>>(), "skipped": self.skipped })
    }
}
/// `applyFillet(feats, job)`: `feats` = the features by id (`{ id, pts, closed }`); nothing is mutated.
pub fn apply_fillet(feats: &Map<String, Value>, o: &FilletJob) -> Result<Applied, &'static str> {
    let (Some(f1), Some(f2)) = (feats.get(o.f1), feats.get(o.f2)) else { return Err("missing") };
    if o.f1 == o.f2 && o.i1 == o.i2 {
        return Err("same");
    }
    let (Some(e1), Some(e2)) = (seg_element(f1, o.i1), seg_element(f2, o.i2)) else { return Err("nofit") };
    let r = fillet(&e1, &e2, o.r, o.pick1, o.pick2)?;
    let mut out = Applied { arc: r.clone(), edits: Vec::new(), skipped: Vec::new() };
    let mode = if o.trim.is_empty() { "none" } else { o.trim };
    if mode == "none" {
        return Ok(out);
    }
    let todo = [
        (f1, o.f1, o.i1, e1, r.t1, P { x: -r.tau1.jcos(), y: -r.tau1.jsin() }, 1u8),
        (f2, o.f2, o.i2, e2, r.t2, P { x: r.tau2.jcos(), y: r.tau2.jsin() }, 2u8),
    ];
    let mut edited: Vec<(String, Vec<Value>)> = Vec::new();
    for (f, _id, i, e, t, k, which) in todo {
        if mode == "first" && which == 2 {
            continue;
        }
        let Some(tr) = trim_element(&e, t, k) else {
            out.skipped.push(which);
            continue;
        };
        let fid = js::string_of(f.get("id"));
        let cur: Vec<Value> = match edited.iter().find(|(x, _)| *x == fid) {
            Some((_, p)) => p.clone(),
            None => js::arr(f.get("pts")).to_vec(),
        };
        let n = cur.len();
        let j = (i + 1) % n;
        let moved = if tr.keep_end == 'b' { i } else { j };
        let closed = f.get("closed").is_some_and(|c| js::truthy(Some(c)));
        if closed || (moved != 0 && moved + 1 != n) || (tr.keep_end == 'b' && i != 0) || (tr.keep_end == 'a' && j + 1 != n) {
            out.skipped.push(which);
            continue;
        }
        let mut pts = cur;
        if let Some(Value::Object(m)) = pts.get_mut(moved) {
            m.insert("x".into(), js::jnum(t.x));
            m.insert("y".into(), js::jnum(t.y));
        }
        if e.arc {
            if let (Some(Value::Object(m)), Some(b)) = (pts.get_mut(i), tr.bulge) {
                m.insert("b".into(), js::jnum(b));
            }
        }
        match edited.iter_mut().find(|(x, _)| *x == fid) {
            Some(slot) => slot.1 = pts,
            None => edited.push((fid, pts)),
        }
    }
    // Object.entries: the keys that are array indexes come first, ascending, the rest in the order they were added
    let index = |k: &str| k.parse::<u32>().ok().filter(|n| *n < u32::MAX && n.to_string() == k);
    let (mut idx, rest): (Vec<_>, Vec<_>) = edited.into_iter().partition(|(k, _)| index(k).is_some());
    idx.sort_by_key(|(k, _)| index(k));
    idx.extend(rest);
    out.edits = idx;
    Ok(out)
}

// ---- more ways to draw an arc, and the conic arc

/// `arcFromStartEndRadius(p, q, r, side, major)`: the arc from p to q with radius r; side = +1 / -1 bulges to the left / right of p -> q.
pub fn arc_from_start_end_radius(p: P, q: P, r: f64, side: f64, major: bool) -> Result<ArcGeom, &'static str> {
    if !fin(p.x) || !fin(q.x) || !fin(p.y) || !fin(q.y) {
        return Err("dw.ta.bad");
    }
    let l = d2(p, q);
    if !(l > EPS) {
        return Err("dw.ser.same");
    }
    if !fin(r) || !(r > EPS) {
        return Err("dw.ser.radius");
    }
    if r < l / 2.0 - 1e-9 * js::max(1.0, l) {
        return Err("dw.ser.small");
    }
    let s = if side >= 0.0 { 1.0 } else { -1.0 };
    let (ux, uy) = ((q.x - p.x) / l, (q.y - p.y) / l);
    let (nx, ny) = (-uy, ux);
    let h = js::max(0.0, r * r - (l * l) / 4.0).sqrt();
    let minor = 2.0 * js::min(1.0, l / (2.0 * r)).jasin();
    let sweep = if major { TAU - minor } else { minor };
    if major && minor < 1e-9 {
        return Err("dw.ser.full");
    }
    let k = s * if major { 1.0 } else { -1.0 } * h;
    let c = P { x: (p.x + q.x) / 2.0 + nx * k, y: (p.y + q.y) / 2.0 + ny * k };
    let b = -s * (sweep / 4.0).jtan();
    let sg = if b > 0.0 { 1.0 } else { -1.0 };
    let dir = (q.y - c.y).jatan2(q.x - c.x) + sg * PI / 2.0;
    Ok(ArcGeom {
        pts: [Pb { x: p.x, y: p.y, b: Some(b) }, Pb { x: q.x, y: q.y, b: None }],
        end: Dir { x: q.x, y: q.y, dir },
        c: Some(c),
        r: Some(r),
        sweep: Some(sg * sweep),
    })
}
/// `arcFromCenterStartEnd(c, s, e, angle)`: the arc about c from s, counter-clockwise, to the ray c -> e or `angle` degrees.
pub fn arc_from_center_start_end(c: P, s: P, e: Option<P>, angle: Option<f64>) -> Result<ArcGeom, &'static str> {
    if !fin(c.x) || !fin(s.x) {
        return Err("dw.cse.bad");
    }
    let r = d2(c, s);
    if !(r > EPS) {
        return Err("dw.cse.bad");
    }
    let a0 = (s.y - c.y).jatan2(s.x - c.x);
    let sweep = match angle.filter(|a| fin(*a)) {
        Some(a) => (a * PI) / 180.0,
        None => {
            let Some(e) = e.filter(|e| fin(e.x) && d2(c, *e) > EPS) else { return Err("dw.cse.bad") };
            let sw = (e.y - c.y).jatan2(e.x - c.x) - a0;
            ((sw % TAU) + TAU) % TAU
        }
    };
    if !(sweep > 1e-6) {
        return Err("dw.cse.zero");
    }
    if sweep > TAU - 1e-6 {
        return Err("dw.ta.full");
    }
    let a1 = a0 + sweep;
    let q = P { x: c.x + r * a1.jcos(), y: c.y + r * a1.jsin() };
    Ok(ArcGeom {
        pts: [Pb { x: s.x, y: s.y, b: Some((sweep / 4.0).jtan()) }, Pb { x: q.x, y: q.y, b: None }],
        end: Dir { x: q.x, y: q.y, dir: a1 + PI / 2.0 },
        c: Some(c),
        r: Some(r),
        sweep: Some(sweep),
    })
}

fn weight_of(rho: f64) -> f64 {
    rho / (1.0 - rho)
}
/// `validRho(rho)`.
pub fn valid_rho(rho: f64) -> bool {
    fin(rho) && rho > 0.0 && rho < 1.0
}
/// `conicPoint(P0, P1, P2, rho, t)`: the point at parameter t (0..1).
pub fn conic_point(p0: P, p1: P, p2: P, rho: f64, t: f64) -> P {
    let w = weight_of(rho);
    let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * w * t * (1.0 - t), t * t);
    let den = a + b + c;
    P { x: (p0.x * a + p1.x * b + p2.x * c) / den, y: (p0.y * a + p1.y * b + p2.y * c) / den }
}
fn seg_dist(p: P, a: P, b: P) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l2 = dx * dx + dy * dy;
    let u = if l2 > 0.0 { js::max(0.0, js::min(1.0, ((p.x - a.x) * dx + (p.y - a.y) * dy) / l2)) } else { 0.0 };
    js::hypot(p.x - (a.x + u * dx), p.y - (a.y + u * dy))
}
/// `conicPolyline(P0, P1, P2, rho, tolFrac)`: the conic as one polyline of points on the true curve, with the tolerance used.
pub fn conic_polyline(p0: P, p1: P, p2: P, rho: f64, tol_frac: f64) -> Result<(Vec<P>, f64), &'static str> {
    if ![p0, p1, p2].iter().all(|p| fin(p.x) && fin(p.y)) {
        return Err("dw.cn.bad");
    }
    if !valid_rho(rho) {
        return Err("dw.cn.rho");
    }
    let chord = d2(p0, p2);
    let area2 = (p1.x - p0.x) * (p2.y - p0.y) - (p1.y - p0.y) * (p2.x - p0.x);
    if !(chord > EPS) || d2(p0, p1) < EPS || d2(p1, p2) < EPS {
        return Err("dw.cn.bad");
    }
    if area2.abs() < 1e-9 * js::max(1.0, chord * chord) {
        return Err("dw.cn.line");
    }
    let tol = chord * tol_frac;
    let at = |t: f64| conic_point(p0, p1, p2, rho, t);
    let tests = [1.0 / 8.0, 2.0 / 8.0, 3.0 / 8.0, 4.0 / 8.0, 5.0 / 8.0, 6.0 / 8.0, 7.0 / 8.0];
    let mut out: Vec<P> = vec![p0];
    #[allow(clippy::too_many_arguments)]
    fn walk(ta: f64, a: P, tb: f64, b: P, depth: u32, out: &mut Vec<P>, at: &dyn Fn(f64) -> P, tests: &[f64], tol: f64) {
        let mut bad = depth < 3;
        if !bad && depth < 18 && out.len() < 6000 {
            for f in tests {
                if seg_dist(at(ta + (tb - ta) * f), a, b) > tol * 0.9 {
                    bad = true;
                    break;
                }
            }
        }
        if bad && depth < 18 && out.len() < 6000 {
            let tm = (ta + tb) / 2.0;
            let m = at(tm);
            walk(ta, a, tm, m, depth + 1, out, at, tests, tol);
            out.push(m);
            walk(tm, m, tb, b, depth + 1, out, at, tests, tol);
        }
    }
    walk(0.0, p0, 1.0, p2, 0, &mut out, &at, &tests, tol);
    out.push(P { x: p2.x, y: p2.y });
    Ok((out, tol))
}
/// `rhoThrough(P0, P1, P2, X)`: the rho that makes the curve pass through X, or None.
pub fn rho_through(p0: P, p1: P, p2: P, x: P) -> Option<f64> {
    let d = (p1.x - p0.x) * (p2.y - p0.y) - (p1.y - p0.y) * (p2.x - p0.x);
    if d.abs() < 1e-12 {
        return None;
    }
    let u1 = ((x.x - p0.x) * (p2.y - p0.y) - (x.y - p0.y) * (p2.x - p0.x)) / d;
    let u2 = ((p1.x - p0.x) * (x.y - p0.y) - (p1.y - p0.y) * (x.x - p0.x)) / d;
    let u0 = 1.0 - u1 - u2;
    if !(u0 > 1e-9) || !(u1 > 1e-9) || !(u2 > 1e-9) {
        return None;
    }
    let w = u1 / (2.0 * (u0 * u2).sqrt());
    let rho = w / (1.0 + w);
    if valid_rho(rho) { Some(js::min(0.995, js::max(0.005, rho))) } else { None }
}
/// `conicKind(rho)`: ellipse | parabola | hyperbola.
pub fn conic_kind(rho: f64) -> &'static str {
    if (rho - 0.5).abs() < 1e-9 {
        "parabola"
    } else if rho < 0.5 {
        "ellipse"
    } else {
        "hyperbola"
    }
}

// ---- circles by two or three places

/// `circleFromThreePoints(a, b, c)`: the circle through three places (center and radius).
pub fn circle_from_three_points(a: P, b: P, c: P) -> Result<(P, f64), &'static str> {
    if ![a, b, c].iter().all(|p| fin(p.x) && fin(p.y)) {
        return Err("dw.c3.line");
    }
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    let scale = js::max(1.0, d2(a, b) * d2(b, c));
    if d.abs() < 1e-9 * scale {
        return Err("dw.c3.line");
    }
    let (a2, b2, c2) = (a.x * a.x + a.y * a.y, b.x * b.x + b.y * b.y, c.x * c.x + c.y * c.y);
    let x = (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d;
    let y = (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d;
    Ok((P { x, y }, js::hypot(a.x - x, a.y - y)))
}
/// `circleFromTwoPoints(a, b)`: the circle that has the segment a b as a diameter.
pub fn circle_from_two_points(a: P, b: P) -> Result<(P, f64), &'static str> {
    if ![a, b].iter().all(|p| fin(p.x) && fin(p.y)) || !(d2(a, b) > EPS) {
        return Err("dw.c2.same");
    }
    Ok((P { x: (a.x + b.x) / 2.0, y: (a.y + b.y) / 2.0 }, d2(a, b) / 2.0))
}
/// `markerAt(P0, P1, P2, rho)`: where the curve crosses the guide from the midpoint of the chord to the apex.
pub fn marker_at(p0: P, p1: P, p2: P, rho: f64) -> P {
    let (mx, my) = ((p0.x + p2.x) / 2.0, (p0.y + p2.y) / 2.0);
    P { x: mx + rho * (p1.x - mx), y: my + rho * (p1.y - my) }
}
/// `rhoFromMarker(P0, P1, P2, X)`: the reverse (kept inside 0.01 .. 0.99); None when the apex is on the chord.
pub fn rho_from_marker(p0: P, p1: P, p2: P, x: P) -> Option<f64> {
    let (mx, my) = ((p0.x + p2.x) / 2.0, (p0.y + p2.y) / 2.0);
    let (gx, gy) = (p1.x - mx, p1.y - my);
    let l2 = gx * gx + gy * gy;
    if !(l2 > EPS) {
        return None;
    }
    Some(js::min(0.99, js::max(0.01, ((x.x - mx) * gx + (x.y - my) * gy) / l2)))
}
