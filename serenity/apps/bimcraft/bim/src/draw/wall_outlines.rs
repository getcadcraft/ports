//! The wall outlines of BimCraft 0.17 (model-walls.js `wallOutlines` and what it stands on): the corners where walls meet
//! (mitre, a sharp corner's blunt cut, a butt or a square-off from the join style), tees, curved walls (model-arcs.js
//! `arcOf`, `wallGeom`, `flatPoly` ...), walls that are thicker at one end (wall-taper.js, see [`crate::draw::wall_taper`]),
//! walls with a joint switched off at an end, the courses of a stacked wall joined step to step (wall-stack.js `stepGroups`)
//! and walls on one line (`stackTwins`). Plan millimetres; no IFC.
//!
//! Not here: the IFC curves a curved wall is written with (`arcAxisCurve`, `profileCurve`, `profileKeyPoints`: they need the
//! writer), `buildingOutlines` (it needs the room loops).

use std::collections::HashMap;

use crate::draw::m::{self, V2, add, cross, dist, dot, mul, sub};
use crate::draw::wall_taper::{Faces, TaperRow, faces_at, mean_thickness, taper_faces, taper_of};
use crate::js::{OMap, jn, num_str};

const TAU: f64 = 2.0 * std::f64::consts::PI;
/// Chords on a flattened arc span at most this angle (4 degrees).
pub const ARC_STEP: f64 = 4.0 * std::f64::consts::PI / 180.0;
/// A corner whose cut end would lie further than this many (larger) half thicknesses from the corner is too sharp.
pub const SHARP: f64 = 4.0;
pub const JOIN_STYLES: [&str; 3] = ["mitre", "butt", "square"];

fn wrap(x: f64) -> f64 {
    let mut y = (x + std::f64::consts::PI) % TAU;
    if y <= 0.0 {
        y += TAU;
    }
    y - std::f64::consts::PI
}
fn left(d: V2) -> V2 {
    [-d[1], d[0]]
}

// -------------------------------------------------------------------------------------------------------- model-arcs.js

/// `arcOf(a, b, bulge)`: the circle of the arc from a to b
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcK {
    pub c: V2,
    pub r: f64,
    pub theta: f64,
    pub sg: f64,
    pub a0: f64,
    pub len: f64,
    pub chord: f64,
    pub mid: V2,
}

/// `arcOf(a, b, bulge)`: None when it is straight or a and b are one point
pub fn arc_of(a: V2, b: V2, bulge: f64) -> Option<ArcK> {
    let bg = if bulge.is_nan() { 0.0 } else { bulge };
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let c = m::hypot(dx, dy);
    if !(bg.abs() > 1e-9) || c < 1e-9 {
        return None;
    }
    let theta = 4.0 * m::atan(bg);
    let nl = [-dy / c, dx / c];
    let h = bg * c / 2.0;
    let mm = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let mid = [mm[0] - nl[0] * h, mm[1] - nl[1] * h];
    let r = ((c / 2.0).powi(2) + h * h) / (2.0 * h.abs());
    let sg = m::sign(theta);
    let cc = [mid[0] + nl[0] * r * sg, mid[1] + nl[1] * r * sg];
    Some(ArcK { c: cc, r, theta, sg, a0: m::atan2(a[1] - cc[1], a[0] - cc[0]), len: r * theta.abs(), chord: c, mid })
}
/// `arcLength(a, b, bulge)`
pub fn arc_length(a: V2, b: V2, bulge: f64) -> f64 {
    arc_of(a, b, bulge).map_or_else(|| dist(a, b), |k| k.len)
}
/// `chordFor(len, bulge)`: the chord of an arc `len` long with this bulge
pub fn chord_for(len: f64, bulge: f64) -> f64 {
    let bg = if bulge.is_nan() { 0.0 } else { bulge };
    let th = (4.0 * m::atan(bg)).abs();
    if th < 1e-9 { len } else { len * m::sin(th / 2.0) / (th / 2.0) }
}
/// `arcMid(p, q, bulge)`: the middle of the arc from p to q
pub fn arc_mid(p: V2, q: V2, bulge: f64) -> V2 {
    let d = dist(p, q);
    let c = if d != 0.0 && !d.is_nan() { d } else { 1.0 };
    let nl = [-(q[1] - p[1]) / c, (q[0] - p[0]) / c];
    let h = (if bulge.is_nan() { 0.0 } else { bulge }) * c / 2.0;
    [(p[0] + q[0]) / 2.0 - nl[0] * h, (p[1] + q[1]) / 2.0 - nl[1] * h]
}
/// `arcHeight(a, b, bulge)`: how far the arc's middle stands off its chord, + to the left of a to b
pub fn arc_height(a: V2, b: V2, bulge: f64) -> f64 {
    -(if bulge.is_nan() { 0.0 } else { bulge }) * dist(a, b) / 2.0
}
/// `bulgeFromHeight(a, b, h)`
pub fn bulge_from_height(a: V2, b: V2, h: f64) -> f64 {
    let c = dist(a, b);
    if c > 0.0 { -2.0 * h / c } else { 0.0 }
}
/// `bulgeThrough(a, p, b)`: the bulge of the arc from a through p to b (0 when the three are in a line)
pub fn bulge_through(a: V2, p: V2, b: V2) -> f64 {
    let d = 2.0 * (a[0] * (p[1] - b[1]) + p[0] * (b[1] - a[1]) + b[0] * (a[1] - p[1]));
    if d.abs() < 1e-9 * (dist(a, b).powi(2) + 1.0) {
        return 0.0;
    }
    let a2 = a[0].powi(2) + a[1].powi(2);
    let p2 = p[0].powi(2) + p[1].powi(2);
    let b2 = b[0].powi(2) + b[1].powi(2);
    let c = [
        (a2 * (p[1] - b[1]) + p2 * (b[1] - a[1]) + b2 * (a[1] - p[1])) / d,
        (a2 * (b[0] - p[0]) + p2 * (a[0] - b[0]) + b2 * (p[0] - a[0])) / d,
    ];
    let ang = |q: V2| m::atan2(q[1] - c[1], q[0] - c[0]);
    let norm = |x: f64| ((x % TAU) + TAU) % TAU;
    let ccw = norm(ang(b) - ang(a));
    let dp = norm(ang(p) - ang(a));
    let theta = if dp < ccw { ccw } else { -(TAU - ccw) };
    m::tan(theta / 4.0)
}
/// `arcPoints(p, q, bulge, step)`: the points strictly between p and q on the arc, one per `step` of angle at most
pub fn arc_points(p: V2, q: V2, bulge: f64, step: f64) -> Vec<V2> {
    let Some(k) = arc_of(p, q, bulge) else { return Vec::new() };
    let n = m::max(1.0, (k.theta.abs() / step).ceil());
    let mut out = Vec::new();
    let mut i = 1.0;
    while i < n {
        let f = k.a0 + k.theta * i / n;
        out.push([k.c[0] + k.r * m::cos(f), k.c[1] + k.r * m::sin(f)]);
        i += 1.0;
    }
    out
}
/// `flatPoly(poly, step)`: a polygon whose points may carry a bulge (`[x, y, bulge]`, the edge from it is an arc) as plain points
pub fn flat_poly(poly: &[[f64; 3]], step: f64) -> Vec<V2> {
    let mut out = Vec::new();
    for (i, p) in poly.iter().enumerate() {
        let q = poly[(i + 1) % poly.len()];
        out.push([p[0], p[1]]);
        if p[2] != 0.0 && !p[2].is_nan() {
            out.extend(arc_points([p[0], p[1]], [q[0], q[1]], p[2], step));
        }
    }
    out
}

