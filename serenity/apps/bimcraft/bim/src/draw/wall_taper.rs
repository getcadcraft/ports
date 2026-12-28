//! wall-taper.js — a wall whose thickness differs at its two ends (FX.1069): pure helpers shared by the outline, the
//! graphics, the schedules and the tools. A tapered wall keeps its stored centre line a-b and its legacy number `t`, the MEAN
//! of the thickness at the start (`ts`) and at the end (`te`); one face is straight and stays in place (`fix`, 'left' or
//! 'right' seen from the wall's start), the other runs straight from `ts` to `te`.
//!
//! A wall row is a [`TaperRow`] (the fields the JS reads off the plan-wall object); layers are JSON values (`{ t, core, … }`).

use serde_json::{Map, Value as J};

use crate::draw::m::{self, V2};

pub const TAPER_MIN: f64 = 20.0;
pub const TAPER_MAX: f64 = 2000.0;
pub const MIN_CORE: f64 = 10.0;
const EPS: f64 = 1e-6;

/// The fields of a plan-wall row the taper helpers read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TaperRow {
    pub a: V2,
    pub b: V2,
    pub t: f64,
    /// `x.len` (None = undefined)
    pub len: Option<f64>,
    pub ts: Option<f64>,
    pub te: Option<f64>,
    pub fix: Option<String>,
    pub justification: Option<String>,
    pub ext_side: Option<String>,
}

/// `{ ts, te, fix }` of a wall that varies
#[derive(Clone, Debug, PartialEq)]
pub struct Taper {
    pub ts: f64,
    pub te: f64,
    pub fix: &'static str,
}

/// `{ yl0, yl1, yr0, yr1 }`: the left and right face's offset from the centre line at the start and the end
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Faces {
    pub yl0: f64,
    pub yl1: f64,
    pub yr0: f64,
    pub yr1: f64,
}

