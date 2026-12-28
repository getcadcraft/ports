//! plan-turn.js (MW.246) — a plan view turned on the page: the turn in degrees, points and directions turned and
//! unturned, text rotation, true north, crops on the page, a plan scene in page axes (`turnScene`), a picture's matrix
//! and a placed view turned on its sheet (`turnSheetItems`). No DOM (the JavaScript 0.17.0 `app/plan-turn.js`).
//!
//! The active turn the screen keeps (`setActiveTurn` / `activeTurn` / `pageStep`) is a value the caller holds:
//! [`ActiveTurn`].

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::indexing_slicing)]

use serde_json::{Map, Value as J};

use crate::js;
use crate::jsv::{get, is_obj, jnum, jstr, num, sval, truthy};

const RAD: f64 = std::f64::consts::PI / 180.0;
const EPS: f64 = 1e-9;
pub const TURN_BY: [&str; 4] = ["", "north", "angle", "wall"];

/// `normDeg(d)`: degrees in (-180, 180], rounded to 1e-9.
pub fn norm_deg(d: f64) -> f64 {
    let mut a = d % 360.0;
    if !a.is_finite() {
        return 0.0;
    }
    if a <= -180.0 + EPS {
        a += 360.0;
    } else if a > 180.0 + EPS {
        a -= 360.0;
    }
    let r = js::round(a * 1e9) / 1e9;
    if r == 0.0 { 0.0 } else { r }
}
/// cos and sin of a turn, exact at the quarter turns.
fn cs(deg: f64) -> (f64, f64) {
    let a = norm_deg(deg);
    if a == 0.0 {
        (1.0, 0.0)
    } else if a == 90.0 {
        (0.0, 1.0)
    } else if a == 180.0 {
        (-1.0, 0.0)
    } else if a == -90.0 {
        (0.0, -1.0)
    } else {
        ((a * RAD).cos(), (a * RAD).sin())
    }
}
/// `turnPt(p, T)`: a point or direction of the plan → page axes.
pub fn turn_pt(p: [f64; 2], t: f64) -> [f64; 2] {
    if t == 0.0 || t.is_nan() {
        return p;
    }
    let (c, s) = cs(t);
    [c * p[0] - s * p[1], s * p[0] + c * p[1]]
}
/// `unturnPt(p, T)`: page axes → plan.
pub fn unturn_pt(p: [f64; 2], t: f64) -> [f64; 2] {
    if t == 0.0 || t.is_nan() {
        return p;
    }
    let (c, s) = cs(t);
    [c * p[0] + s * p[1], -s * p[0] + c * p[1]]
}
/// `upright(deg)`: a direction of writing brought to (-90, 90].
pub fn upright(deg: f64) -> f64 {
    let mut a = norm_deg(deg);
    if a > 90.0 + 1e-6 {
        a -= 180.0;
    } else if a <= -90.0 + 1e-6 {
        a += 180.0;
    }
    norm_deg(a)
}
/// `textRot(rot, T, along)`: the rotation (degrees, plan axes) a text is given so it reads well once the view is turned by T.
pub fn text_rot(rot: f64, t: f64, along: bool) -> f64 {
    if t == 0.0 || t.is_nan() {
        return if rot.is_nan() { 0.0 } else { rot };
    }
    let r = if rot.is_nan() { 0.0 } else { rot };
    norm_deg((if along || r != 0.0 { upright(r + t) } else { 0.0 }) - t)
}
/// `northTurn(north)`: the turn that puts true north up the page; None = 0.
pub fn north_turn(north: Option<[f64; 2]>) -> f64 {
    match north {
        Some(n) if js::hypot3(n[0], n[1], 0.0) > EPS => norm_deg(90.0 - n[1].atan2(n[0]) / RAD),
        _ => 0.0,
    }
}
/// `northAngle(north)`: degrees counter-clockwise from the plan's +Y.
pub fn north_angle(north: Option<[f64; 2]>) -> f64 {
    norm_deg(-north_turn(north))
}
/// `northOfAngle(deg)`: true north in the plan for an angle counter-clockwise from +Y.
pub fn north_of_angle(deg: f64) -> [f64; 2] {
    turn_pt([0.0, 1.0], deg)
}
/// `squareTurn(a, b)`: the turn that makes the line a → b level.
pub fn square_turn(a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    if !(js::hypot3(dx, dy, 0.0) > EPS) {
        return 0.0;
    }
    upright(-dy.atan2(dx) / RAD)
}
/// `viewTurn(view, north)`: a view's turn in degrees (`turnBy`, `turnDeg`).
pub fn view_turn(view: Option<&J>, north: Option<[f64; 2]>) -> f64 {
    let by = match view.and_then(|v| get(v, "turnBy")) {
        Some(J::String(s)) => s.clone(),
        _ => String::new(),
    };
    if by == "north" {
        return north_turn(north);
    }
    if by.is_empty() { 0.0 } else { norm_deg(num(view.and_then(|v| get(v, "turnDeg")))) }
}
/// `cleanTurn(v)` → (turnBy, turnDeg).
pub fn clean_turn(v: Option<&J>) -> (String, f64) {
    let by = match v.and_then(|x| get(x, "turnBy")) {
        Some(J::String(s)) if TURN_BY.contains(&s.as_str()) => s.clone(),
        _ => String::new(),
    };
    let deg = if by == "angle" || by == "wall" { norm_deg(num(v.and_then(|x| get(x, "turnDeg")))) } else { 0.0 };
    (by, deg)
}
/// `cleanTurn(v)` as the record `{ turnBy, turnDeg }`.
pub fn clean_turn_json(v: Option<&J>) -> Map<String, J> {
    let (by, deg) = clean_turn(v);
    let mut m = Map::new();
    m.insert("turnBy".into(), jstr(&by));
    m.insert("turnDeg".into(), jnum(deg));
    m
}
fn around(c: [f64; 2], w: f64, h: f64) -> [f64; 4] {
    [c[0] - w / 2.0, c[1] - h / 2.0, c[0] + w / 2.0, c[1] + h / 2.0]
}
/// `viewCrop(crop, T)`: a kept crop [x0, y0, x1, y1] → the rectangle on the page.
pub fn view_crop(crop: [f64; 4], t: f64) -> [f64; 4] {
    if t == 0.0 || t.is_nan() {
        return crop;
    }
    around(turn_pt([(crop[0] + crop[2]) / 2.0, (crop[1] + crop[3]) / 2.0], t), crop[2] - crop[0], crop[3] - crop[1])
}
/// `storedCrop(rect, T)`: a rectangle drawn on the page → what the view keeps.
pub fn stored_crop(rect: [f64; 4], t: f64) -> [f64; 4] {
    if t == 0.0 || t.is_nan() {
        return rect;
    }
    around(unturn_pt([(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0], t), rect[2] - rect[0], rect[3] - rect[1])
}
/// `pageRect(a, b, T)`: the rectangle two plan points span on the page.
pub fn page_rect(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 4] {
    let (p, q) = (turn_pt(a, t), turn_pt(b, t));
    [js::min(p[0], q[0]), js::min(p[1], q[1]), js::max(p[0], q[0]), js::max(p[1], q[1])]
}
/// `rectCorners(r, T)`: the four corners (plan axes) of a page rectangle, anticlockwise from its lower left.
pub fn rect_corners(r: [f64; 4], t: f64) -> [[f64; 2]; 4] {
    [[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]].map(|p| unturn_pt(p, t))
}

/// The turn of the plan on screen (`setActiveTurn` / `activeTurn`): ortho, angle steps and typed angles follow the page's axes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ActiveTurn(pub f64);
impl ActiveTurn {
    /// `setActiveTurn(T)`: `Number(T) || 0`.
    pub fn set(&mut self, t: f64) {
        self.0 = if t.is_nan() { 0.0 } else { t };
    }
    /// `activeTurn()`.
    pub fn get(&self) -> f64 {
        self.0
    }
    /// `pageStep(d)`: a step typed as dx, dy along the page → plan axes.
    pub fn page_step(&self, d: [f64; 2]) -> [f64; 2] {
        unturn_pt(d, self.0)
    }
}
/// `pageStep(d, T)`.
pub fn page_step(d: [f64; 2], t: f64) -> [f64; 2] {
    unturn_pt(d, t)
}

/// `northArrow(north)`: strokes and the letter's place in a unit circle, pointing along `north` → (shaft, head, letter).
pub fn north_arrow(north: [f64; 2]) -> ([[f64; 2]; 2], [[f64; 2]; 3], [f64; 2]) {
    let l = {
        let h = js::hypot3(north[0], north[1], 0.0);
        if h == 0.0 || h.is_nan() { 1.0 } else { h }
    };
    let u = [north[0] / l, north[1] / l];
    let n = [-u[1], u[0]];
    let p = |a: f64, b: f64| [u[0] * a + n[0] * b, u[1] * a + n[1] * b];
    ([p(-1.0, 0.0), p(1.0, 0.0)], [p(1.0, 0.0), p(0.35, 0.34), p(0.35, -0.34)], p(1.5, 0.0))
}
/// `turnMatrix(m, T)`: a picture's matrix (pixels → plan mm) → pixels → page mm.
pub fn turn_matrix(m: [f64; 6], t: f64) -> [f64; 6] {
    if t == 0.0 || t.is_nan() {
        return m;
    }
    let a = turn_pt([m[0], m[1]], t);
    let b = turn_pt([m[2], m[3]], t);
    let o = turn_pt([m[4], m[5]], t);
    [a[0], a[1], b[0], b[1], o[0], o[1]]
}
/// `turnedSize(w, h, T)`: the upright room a w × h rectangle takes once turned T degrees.
pub fn turned_size(w: f64, h: f64, t: f64) -> (f64, f64) {
    let (c, s) = cs(t);
    ((w * c).abs() + (h * s).abs(), (w * s).abs() + (h * c).abs())
}

// ------------------------------------------------------------------------------------------------ JSON scenes
fn n(v: Option<&J>) -> f64 {
    num(v)
}
fn pt_j(p: &J, t: f64) -> J {
    // `p ? [c*x - s*y, s*x + c*y] : p` with the scene's own cos and sin
    match p {
        J::Array(a) => {
            let (c, s) = cs(t);
            let (x, y) = (n(a.first()), n(a.get(1)));
            J::Array(vec![jnum(c * x - s * y), jnum(s * x + c * y)])
        }
        other => other.clone(),
    }
}
fn pts_j(a: Option<&J>, t: f64) -> J {
    match a {
        Some(J::Array(v)) => J::Array(v.iter().map(|p| pt_j(p, t)).collect()),
        Some(other) => other.clone(),
        None => J::Null,
    }
}
fn flat_j(a: Option<&J>, t: f64) -> J {
    match a {
        Some(J::Array(v)) => {
            let (c, s) = cs(t);
            let mut o = vec![J::Null; v.len()];
            let mut i = 0;
            while i + 1 < v.len() {
                let (x, y) = (n(v.get(i)), n(v.get(i + 1)));
                o[i] = jnum(c * x - s * y);
                o[i + 1] = jnum(s * x + c * y);
                i += 2;
            }
            J::Array(o)
        }
        Some(other) => other.clone(),
        None => J::Null,
    }
}
fn seg4_j(l: &J, t: f64) -> J {
    let g = |i: usize| match l {
        J::Array(a) => a.get(i).cloned().unwrap_or(J::Null),
        _ => J::Null,
    };
    let a = pt_j(&J::Array(vec![g(0), g(1)]), t);
    let b = pt_j(&J::Array(vec![g(2), g(3)]), t);
    let mut o = Vec::new();
    for p in [a, b] {
        if let J::Array(v) = p {
            o.extend(v);
        }
    }
    J::Array(o)
}
fn obj(v: &J) -> Map<String, J> {
    v.as_object().cloned().unwrap_or_default()
}
fn map_list(v: Option<&J>, f: &dyn Fn(&J) -> J) -> J {
    match v {
        Some(J::Array(a)) => J::Array(a.iter().map(f).collect()),
        _ => J::Array(vec![]),
    }
}
fn arc_j(a: &J, t: f64) -> J {
    let r = t * RAD;
    let mut o = obj(a);
    o.insert("c".into(), pt_j(get(a, "c").unwrap_or(&J::Null), t));
    o.insert("a0".into(), jnum(n(get(a, "a0")) + r));
    o.insert("a1".into(), jnum(n(get(a, "a1")) + r));
    J::Object(o)
}
fn wall_j(w: &J, t: f64) -> J {
    let mut o = obj(w);
    if truthy(get(w, "poly")) {
        o.insert("poly".into(), pts_j(get(w, "poly"), t));
    }
    if truthy(get(w, "pieces")) {
        o.insert("pieces".into(), map_list(get(w, "pieces"), &|p| pts_j(Some(p), t)));
    }
    if truthy(get(w, "layers")) {
        o.insert(
            "layers".into(),
            map_list(get(w, "layers"), &|l| {
                let mut q = obj(l);
                q.insert("polys".into(), map_list(get(l, "polys"), &|p| pts_j(Some(p), t)));
                let h = get(l, "hatch").cloned().unwrap_or(J::Array(vec![]));
                q.insert("hatch".into(), flat_j(Some(&h), t));
                J::Object(q)
            }),
        );
    }
    if truthy(get(w, "boundaries")) {
        o.insert(
            "boundaries".into(),
            map_list(get(w, "boundaries"), &|b| {
                let mut q = obj(b);
                q.insert("paths".into(), map_list(get(b, "paths"), &|p| pts_j(Some(p), t)));
                J::Object(q)
            }),
        );
    }
    J::Object(o)
}
fn bucket_j(b: &J, t: f64) -> J {
    let mut o = obj(b);
    o.insert("segs".into(), flat_j(get(b, "segs"), t));
    if truthy(get(b, "loops")) {
        o.insert("loops".into(), map_list(get(b, "loops"), &|l| flat_j(Some(l), t)));
    }
    if truthy(get(b, "pts")) {
        o.insert("pts".into(), pts_j(get(b, "pts"), t));
    }
    J::Object(o)
}
fn symbol_j(x: &J, t: f64) -> J {
    let mut o = obj(x);
    for k in ["lines", "thin", "dashed"] {
        if truthy(get(x, k)) {
            o.insert(k.into(), map_list(get(x, k), &|l| seg4_j(l, t)));
        }
    }
    for k in ["solid", "fill"] {
        if truthy(get(x, k)) {
            o.insert(k.into(), map_list(get(x, k), &|p| pts_j(Some(p), t)));
        }
    }
    if truthy(get(x, "poly")) {
        o.insert("poly".into(), pts_j(get(x, "poly"), t));
    }
    if let Some(J::Array(b)) = get(x, "box") {
        let g = |i: usize| b.get(i);
        let corners = [[g(0), g(1)], [g(2), g(1)], [g(2), g(3)], [g(0), g(3)]];
        let q: Vec<J> =
            corners.iter().map(|c| pt_j(&J::Array(vec![c[0].cloned().unwrap_or(J::Null), c[1].cloned().unwrap_or(J::Null)]), t)).collect();
        let xs: Vec<f64> = q.iter().map(|p| n(get_i(p, 0))).collect();
        let ys: Vec<f64> = q.iter().map(|p| n(get_i(p, 1))).collect();
        let mn = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, js::min);
        let mx = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, js::max);
        o.insert("box".into(), J::Array(vec![jnum(mn(&xs)), jnum(mn(&ys)), jnum(mx(&xs)), jnum(mx(&ys))]));
        if !truthy(o.get("poly")) {
            o.insert("poly".into(), J::Array(q));
        }
    }
    if truthy(get(x, "arcs")) {
        o.insert("arcs".into(), map_list(get(x, "arcs"), &|a| arc_j(a, t)));
    }
    if truthy(get(x, "texts")) {
        o.insert(
            "texts".into(),
            map_list(get(x, "texts"), &|tx| {
                let mut q = obj(tx);
                q.insert("p".into(), pt_j(get(tx, "p").unwrap_or(&J::Null), t));
                let r = if truthy(get(tx, "rot")) { n(get(tx, "rot")) } else { 0.0 };
                q.insert("rot".into(), jnum(norm_deg(r + t)));
                J::Object(q)
            }),
        );
    }
    J::Object(o)
}
fn get_i(v: &J, i: usize) -> Option<&J> {
    match v {
        J::Array(a) => a.get(i),
        _ => None,
    }
}
fn prim_j(p: &J, t: f64) -> J {
    match get(p, "t") {
        Some(J::String(s)) if s == "poly" => {
            let mut o = obj(p);
            o.insert("pts".into(), pts_j(get(p, "pts"), t));
            J::Object(o)
        }
        Some(J::String(s)) if s == "arc" => arc_j(p, t),
        _ => {
            let mut o = obj(p);
            o.insert("at".into(), pt_j(get(p, "at").unwrap_or(&J::Null), t));
            let r = if truthy(get(p, "rot")) { n(get(p, "rot")) } else { 0.0 };
            o.insert("rot".into(), jnum(r + t * RAD));
            J::Object(o)
        }
    }
}
fn pattern_j(x: &J, t: f64) -> J {
    let mut o = obj(x);
    o.insert("origin".into(), pt_j(get(x, "origin").unwrap_or(&J::Null), t));
    o.insert("angle".into(), jnum(n(get(x, "angle")) + t));
    o.insert(
        "families".into(),
        map_list(get(x, "families"), &|f| {
            let p = pt_j(&J::Array(vec![get(f, "x").cloned().unwrap_or(J::Null), get(f, "y").cloned().unwrap_or(J::Null)]), t);
            let mut q = obj(f);
            q.insert("angle".into(), jnum(n(get(f, "angle")) + t));
            q.insert("x".into(), get_i(&p, 0).cloned().unwrap_or(J::Null));
            q.insert("y".into(), get_i(&p, 1).cloned().unwrap_or(J::Null));
            J::Object(q)
        }),
    );
    J::Object(o)
}
fn drafting_j(d: &J, t: f64) -> J {
    let mut o = obj(d);
    if truthy(get(d, "lines")) {
        o.insert("lines".into(), map_list(get(d, "lines"), &|p| pts_j(Some(p), t)));
    }
    if truthy(get(d, "rings")) {
        o.insert("rings".into(), map_list(get(d, "rings"), &|p| pts_j(Some(p), t)));
    }
    if truthy(get(d, "segs")) {
        o.insert("segs".into(), flat_j(get(d, "segs"), t));
    }
    if truthy(get(d, "arc")) {
        o.insert("arc".into(), arc_j(get(d, "arc").unwrap_or(&J::Null), t));
    }
    if let Some(sp) = get(d, "spline").filter(|v| truthy(Some(v))) {
        let mut q = obj(sp);
        q.insert("ctrl".into(), pts_j(get(sp, "ctrl"), t));
        q.insert("fit".into(), pts_j(get(sp, "fit"), t));
        o.insert("spline".into(), J::Object(q));
    }
    if let Some(pl) = get(d, "placed").filter(|v| truthy(Some(v))) {
        let mut q = Map::new();
        q.insert("origin".into(), pt_j(get(pl, "origin").unwrap_or(&J::Null), t));
        q.insert("angle".into(), jnum(n(get(pl, "angle")) + t));
        o.insert("placed".into(), J::Object(q));
    }
    for k in ["place", "plain"] {
        if let Some(p) = get(d, k).filter(|v| truthy(Some(v))) {
            o.insert(k.into(), pattern_j(p, t));
        }
    }
    J::Object(o)
}

