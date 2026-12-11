//! outlines.js (CadCraft 0.14.0, MW.307): ready outlines — a star, heart, arrow, gear outline, slot, cross, ring and
//! tag as closed polylines drawn from typed sizes, with the sharp corners rounded to a typed radius. Pure functions of
//! their sizes (no document), ported function for function; READYOUTLINE (`cc-engine/src/cmd/outlines.rs`) is thin
//! over this file.
//!
//! ```text
//! SHAPES                     the list: { id, fields: [{ key, int, def (in mm) }], rounds }
//! defaults(id, mm)           the starting sizes in drawing units (mm = millimeters per drawing unit)
//! build(id, sizes, radius)   → Built { loops, width, height, rounded }, centered on (0, 0); the first loop is the
//!                              outline, a second one (ring, tag hole) is the hole; `b` = the polyline bulge to the next
//!                              point (arcs are exact)
//!                            → Fail when a size does not make a shape or the radius is too large for it
//!                              (Fail::Radius carries the largest radius that fits)
//! round_polygon(pts, r)      the straight corners of a polygon, each replaced by a tangent arc
//! sample(loop, per)          a loop as straight pieces for a preview
//! ```
//!
//! Bounds on typed input are the reference's: a star has 3 to 60 points, a gear outline 3 to 200 teeth, so the largest
//! loop is 1,600 points (a rounded 200-tooth gear).

use cc_cad::js;

use crate::jsmath::JsMath;

const PI: f64 = core::f64::consts::PI;
const TAU: f64 = PI * 2.0;
const EPS: f64 = 1e-9;

/// One typed size of a shape: its key (the reference's field key, which names its prompt `outline.field.<key>`),
/// whether it is a whole number (`kind: 'int'`) and its starting value in millimeters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    pub key: &'static str,
    pub int: bool,
    pub def: f64,
}

/// One ready outline: its id, whether its corners can be rounded, and its sizes in the order they are asked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub id: &'static str,
    pub rounds: bool,
    pub fields: &'static [Field],
}

const fn len(key: &'static str, def: f64) -> Field {
    Field { key, int: false, def }
}
const fn int(key: &'static str, def: f64) -> Field {
    Field { key, int: true, def }
}

/// The shapes, in the reference's order (`SHAPES`).
pub static SHAPES: [Shape; 8] = [
    Shape { id: "star", rounds: true, fields: &[int("points", 5.0), len("outer", 60.0), len("inner", 24.0)] },
    Shape { id: "heart", rounds: true, fields: &[len("width", 60.0), len("height", 54.0)] },
    Shape {
        id: "arrow",
        rounds: true,
        fields: &[len("length", 100.0), len("headWidth", 50.0), len("headLength", 40.0), len("shaftWidth", 20.0)],
    },
    Shape { id: "gear", rounds: true, fields: &[int("teeth", 12.0), len("outer", 60.0), len("root", 48.0)] },
    Shape { id: "slot", rounds: false, fields: &[len("length", 60.0), len("width", 20.0)] },
    Shape { id: "cross", rounds: true, fields: &[len("size", 60.0), len("arm", 20.0)] },
    Shape { id: "ring", rounds: false, fields: &[len("outer", 60.0), len("inner", 40.0)] },
    Shape {
        id: "tag",
        rounds: true,
        fields: &[len("width", 80.0), len("height", 40.0), len("cut", 12.0), len("hole", 8.0), len("inset", 14.0)],
    },
];

/// `shapeOf(id)`.
pub fn shape_of(id: &str) -> Option<&'static Shape> {
    SHAPES.iter().find(|s| s.id == id)
}

/// A shape's sizes by field key (the reference's plain object). A key that is not set reads as NaN, as a missing
/// property does in the reference's arithmetic.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sizes(Vec<(&'static str, f64)>);

impl Sizes {
    pub fn new() -> Self {
        Self::default()
    }
    /// `s[key]` (NaN when it is not set).
    pub fn get(&self, key: &str) -> f64 {
        self.0.iter().find(|(k, _)| *k == key).map_or(f64::NAN, |(_, v)| *v)
    }
    /// `s[key] = v`; a key no shape has is ignored.
    pub fn set(&mut self, key: &str, v: f64) {
        if let Some(slot) = self.0.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = v;
            return;
        }
        let known = SHAPES.iter().flat_map(|s| s.fields.iter()).find(|f| f.key == key);
        if let Some(f) = known {
            self.0.push((f.key, v));
        }
    }
    /// The keys and values in the order they were set.
    pub fn iter(&self) -> impl Iterator<Item = (&'static str, f64)> + '_ {
        self.0.iter().copied()
    }
}

/// The starting sizes in drawing units (round numbers in millimeters, scaled to inches and the like): `defaults`.
pub fn defaults(id: &str, mm: f64) -> Sizes {
    let mut out = Sizes::new();
    let Some(s) = shape_of(id) else { return out };
    let k = if mm > 0.0 { 1.0 / mm } else { 1.0 };
    for f in s.fields {
        out.set(f.key, if f.int { f.def } else { js::round(f.def * k * 1e4) / 1e4 });
    }
    out
}

/// One point of a loop: `b` is the polyline bulge to the next point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
    pub b: f64,
}

/// `P(x, y)`: a point with a straight piece after it.
fn pt(x: f64, y: f64) -> Pt {
    Pt { x, y, b: 0.0 }
}

