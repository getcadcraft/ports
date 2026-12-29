//! stands-on.js (0.17.0, shared by ModelCraft, CadCraft, BIMCraft and TakeoffCraft): a component that stands on the face it is placed on
//! (0.14 MW.518). A definition may carry `stands = {on, back, fit, margin, cut?}`: which faces it may stand on (`any`, `upright`, `level`),
//! which of its own sides lies on the face (`z`, `y`, `x`: the low end of that axis), whether it stretches to the flat face it is placed on
//! (`fit`, with `margin` kept free all round) and, since 0.16, whether it cuts its own opening (`cut`, see `openings.rs`).
//!
//! BIMCraft's and TakeoffCraft's copies of the file are the same but for `cut`: [`clean_stands_without_cut`] is their `cleanStands`.
//! Not here: the setting's editing dialogs and the placement tool (`standHere`), which call these.

use serde_json::{Map, Value, json};

use crate::jsmath::JsMath;
use crate::model::Model;
use crate::vec::{M4, P3, add, cross, dot, len, mul, norm, sub};

/// `STAND_ON`.
pub const STAND_ON: [&str; 3] = ["any", "upright", "level"];
/// `STAND_BACK`.
pub const STAND_BACK: [&str; 3] = ["z", "y", "x"];
/// `FACE_TOL`: 0.5° in radians.
pub const FACE_TOL: f64 = (0.5 * std::f64::consts::PI) / 180.0;
/// The up direction's part in the face smaller than this: the face is level for working out the turn.
const FLAT: f64 = 1e-6;

/// `AX[back]`: the axis index of a side name (`x` 0, `y` 1, `z` 2; anything else is the JS's undefined: taken as `z`, which a clean setting never has).
pub fn ax(back: &str) -> usize {
    match back {
        "x" => 0,
        "y" => 1,
        _ => 2,
    }
}

/// What `stands.cut` asks for: `'back'` (the outline of the component's back side) or a marked face's outline.
#[derive(Clone, Debug, PartialEq)]
pub enum CutSetting {
    Back,
    /// `{loop, min, size}`: the outline and the component's box then, in the component's coordinates.
    Marked {
        loop_: Vec<P3>,
        min: P3,
        size: P3,
    },
}

impl CutSetting {
    /// The setting as the JS writes it.
    pub fn to_value(&self) -> Value {
        match self {
            CutSetting::Back => json!("back"),
            CutSetting::Marked { loop_, min, size } => json!({ "loop": loop_, "min": min, "size": size }),
        }
    }
}

/// A clean `stands` setting.
#[derive(Clone, Debug, PartialEq)]
pub struct Stands {
    pub on: String,
    pub back: String,
    pub fit: bool,
    pub margin: f64,
    pub cut: Option<CutSetting>,
}

impl Stands {
    /// The setting as `defToJSON` writes it (`cut` last, when there is one).
    pub fn to_value(&self) -> Value {
        let mut o = Map::new();
        o.insert("on".into(), json!(self.on));
        o.insert("back".into(), json!(self.back));
        o.insert("fit".into(), json!(self.fit));
        o.insert("margin".into(), json!(self.margin));
        if let Some(c) = &self.cut {
            o.insert("cut".into(), c.to_value());
        }
        Value::Object(o)
    }
}

/// `Number.isFinite(x)` for a JSON value: a number, not a numeric string.
fn finite(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|x| x.is_finite())
}

/// openings.js `cleanCut(c)`: the setting made clean (a file is untrusted): `'back'`, `{loop, min, size}` or none.
pub fn clean_cut(c: Option<&Value>) -> Option<CutSetting> {
    let c = c?;
    if c.as_str() == Some("back") {
        return Some(CutSetting::Back);
    }
    let pt = |p: Option<&Value>| -> Option<P3> {
        let a = p?.as_array().filter(|a| a.len() == 3)?;
        let mut o = [0.0; 3];
        for (i, x) in a.iter().enumerate() {
            let x = finite(Some(x)).filter(|x| x.abs() < 1e7)?;
            if let Some(s) = o.get_mut(i) {
                *s = x;
            }
        }
        Some(o)
    };
    if !c.is_object() {
        return None;
    }
    let l = c.get("loop")?.as_array().filter(|l| l.len() >= 3 && l.len() <= 400)?;
    let loop_: Option<Vec<P3>> = l.iter().map(|p| pt(Some(p))).collect();
    Some(CutSetting::Marked { loop_: loop_?, min: pt(c.get("min"))?, size: pt(c.get("size"))? })
}