/// `layer.core` truthiness and `layer.t` of a layer value
fn lt(l: &J) -> f64 {
    l.get("t").and_then(J::as_f64).unwrap_or(f64::NAN)
}
fn is_core(l: &J) -> bool {
    match l.get("core") {
        Some(J::Bool(b)) => *b,
        Some(J::Null) | None => false,
        Some(J::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(J::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `variableLayer(layers)`: the thickest layer marked core, else the thickest layer; -1 when there are none.
pub fn variable_layer(layers: &[J]) -> i64 {
    let mut best: i64 = -1;
    for (i, l) in layers.iter().enumerate() {
        if is_core(l) && (best < 0 || lt(l) > lt(&layers[best as usize])) {
            best = i as i64;
        }
    }
    if best >= 0 {
        return best;
    }
    for (i, l) in layers.iter().enumerate() {
        if best < 0 || lt(l) > lt(&layers[best as usize]) {
            best = i as i64;
        }
    }
    best
}
/// `fixedLayersThickness(layers)`: everything but the variable layer
pub fn fixed_layers_thickness(layers: &[J]) -> f64 {
    let v = variable_layer(layers);
    layers.iter().enumerate().fold(0.0, |s, (i, l)| s + if i as i64 == v { 0.0 } else { lt(l) })
}
/// `minThickness(layers)`: the smallest end thickness the layers allow
pub fn min_thickness(layers: Option<&[J]>) -> f64 {
    match layers {
        Some(l) if !l.is_empty() => m::max(TAPER_MIN, fixed_layers_thickness(l) + MIN_CORE),
        _ => TAPER_MIN,
    }
}

/// `taperOf(x)`: the taper a plan-wall row carries, or None
pub fn taper_of(x: &TaperRow) -> Option<Taper> {
    let (ts, te) = (x.ts.unwrap_or(f64::NAN), x.te.unwrap_or(f64::NAN));
    if !(ts.is_finite() && te.is_finite() && ts > 0.0 && te > 0.0) || (ts - te).abs() < EPS {
        return None;
    }
    Some(Taper { ts, te, fix: if x.fix.as_deref() == Some("right") { "right" } else { "left" } })
}
/// `meanThickness(ts, te)`
pub fn mean_thickness(ts: f64, te: f64) -> f64 {
    (ts + te) / 2.0
}

/// What `cleanTaper` answers: the values to keep, nothing, or an error key.
#[derive(Clone, Debug, PartialEq)]
pub enum CleanTaper {
    None,
    Value { ts: f64, te: f64, fix: &'static str },
    Error(&'static str),
}

/// A number of a raw taper object as `Number(v)` and `v == null` see it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RawNum {
    /// undefined or null
    pub nullish: bool,
    /// `Number(v)`
    pub n: f64,
}
/// `cleanTaper(raw, layers)`: a taper from a file or typed entry (`raw` = `{ ts, te, fix }`, `None` = no object).
pub fn clean_taper(raw: Option<(RawNum, RawNum, Option<&str>)>, layers: Option<&[J]>) -> CleanTaper {
    let nan = RawNum { nullish: true, n: f64::NAN };
    let (rts, rte, rfix) = raw.unwrap_or((nan, nan, None));
    let (ts, te) = (rts.n, rte.n);
    if rts.nullish && rte.nullish {
        return CleanTaper::None;
    }
    if !ts.is_finite() || !te.is_finite() {
        return CleanTaper::Error("wall.taper.err.number");
    }
    let r = |v: f64| crate::js::round(v * 10.0) / 10.0;
    let (a, b) = (r(ts), r(te));
    if a > TAPER_MAX || b > TAPER_MAX {
        return CleanTaper::Error("wall.taper.err.max");
    }
    if a < TAPER_MIN || b < TAPER_MIN {
        return CleanTaper::Error("wall.taper.err.min");
    }
    if let Some(l) = layers
        && !l.is_empty()
        && m::min(a, b) < min_thickness(Some(l))
    {
        return CleanTaper::Error("wall.taper.err.layers");
    }
    if (a - b).abs() < 0.05 {
        return CleanTaper::None;
    }
    CleanTaper::Value { ts: a, te: b, fix: if rfix == Some("right") { "right" } else { "left" } }
}

/// `taperFaces(x)`: where each face stands from the centre line, at the start and the end
pub fn taper_faces(x: &TaperRow) -> Option<Faces> {
    let tp = taper_of(x)?;
    let tm = mean_thickness(tp.ts, tp.te);
    Some(if tp.fix == "left" {
        Faces { yl0: tm / 2.0, yl1: tm / 2.0, yr0: tm / 2.0 - tp.ts, yr1: tm / 2.0 - tp.te }
    } else {
        Faces { yl0: tp.ts - tm / 2.0, yl1: tp.te - tm / 2.0, yr0: -tm / 2.0, yr1: -tm / 2.0 }
    })
}
/// `L ?? (x.len || Math.hypot(...) || 1)`: the length of a row (an explicit length is used as it is)
fn row_len(x: &TaperRow, len: Option<f64>) -> f64 {
    if let Some(l) = len {
        return l;
    }
    match x.len.filter(|v| *v != 0.0 && !v.is_nan()) {
        Some(v) => v,
        None => {
            let h = m::hypot(x.b[0] - x.a[0], x.b[1] - x.a[1]);
            if h != 0.0 && !h.is_nan() { h } else { 1.0 }
        }
    }
}
/// `facesAt(x, s, L)`: the faces at s mm along the wall (clamped to the wall): (yl, yr)
pub fn faces_at(x: &TaperRow, s: f64, len: Option<f64>) -> (f64, f64) {
    let Some(f) = taper_faces(x) else {
        let h = x.t / 2.0;
        let h = if h.is_nan() { 0.0 } else { h };
        return (h, -h);
    };
    let l = row_len(x, len);
    let k = m::max(0.0, m::min(1.0, s / l));
    (f.yl0 + (f.yl1 - f.yl0) * k, f.yr0 + (f.yr1 - f.yr0) * k)
}
/// `thicknessAt(x, s, L)`: the wall's thickness at s mm along it
pub fn thickness_at(x: &TaperRow, s: f64, len: Option<f64>) -> f64 {
    let Some(tp) = taper_of(x) else { return if x.t != 0.0 && !x.t.is_nan() { x.t } else { 0.0 } };
    let l = row_len(x, len);
    let k = m::max(0.0, m::min(1.0, s / l));
    tp.ts + (tp.te - tp.ts) * k
}
/// `fixedSideFor(just, extSide)`: the face that holds when a wall is first tapered
pub fn fixed_side_for(just: Option<&str>, ext_side: Option<&str>) -> &'static str {
    let ext = if ext_side == Some("right") { "right" } else { "left" };
    let other = if ext == "left" { "right" } else { "left" };
    match just {
        Some("left") => "left",
        Some("right") => "right",
        Some("interior") => other,
        _ => ext,
    }
}
/// `centreShift(fix, t0, t1)`: where the centre line must move when the mean thickness goes from t0 to t1 and the straight face stays
pub fn centre_shift(fix: &str, t0: f64, t1: f64) -> f64 {
    (if fix == "right" { -1.0 } else { 1.0 }) * (t0 - t1) / 2.0
}
fn r1(v: f64) -> f64 {
    crate::js::round(v * 10.0) / 10.0
}
/// `thicknessText(x, fmt)`: "300" or "300 to 450"
pub fn thickness_text(x: &TaperRow, fmt: &dyn Fn(f64) -> String) -> String {
    match taper_of(x) {
        Some(tp) => format!("{} to {}", fmt(tp.ts), fmt(tp.te)),
        None => fmt(if x.t != 0.0 && !x.t.is_nan() { x.t } else { 0.0 }),
    }
}
/// the default `fmt` of `thicknessText`: `String(Math.round(v * 10) / 10)`
pub fn thickness_fmt(v: f64) -> String {
    crate::js::num_str(r1(v))
}
/// `thicknessKey(x)`: a short key for grouping schedule lines
pub fn thickness_key(x: &TaperRow) -> String {
    match taper_of(x) {
        Some(tp) => format!("{}~{}", crate::js::num_str(r1(tp.ts)), crate::js::num_str(r1(tp.te))),
        None => crate::js::num_str(r1(if x.t != 0.0 && !x.t.is_nan() { x.t } else { 0.0 })),
    }
}

/// `layersAtEnds(layers, ts, te)`: the type's layers at the start and the end of a tapered wall, or None when a layer cannot
/// absorb the variation.
pub fn layers_at_ends(layers: &[J], ts: Option<f64>, te: Option<f64>) -> Option<(Vec<J>, Vec<J>)> {
    let ls: Vec<J> = layers.to_vec();
    let (tsv, tev) = (ts.unwrap_or(f64::NAN), te.unwrap_or(f64::NAN));
    if !(tsv > 0.0) || !(tev > 0.0) {
        return Some((ls.clone(), ls));
    }
    let v = variable_layer(&ls);
    if v < 0 {
        return Some((ls.clone(), ls));
    }
    let rest = fixed_layers_thickness(&ls);
    if tsv - rest < MIN_CORE - EPS || tev - rest < MIN_CORE - EPS {
        return None;
    }
    let set = |t: f64| -> Vec<J> {
        ls.iter()
            .enumerate()
            .map(|(i, l)| {
                if i as i64 == v {
                    let mut o: Map<String, J> = l.as_object().cloned().unwrap_or_default();
                    o.insert("t".into(), crate::js::jn(t));
                    J::Object(o)
                } else {
                    l.clone()
                }
            })
            .collect()
    };
    Some((set(tsv - rest), set(tev - rest)))
}

fn unit_of(a: V2, b: V2) -> V2 {
    let h = m::hypot(b[0] - a[0], b[1] - a[1]);
    let l = if h != 0.0 && !h.is_nan() { h } else { 1.0 };
    [(b[0] - a[0]) / l, (b[1] - a[1]) / l]
}
/// `fixedFaceOf(wall)`: the face that holds
pub fn fixed_face_of(wall: &TaperRow) -> &'static str {
    match taper_of(wall) {
        Some(t) => t.fix,
        None => fixed_side_for(wall.justification.as_deref(), wall.ext_side.as_deref()),
    }
}
/// `freeFacePoints(wall)`: the two ends of the FREE face, and which face holds → (a, b, fix)
pub fn free_face_points(wall: &TaperRow) -> (V2, V2, &'static str) {
    let fix = fixed_face_of(wall);
    let tm = wall.t;
    let tp = taper_of(wall);
    let (ts, te) = (tp.as_ref().map_or(tm, |t| t.ts), tp.as_ref().map_or(tm, |t| t.te));
    let u = unit_of(wall.a, wall.b);
    let n = [-u[1], u[0]];
    let y0 = if fix == "left" { tm / 2.0 - ts } else { ts - tm / 2.0 };
    let y1 = if fix == "left" { tm / 2.0 - te } else { te - tm / 2.0 };
    ([wall.a[0] + n[0] * y0, wall.a[1] + n[1] * y0], [wall.b[0] + n[0] * y1, wall.b[1] + n[1] * y1], fix)
}
/// `normalAtEnd(wall, end)`: the point on the held face at an end and the unit vector toward the free side → (o, d, fix)
pub fn normal_at_end(wall: &TaperRow, end_a: bool) -> (V2, V2, &'static str) {
    let fix = fixed_face_of(wall);
    let u = unit_of(wall.a, wall.b);
    let n = [-u[1], u[0]];
    let base = if end_a { wall.a } else { wall.b };
    let yf = if fix == "left" { wall.t / 2.0 } else { -wall.t / 2.0 };
    let sg = if fix == "left" { -1.0 } else { 1.0 };
    ([base[0] + n[0] * yf, base[1] + n[1] * yf], [n[0] * sg, n[1] * sg], fix)
}
/// `thicknessFor(wall, end, p)`: the thickness at an end that puts the free face on plan point p
pub fn thickness_for(wall: &TaperRow, end_a: bool, p: V2) -> f64 {
    let (o, d, _) = normal_at_end(wall, end_a);
    (p[0] - o[0]) * d[0] + (p[1] - o[1]) * d[1]
}
/// `taperedRow(wall, ts, te)`: the wall as it will be when its ends are made ts and te (mean thickness, straight face held)
pub fn tapered_row(wall: &TaperRow, ts: f64, te: f64) -> TaperRow {
    let fix = fixed_face_of(wall);
    let tm = (ts + te) / 2.0;
    let sh = centre_shift(fix, wall.t, tm);
    let u = unit_of(wall.a, wall.b);
    let n = [-u[1], u[0]];
    TaperRow {
        a: [wall.a[0] + n[0] * sh, wall.a[1] + n[1] * sh],
        b: [wall.b[0] + n[0] * sh, wall.b[1] + n[1] * sh],
        t: tm,
        ts: Some(ts),
        te: Some(te),
        fix: Some(fix.to_string()),
        ..wall.clone()
    }
}