/// `profileKeyPoints(pts, v4)`: the points a profile with arc edges stores (mm): IFC4 each corner then each arc's middle, IFC2X3 the chords' points
pub fn profile_key_points(pts: &[[f64; 3]], v4: bool) -> Vec<V2> {
    if !v4 || !pts.iter().any(|p| p[2] != 0.0 && !p[2].is_nan()) {
        return flat_poly(pts, ARC_STEP);
    }
    let mut out = Vec::new();
    for (i, p) in pts.iter().enumerate() {
        out.push([p[0], p[1]]);
        if p[2] != 0.0 && !p[2].is_nan() {
            let q = pts[(i + 1) % pts.len()];
            out.push(arc_mid([p[0], p[1]], [q[0], q[1]], p[2]));
        }
    }
    out
}

/// `wallGeom(wall)`: one answer for straight and curved walls
#[derive(Clone, Copy, Debug)]
pub enum Geom {
    Straight { a: V2, u: V2, n: V2, l: f64 },
    Arc { k: ArcK },
}
/// `wallGeom({ a, b, bulge })`
pub fn wall_geom(a: V2, b: V2, bulge: f64) -> Geom {
    match arc_of(a, b, bulge) {
        None => {
            let d = dist(a, b);
            let l = if d != 0.0 && !d.is_nan() { d } else { 1e-9 };
            let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
            Geom::Straight { a, u, n: [-u[1], u[0]], l }
        }
        Some(k) => Geom::Arc { k },
    }
}
impl Geom {
    /// `g.L`
    pub fn l(&self) -> f64 {
        match self {
            Geom::Straight { l, .. } => *l,
            Geom::Arc { k } => k.len,
        }
    }
    pub fn chord(&self) -> f64 {
        match self {
            Geom::Straight { l, .. } => *l,
            Geom::Arc { k } => k.chord,
        }
    }
    pub fn arc(&self) -> Option<&ArcK> {
        match self {
            Geom::Arc { k } => Some(k),
            Geom::Straight { .. } => None,
        }
    }
    /// `g.at(s, off)`
    pub fn at(&self, s: f64, off: f64) -> V2 {
        match self {
            Geom::Straight { a, u, n, .. } => [a[0] + u[0] * s + n[0] * off, a[1] + u[1] * s + n[1] * off],
            Geom::Arc { k } => {
                let f = k.a0 + k.sg * s / k.r;
                let r = k.r - off * k.sg;
                [k.c[0] + r * m::cos(f), k.c[1] + r * m::sin(f)]
            }
        }
    }
    /// `g.tan(s)`
    pub fn tan(&self, s: f64) -> V2 {
        match self {
            Geom::Straight { u, .. } => *u,
            Geom::Arc { k } => {
                let f = k.a0 + k.sg * s / k.r;
                [-k.sg * m::sin(f), k.sg * m::cos(f)]
            }
        }
    }
    /// `g.normal(s)`
    pub fn normal(&self, s: f64) -> V2 {
        match self {
            Geom::Straight { n, .. } => *n,
            Geom::Arc { k } => {
                let f = k.a0 + k.sg * s / k.r;
                [-k.sg * m::cos(f), -k.sg * m::sin(f)]
            }
        }
    }
    /// `g.param(p)` → (s, off)
    pub fn param(&self, p: V2) -> (f64, f64) {
        match self {
            Geom::Straight { a, u, n, .. } => (dot(sub(p, *a), *u), dot(sub(p, *a), *n)),
            Geom::Arc { k } => {
                let half = k.theta.abs() / 2.0;
                let d = (m::atan2(p[1] - k.c[1], p[0] - k.c[0]) - k.a0) * k.sg;
                (k.r * (wrap(d - half) + half), (k.r - dist(p, k.c)) * k.sg)
            }
        }
    }
}
/// `wallMap(wall)`: plan point to (along, off) and back
pub fn wall_map(a: V2, b: V2, bulge: f64) -> (impl Fn(V2) -> V2, impl Fn(V2) -> V2) {
    let g = wall_geom(a, b, bulge);
    let g2 = g;
    (
        move |p: V2| {
            let q = g.param(p);
            [q.0, q.1]
        },
        move |q: V2| g2.at(q[0], q[1]),
    )
}