/// `cleanStands(j)`: an untrusted setting made into a clean one, or none (no setting).
pub fn clean_stands(j: Option<&Value>) -> Option<Stands> {
    let mut s = clean_stands_without_cut(j)?;
    s.cut = clean_cut(j.and_then(|j| j.get("cut")));
    Some(s)
}

/// `cleanStands(j)` of BIMCraft's and TakeoffCraft's copy of stands-on.js: the same, without `cut`.
pub fn clean_stands_without_cut(j: Option<&Value>) -> Option<Stands> {
    let j = j.filter(|j| j.is_object())?;
    let on = j.get("on").and_then(Value::as_str).filter(|o| STAND_ON.contains(o))?;
    let back = j.get("back").and_then(Value::as_str).filter(|b| STAND_BACK.contains(b)).unwrap_or("z");
    let margin = finite(j.get("margin")).filter(|m| *m >= 0.0 && *m < 1e9).unwrap_or(0.0);
    Some(Stands { on: on.to_string(), back: back.to_string(), fit: j.get("fit") == Some(&Value::Bool(true)), margin, cut: None })
}

/// `standsOf(model, def)`: the setting a definition works by: a stretched copy follows its original. → clean setting or none.
pub fn stands_of(model: &Model, def_id: &str) -> Option<Stands> {
    let def = model.def(def_id)?;
    let src = match &def.dyn_ {
        Some(dy) => model.def(&dy.src).unwrap_or(def),
        None => def,
    };
    src.stands.clone()
}

/// `faceOk(on, n, up)`: may a component with `on` stand on a face with normal n (up = the model's blue)?
pub fn face_ok(on: &str, n: P3, up: P3) -> bool {
    let c = dot(norm(n), norm(up)).abs();
    let (sin_tol, cos_tol) = (FACE_TOL.jsin(), FACE_TOL.jcos());
    match on {
        "upright" => c <= sin_tol,
        "level" => c >= cos_tol,
        _ => on == "any",
    }
}

/// +1 when (a, b, c) is a cyclic turn of (x, y, z).
fn parity(a: usize, b: usize, c: usize) -> f64 {
    if (b + 3 - a) % 3 == 1 && (c + 3 - b) % 3 == 1 { 1.0 } else { -1.0 }
}

/// What [`frame_on`] gives: `cols` the three unit vectors (right-handed), `a` the back axis, `b` the up axis (z, or y when the back is z), `c` the
/// third, `level` when the face is level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StandFrame {
    pub cols: [P3; 3],
    pub a: usize,
    pub b: usize,
    pub c: usize,
    pub level: bool,
}

/// `frameOn(n, up, back, side)`: the frame of the standing component: its back axis along n, its up axis as near `up` as the face allows, on a level
/// face its side axis along `side` (the model's red).
pub fn frame_on(n: P3, up: P3, back: &str, side: P3) -> StandFrame {
    let a = ax(back);
    let b = if back == "z" { 1 } else { 2 };
    let c = 3 - a - b;
    let nn = norm(n);
    let u = sub(up, mul(nn, dot(nn, up)));
    let mut cols = [[0.0; 3]; 3];
    let s = parity(a, b, c);
    let level = len(u) < FLAT;
    if let Some(x) = cols.get_mut(a) {
        *x = nn;
    }
    if !level {
        let cb = norm(u);
        if let Some(x) = cols.get_mut(b) {
            *x = cb;
        }
        if let Some(x) = cols.get_mut(c) {
            *x = mul(cross(nn, cb), s);
        }
    } else {
        let mut r = sub(side, mul(nn, dot(nn, side)));
        if len(r) < FLAT {
            r = sub([0.0, 1.0, 0.0], mul(nn, nn[1]));
        }
        let cc = norm(r);
        if let Some(x) = cols.get_mut(c) {
            *x = cc;
        }
        if let Some(x) = cols.get_mut(b) {
            *x = mul(cross(cc, nn), s);
        }
    }
    StandFrame { cols, a, b, c, level }
}

/// A box `{min, max}` in a component's own coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box3 {
    pub min: P3,
    pub max: P3,
}

