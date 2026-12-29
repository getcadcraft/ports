//! seatpad.js (0.17.0): the Seating pad kind of Printed hardware (DOM-free): a flat place on a curved or sloped wall, made in one step. The tables,
//! the effective sizes of a bumper seat, the footprint maths, the refusals, the read-out, the ray test against a triangle mesh and the sample points.
//! The solid is `seatpad-mesh.js`.

use crate::js;
use crate::jv;
use serde_json::{Value, json};

pub const SEAT_SHAPES: [&str; 2] = ["round", "rect"];
pub const SEAT_FACINGS: [&str; 3] = ["face", "plane", "axis"];
pub const SEAT_PLANES: [&str; 3] = ["front", "top", "right"];
pub const SEAT_AXES: [&str; 3] = ["x", "y", "z"];
pub const SEAT_OVERLAP: f64 = 0.4;
pub const SEAT_DRAFT_MAX: f64 = 30.0;
pub const SEAT_PLAY: f64 = 0.2;
pub const SEAT_PROUD: f64 = 1.0;
pub const FOOT_GAP: f64 = 5.0;
pub const SEAT_FLOOR: f64 = 0.4;
/// `BUMPERS`: key, shape, diameter or side mm, height mm.
pub const BUMPERS: [(&str, &str, f64, f64); 12] = [
    ("r6.4x2", "round", 6.4, 2.0),
    ("r8x2.5", "round", 8.0, 2.5),
    ("r10x3", "round", 10.0, 3.0),
    ("r11.1x5", "round", 11.1, 5.0),
    ("r12.7x3.5", "round", 12.7, 3.5),
    ("r12.7x6", "round", 12.7, 6.0),
    ("r16x8", "round", 16.0, 8.0),
    ("r19x4", "round", 19.0, 4.0),
    ("r22x10", "round", 22.0, 10.0),
    ("s10x3", "square", 10.0, 3.0),
    ("s12.7x6", "square", 12.7, 6.0),
    ("s20.5x7.5", "square", 20.5, 7.5),
];

fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn r6(x: f64) -> Value {
    jv::num(js::prec_num(x, 6))
}
fn pos(x: f64) -> bool {
    x.is_finite() && x > 0.0
}
fn nn(x: f64) -> bool {
    x.is_finite() && x >= 0.0
}
fn bumper_of(f: &Value) -> Option<(&'static str, f64, f64)> {
    let key = f.get("bumper").and_then(Value::as_str)?;
    BUMPERS.iter().find(|b| b.0 == key).map(|b| (b.1, b.2, b.3))
}
fn pair(key: &str, vals: Option<Value>) -> Option<Value> {
    Some(match vals {
        Some(v) => json!([key, v]),
        None => json!([key]),
    })
}
/// `f.proud ?? SEAT_PROUD`.
fn proud(f: &Value) -> f64 {
    if jv::nullish(f.get("proud")) { SEAT_PROUD } else { n(f, "proud") }
}

/// `usesBumper(part)`.
pub fn uses_bumper(part: &Value) -> bool {
    jv::arr(part.get("features"))
        .iter()
        .any(|f| jv::s(f, "type") == "hardware" && jv::s(f, "kind") == "seatpad" && jv::truthy(f.get("bumper")))
}
/// `seatEffective(f)`: the pad as it is built: with a bumper, its seat's sizes replace the typed ones.
pub fn seat_effective(f: &Value) -> Value {
    let Some((shape, d, h)) = bumper_of(f) else { return f.clone() };
    let wide = js::prec_num(d + 2.0 * SEAT_PLAY, 12);
    let mut o = f.clone();
    jv::set(&mut o, "op", json!("cut"));
    jv::set(&mut o, "shape", json!(if shape == "square" { "rect" } else { "round" }));
    for k in ["size", "length", "width"] {
        jv::set(&mut o, k, jv::num(wide));
    }
    jv::set(&mut o, "sink", jv::num(js::prec_num(h - proud(f), 12)));
    jv::set(&mut o, "holeMode", json!("none"));
    o
}
/// `bumperFacts(f)`: what the bumper asks for, or none.
pub fn bumper_facts(f: &Value) -> Option<Value> {
    let (shape, d, h) = bumper_of(f)?;
    let e = seat_effective(f);
    Some(
        json!({"shape": shape, "d": d, "h": h, "proud": jv::num(proud(f)), "wide": jv::num(n(&e, "size")), "depth": jv::num(n(&e, "sink"))}),
    )
}