/// `wallAxes(wall)`: the wall's own axes (origin at its start, X along its chord): (angle, toLocal, toWorld)
pub fn wall_axes(a: V2, b: V2) -> (f64, impl Fn(V2) -> V2, impl Fn(V2) -> V2) {
    let ang = m::atan2(b[1] - a[1], b[0] - a[0]);
    let (c, s) = (m::cos(ang), m::sin(ang));
    (
        ang,
        move |p: V2| [(p[0] - a[0]) * c + (p[1] - a[1]) * s, -(p[0] - a[0]) * s + (p[1] - a[1]) * c],
        move |q: V2| [a[0] + q[0] * c - q[1] * s, a[1] + q[0] * s + q[1] * c],
    )
}
/// `hostFrame(wall, off, width)`: where an opening `width` wide whose near edge is `off` along the wall sits in the wall's axes → (x, y, angle in degrees)
pub fn host_frame(row: &TaperRow, bulge: f64, off: f64, width: f64) -> (f64, f64, f64) {
    if arc_of(row.a, row.b, bulge).is_none() {
        if taper_of(row).is_none() {
            return (off, 0.0, 0.0);
        }
        let (yl, yr) = faces_at(row, off + width / 2.0, None);
        return (off, (yl + yr) / 2.0, 0.0);
    }
    let g = wall_geom(row.a, row.b, bulge);
    let sc = off + width / 2.0;
    let mm = g.at(sc, 0.0);
    let t = g.tan(sc);
    let o = [mm[0] - t[0] * width / 2.0, mm[1] - t[1] * width / 2.0];
    let (ang, to_local, _) = wall_axes(row.a, row.b);
    let l = to_local(o);
    (l[0], l[1], (m::atan2(t[1], t[0]) - ang) * 180.0 / std::f64::consts::PI)
}
/// `hostOffset(wall, M, width)`: the offset of an opening placed by matrix M (wall axes, mm)
pub fn host_offset(a: V2, b: V2, bulge: f64, mx: &[f64; 16], width: f64) -> f64 {
    if arc_of(a, b, bulge).is_none() {
        return mx[12];
    }
    let h = m::hypot(mx[0], mx[1]);
    let xl = if h != 0.0 && !h.is_nan() { h } else { 1.0 };
    let x = [mx[0] / xl, mx[1] / xl];
    let (_, _, to_world) = wall_axes(a, b);
    let c = to_world([mx[12] + x[0] * width / 2.0, mx[13] + x[1] * width / 2.0]);
    wall_geom(a, b, bulge).param(c).0 - width / 2.0
}
/// `openingCut(wall, op, proud)`: a curved wall's opening body in the opening's axes (None for a straight wall)
pub fn opening_cut(a: V2, b: V2, bulge: f64, t: f64, offset: f64, width: f64, proud: f64) -> Option<Vec<V2>> {
    let k = arc_of(a, b, bulge)?;
    let g = wall_geom(a, b, bulge);
    let t = if t != 0.0 && !t.is_nan() { t } else { 0.0 };
    let (s0, s1) = (offset, offset + width);
    let sc = (s0 + s1) / 2.0;
    let half = width / k.r / 2.0;
    let y = t / 2.0 + proud;
    let pt = |s: f64, off: f64| -> V2 {
        let r = k.r - off * k.sg;
        let f = k.a0 + k.sg * s / k.r;
        let rr = if r > k.r { r / m::cos(half) } else { r };
        [k.c[0] + rr * m::cos(f), k.c[1] + rr * m::sin(f)]
    };
    let mm = g.at(sc, 0.0);
    let tg = g.tan(sc);
    let n = [-tg[1], tg[0]];
    let o = [mm[0] - tg[0] * width / 2.0, mm[1] - tg[1] * width / 2.0];
    let loc = |p: V2| -> V2 { [dot(sub(p, o), tg), dot(sub(p, o), n)] };
    Some(vec![loc(pt(s0, -y)), loc(pt(s1, -y)), loc(pt(s1, y)), loc(pt(s0, y))])
}

// ------------------------------------------------------------------------------------------------------ walls/joinstyle.js

/// `meet(p1, d1, p2, d2)`: where p1 + s d1 meets p2 + t d2 (None when parallel)
fn meet(p1: V2, d1: V2, p2: V2, d2: V2) -> Option<V2> {
    let c = cross(d1, d2);
    if c.abs() < 1e-9 {
        return None;
    }
    Some(add(p1, mul(d1, cross(sub(p2, p1), d2) / c)))
}

/// A wall end at a corner: the corner `p`, the unit direction `d` out of it and half the thickness `h`.
#[derive(Clone, Copy, Debug)]
pub struct CornerWall {
    pub p: V2,
    pub d: V2,
    pub h: f64,
}
/// The two points where a wall's end is cut (looking along `d`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cut {
    pub left: Option<V2>,
    pub right: Option<V2>,
}
fn face(w: &CornerWall, side: f64) -> V2 {
    add(w.p, mul(left(w.d), w.h * side))
}
fn mitre(a: &CornerWall, b: &CornerWall, limit: f64) -> (Cut, Cut, &'static str) {
    let mut ca = Cut { left: Some(face(a, 1.0)), right: Some(face(a, -1.0)) };
    let mut cb = Cut { left: Some(face(b, 1.0)), right: Some(face(b, -1.0)) };
    let (al, ar, bl, br) = (face(a, 1.0), face(a, -1.0), face(b, 1.0), face(b, -1.0));
    let cl = meet(al, a.d, br, b.d);
    let cr = meet(ar, a.d, bl, b.d);
    if let Some(c) = cl
        && dist(c, a.p) <= limit
    {
        ca.left = Some(c);
        cb.right = Some(c);
    }
    if let Some(c) = cr
        && dist(c, a.p) <= limit
    {
        ca.right = Some(c);
        cb.left = Some(c);
    }
    (ca, cb, "mitre")
}
/// `cornerEnds(A, B, { style, through, tol })` → (a's cut, b's cut, the style applied)
pub fn corner_ends(a: &CornerWall, b: &CornerWall, style: &str, through: &str, tol: f64) -> (Cut, Cut, &'static str) {
    let limit = SHARP * m::max(a.h, b.h) + tol;
    if style != "butt" && style != "square" {
        return mitre(a, b, limit);
    }
    let (t, s) = if through == "b" { (b, a) } else { (a, b) };
    let turn = cross(t.d, s.d);
    if turn.abs() < 1e-9 {
        return mitre(a, b, limit);
    }
    let side_s = if turn > 0.0 { 1.0 } else { -1.0 };
    let near = face(t, side_s);
    let far = face(s, side_s);
    let sc = Cut { left: meet(face(s, 1.0), s.d, near, t.d), right: meet(face(s, -1.0), s.d, near, t.d) };
    let tc = if style == "butt" {
        Cut { left: meet(face(t, 1.0), t.d, far, s.d), right: meet(face(t, -1.0), t.d, far, s.d) }
    } else {
        let x = meet(near, t.d, far, s.d);
        match x {
            Some(x) => {
                let at = add(t.p, mul(t.d, dot(sub(x, t.p), t.d)));
                Cut { left: Some(add(at, mul(left(t.d), t.h))), right: Some(add(at, mul(left(t.d), -t.h))) }
            }
            None => Cut { left: None, right: None },
        }
    };
    let pts = [sc.left, sc.right, tc.left, tc.right];
    if pts.iter().any(|q| q.is_none_or(|q| dist(q, t.p) > limit)) {
        return mitre(a, b, limit);
    }
    let st = if style == "butt" { "butt" } else { "square" };
    if through == "b" { (sc, tc, st) } else { (tc, sc, st) }
}
/// `styleToken({ style, through })`
pub fn style_token(style: &str, through: u8) -> String {
    if style == "butt" || style == "square" { format!("{style} {}", if through == 2 { 2 } else { 1 }) } else { String::new() }
}
/// `parseStyleToken(text)` → (style, through 1 | 2)
pub fn parse_style_token(text: &str) -> (&'static str, u8) {
    // /(?:^|\s)(butt|square)(?:\s+([12]))?(?=\s|$)/
    let words: Vec<&str> = text.split(|c: char| c.is_whitespace() || c == '\u{feff}').filter(|w| !w.is_empty()).collect();
    for (i, w) in words.iter().enumerate() {
        if *w == "butt" || *w == "square" {
            let style = if *w == "butt" { "butt" } else { "square" };
            let through = if words.get(i + 1) == Some(&"2") { 2 } else { 1 };
            return (style, through);
        }
    }
    ("mitre", 1)
}
/// `nextStyle(style)`
pub fn next_style(style: &str) -> &'static str {
    let i = JOIN_STYLES.iter().position(|s| *s == style).unwrap_or(0);
    JOIN_STYLES[(i + 1) % JOIN_STYLES.len()]
}