/// `standMatrix(box, st, n, up, side, hit)`: the placement of a component whose box is `box` standing on a face with normal n at point hit: its back
/// side's middle on `hit`. n must face the viewer; the caller flips it. → 16 numbers.
pub fn stand_matrix(bx: &Box3, back: &str, n: P3, up: P3, side: P3, hit: P3) -> M4 {
    let f = frame_on(n, up, back, side);
    let mut anchor = [0.0; 3];
    for (k, a) in anchor.iter_mut().enumerate() {
        let (lo, hi) = (bx.min.get(k).copied().unwrap_or(0.0), bx.max.get(k).copied().unwrap_or(0.0));
        *a = if k == f.a { lo } else { (lo + hi) / 2.0 };
    }
    let mut t = hit;
    for k in 0..3 {
        let col = f.cols.get(k).copied().unwrap_or([0.0; 3]);
        t = sub(t, mul(col, anchor.get(k).copied().unwrap_or(0.0)));
    }
    let [x, y, z] = f.cols;
    [x[0], x[1], x[2], 0.0, y[0], y[1], y[2], 0.0, z[0], z[1], z[2], 0.0, t[0], t[1], t[2], 1.0]
}

/// A triangle of a face.
pub type Tri = [P3; 3];
type P2 = [f64; 2];

/// What [`face_rect`] gives: the rectangle in the face's plane along U and V, and its centre (a 3D point).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FaceRect {
    pub u0: f64,
    pub u1: f64,
    pub v0: f64,
    pub v1: f64,
    /// True when the face is that rectangle.
    pub exact: bool,
    /// True when the face had too many triangles (or no rectangle was found): the bounding rectangle is given.
    pub approx: bool,
    pub centre: P3,
}

/// `tri2(t)`: the signed area of a 2D triangle.
pub fn tri2(t: &[P2; 3]) -> f64 {
    ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (t[1][1] - t[0][1])) / 2.0
}

/// `clipArea(t, a, b, c, d)`: area of triangle t (2D points) inside the rectangle [a, b] x [c, d] (Sutherland-Hodgman against the four sides).
pub fn clip_area(t: &[P2; 3], a: f64, b: f64, c: f64, d: f64) -> f64 {
    let mut poly: Vec<P2> = t.to_vec();
    let cut = |poly: &mut Vec<P2>, inside: &dyn Fn(P2) -> bool, meet: &dyn Fn(P2, P2) -> P2| {
        let mut out = Vec::new();
        let n = poly.len();
        for i in 0..n {
            let (Some(&p), Some(&q)) = (poly.get(i), poly.get((i + 1) % n)) else { continue };
            let (ip, iq) = (inside(p), inside(q));
            if ip {
                out.push(p);
            }
            if ip != iq {
                out.push(meet(p, q));
            }
        }
        *poly = out;
    };
    cut(&mut poly, &|p| p[0] >= a, &|p, q| [a, p[1] + ((q[1] - p[1]) * (a - p[0])) / (q[0] - p[0])]);
    if !poly.is_empty() {
        cut(&mut poly, &|p| p[0] <= b, &|p, q| [b, p[1] + ((q[1] - p[1]) * (b - p[0])) / (q[0] - p[0])]);
    }
    if !poly.is_empty() {
        cut(&mut poly, &|p| p[1] >= c, &|p, q| [p[0] + ((q[0] - p[0]) * (c - p[1])) / (q[1] - p[1]), c]);
    }
    if !poly.is_empty() {
        cut(&mut poly, &|p| p[1] <= d, &|p, q| [p[0] + ((q[0] - p[0]) * (d - p[1])) / (q[1] - p[1]), d]);
    }
    let mut s = 0.0;
    let Some(&p0) = poly.first() else { return 0.0 };
    for i in 1..poly.len().saturating_sub(1) {
        if let (Some(&p1), Some(&p2)) = (poly.get(i), poly.get(i + 1)) {
            s += tri2(&[p0, p1, p2]);
        }
    }
    s.abs()
}

