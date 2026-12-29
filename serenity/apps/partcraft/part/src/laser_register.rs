//! laser/laser-register.js (0.17.0) — line a job up with a printed sheet from two marks (MW.104). Two marks of the drawing (a1,
//! a2, mm) and the places of the same two marks on the machine (b1, b2, mm from the work zero) give a turn and a move, and with
//! `scale` a stretch of the same size both ways: p → b1 + s × R(θ) × (p − a1), θ = the direction b1→b2 less the direction a1→a2.
//! Without scale the first mark lands exactly and the second lies on the measured line.
//!
//! Deviation: the JS pushes `undefined` into `markPoints`' result for a whole circle whose two arcs have a zero chord (two equal
//! points); here that case adds no point.

use crate::js;
use serde_json::Value;

/// mm between the drawn marks: closer ones turn a small reading error into a large angle.
pub const MIN_DRAWN: f64 = 20.0;
/// mm between the two places.
pub const MIN_MEASURED: f64 = 1.0;
/// mm: a closed outline no larger than this is a mark, taken by its middle.
pub const SMALL: f64 = 15.0;
const ARM: f64 = 20.0;

/// A point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}
/// `registerFit` when it worked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    /// degrees
    pub angle: f64,
    pub drawn: f64,
    pub measured: f64,
    /// measured against drawn, %
    pub percent: f64,
    pub s: f64,
    pub a1: [f64; 2],
    pub a2: [f64; 2],
    pub b1: [f64; 2],
    pub b2: [f64; 2],
    c: f64,
    sn: f64,
}
/// What `registerFit` returns: the fit, or why not (`too-close`, `same-place`) with the two lengths.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FitResult {
    Ok(Fit),
    No { code: &'static str, drawn: f64, measured: f64 },
}
impl Fit {
    /// `map(p)`: the drawing → the machine.
    pub fn map(&self, p: Pt) -> Pt {
        let (x, y) = (p.x - self.a1[0], p.y - self.a1[1]);
        Pt { x: self.b1[0] + self.s * (self.c * x - self.sn * y), y: self.b1[1] + self.s * (self.sn * x + self.c * y) }
    }
    /// `unmap(q)`: the way back.
    pub fn unmap(&self, q: Pt) -> Pt {
        let (x, y) = ((q.x - self.b1[0]) / self.s, (q.y - self.b1[1]) / self.s);
        Pt { x: self.a1[0] + self.c * x + self.sn * y, y: self.a1[1] - self.sn * x + self.c * y }
    }
}
/// `registerFit(a1, a2, b1, b2, scale)`.
pub fn register_fit(a1: [f64; 2], a2: [f64; 2], b1: [f64; 2], b2: [f64; 2], scale: bool) -> FitResult {
    let (ux, uy, vx, vy) = (a2[0] - a1[0], a2[1] - a1[1], b2[0] - b1[0], b2[1] - b1[1]);
    let (drawn, measured) = (js::hypot2(ux, uy), js::hypot2(vx, vy));
    if !(drawn >= MIN_DRAWN) {
        return FitResult::No { code: "too-close", drawn, measured };
    }
    if !(measured >= MIN_MEASURED) {
        return FitResult::No { code: "same-place", drawn, measured };
    }
    let (dot, cross) = (ux * vx + uy * vy, ux * vy - uy * vx);
    let n = js::hypot2(dot, cross);
    let (mut c, mut sn) = (dot / n, cross / n);
    if sn.abs() < 1e-15 {
        sn = 0.0;
        c = js::sign(c);
    }
    if c.abs() < 1e-15 {
        c = 0.0;
        sn = js::sign(sn);
    }
    let s = if scale { measured / drawn } else { 1.0 };
    FitResult::Ok(Fit {
        angle: js::atan2(cross, dot) * 180.0 / std::f64::consts::PI,
        drawn,
        measured,
        percent: (measured / drawn - 1.0) * 100.0,
        s,
        a1,
        a2,
        b1,
        b2,
        c,
        sn,
    })
}
/// `registerComments(fit)`: the lines the G-code header carries.
pub fn register_comments(fit: &Fit) -> Vec<String> {
    let n = |v: f64| js::num_str(js::round(v * 1000.0) / 1000.0);
    vec![
        format!("lined up with two marks: turned {} deg, scale {}", n(fit.angle), js::num_str(js::round(fit.s * 1e6) / 1e6)),
        format!("mark 1 at X{} Y{}, mark 2 at X{} Y{}", n(fit.b1[0]), n(fit.b1[1]), n(fit.b2[0]), n(fit.b2[1])),
        "X0 Y0 is the work zero the two places were measured from".to_string(),
    ]
}
/// `arcCentre(p, q, b)`: the centre of the arc from p to q with bulge b (tan of a quarter of its sweep).
pub fn arc_centre(p: Pt, q: Pt, b: f64) -> Option<Pt> {
    let ch = js::hypot2(q.x - p.x, q.y - p.y);
    if !(ch > 1e-12) {
        return None;
    }
    let d = ch * (1.0 - b * b) / (4.0 * b);
    Some(Pt { x: (p.x + q.x) / 2.0 - (q.y - p.y) / ch * d, y: (p.y + q.y) / 2.0 + (q.x - p.x) / ch * d })
}
fn nf(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).unwrap_or(f64::NAN)
}
fn bulge(p: &Value) -> f64 {
    // `path[i].b` as a number (0 for none); a non-number bulge is taken as 0 (the JS would divide by a string or a null)
    p.get("b").and_then(Value::as_f64).unwrap_or(0.0)
}
fn truthy_b(b: f64) -> bool {
    b != 0.0 && !b.is_nan()
}
struct Short {
    a: Pt,
    b: Pt,
    x0: f64,
    x1: f64,
    crossed: bool,
}
/// `markPoints(shapes)`: what a pick on the preview can take: ends and corners of outlines, centres of arcs and circles, the
/// middle of a small closed outline (a dot), the crossing of two short lines (a cross). `shapes` = an array of `{closed?, loops:
/// [[{x, y, b?}, …], …]}`.
pub fn mark_points(shapes: &Value) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::new();
    let mut short: Vec<Short> = Vec::new();
    for sh in shapes.as_array().map(Vec::as_slice).unwrap_or(&[]) {
        let closed = sh.get("closed") != Some(&Value::Bool(false));
        for path in sh.get("loops").and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[]) {
            let Some(path) = path.as_array() else { continue };
            if path.len() < 2 {
                continue;
            }
            let pt =
                |i: usize| -> Pt { path.get(i).map_or(Pt { x: f64::NAN, y: f64::NAN }, |p| Pt { x: nf(p.get("x")), y: nf(p.get("y")) }) };
            let mut centres: Vec<Pt> = Vec::new();
            let count = if closed { path.len() } else { path.len() - 1 };
            for i in 0..count {
                let b = path.get(i).map_or(0.0, bulge);
                if !truthy_b(b) {
                    continue;
                }
                if let Some(c) = arc_centre(pt(i), pt((i + 1) % path.len()), b) {
                    centres.push(c);
                }
            }
            // a whole circle is two half arcs: its two joints are not corners of anything
            if closed
                && path.len() == 2
                && (path.first().map_or(0.0, bulge).abs() - 1.0).abs() < 1e-9
                && (path.get(1).map_or(0.0, bulge).abs() - 1.0).abs() < 1e-9
            {
                if let Some(c) = centres.first() {
                    out.push(*c);
                }
                continue;
            }
            if closed {
                let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
                for i in 0..path.len() {
                    let p = pt(i);
                    x0 = js::min(x0, p.x);
                    y0 = js::min(y0, p.y);
                    x1 = js::max(x1, p.x);
                    y1 = js::max(y1, p.y);
                }
                if x1 - x0 <= SMALL && y1 - y0 <= SMALL {
                    out.push(Pt { x: (x0 + x1) / 2.0, y: (y0 + y1) / 2.0 });
                    continue;
                }
            }
            out.extend(centres);
            if !closed
                && path.len() == 2
                && !truthy_b(path.first().map_or(0.0, bulge))
                && js::hypot2(pt(1).x - pt(0).x, pt(1).y - pt(0).y) <= ARM
            {
                let (a, b) = (pt(0), pt(1));
                short.push(Short { a, b, x0: js::min(a.x, b.x), x1: js::max(a.x, b.x), crossed: false });
                continue;
            }
            for i in 0..path.len() {
                out.push(pt(i));
            }
        }
    }
    // two short lines that cross near the middle of both are one cross: it counts by the crossing, not by its four ends
    js_sort_by_x0(&mut short);
    for i in 0..short.len() {
        let (la, lb) = match short.get(i) {
            Some(l) => (l.a, l.b),
            None => break,
        };
        let l_x1 = short.get(i).map_or(f64::NAN, |l| l.x1);
        let (rx, ry) = (lb.x - la.x, lb.y - la.y);
        let mut j = i + 1;
        while j < short.len() && short.get(j).is_some_and(|m| m.x0 <= l_x1 + 1e-9) {
            let (ma, mb) = match short.get(j) {
                Some(m) => (m.a, m.b),
                None => break,
            };
            let (sx, sy) = (mb.x - ma.x, mb.y - ma.y);
            let den = rx * sy - ry * sx;
            if den.abs() >= 1e-9 {
                let u = ((ma.x - la.x) * sy - (ma.y - la.y) * sx) / den;
                let v = ((ma.x - la.x) * ry - (ma.y - la.y) * rx) / den;
                if !(u < 0.2 || u > 0.8 || v < 0.2 || v > 0.8) {
                    if let Some(l) = short.get_mut(i) {
                        l.crossed = true;
                    }
                    if let Some(m) = short.get_mut(j) {
                        m.crossed = true;
                    }
                    out.push(Pt { x: la.x + rx * u, y: la.y + ry * u });
                }
            }
            j += 1;
        }
    }
    for l in &short {
        if !l.crossed {
            out.push(l.a);
            out.push(l.b);
        }
    }
    out
}
fn js_sort_by_x0(v: &mut [Short]) {
    // the JS sorts with (p, q) => p.x0 - q.x0: a stable sort for numbers
    v.sort_by(|p, q| (p.x0 - q.x0).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
}
/// `nearestPoint(points, at, within)`: the closest point no farther than `within`, if any.
pub fn nearest_point(points: &[Pt], at: Pt, within: f64) -> Option<Pt> {
    let (mut best, mut bd) = (None, within);
    for p in points {
        let d = js::hypot2(p.x - at.x, p.y - at.y);
        if d <= bd {
            bd = d;
            best = Some(*p);
        }
    }
    best
}
/// `markPlaces(box, out)`: where "Add two marks" puts its crosses: two opposite corners of the job's box (x0, y0, x1, y1), moved
/// out by `out` mm (the JS default is 10).
pub fn mark_places(b: (f64, f64, f64, f64), out: f64) -> [[f64; 2]; 2] {
    [[b.0 - out, b.1 - out], [b.2 + out, b.3 + out]]
}