// ------------------------------------------------------------------------------------------------------------- the walls

/// A style a join carries on the wall's side of it (`joinOff.st[end]`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EndStyle {
    pub style: String,
    pub through: bool,
    pub other: String,
}
/// `joinOff`: a joint switched off per end, the step of a stacked wall, the styles of its L joins
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Off {
    pub a: bool,
    pub b: bool,
    pub step: Option<f64>,
    pub st_a: Option<EndStyle>,
    pub st_b: Option<EndStyle>,
}
impl Off {
    fn end(&self, b: bool) -> bool {
        if b { self.b } else { self.a }
    }
    fn st(&self, b: bool) -> Option<&EndStyle> {
        if b { self.st_b.as_ref() } else { self.st_a.as_ref() }
    }
}
/// A wall as `wallOutlines` takes it: `{ key, a, b, t, bulge, off, ts, te, fix }`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WallSpec {
    pub key: String,
    pub a: V2,
    pub b: V2,
    pub t: f64,
    pub bulge: f64,
    pub off: Option<Off>,
    pub ts: Option<f64>,
    pub te: Option<f64>,
    pub fix: Option<String>,
}
impl WallSpec {
    fn row(&self) -> TaperRow {
        TaperRow {
            a: self.a,
            b: self.b,
            t: self.t,
            len: None,
            ts: self.ts,
            te: self.te,
            fix: self.fix.clone(),
            justification: None,
            ext_side: None,
        }
    }
    fn step(&self) -> Option<f64> {
        self.off.as_ref().and_then(|o| o.step)
    }
}

/// What `wallOutlines` stores for a wall: the plan polygon (chords), the points with their bulges of a curved wall (`bulged`)
/// and, for a straight wall, the points where each end is cut on the wall's own left and right face (`ends`).
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    pub poly: Vec<V2>,
    pub bulged: Option<Vec<[f64; 3]>>,
    pub ends: Option<[[V2; 2]; 2]>,
}

/// A join style by join key: `{ style, through: the GlobalId of the wall that runs through }`.
pub type Styles = HashMap<String, (String, String)>;

/// `joinKey(a, b)` of wall-joins.js (walls/joins.js): the key of a join between two wall ends (`pos` = 'start' | 'end' | 'mid').
pub fn join_key(a_guid: &str, a_pos: &str, b_guid: &str, b_pos: &str) -> String {
    let x = format!("{a_guid}:{a_pos}");
    let y = format!("{b_guid}:{b_pos}");
    let less = x.encode_utf16().lt(y.encode_utf16());
    if less { format!("{x}|{y}") } else { format!("{y}|{x}") }
}

struct Prep {
    key: String,
    a: V2,
    b: V2,
    off: Option<Off>,
    l: f64,
    n: V2,
    h: f64,
    g: Geom,
    arc: Option<ArcK>,
    tp: Option<Faces>,
    dir_l: V2,
    dir_r: V2,
}
impl Prep {
    fn off_end(&self, b: bool) -> bool {
        self.off.as_ref().is_some_and(|o| o.end(b))
    }
    fn end_pt(&self, b: bool) -> V2 {
        if b { self.b } else { self.a }
    }
}

fn norm(v: V2) -> V2 {
    let h = m::hypot(v[0], v[1]);
    let l = if h != 0.0 && !h.is_nan() { h } else { 1.0 };
    [v[0] / l, v[1] / l]
}

fn prepare(walls: &[WallSpec]) -> Vec<Prep> {
    let mut out = Vec::new();
    for w in walls {
        if dist(w.a, w.b) <= 0.0 {
            continue;
        }
        let g = wall_geom(w.a, w.b, w.bulge);
        let l = g.l();
        let u = g.tan(0.0);
        let row = w.row();
        let tp = if g.arc().is_none() && taper_of(&row).is_some() { taper_faces(&row) } else { None };
        if let (Some(tp), Some(t)) = (tp, taper_of(&row)) {
            let n = left(u);
            let h = m::max(m::max(tp.yl0, tp.yl1), m::max(-tp.yr0, -tp.yr1));
            if !(l > 0.0 && h > 0.0) {
                continue;
            }
            let _ = mean_thickness(t.ts, t.te);
            out.push(Prep {
                key: w.key.clone(),
                a: w.a,
                b: w.b,
                off: w.off.clone(),
                l,
                n,
                h,
                g,
                arc: None,
                tp: Some(tp),
                dir_l: norm(add(mul(u, l), mul(n, tp.yl1 - tp.yl0))),
                dir_r: norm(add(mul(u, l), mul(n, tp.yr1 - tp.yr0))),
            });
            continue;
        }
        let h = (if w.t.is_nan() { 0.0 } else { w.t }) / 2.0;
        if !(l > 0.0 && h > 0.0) {
            continue;
        }
        out.push(Prep {
            key: w.key.clone(),
            a: w.a,
            b: w.b,
            off: w.off.clone(),
            l,
            n: left(u),
            h,
            g,
            arc: g.arc().copied(),
            tp: None,
            dir_l: u,
            dir_r: u,
        });
    }
    out
}

/// `faceAt(w, s)`: the offsets of a prepared wall's faces from its centre line at s
fn face_at(w: &Prep, s: f64) -> (f64, f64) {
    match &w.tp {
        None => (w.h, -w.h),
        Some(tp) => {
            let k = m::max(0.0, m::min(1.0, s / w.l));
            (tp.yl0 + (tp.yl1 - tp.yl0) * k, tp.yr0 + (tp.yr1 - tp.yr0) * k)
        }
    }
}