/// `turnScene(scene)`: the scene in page axes: every coordinate turned by `scene.turn`, every angle with it. A scene
/// that is not turned comes back as it is.
pub fn turn_scene(scene: &J) -> J {
    let t = if is_obj(Some(scene)) {
        let v = get(scene, "turn");
        if truthy(v) { n(v) } else { 0.0 }
    } else {
        0.0
    };
    if t == 0.0 || t.is_nan() {
        return scene.clone();
    }
    let mut out = obj(scene);
    out.insert("turn".into(), J::from(0));
    out.insert("turned".into(), jnum(t));
    let has = |k: &str| truthy(get(scene, k));
    if has("walls") {
        out.insert("walls".into(), map_list(get(scene, "walls"), &|w| wall_j(w, t)));
    }
    if has("through") {
        out.insert("through".into(), map_list(get(scene, "through"), &|w| wall_j(w, t)));
    }
    if has("wallEdges") {
        out.insert("wallEdges".into(), map_list(get(scene, "wallEdges"), &|p| pts_j(Some(p), t)));
    }
    for k in ["cut", "below", "above"] {
        if has(k) {
            out.insert(k.into(), map_list(get(scene, k), &|b| bucket_j(b, t)));
        }
    }
    if has("symbols") {
        out.insert("symbols".into(), map_list(get(scene, "symbols"), &|s| symbol_j(s, t)));
    }
    if has("rooms") {
        out.insert(
            "rooms".into(),
            map_list(get(scene, "rooms"), &|x| {
                let mut o = obj(x);
                if truthy(get(x, "poly")) {
                    o.insert("poly".into(), pts_j(get(x, "poly"), t));
                }
                if truthy(get(x, "at")) {
                    o.insert("at".into(), pt_j(get(x, "at").unwrap_or(&J::Null), t));
                }
                J::Object(o)
            }),
        );
    }
    if has("dims") {
        out.insert(
            "dims".into(),
            map_list(get(scene, "dims"), &|d| {
                let mut o = obj(d);
                o.insert("a".into(), pt_j(get(d, "a").unwrap_or(&J::Null), t));
                o.insert("b".into(), pt_j(get(d, "b").unwrap_or(&J::Null), t));
                if truthy(get(d, "witnesses")) {
                    o.insert("witnesses".into(), pts_j(get(d, "witnesses"), t));
                }
                J::Object(o)
            }),
        );
    }
    if has("annos") {
        out.insert(
            "annos".into(),
            map_list(get(scene, "annos"), &|a| {
                let mut o = obj(a);
                o.insert("prims".into(), map_list(get(a, "prims"), &|p| prim_j(p, t)));
                o.insert("pick".into(), map_list(get(a, "pick"), &|l| seg4_j(l, t)));
                J::Object(o)
            }),
        );
    }
    if has("grids") {
        out.insert(
            "grids".into(),
            map_list(get(scene, "grids"), &|x| {
                let mut o = obj(x);
                o.insert("a".into(), pt_j(get(x, "a").unwrap_or(&J::Null), t));
                o.insert("b".into(), pt_j(get(x, "b").unwrap_or(&J::Null), t));
                J::Object(o)
            }),
        );
    }
    if has("heads") {
        out.insert(
            "heads".into(),
            map_list(get(scene, "heads"), &|x| {
                let mut o = obj(x);
                o.insert("at".into(), pt_j(get(x, "at").unwrap_or(&J::Null), t));
                o.insert("dir".into(), pt_j(get(x, "dir").unwrap_or(&J::Null), t));
                J::Object(o)
            }),
        );
    }
    if has("drafting") {
        out.insert("drafting".into(), map_list(get(scene, "drafting"), &|d| drafting_j(d, t)));
    }
    for k in ["underlay", "trace"] {
        if let Some(u) = get(scene, k).filter(|u| truthy(get(u, "segs"))) {
            let mut o = obj(u);
            o.insert("segs".into(), flat_j(get(u, "segs"), t));
            out.insert(k.into(), J::Object(o));
        }
    }
    if has("labels") {
        out.insert(
            "labels".into(),
            map_list(get(scene, "labels"), &|l| {
                let mut o = obj(l);
                o.insert("p".into(), pt_j(get(l, "p").unwrap_or(&J::Null), t));
                let r = if truthy(get(l, "rot")) { n(get(l, "rot")) } else { 0.0 };
                o.insert("rot".into(), jnum(norm_deg(r + t)));
                J::Object(o)
            }),
        );
    }
    if let Some(c) = get(scene, "cloud").filter(|c| truthy(get(c, "xy"))) {
        let mut o = obj(c);
        o.insert("xy".into(), flat_j(get(c, "xy"), t));
        out.insert("cloud".into(), J::Object(o));
    }
    if has("north") {
        out.insert("north".into(), pt_j(get(scene, "north").unwrap_or(&J::Null), t));
    }
    if has("fills") {
        out.insert(
            "fills".into(),
            map_list(get(scene, "fills"), &|f| {
                let mut o = obj(f);
                o.insert("poly".into(), pts_j(get(f, "poly"), t));
                o.insert("holes".into(), map_list(get(f, "holes"), &|h| pts_j(Some(h), t)));
                J::Object(o)
            }),
        );
    }
    if let Some(s) = get(scene, "sunShadow").filter(|s| truthy(Some(s))) {
        let mut o = obj(s);
        o.insert("pieces".into(), map_list(get(s, "pieces"), &|p| pts_j(Some(p), t)));
        o.insert("holes".into(), map_list(get(s, "holes"), &|p| pts_j(Some(p), t)));
        out.insert("sunShadow".into(), J::Object(o));
    }
    J::Object(out)
}