/// Why a shape was refused (`{ ok: false, code, vars }`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fail {
    /// a size is not a number above zero
    Number,
    /// a star's points are not a whole number from `min` to `max`
    Points {
        min: u32,
        max: u32,
    },
    /// a gear outline's teeth are not a whole number from `min` to `max`
    Teeth {
        min: u32,
        max: u32,
    },
    StarInner,
    HeartShape,
    ArrowHead,
    ArrowShaft,
    GearRoot,
    SlotLen,
    CrossArm,
    RingInner,
    TagCut,
    TagHole,
    /// the corner radius is too large: `max` is the largest that fits
    Radius {
        max: f64,
    },
    /// not one of the shapes
    Shape,
}

impl Fail {
    /// The reference's code (the words are `outline.err.<code>`).
    pub fn code(&self) -> &'static str {
        match self {
            Fail::Number => "number",
            Fail::Points { .. } => "points",
            Fail::Teeth { .. } => "teeth",
            Fail::StarInner => "starinner",
            Fail::HeartShape => "heartshape",
            Fail::ArrowHead => "arrowhead",
            Fail::ArrowShaft => "arrowshaft",
            Fail::GearRoot => "gearroot",
            Fail::SlotLen => "slotlen",
            Fail::CrossArm => "crossarm",
            Fail::RingInner => "ringinner",
            Fail::TagCut => "tagcut",
            Fail::TagHole => "taghole",
            Fail::Radius { .. } => "radius",
            Fail::Shape => "shape",
        }
    }
}

/// A built shape, centered on (0, 0).
#[derive(Clone, Debug, PartialEq)]
pub struct Built {
    pub loops: Vec<Vec<Pt>>,
    pub width: f64,
    pub height: f64,
    pub rounded: bool,
}

fn pos(v: f64) -> bool {
    v.is_finite() && v > 0.0
}

/// `pts[(i + n + d) % n]` for d = -1, 0 or 1 (None only for an empty list).
fn at(pts: &[Pt], i: usize, d: isize) -> Option<Pt> {
    let n = pts.len();
    if n == 0 {
        return None;
    }
    let j = match d {
        -1 => (i + n - 1) % n,
        1 => (i + 1) % n,
        _ => i % n,
    };
    pts.get(j).copied()
}

/// Round the straight corners of a closed polygon with tangent arcs of radius `r` (`roundPolygon`). Each corner needs
/// a tangent length of r·tan(turn / 2) on both of its sides; two neighbors together must fit on the edge between
/// them, or the radius is refused with the largest one that fits (`Err(max)`).
pub fn round_polygon(pts: &[Pt], r: f64) -> Result<Vec<Pt>, f64> {
    let n = pts.len();
    if !(r > 0.0) {
        return Ok(pts.iter().map(|p| pt(p.x, p.y)).collect());
    }
    let mut turn: Vec<f64> = Vec::with_capacity(n);
    let mut len: Vec<f64> = Vec::with_capacity(n);
    for i in 0..n {
        let (Some(a), Some(p), Some(b)) = (at(pts, i, -1), at(pts, i, 0), at(pts, i, 1)) else { continue };
        let (ax, ay, bx, by) = (p.x - a.x, p.y - a.y, b.x - p.x, b.y - p.y);
        turn.push((ax * by - ay * bx).jatan2(ax * bx + ay * by)); // signed turn: > 0 turns left
        len.push(js::hypot(bx, by)); // edge i → i + 1
    }
    let m: Vec<f64> = turn.iter().map(|d| if d.abs() < EPS { 0.0 } else { (d.abs() / 2.0).jtan() }).collect();
    let mut max = f64::INFINITY;
    for i in 0..n {
        let (Some(mi), Some(mj), Some(li)) = (m.get(i), m.get((i + 1) % n), len.get(i)) else { continue };
        let s = mi + mj;
        if s > EPS {
            max = js::min(max, li / s);
        }
    }
    if r > max * (1.0 + 1e-9) {
        return Err(max);
    }
    let mut out: Vec<Pt> = Vec::with_capacity(n.saturating_mul(2));
    for i in 0..n {
        let (Some(a), Some(p), Some(b)) = (at(pts, i, -1), at(pts, i, 0), at(pts, i, 1)) else { continue };
        let (Some(mi), Some(ti)) = (m.get(i).copied(), turn.get(i).copied()) else { continue };
        if mi == 0.0 {
            out.push(pt(p.x, p.y));
            continue;
        }
        let t = r * mi;
        let la = js::hypot(p.x - a.x, p.y - a.y);
        let lb = js::hypot(b.x - p.x, b.y - p.y);
        let s = (p.x - ((p.x - a.x) / la) * t, p.y - ((p.y - a.y) / la) * t);
        let e = (p.x + ((b.x - p.x) / lb) * t, p.y + ((b.y - p.y) / lb) * t);
        out.push(Pt { x: s.0, y: s.1, b: js::sign(ti) * (ti.abs() / 4.0).jtan() });
        out.push(pt(e.0, e.1));
    }
    // two neighbors that share the whole edge between them leave a zero-length straight piece: drop it
    let mut scale = 0.0;
    for p in pts {
        scale = js::max(js::max(scale, p.x.abs()), p.y.abs());
    }
    let tiny = 1e-9 * js::max(scale, 1e-12);
    let keep: Vec<Pt> = out
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            let Some(q) = at(&out, *i, 1) else { return true };
            !(p.b == 0.0 && js::hypot(q.x - p.x, q.y - p.y) <= tiny)
        })
        .map(|(_, p)| *p)
        .collect();
    Ok(keep)
}

/// `circle(cx, cy, r)`: two half circles.
fn circle(cx: f64, cy: f64, r: f64) -> Vec<Pt> {
    vec![Pt { x: cx + r, y: cy, b: 1.0 }, Pt { x: cx - r, y: cy, b: 1.0 }]
}