struct RayFaces {
    d: V2,
    hl: f64,
    hr: f64,
    dl: V2,
    dr: V2,
}
/// `rayFaces(x, s, fwd)`: a ray out of a node along wall x
fn ray_faces(x: &Prep, s: f64, fwd: bool) -> RayFaces {
    let d = if fwd { x.g.tan(s) } else { mul(x.g.tan(s), -1.0) };
    if x.tp.is_none() {
        return RayFaces { d, hl: x.h, hr: x.h, dl: d, dr: d };
    }
    let (yl, yr) = face_at(x, s);
    if fwd {
        RayFaces { d, hl: yl, hr: -yr, dl: x.dir_l, dr: x.dir_r }
    } else {
        RayFaces { d, hl: -yr, hr: yl, dl: mul(x.dir_r, -1.0), dr: mul(x.dir_l, -1.0) }
    }
}

/// `wallNodes` result: where walls meet: the point, the ends (wall index, at its end b), the tees (wall index, s), a solo end
#[derive(Clone, Debug)]
pub struct Node {
    pub p: V2,
    pub ends: Vec<(usize, bool)>,
    pub tees: Vec<(usize, f64)>,
    pub solo: bool,
}

/// `joinedByEnd(x, skip, w, tol)`: is wall `w` joined end to end with wall `x` at x's other end than `skip`?
fn joined_by_end(x: &Prep, skip_b: bool, w: &Prep, tol: f64) -> bool {
    let other_b = !skip_b;
    if x.off_end(other_b) {
        return false;
    }
    [false, true].iter().any(|&e| !w.off_end(e) && dist(x.end_pt(other_b), w.end_pt(e)) <= tol)
}

fn wall_nodes_of(w: &[Prep], tol: f64) -> Vec<Node> {
    let mut nodes: Vec<Node> = Vec::new();
    for (i, x) in w.iter().enumerate() {
        for end_b in [false, true] {
            let p = x.end_pt(end_b);
            if x.off_end(end_b) {
                nodes.push(Node { p, ends: vec![(i, end_b)], tees: Vec::new(), solo: true });
                continue;
            }
            match nodes.iter().position(|n| !n.solo && dist(n.p, p) <= tol) {
                Some(k) => nodes[k].ends.push((i, end_b)),
                None => nodes.push(Node { p, ends: vec![(i, end_b)], tees: Vec::new(), solo: false }),
            }
        }
    }
    for ni in 0..nodes.len() {
        if nodes[ni].solo {
            continue;
        }
        let p = nodes[ni].p;
        let here: Vec<usize> = nodes[ni].ends.iter().map(|e| e.0).collect();
        let mut tees = Vec::new();
        for (j, x) in w.iter().enumerate() {
            if here.contains(&j) {
                continue;
            }
            let (s, qoff) = x.g.param(p);
            let off = qoff.abs();
            if s > tol && s < x.l - tol {
                let inside = match &x.tp {
                    Some(_) => {
                        let (yl, yr) = face_at(x, s);
                        qoff <= yl + tol && qoff >= yr - tol
                    }
                    None => off <= x.h + tol,
                };
                if inside && !nodes[ni].ends.iter().any(|e| joined_by_end(&w[e.0], e.1, x, tol)) {
                    tees.push((j, s));
                }
            }
        }
        nodes[ni].tees = tees;
    }
    nodes
}
/// `wallNodes(W, tol)` for a list of walls: the nodes where walls meet (indexes into the walls that are not degenerate)
pub fn wall_nodes(walls: &[WallSpec], tol: f64) -> Vec<Node> {
    wall_nodes_of(&prepare(walls), tol)
}

/// `enclosingWalls(walls, { tol })`: the walls that enclose something (walls with a free end are taken out, again and again);
/// the indexes of those kept, in the walls' order
pub fn enclosing_walls(walls: &[WallSpec], tol: f64) -> Vec<usize> {
    let mut w: Vec<(usize, WallSpec)> = walls.iter().cloned().enumerate().collect();
    loop {
        let specs: Vec<WallSpec> = w.iter().map(|x| x.1.clone()).collect();
        // prepare() drops degenerate walls: map prepared indexes back
        let mut keep: Vec<usize> = Vec::new();
        for (i, s) in specs.iter().enumerate() {
            if prepare(std::slice::from_ref(s)).len() == 1 {
                keep.push(i);
            }
        }
        let kept: Vec<WallSpec> = keep.iter().map(|&i| specs[i].clone()).collect();
        let nodes = wall_nodes(&kept, tol);
        let mut free: Vec<usize> = Vec::new();
        for n in &nodes {
            if n.ends.len() == 1 && n.tees.is_empty() {
                free.push(n.ends[0].0);
            }
        }
        let next: Vec<(usize, WallSpec)> =
            keep.iter().enumerate().filter(|(pi, _)| !free.contains(pi)).map(|(_, &i)| w[i].clone()).collect();
        if free.is_empty() {
            return next.iter().map(|x| x.0).collect();
        }
        w = next;
    }
}

/// `stackTwins(walls, tol, keyOf)`: walls on exactly the same plan line → (the later one's key, the first one's key)
pub fn stack_twins(walls: &[WallSpec], tol: f64) -> Vec<(String, String)> {
    let mut seen: OMap<String, String> = OMap::default();
    let mut twins: Vec<(String, String)> = Vec::new();
    let at = |v: f64| num_str(crate::js::round(v / tol));
    for x in walls {
        let line = [
            at(x.a[0]),
            at(x.a[1]),
            at(x.b[0]),
            at(x.b[1]),
            num_str(crate::js::round((if x.bulge != 0.0 && !x.bulge.is_nan() { x.bulge } else { 0.0 }) * 1e6)),
            at(if x.t != 0.0 && !x.t.is_nan() { x.t } else { 0.0 }),
            at(x.ts.filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(0.0)),
            at(x.te.filter(|v| *v != 0.0 && !v.is_nan()).unwrap_or(0.0)),
            x.fix.clone().unwrap_or_default(),
        ]
        .join(",");
        match seen.get(&line) {
            Some(first) => {
                let first = first.clone();
                if let Some(t) = twins.iter_mut().find(|t| t.0 == x.key) {
                    t.1 = first;
                } else {
                    twins.push((x.key.clone(), first));
                }
            }
            None => seen.set(line, x.key.clone()),
        }
    }
    twins
}