/// `seatHalf(f)`: half-extent of the footprint at its top.
pub fn seat_half(f: &Value) -> [f64; 2] {
    if jv::s(f, "shape") == "rect" { [n(f, "length") / 2.0, n(f, "width") / 2.0] } else { [n(f, "size") / 2.0, n(f, "size") / 2.0] }
}
/// `x || 0` for a number.
fn or0(x: f64) -> f64 {
    if x.is_nan() || x == 0.0 { 0.0 } else { x }
}
/// `seatGrown(f, d)`: the footprint at the bottom of a column of depth `d` below the top: grown by the draft and the foot.
pub fn seat_grown(f: &Value, d: f64) -> [f64; 2] {
    let [rx, ry] = seat_half(f);
    let cut = jv::s(f, "op") == "cut";
    let g = js::tan((if cut { 0.0 } else { or0(n(f, "draft")) }) * std::f64::consts::PI / 180.0) * d;
    let ft = if cut || jv::s(f, "shape") != "round" { 0.0 } else { or0(n(f, "fillet")) };
    [rx + g + ft, ry + g + ft]
}
/// `seatpadShows(f, k)`: whether Properties lists a seating pad field now.
pub fn seatpad_shows(f: &Value, k: &str) -> bool {
    if jv::truthy(f.get("bumper")) {
        return false;
    }
    let add = jv::s(f, "op") != "cut";
    let typed = jv::s(f, "holeMode") == "typed";
    match k {
        "size" => jv::s(f, "shape") == "round",
        "length" | "width" => jv::s(f, "shape") == "rect",
        "height" | "draft" => add,
        "fillet" => add && jv::s(f, "shape") == "round",
        "hole" | "depth" | "wall" => add && typed,
        "sink" => !add,
        _ => true,
    }
}

/// `seatpadProblem(f, pos, nn)`: `[message key, values]` when the typed sizes cannot make the pad, else none.
pub fn seatpad_problem(f0: &Value) -> Option<Value> {
    let eff;
    let mut f = f0;
    if jv::truthy(f.get("bumper")) {
        let Some((_, _, h)) = bumper_of(f) else { return pair("hardware.err.kind", None) };
        let p = proud(f);
        if !(p.is_finite() && p > 0.0 && p < h) {
            return pair("hardware.err.seat_proud", Some(json!({"h": r6(h)})));
        }
        eff = seat_effective(f);
        f = &eff;
    }
    let (shape, facing, op) = (jv::s(f, "shape"), jv::s(f, "facing"), jv::s(f, "op"));
    let hole_mode = jv::s(f, "holeMode");
    if !SEAT_SHAPES.contains(&shape) || !SEAT_FACINGS.contains(&facing) || !(hole_mode == "none" || hole_mode == "typed") {
        return pair("hardware.err.kind", None);
    }
    if !(op == "add" || op == "cut") {
        return pair("hardware.err.seat_op", None);
    }
    if facing == "plane" && !SEAT_PLANES.contains(&jv::s(f, "facePlane")) {
        return pair("hardware.err.kind", None);
    }
    if facing == "axis" && !SEAT_AXES.contains(&jv::s(f, "faceAxis")) {
        return pair("hardware.err.kind", None);
    }
    let okv = |v: Option<&Value>| -> Option<[f64; 3]> {
        let a = v.and_then(Value::as_array)?;
        if a.len() != 3 {
            return None;
        }
        let g = |i: usize| a.get(i).and_then(Value::as_f64).filter(|x| x.is_finite());
        Some([g(0)?, g(1)?, g(2)?])
    };
    let dir_ok = okv(f.get("wallDir")).is_some_and(|d| js::hypot3(d[0], d[1], d[2]) > 1e-9);
    if okv(f.get("wallAt")).is_none() || !dir_ok {
        return pair("hardware.err.seat_nopoint", None);
    }
    let round = shape == "round";
    if if round { !pos(n(f, "size")) } else { !(pos(n(f, "length")) && pos(n(f, "width"))) } {
        return pair("hardware.err.positive", None);
    }
    if op == "cut" {
        return if pos(n(f, "sink")) { None } else { pair("hardware.err.seat_sink", None) };
    }
    if !(pos(n(f, "height")) && nn(n(f, "fillet")) && nn(n(f, "depth"))) {
        return pair("hardware.err.positive", None);
    }
    let draft = n(f, "draft");
    if !(draft.is_finite() && (0.0..=SEAT_DRAFT_MAX).contains(&draft)) {
        return pair("hardware.err.seat_draft", Some(json!({"max": SEAT_DRAFT_MAX})));
    }
    if n(f, "fillet") > 0.0 && !round {
        return pair("hardware.err.seat_foot_round", None);
    }
    if hole_mode == "typed" {
        if !pos(n(f, "hole")) {
            return pair("hardware.err.positive", None);
        }
        let h = seat_half(f);
        let room = js::min(h[0], h[1]) * 2.0 - 2.0 * n(f, "wall");
        if n(f, "hole") > room + 1e-9 {
            return pair(
                "hardware.err.hole_wide",
                Some(json!({"hole": r6(n(f, "hole")), "max": r6(js::max(room, 0.0)), "wall": r6(n(f, "wall"))})),
            );
        }
    }
    None
}