/// The box of the straight points (arcs of a rounded polygon stay inside; a circle / slot is measured by its sizes).
fn bounds(pts: &[Pt]) -> (f64, f64) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for p in pts {
        x0 = js::min(x0, p.x);
        x1 = js::max(x1, p.x);
        y0 = js::min(y0, p.y);
        y1 = js::max(y1, p.y);
    }
    (x1 - x0, y1 - y0)
}

fn polygon_shape(poly: &[Pt], r: f64, extra: Vec<Vec<Pt>>) -> Result<Built, Fail> {
    let got = round_polygon(poly, r).map_err(|max| Fail::Radius { max })?;
    let (width, height) = bounds(poly);
    let mut loops = vec![got];
    loops.extend(extra);
    Ok(Built { loops, width, height, rounded: r > 0.0 })
}

fn dist_to_seg(p: (f64, f64), a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l2 = dx * dx + dy * dy;
    let t = if l2 != 0.0 { js::max(0.0, js::min(1.0, ((p.0 - a.x) * dx + (p.1 - a.y) * dy) / l2)) } else { 0.0 };
    js::hypot(p.0 - (a.x + t * dx), p.1 - (a.y + t * dy))
}

fn heart(w: f64, h: f64, f: f64) -> Result<Built, Fail> {
    // tip (0, y0); lobe centers (±r, yc), radius r; tl = the straight tangent from the tip
    let r = w / 4.0;
    let y0 = -h / 2.0;
    let yc = y0 + (h - r);
    let tl = h - r;
    if !(tl > 0.0) {
        return Err(Fail::HeartShape);
    }
    let d = js::hypot(r, tl);
    let a0 = (-tl).jatan2(-r);
    let ph = (r / d).jacos();
    // the tangent point on the right lobe, on its outside (the candidate with the larger x)
    let (c1, c2) = (a0 + ph, a0 - ph);
    let al = if c2.jcos() > c1.jcos() { c2 } else { c1 };
    let pr = (r + r * al.jcos(), yc + r * al.jsin());
    let pl = (-pr.0, pr.1);
    // the right side's direction from the tip; the left one is (-ux, uy)
    let ux = pr.0 / tl;
    let uy = (pr.1 - y0) / tl;
    let theta = js::max(-1.0, js::min(1.0, uy * uy - ux * ux)).jacos(); // the tip's inside angle
    let max_tip = tl * (theta / 2.0).jtan();
    let max = js::min(max_tip, r);
    if f > max * (1.0 + 1e-9) {
        return Err(Fail::Radius { max });
    }
    let mut pts: Vec<Pt> = Vec::with_capacity(6);
    if f > 0.0 {
        let tt = f / (theta / 2.0).jtan();
        let root = (f * f + 2.0 * r * f).sqrt();
        let beta = root.jatan2(r);
        let tr = (r - r * beta.jcos(), yc + r * beta.jsin());
        pts.push(Pt { x: -ux * tt, y: y0 + uy * tt, b: ((PI - theta) / 4.0).jtan() });
        pts.push(pt(ux * tt, y0 + uy * tt));
        pts.push(Pt { x: pr.0, y: pr.1, b: ((PI - beta - al) / 4.0).jtan() });
        pts.push(Pt { x: tr.0, y: tr.1, b: -((PI - 2.0 * beta) / 4.0).jtan() });
        pts.push(Pt { x: -tr.0, y: tr.1, b: ((PI - al - beta) / 4.0).jtan() });
        pts.push(pt(pl.0, pl.1));
    } else {
        pts.push(pt(0.0, y0));
        pts.push(Pt { x: pr.0, y: pr.1, b: ((PI - al) / 4.0).jtan() });
        pts.push(Pt { x: 0.0, y: yc, b: ((PI - al) / 4.0).jtan() });
        pts.push(pt(pl.0, pl.1));
    }
    Ok(Built { loops: vec![pts], width: w, height: h, rounded: f > 0.0 })
}

/// A whole number of points or teeth from `lo` to `hi` (`n = Math.round(v); n >= lo && n <= hi && n === v`).
fn whole(v: f64, lo: u32, hi: u32) -> Option<u32> {
    let n = js::round(v);
    if !(n >= f64::from(lo) && n <= f64::from(hi)) || n != v {
        return None;
    }
    (lo..=hi).find(|k| f64::from(*k) == n)
}