/// `stepGroups(walls, stepOf)` of wall-stack.js: None when no wall is a step of a stack, else the groups (members, around)
pub fn step_groups<T: Clone>(walls: &[T], step_of: impl Fn(&T) -> Option<f64>) -> Option<Vec<(Vec<T>, Vec<T>)>> {
    let mut steps: Vec<f64> = Vec::new();
    for x in walls {
        if let Some(s) = step_of(x)
            && !steps.contains(&s)
        {
            steps.push(s);
        }
    }
    if steps.is_empty() {
        return None;
    }
    if !steps.contains(&0.0) {
        steps.push(0.0);
    }
    let plain: Vec<T> = walls.iter().filter(|x| step_of(x).is_none()).cloned().collect();
    steps.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    Some(
        steps
            .iter()
            .map(|&s| {
                let own: Vec<T> = walls.iter().filter(|x| step_of(x) == Some(s)).cloned().collect();
                let members = if s == 0.0 { own.iter().cloned().chain(plain.iter().cloned()).collect() } else { own.clone() };
                let around = own.into_iter().chain(plain.iter().cloned()).collect();
                (members, around)
            })
            .collect(),
    )
}

#[derive(Clone, Copy, Debug)]
enum FaceLine {
    Line { p: V2, d: V2 },
    Circle { c: V2, r: f64 },
}

#[derive(Clone, Debug)]
struct Ray {
    w: usize,
    end_b: bool,
    d: V2,
    hl: f64,
    hr: f64,
    dl: V2,
    dr: V2,
    o: V2,
    h: f64,
    real: bool,
    yl: f64,
    ang: f64,
    left: V2,
    right: V2,
    fl: FaceLine,
    fr: FaceLine,
    centre: Option<V2>,
}

#[derive(Clone, Copy, Debug)]
struct EndPts {
    left: V2,
    right: V2,
    centre: Option<V2>,
}

fn ray_face(r: &Ray, side: f64) -> V2 {
    add(r.o, mul(left(r.d), side * r.h))
}

/// `sharpCorner(W, rays, p, tol)`: a corner of exactly two straight walls under a right angle whose mitre point is too far out
fn sharp_corner(w: &[Prep], rays: &mut [Ray], p: V2, tol: f64) -> bool {
    if rays.len() != 2 || !rays.iter().all(|r| r.real && w[r.w].arc.is_none()) || rays[0].w == rays[1].w {
        return false;
    }
    let (x, y) = (rays[0].clone(), rays[1].clone());
    if dot(x.d, y.d) <= 1e-9 {
        return false;
    }
    let lim = 4.0 * m::max(x.h, y.h) + tol;
    let min_l = m::min(w[x.w].l, w[y.w].l);
    if w[x.w].tp.is_some() || w[y.w].tp.is_some() {
        return false;
    }
    let (i, j, i_idx, j_idx) = if cross(x.d, y.d) > 0.0 { (&x, &y, 0usize, 1usize) } else { (&y, &x, 1usize, 0usize) };
    let c_in = meet(ray_face(i, 1.0), i.d, ray_face(j, -1.0), j.d);
    let c_out = meet(ray_face(j, 1.0), j.d, ray_face(i, -1.0), i.d);
    let (Some(c_in), Some(c_out)) = (c_in, c_out) else { return false };
    if dist(c_out, p) <= lim || dist(c_in, p) > 0.9 * min_l {
        return false;
    }
    let span = dist(c_in, c_out);
    let e = mul(sub(c_out, c_in), 1.0 / span);
    let mm = add(c_in, mul(e, m::max(0.0, m::min(span, dot(sub(p, c_in), e)))));
    let cap = left(e);
    let a = meet(ray_face(j, 1.0), j.d, mm, cap);
    let b = meet(ray_face(i, -1.0), i.d, mm, cap);
    let (Some(a), Some(b)) = (a, b) else { return false };
    rays[i_idx].left = c_in;
    rays[i_idx].right = b;
    rays[j_idx].right = c_in;
    rays[j_idx].left = a;
    rays[i_idx].centre = Some(mm);
    rays[j_idx].centre = Some(mm);
    true
}

/// `styledCorner(W, n, styles)`: a node of exactly two straight wall ends takes a butt or square style → the cut ends
fn styled_corner(w: &[Prep], n: &Node, styles: Option<&Styles>) -> Option<[(usize, bool, Cut); 2]> {
    if n.solo || n.ends.len() != 2 || !n.tees.is_empty() {
        return None;
    }
    let (e0, e1) = (n.ends[0], n.ends[1]);
    let (a, b) = (&w[e0.0], &w[e1.0]);
    if a.arc.is_some() || b.arc.is_some() || e0.0 == e1.0 || a.tp.is_some() || b.tp.is_some() {
        return None;
    }
    let mut st: Option<(String, bool)> = None; // (style, through is a)
    if let Some(styles) = styles {
        let pos = |e: bool| if e { "end" } else { "start" };
        let key = join_key(&a.key, pos(e0.1), &b.key, pos(e1.1));
        if let Some((style, through)) = styles.get(&key) {
            st = Some((style.clone(), *through != b.key));
        }
    }
    if st.is_none() {
        let s0 = a.off.as_ref().and_then(|o| o.st(e0.1));
        let s1 = b.off.as_ref().and_then(|o| o.st(e1.1));
        if let Some(s) = s0.filter(|s| s.other == b.key) {
            st = Some((s.style.clone(), s.through));
        } else if let Some(s) = s1.filter(|s| s.other == a.key) {
            st = Some((s.style.clone(), !s.through));
        }
    }
    let (style, through_a) = st?;
    if style != "butt" && style != "square" {
        return None;
    }
    let ray = |x: &Prep, e: bool| CornerWall { p: n.p, d: if e { mul(x.g.tan(x.l), -1.0) } else { x.g.tan(0.0) }, h: x.h };
    let (ca, cb, applied) = corner_ends(&ray(a, e0.1), &ray(b, e1.1), &style, if through_a { "a" } else { "b" }, 1.0);
    if applied == "mitre" {
        return None;
    }
    Some([(e0.0, e0.1, ca), (e1.0, e1.1, cb)])
}