/// `uprightScene(scene, T)`: the plan scene's texts given the rotations that read well at turn T (a copy).
pub fn upright_scene(scene: &J, t: f64) -> J {
    if t == 0.0 || t.is_nan() {
        return scene.clone();
    }
    let fix = |tx: &J| -> J {
        let mut o = obj(tx);
        let r = if truthy(get(tx, "rot")) { n(get(tx, "rot")) } else { 0.0 };
        o.insert("rot".into(), jnum(text_rot(r, t, truthy(get(tx, "along")))));
        J::Object(o)
    };
    let mut out = obj(scene);
    out.insert(
        "symbols".into(),
        map_list(get(scene, "symbols"), &|s| match get(s, "texts") {
            Some(J::Array(a)) if !a.is_empty() => {
                let mut o = obj(s);
                o.insert("texts".into(), J::Array(a.iter().map(&fix).collect()));
                J::Object(o)
            }
            _ => s.clone(),
        }),
    );
    if truthy(get(scene, "labels")) {
        out.insert("labels".into(), map_list(get(scene, "labels"), &fix));
    }
    J::Object(out)
}

const MM_PT: f64 = 25.4 / 72.0;
/// `turnSheetItems(items, at, T)`: sheet items (line / fill / clip / image / text, paper mm) turned T degrees
/// counter-clockwise about `at`; only what is already drawn moves.
pub fn turn_sheet_items(items: &[J], at: [f64; 2], t: f64) -> Vec<J> {
    if norm_deg(t) == 0.0 {
        return items.to_vec();
    }
    let pt = |p: [f64; 2]| -> [f64; 2] {
        let q = turn_pt([p[0] - at[0], p[1] - at[1]], t);
        [q[0] + at[0], q[1] + at[1]]
    };
    let ptj = |p: &J| -> [f64; 2] { pt([n(get_i(p, 0)), n(get_i(p, 1))]) };
    let tj = |p: [f64; 2]| J::Array(vec![jnum(p[0]), jnum(p[1])]);
    let quarter = norm_deg(t) % 90.0 == 0.0;
    items
        .iter()
        .map(|it| {
            let kind = match get(it, "t") {
                Some(J::String(s)) => s.as_str(),
                _ => "",
            };
            let mut o = obj(it);
            match kind {
                "line" => {
                    o.insert("pts".into(), map_list(get(it, "pts"), &|p| tj(ptj(p))));
                    J::Object(o)
                }
                "fill" => {
                    o.insert(
                        "polys".into(),
                        map_list(get(it, "polys"), &|p| match p {
                            J::Array(a) => J::Array(a.iter().map(|q| tj(ptj(q))).collect()),
                            _ => J::Null,
                        }),
                    );
                    J::Object(o)
                }
                "clip" => {
                    let r = match get(it, "rect") {
                        Some(J::Array(a)) => a.clone(),
                        _ => vec![],
                    };
                    let g = |i: usize| n(r.get(i));
                    let poly: Vec<[f64; 2]> = match get(it, "poly") {
                        Some(J::Array(a)) => a.iter().map(&ptj).collect(),
                        _ => [[g(0), g(1)], [g(2), g(1)], [g(2), g(3)], [g(0), g(3)]].iter().map(|p| pt(*p)).collect(),
                    };
                    let xs: Vec<f64> = poly.iter().map(|p| p[0]).collect();
                    let ys: Vec<f64> = poly.iter().map(|p| p[1]).collect();
                    let mn = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, js::min);
                    let mx = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, js::max);
                    o.insert("rect".into(), J::Array(vec![jnum(mn(&xs)), jnum(mn(&ys)), jnum(mx(&xs)), jnum(mx(&ys))]));
                    if quarter && !truthy(get(it, "poly")) {
                        o.shift_remove("poly");
                    } else {
                        o.insert("poly".into(), J::Array(poly.iter().map(|p| tj(*p)).collect()));
                    }
                    J::Object(o)
                }
                "image" => {
                    let m: Vec<f64> = match get(it, "m") {
                        Some(J::Array(a)) => (0..6).map(|i| n(a.get(i))).collect(),
                        _ => vec![f64::NAN; 6],
                    };
                    let mm = turn_matrix([m[0], m[1], m[2], m[3], 0.0, 0.0], t);
                    let org = pt([m[4], m[5]]);
                    o.insert("m".into(), J::Array([mm[0], mm[1], mm[2], mm[3], org[0], org[1]].iter().map(|v| jnum(*v)).collect()));
                    J::Object(o)
                }
                "text" => {
                    let p = pt([n(get(it, "x")), n(get(it, "y"))]);
                    let (mut x, mut y) = (p[0], p[1]);
                    let rot = if truthy(get(it, "rot")) { n(get(it, "rot")) } else { 0.0 };
                    let mut deg = norm_deg(rot / RAD + t);
                    let mut align = get(it, "align").cloned();
                    let read = upright(deg);
                    if norm_deg(read - deg) != 0.0 {
                        let h = 0.7 * n(get(it, "size")) * MM_PT;
                        x -= (deg * RAD).sin() * h;
                        y += (deg * RAD).cos() * h;
                        if align.as_ref().and_then(J::as_str) == Some("left") {
                            align = Some(jstr("right"));
                        } else if align.as_ref().and_then(J::as_str) == Some("right") {
                            align = Some(jstr("left"));
                        }
                        deg = read;
                    }
                    o.insert("x".into(), jnum(x));
                    o.insert("y".into(), jnum(y));
                    o.insert("rot".into(), jnum(deg * RAD));
                    if let Some(a) = align.filter(|a| truthy(Some(a))) {
                        o.insert("align".into(), a);
                    }
                    let _ = sval(None);
                    J::Object(o)
                }
                _ => it.clone(),
            }
        })
        .collect()
}