/// `build(id, s, radius)`: the shape `id` from its sizes, its corners rounded to `radius` (0 = sharp).
pub fn build(id: &str, s: &Sizes, radius: f64) -> Result<Built, Fail> {
    let f = if radius.is_finite() && radius > 0.0 { radius } else { 0.0 };
    if !(radius == 0.0 || (radius.is_finite() && radius >= 0.0)) {
        return Err(Fail::Number);
    }
    match id {
        "star" => {
            let Some(n) = whole(s.get("points"), 3, 60) else { return Err(Fail::Points { min: 3, max: 60 }) };
            let (outer, inner) = (s.get("outer"), s.get("inner"));
            if !pos(outer) || !pos(inner) {
                return Err(Fail::Number);
            }
            if !(inner < outer) {
                return Err(Fail::StarInner);
            }
            let nf = f64::from(n);
            let mut poly: Vec<Pt> = Vec::new();
            for i in 0..n.saturating_mul(2) {
                let a = PI / 2.0 + (f64::from(i) * PI) / nf;
                let rr = (if i % 2 == 1 { inner } else { outer }) / 2.0;
                poly.push(pt(rr * a.jcos(), rr * a.jsin()));
            }
            polygon_shape(&poly, f, Vec::new())
        }
        "heart" => {
            let (w, h) = (s.get("width"), s.get("height"));
            if !pos(w) || !pos(h) {
                return Err(Fail::Number);
            }
            heart(w, h, f)
        }
        "arrow" => {
            let (l, hw, hl, sw) = (s.get("length"), s.get("headWidth"), s.get("headLength"), s.get("shaftWidth"));
            if ![l, hw, hl, sw].into_iter().all(pos) {
                return Err(Fail::Number);
            }
            if !(hl < l) {
                return Err(Fail::ArrowHead);
            }
            if !(sw < hw) {
                return Err(Fail::ArrowShaft);
            }
            let x = l / 2.0;
            let poly = [
                pt(x, 0.0),
                pt(x - hl, hw / 2.0),
                pt(x - hl, sw / 2.0),
                pt(-x, sw / 2.0),
                pt(-x, -sw / 2.0),
                pt(x - hl, -sw / 2.0),
                pt(x - hl, -hw / 2.0),
            ];
            polygon_shape(&poly, f, Vec::new())
        }
        "gear" => {
            let Some(n) = whole(s.get("teeth"), 3, 200) else { return Err(Fail::Teeth { min: 3, max: 200 }) };
            let (outer, root) = (s.get("outer"), s.get("root"));
            if !pos(outer) || !pos(root) {
                return Err(Fail::Number);
            }
            if !(root < outer) {
                return Err(Fail::GearRoot);
            }
            let (ro, rr) = (outer / 2.0, root / 2.0);
            let pitch = TAU / f64::from(n);
            let mut poly: Vec<Pt> = Vec::new();
            for i in 0..n {
                let c = PI / 2.0 + f64::from(i) * pitch;
                for (r, k) in [(rr, -0.25), (ro, -0.125), (ro, 0.125), (rr, 0.25)] {
                    poly.push(pt(r * (c + k * pitch).jcos(), r * (c + k * pitch).jsin()));
                }
            }
            polygon_shape(&poly, f, Vec::new())
        }
        "slot" => {
            let (l, w) = (s.get("length"), s.get("width"));
            if ![l, w].into_iter().all(pos) {
                return Err(Fail::Number);
            }
            if !(l > w) {
                return Err(Fail::SlotLen);
            }
            let (a, h) = (l / 2.0 - w / 2.0, w / 2.0);
            let lp = vec![pt(-a, -h), Pt { x: a, y: -h, b: 1.0 }, pt(a, h), Pt { x: -a, y: h, b: 1.0 }];
            Ok(Built { loops: vec![lp], width: l, height: w, rounded: false })
        }
        "cross" => {
            let (sz, a) = (s.get("size"), s.get("arm"));
            if ![sz, a].into_iter().all(pos) {
                return Err(Fail::Number);
            }
            if !(a < sz) {
                return Err(Fail::CrossArm);
            }
            let (o, i) = (sz / 2.0, a / 2.0);
            let poly = [
                pt(i, -o),
                pt(i, -i),
                pt(o, -i),
                pt(o, i),
                pt(i, i),
                pt(i, o),
                pt(-i, o),
                pt(-i, i),
                pt(-o, i),
                pt(-o, -i),
                pt(-i, -i),
                pt(-i, -o),
            ];
            polygon_shape(&poly, f, Vec::new())
        }
        "ring" => {
            let (outer, inner) = (s.get("outer"), s.get("inner"));
            if !pos(outer) || !pos(inner) {
                return Err(Fail::Number);
            }
            if !(inner < outer) {
                return Err(Fail::RingInner);
            }
            Ok(Built {
                loops: vec![circle(0.0, 0.0, outer / 2.0), circle(0.0, 0.0, inner / 2.0)],
                width: outer,
                height: outer,
                rounded: false,
            })
        }
        "tag" => {
            let (w, h, c, d, ins) = (s.get("width"), s.get("height"), s.get("cut"), s.get("hole"), s.get("inset"));
            let zero_up = |v: f64| v.is_finite() && v >= 0.0;
            if ![w, h].into_iter().all(pos) || !zero_up(c) || !zero_up(d) || !zero_up(ins) {
                return Err(Fail::Number);
            }
            if !(c < h / 2.0) || !(c < w) {
                return Err(Fail::TagCut);
            }
            let (x0, x1, y0, y1) = (-w / 2.0, w / 2.0, -h / 2.0, h / 2.0);
            let poly: Vec<Pt> = if c > 0.0 {
                vec![pt(x0 + c, y0), pt(x1, y0), pt(x1, y1), pt(x0 + c, y1), pt(x0, y1 - c), pt(x0, y0 + c)]
            } else {
                vec![pt(x0, y0), pt(x1, y0), pt(x1, y1), pt(x0, y1)]
            };
            let mut hole: Vec<Vec<Pt>> = Vec::new();
            if d > 0.0 {
                let hc = (x0 + ins, 0.0);
                if !(hc.0 + d / 2.0 < x1) {
                    return Err(Fail::TagHole);
                }
                for i in 0..poly.len() {
                    let (Some(a), Some(b)) = (at(&poly, i, 0), at(&poly, i, 1)) else { continue };
                    if dist_to_seg(hc, a, b) < d / 2.0 - EPS {
                        return Err(Fail::TagHole);
                    }
                }
                hole.push(circle(hc.0, hc.1, d / 2.0));
            }
            polygon_shape(&poly, f, hole)
        }
        _ => Err(Fail::Shape),
    }
}