/// `meetFaces(F, G, near)`: where two faces meet nearest `near`: lines and circles (a curved wall's faces)
fn meet_faces(f: FaceLine, g: FaceLine, near: V2) -> Option<V2> {
    let pick = |list: Vec<Option<V2>>| -> Option<V2> {
        let mut l: Vec<V2> = list.into_iter().flatten().collect();
        l.sort_by(|x, y| (dist(*x, near) - dist(*y, near)).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        l.first().copied()
    };
    match (f, g) {
        (FaceLine::Line { p: p1, d: d1 }, FaceLine::Line { p: p2, d: d2 }) => meet(p1, d1, p2, d2),
        (FaceLine::Line { .. }, FaceLine::Circle { .. }) | (FaceLine::Circle { .. }, FaceLine::Line { .. }) => {
            let (l, k) = if matches!(f, FaceLine::Line { .. }) { (f, g) } else { (g, f) };
            let (FaceLine::Line { p: lp, d: ld }, FaceLine::Circle { c: kc, r: kr }) = (l, k) else { return None };
            let mm = sub(lp, kc);
            let bq = dot(ld, mm);
            let cq = dot(mm, mm) - kr * kr;
            let disc = bq * bq - cq;
            if disc < 0.0 {
                return None;
            }
            let sq = disc.sqrt();
            pick(vec![Some(add(lp, mul(ld, -bq - sq))), Some(add(lp, mul(ld, -bq + sq)))])
        }
        (FaceLine::Circle { c: fc, r: fr }, FaceLine::Circle { c: gc, r: gr }) => {
            let dd = dist(fc, gc);
            if dd < 1e-6 || dd > fr + gr || dd < (fr - gr).abs() {
                return None;
            }
            let x = (dd * dd + fr * fr - gr * gr) / (2.0 * dd);
            let y = m::max(0.0, fr * fr - x * x).sqrt();
            let u = mul(sub(gc, fc), 1.0 / dd);
            let mm = add(fc, mul(u, x));
            pick(vec![Some(add(mm, mul(left(u), y))), Some(add(mm, mul(left(u), -y)))])
        }
    }
}

/// `clean(poly)`: drop repeated and collinear points
fn clean(poly: &[V2]) -> Vec<V2> {
    let mut p: Vec<V2> = Vec::new();
    for (i, q) in poly.iter().enumerate() {
        if i == 0 || dist(*q, poly[i - 1]) > 1e-6 {
            p.push(*q);
        }
    }
    if p.len() > 1 && dist(p[0], p[p.len() - 1]) <= 1e-6 {
        p.pop();
    }
    let mut changed = true;
    while changed && p.len() > 3 {
        changed = false;
        for i in 0..p.len() {
            let a = p[(i + p.len() - 1) % p.len()];
            let b = p[i];
            let c = p[(i + 1) % p.len()];
            let (ab, bc) = (sub(b, a), sub(c, b));
            if cross(ab, bc).abs() <= 1e-6 * (m::hypot(ab[0], ab[1]) * m::hypot(bc[0], bc[1]) + 1e-12) && dot(ab, bc) >= 0.0 {
                p.remove(i);
                changed = true;
                break;
            }
        }
    }
    p
}
/// `polyArea(p)`
pub fn poly_area(p: &[V2]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        s += cross(p[i], p[(i + 1) % p.len()]);
    }
    s / 2.0
}
fn seg_cross(a: V2, b: V2, c: V2, d: V2) -> bool {
    let o = |p: V2, q: V2, r: V2| m::sign(cross(sub(q, p), sub(r, p)));
    o(a, b, c) * o(a, b, d) < 0.0 && o(c, d, a) * o(c, d, b) < 0.0
}
fn simple_ccw(p: &[V2]) -> bool {
    if p.len() < 3 || poly_area(p) <= 1e-6 {
        return false;
    }
    let n = p.len();
    for i in 0..n {
        for j in (i + 1)..n {
            if j == i + 1 || (i == 0 && j == n - 1) {
                continue;
            }
            if seg_cross(p[i], p[(i + 1) % n], p[j], p[(j + 1) % n]) {
                return false;
            }
        }
    }
    true
}
fn rect(w: &Prep) -> Vec<V2> {
    match &w.tp {
        Some(tp) => vec![add(w.a, mul(w.n, tp.yr0)), add(w.b, mul(w.n, tp.yr1)), add(w.b, mul(w.n, tp.yl1)), add(w.a, mul(w.n, tp.yl0))],
        None => vec![add(w.a, mul(w.n, -w.h)), add(w.b, mul(w.n, -w.h)), add(w.b, mul(w.n, w.h)), add(w.a, mul(w.n, w.h))],
    }
}

/// `arcOutline(w, A, B)`: a curved wall's outline from its corners
fn arc_outline(w: &Prep, a: &EndPts, b: &EndPts) -> Outline {
    let Some(k) = w.arc else { return Outline { poly: Vec::new(), bulged: None, ends: None } };
    let ang = |q: V2| m::atan2(q[1] - k.c[1], q[0] - k.c[0]);
    let bulge = |p: V2, q: V2, want: f64| m::tan((wrap(ang(q) - ang(p) - want) + want) / 4.0);
    let pt = |p: V2, bg: f64| [p[0], p[1], bg];
    let mut poly: Vec<[f64; 3]> = vec![pt(a.right, bulge(a.right, b.left, k.theta)), pt(b.left, 0.0)];
    if let Some(c) = b.centre {
        poly.push(pt(c, 0.0));
    }
    poly.push(pt(b.right, bulge(b.right, a.left, -k.theta)));
    poly.push(pt(a.left, 0.0));
    if let Some(c) = a.centre {
        poly.push(pt(c, 0.0));
    }
    // repeated points: the later one keeps its bulge (the edge to it is nothing)
    let n0 = poly.len();
    let kept: Vec<[f64; 3]> = poly
        .iter()
        .enumerate()
        .filter(|(i, q)| dist([q[0], q[1]], [poly[(i + 1) % n0][0], poly[(i + 1) % n0][1]]) > 1e-6 || n0 < 4)
        .map(|(_, q)| *q)
        .collect();
    poly = kept;
    let mut flat = flat_poly(&poly, ARC_STEP);
    if poly.len() < 4 || !simple_ccw(&flat) {
        let p0 = w.g.at(0.0, -w.h);
        let p1 = w.g.at(w.l, -w.h);
        let p2 = w.g.at(w.l, w.h);
        let p3 = w.g.at(0.0, w.h);
        poly =
            vec![[p0[0], p0[1], m::tan(k.theta / 4.0)], [p1[0], p1[1], 0.0], [p2[0], p2[1], m::tan(-k.theta / 4.0)], [p3[0], p3[1], 0.0]];
        flat = flat_poly(&poly, ARC_STEP);
    }
    Outline { poly: flat, bulged: Some(poly), ends: None }
}