/// A sorted list of the distinct values (a JS `Set`, then `sort((p, q) => p - q)`).
fn distinct_sorted(vals: impl Iterator<Item = f64>) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for v in vals {
        if !out.iter().any(|w| *w == v || (w.is_nan() && v.is_nan())) {
            out.push(v);
        }
    }
    out.sort_by(|p, q| (p - q).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// `faceRect(tris, hit, U, V)`: the largest axis-aligned rectangle (in the face's plane, along unit directions U and V) that contains the point `hit`
/// and lies inside the face, from the face's triangles (holes are left out of the triangles, so they stay out of the rectangle). A face of more than
/// 400 triangles gives its bounding rectangle (`exact` false, `approx` true).
pub fn face_rect(tris: &[Tri], hit: P3, u_dir: P3, v_dir: P3) -> FaceRect {
    let pts: Vec<[P2; 3]> = tris.iter().map(|t| t.map(|p| [dot(p, u_dir), dot(p, v_dir)])).collect();
    let (hu, hv) = (dot(hit, u_dir), dot(hit, v_dir));
    let (mut u0, mut u1, mut v0, mut v1, mut area) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY, 0.0);
    for t in &pts {
        for [u, v] in t {
            u0 = crate::js::min(u0, *u);
            u1 = crate::js::max(u1, *u);
            v0 = crate::js::min(v0, *v);
            v1 = crate::js::max(v1, *v);
        }
        area += tri2(t).abs();
    }
    let full = (u1 - u0) * (v1 - v0);
    let tol = 1e-9 * crate::js::max(1.0, full);
    // (u0, u1, v0, v1, exact, approx)
    let mut best: Option<(f64, f64, f64, f64, bool, bool)> = Some((u0, u1, v0, v1, true, false));
    if (full - area).abs() > tol {
        best = None;
        if pts.len() <= 400 {
            let us = distinct_sorted(pts.iter().flat_map(|t| t.iter().map(|p| p[0])));
            let vs = distinct_sorted(pts.iter().flat_map(|t| t.iter().map(|p| p[1])));
            if us.len() <= 40 && vs.len() <= 40 {
                let mut top = 0.0;
                let left = |arr: &[f64], x: f64| -> Vec<f64> { arr.iter().copied().filter(|w| *w <= x + 1e-12).collect() };
                let right = |arr: &[f64], x: f64| -> Vec<f64> { arr.iter().copied().filter(|w| *w >= x - 1e-12).collect() };
                let (lus, rus, lvs, rvs) = (left(&us, hu), right(&us, hu), left(&vs, hv), right(&vs, hv));
                for &a in &lus {
                    for &b in &rus {
                        for &c in &lvs {
                            for &d in &rvs {
                                let area_r = (b - a) * (d - c);
                                // `if (A <= top + 1e-15) continue;` (NaN is not <=, so it goes on)
                                if area_r <= top + 1e-15 {
                                    continue;
                                }
                                let mut inside = 0.0;
                                for t in &pts {
                                    inside += clip_area(t, a, b, c, d);
                                }
                                if (inside - area_r).abs() <= 1e-9 * crate::js::max(1.0, area_r) {
                                    top = area_r;
                                    best = Some((a, b, c, d, false, false));
                                }
                            }
                        }
                    }
                }
            }
        }
        if best.is_none() {
            best = Some((u0, u1, v0, v1, false, true));
        }
    }
    let (b0, b1, c0, c1, exact, approx) = best.unwrap_or((u0, u1, v0, v1, false, true));
    // the point of the plane at (u, v): the hit moved along U and V
    let centre = add(hit, add(mul(u_dir, (b0 + b1) / 2.0 - hu), mul(v_dir, (c0 + c1) / 2.0 - hv)));
    FaceRect { u0: b0, u1: b1, v0: c0, v1: c1, exact, approx, centre }
}

/// What [`fit_size`] gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FitSize {
    pub size: P3,
    pub rect: FaceRect,
    pub centre: P3,
}

/// `fitSize(box, st, f, tris, hit)`: the size [x, y, z] (the component's own axes) a fitting component takes on a face: along its two in-plane axes the
/// face's rectangle less the margin on each side; along its back axis the size it has. None when the margins leave nothing (the face is too small).
pub fn fit_size(bx: &Box3, margin: f64, f: &StandFrame, tris: &[Tri], hit: P3) -> Option<FitSize> {
    let mut size = [0.0; 3];
    for (k, s) in size.iter_mut().enumerate() {
        *s = bx.max.get(k).copied().unwrap_or(0.0) - bx.min.get(k).copied().unwrap_or(0.0);
    }
    let r = face_rect(tris, hit, f.cols.get(f.b).copied().unwrap_or([0.0; 3]), f.cols.get(f.c).copied().unwrap_or([0.0; 3]));
    let m = if margin.is_nan() { 0.0 } else { margin };
    let (wb, wc) = (r.u1 - r.u0 - 2.0 * m, r.v1 - r.v0 - 2.0 * m);
    if !(wb > 1e-9) || !(wc > 1e-9) {
        return None;
    }
    if let Some(s) = size.get_mut(f.b) {
        *s = wb;
    }
    if let Some(s) = size.get_mut(f.c) {
        *s = wc;
    }
    Some(FitSize { size, rect: r, centre: r.centre })
}