/// `seatpadFacts(f)`: what a seating pad adds.
pub fn seatpad_facts(f: &Value) -> Value {
    let [rx, ry] = seat_half(f);
    let round = jv::s(f, "shape") == "round";
    let area = if round { std::f64::consts::PI * rx * rx } else { 4.0 * rx * ry };
    json!({"top": jv::num(area), "topSize": if round { f.get("size").cloned().unwrap_or(Value::Null) } else { Value::Null }})
}

/// One hit of `lineHits`.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub t: f64,
    pub n: [f64; 3],
    pub up: bool,
}
/// `lineHits(P, I, o, d)`: where the line o + t d meets the mesh (Moller-Trumbore, both sides), sorted by t. A triangle with an index past the
/// positions is skipped.
pub fn line_hits(p: &[f64], idx: &[usize], o: [f64; 3], d: [f64; 3]) -> Vec<Hit> {
    let mut out: Vec<Hit> = Vec::new();
    for tri in idx.chunks_exact(3) {
        let (a, b, c) = (tri[0] * 3, tri[1] * 3, tri[2] * 3);
        let Some(pa) = p.get(a..a + 3) else { continue };
        let Some(pb) = p.get(b..b + 3) else { continue };
        let Some(pc) = p.get(c..c + 3) else { continue };
        let (e1x, e1y, e1z) = (pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]);
        let (e2x, e2y, e2z) = (pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]);
        let (px, py, pz) = (d[1] * e2z - d[2] * e2y, d[2] * e2x - d[0] * e2z, d[0] * e2y - d[1] * e2x);
        let det = e1x * px + e1y * py + e1z * pz;
        if js::abs(det) < 1e-14 {
            continue;
        }
        let (tx, ty, tz) = (o[0] - pa[0], o[1] - pa[1], o[2] - pa[2]);
        let u = (tx * px + ty * py + tz * pz) / det;
        if !(u >= -1e-9 && u <= 1.0 + 1e-9) {
            continue;
        }
        let (qx, qy, qz) = (ty * e1z - tz * e1y, tz * e1x - tx * e1z, tx * e1y - ty * e1x);
        let v = (d[0] * qx + d[1] * qy + d[2] * qz) / det;
        if v < -1e-9 || u + v > 1.0 + 1e-9 {
            continue;
        }
        let t = (e2x * qx + e2y * qy + e2z * qz) / det;
        let (mut nx, mut ny, mut nz) = (e1y * e2z - e1z * e2y, e1z * e2x - e1x * e2z, e1x * e2y - e1y * e2x);
        let l0 = js::hypot3(nx, ny, nz);
        let l = if l0 == 0.0 || l0.is_nan() { 1.0 } else { l0 };
        nx /= l;
        ny /= l;
        nz /= l;
        out.push(Hit { t, n: [nx, ny, nz], up: nx * d[0] + ny * d[1] + nz * d[2] > 0.0 });
    }
    out.sort_by(|x, y| x.t.partial_cmp(&y.t).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// `seatSamples(shape, rx, ry)`: sample points (u, v) under a footprint of half-extents [rx, ry].
pub fn seat_samples(shape: &str, rx: f64, ry: f64) -> Vec<[f64; 2]> {
    let mut pts = vec![[0.0, 0.0]];
    if shape == "round" {
        for k in [0.5, 1.0] {
            for i in 0..16 {
                let a = 2.0 * std::f64::consts::PI * f64::from(i) / 16.0;
                pts.push([k * rx * js::cos(a), k * ry * js::sin(a)]);
            }
        }
    } else {
        for iu in [-1.0, -0.5, 0.0, 0.5, 1.0] {
            for iv in [-1.0, -0.5, 0.0, 0.5, 1.0] {
                if iu != 0.0 || iv != 0.0 {
                    pts.push([iu * rx, iv * ry]);
                }
            }
        }
    }
    pts
}