/// `wallOutlines(walls, { tol, styles })`: the outline of every wall (key → outline, None for one that was left out); the
/// order is the JavaScript Map's.
pub fn wall_outlines(walls: &[WallSpec], tol: f64, styles: Option<&Styles>) -> OMap<String, Option<Outline>> {
    // MW.823: stacked walls: each step is joined on its own
    if let Some(groups) = step_groups(walls, WallSpec::step) {
        let mut out: OMap<String, Option<Outline>> = OMap::default();
        for (members, around) in groups {
            let stripped: Vec<WallSpec> = around
                .iter()
                .map(|x| {
                    if x.step().is_none() {
                        x.clone()
                    } else {
                        let mut y = x.clone();
                        if let Some(o) = y.off.as_mut() {
                            o.step = None;
                        }
                        y
                    }
                })
                .collect();
            let o = wall_outlines(&stripped, tol, styles);
            for x in &members {
                if let Some(v) = o.get(&x.key) {
                    out.set(x.key.clone(), v.clone());
                }
            }
        }
        return out;
    }
    let twins = stack_twins(walls, tol);
    if !twins.is_empty() {
        let rest: Vec<WallSpec> = walls.iter().filter(|x| !twins.iter().any(|t| t.0 == x.key)).cloned().collect();
        let mut out = wall_outlines(&rest, tol, styles);
        for (k, first) in &twins {
            let v = out.get(first).cloned().unwrap_or(None);
            out.set(k.clone(), v);
        }
        return out;
    }
    let w = prepare(walls);
    let nodes = wall_nodes_of(&w, tol);
    let mut ends: Vec<[Option<EndPts>; 2]> = vec![[None, None]; w.len()];
    for n in &nodes {
        if let Some(styled) = styled_corner(&w, n, styles) {
            for (wi, e, c) in styled {
                let (Some(l), Some(r)) = (c.left, c.right) else { continue };
                ends[wi][usize::from(e)] = Some(EndPts { left: l, right: r, centre: None });
            }
            continue;
        }
        let mut rays: Vec<Ray> = Vec::new();
        let finish = |r: &mut Ray| {
            r.ang = m::atan2(r.d[1], r.d[0]);
            r.left = add(r.o, mul(left(r.d), r.hl));
            r.right = add(r.o, mul(left(r.d), -r.hr));
        };
        let blank = |w: usize, end_b: bool, f: RayFaces, o: V2, h: f64, real: bool, yl: f64| Ray {
            w,
            end_b,
            d: f.d,
            hl: f.hl,
            hr: f.hr,
            dl: f.dl,
            dr: f.dr,
            o,
            h,
            real,
            yl,
            ang: 0.0,
            left: [0.0, 0.0],
            right: [0.0, 0.0],
            fl: FaceLine::Line { p: [0.0, 0.0], d: f.d },
            fr: FaceLine::Line { p: [0.0, 0.0], d: f.d },
            centre: None,
        };
        for &(wi, end_b) in &n.ends {
            let x = &w[wi];
            let f = ray_faces(x, if end_b { x.l } else { 0.0 }, !end_b);
            rays.push(blank(wi, end_b, f, n.p, x.h, true, if end_b { -x.h } else { x.h }));
        }
        for &(tj, ts) in &n.tees {
            let t = &w[tj];
            let q = t.g.at(ts, 0.0);
            let f = ray_faces(t, ts, true);
            let g = ray_faces(t, ts, false);
            rays.push(blank(tj, false, f, q, t.h, false, t.h));
            rays.push(blank(tj, false, g, q, t.h, false, -t.h));
        }
        let p = n.p;
        for r in &mut rays {
            finish(r);
            let arc = w[r.w].arc;
            r.fl = match arc {
                Some(k) => FaceLine::Circle { c: k.c, r: k.r - r.yl * k.sg },
                None => FaceLine::Line { p: r.left, d: r.d },
            };
            r.fr = match arc {
                Some(k) => FaceLine::Circle { c: k.c, r: k.r + r.yl * k.sg },
                None => FaceLine::Line { p: r.right, d: r.d },
            };
        }
        if rays.len() > 1 {
            rays.sort_by(|x, y| (x.ang - y.ang).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
            if !sharp_corner(&w, &mut rays, p, tol) {
                let len = rays.len();
                for i in 0..len {
                    let (ai, bi) = (i, (i + 1) % len);
                    let (a, b) = (rays[ai].clone(), rays[bi].clone());
                    if !a.real && !b.real {
                        continue;
                    }
                    let c = if w[a.w].arc.is_some() || w[b.w].arc.is_some() {
                        meet_faces(a.fl, b.fr, p)
                    } else {
                        meet(a.left, a.dl, b.right, b.dr)
                    };
                    let turn = cross(a.d, b.d);
                    let ahead = dot(a.d, b.d);
                    let Some(c) = c else { continue };
                    if turn.abs() <= 1e-9 && ahead > 1e-9 {
                        continue;
                    }
                    if dist(c, p) > 4.0 * m::max(a.h, b.h) + tol {
                        continue;
                    }
                    rays[ai].left = c;
                    rays[bi].right = c;
                }
            }
        }
        let centre = if rays.len() >= 3 && n.tees.is_empty() { Some(p) } else { None };
        for r in &rays {
            if r.real {
                ends[r.w][usize::from(r.end_b)] = Some(EndPts { left: r.left, right: r.right, centre: r.centre.or(centre) });
            }
        }
    }
    let mut out: OMap<String, Option<Outline>> = OMap::default();
    for (i, x) in w.iter().enumerate() {
        let (Some(a), Some(b)) = (ends[i][0], ends[i][1]) else { continue };
        if x.arc.is_some() {
            out.set(x.key.clone(), Some(arc_outline(x, &a, &b)));
            continue;
        }
        let pts: Vec<V2> = [Some(a.right), Some(b.left), b.centre, Some(b.right), Some(a.left), a.centre].into_iter().flatten().collect();
        let mut poly = clean(&pts);
        let mut cut = [[a.left, a.right], [b.right, b.left]];
        if !simple_ccw(&poly) {
            poly = rect(x);
            cut = [[poly[3], poly[0]], [poly[2], poly[1]]];
        }
        out.set(x.key.clone(), Some(Outline { poly, bulged: None, ends: Some(cut) }));
    }
    out
}

/// A JSON number as the oracle files write it
pub fn outline_json(o: &Outline) -> serde_json::Value {
    let p = |q: &V2| serde_json::json!([jn(q[0]), jn(q[1])]);
    serde_json::json!({
        "poly": o.poly.iter().map(p).collect::<Vec<_>>(),
        "bulged": o.bulged.as_ref().map(|b| b.iter().map(|q| serde_json::json!([jn(q[0]), jn(q[1]), jn(q[2])])).collect::<Vec<_>>()),
        "ends": o.ends.as_ref().map(|e| serde_json::json!({ "a": [p(&e[0][0]), p(&e[0][1])], "b": [p(&e[1][0]), p(&e[1][1])] })),
    })
}