/// A loop sampled into straight pieces for a preview: `per` points on each half turn of an arc (`sample`). `per` is
/// read as at most 360, so one arc gives at most 720 points.
pub fn sample(lp: &[Pt], per: u32) -> Vec<(f64, f64)> {
    let per = f64::from(per.min(360));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for i in 0..lp.len() {
        let (Some(a), Some(b)) = (at(lp, i, 0), at(lp, i, 1)) else { continue };
        out.push((a.x, a.y));
        if a.b == 0.0 || a.b.is_nan() {
            continue;
        }
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let chord = js::hypot(dx, dy);
        let th = 4.0 * a.b.jatan();
        if !(chord > 0.0) {
            continue;
        }
        let r = chord / (2.0 * (th.abs() / 2.0).jsin());
        let sg = js::sign(th);
        let hh = r * (th / 2.0).jcos();
        let cx = (a.x + b.x) / 2.0 - sg * (dy / chord) * hh;
        let cy = (a.y + b.y) / 2.0 + sg * (dx / chord) * hh;
        let a0 = (a.y - cy).jatan2(a.x - cx);
        let k = js::max(2.0, ((per * th.abs()) / PI).ceil());
        if !k.is_finite() {
            continue;
        }
        let mut j = 1.0;
        while j < k {
            out.push((cx + r * (a0 + (th * j) / k).jcos(), cy + r * (a0 + (th * j) / k).jsin()));
            j += 1.0;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    //! Expected values: the reference's `outlines.js` run under Node (CadCraft 0.14.0), printed with full precision.
    //! The reference's own test file has no case for this module.
    use super::*;

    type Row = (f64, f64, f64);

    fn sizes(list: &[(&str, f64)]) -> Sizes {
        let mut s = Sizes::new();
        for (k, v) in list {
            s.set(k, *v);
        }
        s
    }
    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9
    }
    fn same(got: &[Pt], want: &[Row], what: &str) {
        assert_eq!(got.len(), want.len(), "{what}: {got:?}");
        for (i, (g, w)) in got.iter().zip(want).enumerate() {
            assert!(close(g.x, w.0) && close(g.y, w.1) && close(g.b, w.2), "{what} point {i}: {g:?} is not {w:?}");
        }
    }
    /// The checksum the Node run printed for a long loop: Σ (i + 1)·(x + 2y + 3b).
    fn checksum(lp: &[Pt]) -> f64 {
        lp.iter().enumerate().map(|(i, p)| (i as f64 + 1.0) * (p.x + 2.0 * p.y + 3.0 * p.b)).sum()
    }

    const STAR: [(&str, f64); 3] = [("points", 5.0), ("outer", 60.0), ("inner", 24.0)];
    const HEART: [(&str, f64); 2] = [("width", 60.0), ("height", 54.0)];
    const ARROW: [(&str, f64); 4] = [("length", 100.0), ("headWidth", 50.0), ("headLength", 40.0), ("shaftWidth", 20.0)];
    const GEAR: [(&str, f64); 3] = [("teeth", 12.0), ("outer", 60.0), ("root", 48.0)];
    const TAG: [(&str, f64); 5] = [("width", 80.0), ("height", 40.0), ("cut", 12.0), ("hole", 8.0), ("inset", 14.0)];

    #[test]
    fn the_list_and_the_starting_sizes_are_the_references() {
        let ids: Vec<&str> = SHAPES.iter().map(|s| s.id).collect();
        assert_eq!(ids, ["star", "heart", "arrow", "gear", "slot", "cross", "ring", "tag"]);
        assert!(!shape_of("slot").expect("slot").rounds && !shape_of("ring").expect("ring").rounds);
        assert!(shape_of("blob").is_none());
        // defaults('star', 25.4), defaults('tag', 25.4), defaults('tag'), defaults('nope'), defaults('heart', 0)
        assert_eq!(defaults("star", 25.4), sizes(&[("points", 5.0), ("outer", 2.3622), ("inner", 0.9449)]));
        assert_eq!(
            defaults("tag", 25.4),
            sizes(&[("width", 3.1496), ("height", 1.5748), ("cut", 0.4724), ("hole", 0.315), ("inset", 0.5512)])
        );
        assert_eq!(defaults("tag", 1.0), sizes(&TAG));
        assert_eq!(defaults("nope", 1.0), Sizes::new());
        assert_eq!(defaults("heart", 0.0), sizes(&HEART));
        // every shape draws from its own starting sizes, sharp
        for s in &SHAPES {
            assert!(build(s.id, &defaults(s.id, 1.0), 0.0).is_ok(), "{}", s.id);
        }
    }

    #[test]
    fn a_star_sharp_and_rounded() {
        let b = build("star", &sizes(&STAR), 0.0).expect("a star");
        assert!(close(b.width, 57.06339097770922) && close(b.height, 54.270509831248425) && !b.rounded);
        same(
            &b.loops[0],
            &[
                (1.83697019872103e-15, 30.0, 0.0),
                (-7.053423027509677, 9.70820393249937, 0.0),
                (-28.531695488854606, 9.270509831248425, 0.0),
                (-11.412678195541844, -3.7082039324993676, 0.0),
                (-17.633557568774197, -24.27050983124842, 0.0),
                (-2.204364238465236e-15, -12.0, 0.0),
                (17.633557568774187, -24.270509831248425, 0.0),
                (11.412678195541842, -3.708203932499371, 0.0),
                (28.53169548885461, 9.270509831248415, 0.0),
                (7.05342302750968, 9.708203932499366, 0.0),
            ],
            "star",
        );
        let r = build("star", &sizes(&STAR), 2.0).expect("a rounded star");
        assert!(close(r.width, 57.06339097770922) && r.rounded, "the size is the sharp star's");
        same(
            &r.loops[0],
            &[
                (1.8891262331331273, 24.565225406303558, 0.7110907624259759),
                (-1.8891262331331238, 24.565225406303558, 0.0),
                (-6.596478911985959, 11.022773719436625, -0.31369309411777757),
                (-8.444856686677543, 9.679848658303278, 0.0),
                (-22.779145586366596, 9.3877379353244, 0.7110907624259759),
                (-23.946689807481924, 5.794406307073647, 0.0),
                (-12.521704860356794, -2.8673998493923447, -0.31369309411777757),
                (-11.815687374474503, -5.04029824265013, 0.0),
                (-15.967412440189838, -18.763284284796317, 0.7110907624259759),
                (-12.910741985941383, -20.984085363905283, 0.0),
                (-1.1423602888092965, -12.794924285697425, -0.3136930941177776),
                (1.1423602888092919, -12.794924285697425, 0.0),
                (12.910741985941375, -20.984085363905287, 0.7110907624259759),
                (15.967412440189829, -18.76328428479632, 0.0),
                (11.815687374474502, -5.040298242650135, -0.31369309411777757),
                (12.521704860356792, -2.8673998493923487, 0.0),
                (23.946689807481924, 5.794406307073638, 0.7110907624259759),
                (22.7791455863666, 9.387737935324392, 0.0),
                (8.444856686677547, 9.679848658303275, -0.3136930941177775),
                (6.596478911985963, 11.022773719436621, 0.0),
            ],
            "rounded star",
        );
        // the most points a star takes: 60, so 120 corners
        let big = build("star", &sizes(&[("points", 60.0), ("outer", 60.0), ("inner", 24.0)]), 0.0).expect("60 points");
        assert_eq!(big.loops[0].len(), 120);
        assert!((checksum(&big.loops[0]) - 44503.318316604884).abs() < 1e-6);
    }

    #[test]
    fn a_heart_sharp_and_rounded() {
        let b = build("heart", &sizes(&HEART), 0.0).expect("a heart");
        assert_eq!((b.width, b.height, b.rounded), (60.0, 54.0, false));
        same(
            &b.loops[0],
            &[
                (0.0, -27.0, 0.0),
                (26.1340206185567, 1.948453608247421, 1.4560298674757013),
                (0.0, 12.0, 1.4560298674757013),
                (-26.1340206185567, 1.948453608247421, 0.0),
            ],
            "heart",
        );
        let r = build("heart", &sizes(&HEART), 3.0).expect("a rounded heart");
        assert!(r.rounded);
        same(
            &r.loops[0],
            &[
                (-2.22680412371134, -24.53338620142744, 0.4444444444444444),
                (2.22680412371134, -24.53338620142744, 0.0),
                (26.1340206185567, 1.948453608247421, 1.0772371884667924),
                (2.5, 20.2915619758885, -0.53667504192892),
                (-2.5, 20.2915619758885, 1.0772371884667924),
                (-26.1340206185567, 1.948453608247421, 0.0),
            ],
            "rounded heart",
        );
    }

    #[test]
    fn an_arrow_a_cross_a_slot_a_ring_and_a_tag() {
        let a = build("arrow", &sizes(&ARROW), 2.0).expect("an arrow");
        assert_eq!((a.width, a.height, a.rounded), (100.0, 50.0, true));
        same(
            &a.loops[0],
            &[
                (47.286405427183716, -1.695996608010176, 0.5542476415070754),
                (47.286405427183716, 1.695996608010176, 0.0),
                (13.059997880006362, 23.087501324996023, 0.5890766554953787),
                (10.0, 21.391504716985846, 0.0),
                (10.0, 12.0, -0.41421356237309503),
                (8.0, 10.0, 0.0),
                (-48.0, 10.0, 0.41421356237309503),
                (-50.0, 8.0, 0.0),
                (-50.0, -8.0, 0.41421356237309503),
                (-48.0, -10.0, 0.0),
                (8.0, -10.0, -0.41421356237309503),
                (10.0, -12.0, 0.0),
                (10.0, -21.391504716985846, 0.5890766554953787),
                (13.059997880006362, -23.087501324996023, 0.0),
            ],
            "arrow",
        );
        let c = build("cross", &sizes(&[("size", 60.0), ("arm", 20.0)]), 3.0).expect("a cross");
        assert_eq!((c.width, c.height, c.loops[0].len()), (60.0, 60.0, 24));
        same(
            &c.loops[0][..4],
            &[(7.0, -30.0, 0.41421356237309503), (10.0, -27.0, 0.0), (10.0, -13.0, -0.41421356237309503), (13.0, -10.0, 0.0)],
            "cross",
        );
        // the largest radius that fits: neighbors share each edge whole, and the zero-length straight pieces are dropped
        let full = build("cross", &sizes(&[("size", 60.0), ("arm", 20.0)]), 10.0).expect("a cross of arcs");
        same(
            &full.loops[0],
            &[
                (1.7763568394002505e-15, -30.0, 0.41421356237309503),
                (10.0, -20.0, -0.41421356237309503),
                (20.0, -10.0, 0.41421356237309503),
                (30.0, 1.7763568394002505e-15, 0.41421356237309503),
                (20.0, 10.0, -0.41421356237309503),
                (10.0, 20.0, 0.41421356237309503),
                (-1.7763568394002505e-15, 30.0, 0.41421356237309503),
                (-10.0, 20.0, -0.41421356237309503),
                (-20.0, 10.0, 0.41421356237309503),
                (-30.0, -1.7763568394002505e-15, 0.41421356237309503),
                (-20.0, -10.0, -0.41421356237309503),
                (-10.0, -20.0, 0.41421356237309503),
            ],
            "cross of arcs",
        );
        let s = build("slot", &sizes(&[("length", 60.0), ("width", 20.0)]), 0.0).expect("a slot");
        assert_eq!((s.width, s.height, s.rounded), (60.0, 20.0, false));
        same(&s.loops[0], &[(-20.0, -10.0, 0.0), (20.0, -10.0, 1.0), (20.0, 10.0, 0.0), (-20.0, 10.0, 1.0)], "slot");
        let r = build("ring", &sizes(&[("outer", 60.0), ("inner", 40.0)]), 0.0).expect("a ring");
        assert_eq!((r.width, r.height, r.loops.len()), (60.0, 60.0, 2));
        same(&r.loops[0], &[(30.0, 0.0, 1.0), (-30.0, 0.0, 1.0)], "ring");
        same(&r.loops[1], &[(20.0, 0.0, 1.0), (-20.0, 0.0, 1.0)], "ring hole");
        let t = build("tag", &sizes(&TAG), 1.0).expect("a tag");
        assert_eq!((t.width, t.height, t.rounded, t.loops.len()), (80.0, 40.0, true, 2));
        same(
            &t.loops[0],
            &[
                (-28.292893218813454, -19.707106781186546, 0.198912367379658),
                (-27.585786437626904, -20.0, 0.0),
                (39.0, -20.0, 0.41421356237309503),
                (40.0, -19.0, 0.0),
                (40.0, 19.0, 0.41421356237309503),
                (39.0, 20.0, 0.0),
                (-27.585786437626904, 20.0, 0.198912367379658),
                (-28.292893218813454, 19.707106781186546, 0.0),
                (-39.707106781186546, 8.292893218813452, 0.198912367379658),
                (-40.0, 7.585786437626905, 0.0),
                (-40.0, -7.585786437626905, 0.198912367379658),
                (-39.707106781186546, -8.292893218813452, 0.0),
            ],
            "tag",
        );
        same(&t.loops[1], &[(-22.0, 0.0, 1.0), (-30.0, 0.0, 1.0)], "tag hole");
        // no cut and no hole: a plain rectangle, one loop
        let plain = build("tag", &sizes(&[("width", 80.0), ("height", 40.0), ("cut", 0.0), ("hole", 0.0), ("inset", 14.0)]), 0.0)
            .expect("a plain tag");
        assert_eq!(plain.loops.len(), 1);
        same(&plain.loops[0], &[(-40.0, -20.0, 0.0), (40.0, -20.0, 0.0), (40.0, 20.0, 0.0), (-40.0, 20.0, 0.0)], "plain tag");
    }

    #[test]
    fn a_gear_outline_by_its_checksum() {
        // teeth, radius → points, Σ (i + 1)(x + 2y + 3b), width, height
        let rows: [(f64, f64, usize, f64, f64, f64); 5] = [
            (12.0, 0.0, 48, 4467.0652589912315, 59.87153539431621, 59.87153539431621),
            (12.0, 0.5, 96, 18088.413301693356, 59.87153539431621, 59.87153539431621),
            (3.0, 0.0, 12, -849.5333146108927, 57.9555495773441, 50.19097822426848),
            (200.0, 0.0, 800, 2663523.2968864404, 59.99953736288823, 59.99953736288823),
            (200.0, 0.05, 1600, 10658340.762390131, 59.99953736288823, 59.99953736288823),
        ];
        for (teeth, r, n, sum, w, h) in rows {
            let b = build("gear", &sizes(&[("teeth", teeth), ("outer", 60.0), ("root", 48.0)]), r).expect("a gear outline");
            assert_eq!(b.loops[0].len(), n, "{teeth} teeth, radius {r}");
            assert!(
                (checksum(&b.loops[0]) - sum).abs() <= 1e-6 * sum.abs().max(1.0),
                "{teeth} teeth, radius {r}: {}",
                checksum(&b.loops[0])
            );
            assert!(close(b.width, w) && close(b.height, h), "{teeth} teeth: {} by {}", b.width, b.height);
        }
        let b = build("gear", &sizes(&GEAR), 0.0).expect("a gear outline");
        same(&b.loops[0][..2], &[(3.1326286132812413, 23.79467667297145, 0.0), (1.9620938769042915, 29.935767697158106, 0.0)], "gear");
    }

    #[test]
    fn what_does_not_make_a_shape_is_refused_with_the_references_code() {
        let star = |points: f64, outer: f64, inner: f64, r: f64| {
            build("star", &sizes(&[("points", points), ("outer", outer), ("inner", inner)]), r)
        };
        assert_eq!(star(2.0, 60.0, 24.0, 0.0), Err(Fail::Points { min: 3, max: 60 }));
        assert_eq!(star(61.0, 60.0, 24.0, 0.0), Err(Fail::Points { min: 3, max: 60 }));
        assert_eq!(star(5.5, 60.0, 24.0, 0.0), Err(Fail::Points { min: 3, max: 60 }));
        assert_eq!(star(f64::NAN, 60.0, 24.0, 0.0), Err(Fail::Points { min: 3, max: 60 }));
        assert_eq!(star(5.0, 60.0, 60.0, 0.0), Err(Fail::StarInner));
        assert_eq!(star(5.0, -1.0, 24.0, 0.0), Err(Fail::Number));
        assert_eq!(star(5.0, f64::INFINITY, 24.0, 0.0), Err(Fail::Number));
        assert_eq!(star(5.0, 60.0, 24.0, -1.0), Err(Fail::Number));
        assert_eq!(star(5.0, 60.0, 24.0, f64::NAN), Err(Fail::Number));
        assert_eq!(star(5.0, 60.0, 24.0, f64::INFINITY), Err(Fail::Number));
        // too large a radius comes back with the largest that fits
        let max_of = |r: Result<Built, Fail>| match r {
            Err(Fail::Radius { max }) => max,
            other => panic!("not a radius refusal: {other:?}"),
        };
        assert!(close(max_of(star(5.0, 60.0, 24.0, 50.0)), 6.01296805234153));
        assert!(close(max_of(build("heart", &sizes(&HEART), 20.0)), 15.0));
        assert!(close(max_of(build("arrow", &sizes(&ARROW), 30.0)), 5.3490283019150935));
        assert!(close(max_of(build("gear", &sizes(&GEAR), 5.0)), 2.3714070915474803));
        assert!(close(max_of(build("cross", &sizes(&[("size", 60.0), ("arm", 20.0)]), 10.1)), 10.000000000000002));
        assert_eq!(build("heart", &sizes(&[("width", 60.0), ("height", 15.0)]), 0.0), Err(Fail::HeartShape));
        assert_eq!(build("heart", &sizes(&[("width", 0.0), ("height", 54.0)]), 0.0), Err(Fail::Number));
        let arrow = |hl: f64, sw: f64| {
            build("arrow", &sizes(&[("length", 100.0), ("headWidth", 50.0), ("headLength", hl), ("shaftWidth", sw)]), 0.0)
        };
        assert_eq!(arrow(100.0, 20.0), Err(Fail::ArrowHead));
        assert_eq!(arrow(40.0, 50.0), Err(Fail::ArrowShaft));
        let gear = |teeth: f64, root: f64| build("gear", &sizes(&[("teeth", teeth), ("outer", 60.0), ("root", root)]), 0.0);
        assert_eq!(gear(2.0, 48.0), Err(Fail::Teeth { min: 3, max: 200 }));
        assert_eq!(gear(201.0, 48.0), Err(Fail::Teeth { min: 3, max: 200 }));
        assert_eq!(gear(1e300, 48.0), Err(Fail::Teeth { min: 3, max: 200 }));
        assert_eq!(gear(12.0, 60.0), Err(Fail::GearRoot));
        assert_eq!(build("slot", &sizes(&[("length", 20.0), ("width", 20.0)]), 0.0), Err(Fail::SlotLen));
        assert_eq!(build("slot", &sizes(&[("length", 20.0)]), 0.0), Err(Fail::Number), "a size that is not set");
        assert_eq!(build("cross", &sizes(&[("size", 60.0), ("arm", 60.0)]), 0.0), Err(Fail::CrossArm));
        assert_eq!(build("ring", &sizes(&[("outer", 40.0), ("inner", 40.0)]), 0.0), Err(Fail::RingInner));
        let tag = |cut: f64, hole: f64, inset: f64| {
            build("tag", &sizes(&[("width", 80.0), ("height", 40.0), ("cut", cut), ("hole", hole), ("inset", inset)]), 0.0)
        };
        assert_eq!(tag(20.0, 8.0, 14.0), Err(Fail::TagCut));
        assert_eq!(tag(12.0, 8.0, 2.0), Err(Fail::TagHole));
        assert_eq!(tag(12.0, 8.0, 80.0), Err(Fail::TagHole));
        assert_eq!(tag(12.0, -1.0, 14.0), Err(Fail::Number));
        assert_eq!(build("blob", &Sizes::new(), 0.0), Err(Fail::Shape));
        assert_eq!(Fail::Radius { max: 1.0 }.code(), "radius");
        assert_eq!(Fail::TagHole.code(), "taghole");
    }

    #[test]
    fn a_polygons_corners_round_until_two_neighbors_fill_an_edge() {
        let sq = [pt(0.0, 0.0), pt(10.0, 0.0), pt(10.0, 10.0), pt(0.0, 10.0)];
        let got = round_polygon(&sq, 5.0).expect("fits");
        same(
            &got,
            &[
                (0.0, 4.999999999999999, 0.41421356237309503),
                (5.000000000000001, 0.0, 0.41421356237309503),
                (10.0, 5.000000000000001, 0.41421356237309503),
                (4.999999999999999, 10.0, 0.41421356237309503),
            ],
            "a square of four arcs",
        );
        let max = round_polygon(&sq, 5.1).expect_err("too large");
        assert!(close(max, 5.000000000000001));
        same(&round_polygon(&sq, 0.0).expect("sharp"), &[(0.0, 0.0, 0.0), (10.0, 0.0, 0.0), (10.0, 10.0, 0.0), (0.0, 10.0, 0.0)], "sharp");
        assert_eq!(round_polygon(&[], 1.0), Ok(Vec::new()));
    }

    #[test]
    fn a_loop_is_sampled_for_a_preview() {
        let slot = build("slot", &sizes(&[("length", 60.0), ("width", 20.0)]), 0.0).expect("a slot");
        let got = sample(&slot.loops[0], 4);
        let want = [
            (-20.0, -10.0),
            (20.0, -10.0),
            (27.071067811865476, -7.071067811865475),
            (30.0, 0.0),
            (27.071067811865476, 7.071067811865475),
            (20.0, 10.0),
            (-20.0, 10.0),
            (-27.071067811865476, 7.0710678118654755),
            (-30.0, 1.2246467991473533e-15),
            (-27.071067811865476, -7.071067811865475),
        ];
        assert_eq!(got.len(), want.len());
        for (g, w) in got.iter().zip(&want) {
            assert!(close(g.0, w.0) && close(g.1, w.1), "{g:?} is not {w:?}");
        }
        // sample(loop) with the reference's default of 24 points per half turn
        let ring = build("ring", &sizes(&[("outer", 60.0), ("inner", 40.0)]), 0.0).expect("a ring");
        assert_eq!(sample(&ring.loops[0], 24).len(), 48);
        let heart = build("heart", &sizes(&HEART), 3.0).expect("a heart");
        assert_eq!(sample(&heart.loops[0], 24).len(), 83);
    }
}
