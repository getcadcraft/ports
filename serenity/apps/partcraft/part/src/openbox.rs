//! openbox.js (0.17.0): the extras of the Printed hardware kind Open box, DOM-free: a round outline (a cup) with an optional flat back, a label
//! holder and a grip notch. Millimetres, 64-bit. The box stands on its plane: x = length, y = width, z = up. Front is -y, back +y, left -x, right +x.
//! `openbox_extras_solid` builds the solid on the Manifold kernel (the JS takes `{ M, T, res, poly }`; `T` only tracks objects for deletion).

use crate::js;
use crate::jv;
use cc_manifold::{CrossSection, FillRule, Manifold};
use serde_json::{Value, json};

pub const BOX_OUTLINES: [&str; 2] = ["rect", "round"];
pub const BOX_WALLS: [&str; 4] = ["front", "back", "left", "right"];
pub const LABEL_SIDE: f64 = 1.6;
pub const LABEL_LIP: f64 = 1.5;
pub const LABEL_FACE: f64 = 1.2;
pub const LABEL_PLAY: f64 = 0.4;
pub const LABEL_PLAY_T: f64 = 0.3;
pub const BOX_NUMBERS: [&str; 7] = ["boxD", "boxFlat", "labelW", "labelH", "labelT", "gripW", "gripD"];
const E: f64 = 1e-9;

/// `BOX_WALL_TURN[wall]`: degrees about z from the front wall.
pub fn box_wall_turn(wall: &str) -> f64 {
    match wall {
        "back" => 180.0,
        "left" => -90.0,
        "right" => 90.0,
        _ => 0.0,
    }
}
/// `BOX_DEFAULTS.round`, `.label`, `.grip`.
pub fn box_defaults(which: &str) -> Value {
    match which {
        "round" => json!({"boxD": 70, "boxFlat": 50}),
        "label" => json!({"labelWall": "front", "labelW": 50, "labelH": 20, "labelT": 0.3}),
        _ => json!({"gripWall": "front", "gripW": 30, "gripD": 12}),
    }
}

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
fn pair(key: &str, vals: Option<Value>) -> Option<Value> {
    Some(match vals {
        Some(v) => json!([key, v]),
        None => json!([key]),
    })
}
/// `isRound(f)`.
pub fn is_round(f: &Value) -> bool {
    jv::s(f, "boxShape") == "round"
}
/// `openboxShows(f, k)`: whether Properties lists an open box field now.
pub fn openbox_shows(f: &Value, k: &str) -> bool {
    match k {
        "boxD" | "boxFlat" => is_round(f),
        "length" | "width" | "radius" => !is_round(f),
        "labelW" | "labelH" | "labelT" => jv::is_true(f.get("labelOn")),
        "gripW" | "gripD" => jv::is_true(f.get("gripOn")),
        _ => true,
    }
}

/// `wallFace(f, wall)`: the length of the flat part of a wall (mm) and the distance of its outer face from the box's middle; `len` and `r` only
/// for a rectangle box.
#[derive(Clone, Copy, Debug)]
pub struct WallFace {
    pub span: f64,
    pub at: f64,
    pub len: Option<f64>,
    pub r: Option<f64>,
}
impl WallFace {
    pub fn to_json(&self) -> Value {
        let mut o = json!({"span": jv::num(self.span), "at": jv::num(self.at)});
        if let Some(l) = self.len {
            jv::set(&mut o, "len", jv::num(l));
        }
        if let Some(r) = self.r {
            jv::set(&mut o, "r", jv::num(r));
        }
        o
    }
}
pub fn wall_face(f: &Value, wall: &str) -> WallFace {
    let side = wall == "left" || wall == "right";
    if is_round(f) {
        return WallFace { span: if wall == "back" { n(f, "boxFlat") } else { 0.0 }, at: n(f, "boxD") / 2.0, len: None, r: None };
    }
    let len = if side { n(f, "width") } else { n(f, "length") };
    let r = js::min(n(f, "radius"), js::min(n(f, "length"), n(f, "width")) / 2.0);
    WallFace { span: len - 2.0 * r, at: (if side { n(f, "length") } else { n(f, "width") }) / 2.0, len: Some(len), r: Some(r) }
}
/// `notchMax(f, wall)`: the widest notch a wall takes (mm).
pub fn notch_max(f: &Value, wall: &str) -> f64 {
    if is_round(f) {
        return n(f, "boxD") - 2.0 * n(f, "wall");
    }
    let w = wall_face(f, wall);
    w.len.unwrap_or(f64::NAN) - 2.0 * js::max(n(f, "wall"), w.r.unwrap_or(f64::NAN))
}

/// `labelGeometry(f)`: the channel (cw wide, cd deep), the window (ww), the frame (w wide, h high, d proud of the wall), from height z0.
#[derive(Clone, Copy, Debug)]
pub struct LabelGeom {
    pub cw: f64,
    pub cd: f64,
    pub ww: f64,
    pub w: f64,
    pub h: f64,
    pub d: f64,
    pub room: f64,
    pub z0: f64,
    pub at: f64,
}
impl LabelGeom {
    pub fn to_json(&self) -> Value {
        let v = jv::num;
        json!({"cw": v(self.cw), "cd": v(self.cd), "ww": v(self.ww), "w": v(self.w), "h": v(self.h), "d": v(self.d), "room": v(self.room), "z0": v(self.z0), "at": v(self.at)})
    }
}
pub fn label_geometry(f: &Value) -> LabelGeom {
    let cw = n(f, "labelW") + LABEL_PLAY;
    let cd = n(f, "labelT") + LABEL_PLAY_T;
    let ww = n(f, "labelW") - 2.0 * LABEL_LIP;
    let (w, h, d) = (cw + 2.0 * LABEL_SIDE, LABEL_SIDE + n(f, "labelH"), cd + LABEL_FACE);
    let top = if jv::is_true(f.get("gripOn")) && jv::strict_eq(f.get("gripWall"), f.get("labelWall")) {
        n(f, "height") - n(f, "gripD")
    } else {
        n(f, "height")
    };
    LabelGeom { cw, cd, ww, w, h, d, room: top, z0: (top - h) / 2.0, at: wall_face(f, jv::s(f, "labelWall")).at }
}
/// `labelVolume(f)`.
pub fn label_volume(f: &Value) -> f64 {
    let g = label_geometry(f);
    g.w * g.h * g.d - g.cw * (g.h - LABEL_SIDE) * g.cd - g.ww * (g.h - LABEL_SIDE - LABEL_LIP) * LABEL_FACE
}
/// `notchGeometry(f)`: the notch's corner radius and the area of its outline seen from outside (mm²).
pub fn notch_geometry(f: &Value) -> (f64, f64) {
    let r = js::min(n(f, "gripD"), n(f, "gripW") / 2.0);
    (r, n(f, "gripW") * n(f, "gripD") - (2.0 - std::f64::consts::PI / 2.0) * r * r)
}
/// `cupArea(f)`: the cup's outline area (mm²): the circle, plus the two corners the flat back adds.
pub fn cup_area(f: &Value) -> f64 {
    let (rr, a) = (n(f, "boxD") / 2.0, n(f, "boxFlat") / 2.0);
    std::f64::consts::PI * rr * rr + if a > 0.0 { 2.0 * (rr * a - rr * rr * js::atan(a / rr)) } else { 0.0 }
}

/// `openboxExtrasProblem(f)`: `[message key, values?]` when the extras cannot be made, else none.
pub fn openbox_extras_problem(f: &Value) -> Option<Value> {
    if f.get("boxShape").is_some() && !BOX_OUTLINES.contains(&jv::s(f, "boxShape")) {
        return pair("hardware.err.kind", None);
    }
    let (height, bottom, wall) = (n(f, "height"), n(f, "bottom"), n(f, "wall"));
    if is_round(f) {
        let (box_d, flat) = (n(f, "boxD"), n(f, "boxFlat"));
        if !(pos(box_d) && nn(flat) && pos(height) && nn(bottom)) {
            return pair("hardware.err.positive", None);
        }
        if wall >= box_d / 2.0 - E {
            return pair("hardware.err.openbox_wall", Some(json!({"max": r6(box_d / 2.0)})));
        }
        if flat > box_d + E {
            return pair("hardware.err.openbox_flat", Some(json!({"max": r6(box_d)})));
        }
        if bottom >= height - E {
            return pair("hardware.err.openbox_bottom", Some(json!({"max": r6(height)})));
        }
    }
    if jv::is_true(f.get("gripOn")) {
        if !BOX_WALLS.contains(&jv::s(f, "gripWall")) {
            return pair("hardware.err.kind", None);
        }
        let (gw, gd) = (n(f, "gripW"), n(f, "gripD"));
        if !(pos(gw) && pos(gd)) {
            return pair("hardware.err.positive", None);
        }
        let max = notch_max(f, jv::s(f, "gripWall"));
        if gw > max + E {
            return pair("hardware.err.openbox_notch_wide", Some(json!({"w": r6(gw), "max": r6(js::max(0.0, max))})));
        }
        if gd > height - bottom + E {
            return pair("hardware.err.openbox_notch_deep", Some(json!({"max": r6(height - bottom)})));
        }
    }
    if jv::is_true(f.get("labelOn")) {
        if !BOX_WALLS.contains(&jv::s(f, "labelWall")) {
            return pair("hardware.err.kind", None);
        }
        let (lw, lh) = (n(f, "labelW"), n(f, "labelH"));
        if !(pos(lw) && pos(lh) && pos(n(f, "labelT"))) {
            return pair("hardware.err.positive", None);
        }
        if lw <= 2.0 * LABEL_LIP + E || lh <= LABEL_LIP + E {
            return pair("hardware.err.openbox_label_small", Some(json!({"w": r6(2.0 * LABEL_LIP), "h": r6(LABEL_LIP)})));
        }
        let face = wall_face(f, jv::s(f, "labelWall"));
        let g = label_geometry(f);
        if is_round(f) && !(face.span > 0.0) {
            return pair("hardware.err.openbox_label_round", None);
        }
        if g.w > face.span + E {
            return pair("hardware.err.openbox_label_wide", Some(json!({"need": r6(g.w), "max": r6(js::max(0.0, face.span))})));
        }
        if g.h > g.room + E {
            return pair("hardware.err.openbox_label_high", Some(json!({"need": r6(g.h), "max": r6(js::max(0.0, g.room))})));
        }
    }
    None
}

/// `openboxWalls(f)`: the flat outside walls in the box's own frame, `{ wall, n, o }` each.
pub fn openbox_walls(f: &Value) -> Vec<Value> {
    let h = (if jv::truthy(f.get("reverse")) { -1.0 } else { 1.0 }) * n(f, "height") / 2.0;
    let v = jv::num;
    if is_round(f) {
        return if n(f, "boxFlat") > 0.0 {
            vec![json!({"wall": "back", "n": [0, 1, 0], "o": [0, v(n(f, "boxD") / 2.0), v(h)]})]
        } else {
            vec![]
        };
    }
    let (x, y) = (n(f, "length") / 2.0, n(f, "width") / 2.0);
    vec![
        json!({"wall": "front", "n": [0, -1, 0], "o": [0, v(-y), v(h)]}),
        json!({"wall": "back", "n": [0, 1, 0], "o": [0, v(y), v(h)]}),
        json!({"wall": "left", "n": [-1, 0, 0], "o": [v(-x), 0, v(h)]}),
        json!({"wall": "right", "n": [1, 0, 0], "o": [v(x), 0, v(h)]}),
    ]
}

/// `readOpenboxExtras(f, out, need, num)`: read the extras of a file's open box into `out` (untrusted input). `need(ok)` is `Err` when `ok` is false
/// (the JS throws); `num(v)` is whether `v` is a finite size in range.
pub fn read_openbox_extras<E2>(
    f: &Value,
    out: &mut Value,
    need: &mut dyn FnMut(bool) -> Result<(), E2>,
    num: &dyn Fn(&Value) -> bool,
) -> Result<(), E2> {
    need(f.get("boxShape").is_none() || BOX_OUTLINES.contains(&jv::s(f, "boxShape")))?;
    for k in ["labelOn", "gripOn"] {
        need(f.get(k).is_none() || matches!(f.get(k), Some(Value::Bool(_))))?;
    }
    for k in BOX_NUMBERS {
        need(f.get(k).is_none() || f.get(k).is_some_and(num))?;
    }
    let take = |out: &mut Value, d: &Value| {
        if let Some(m) = d.as_object() {
            for (k, dv) in m {
                jv::set(out, k, f.get(k).cloned().unwrap_or_else(|| dv.clone()));
            }
        }
    };
    if jv::s(f, "boxShape") == "round" {
        jv::set(out, "boxShape", json!("round"));
        take(out, &box_defaults("round"));
    }
    if jv::is_true(f.get("labelOn")) {
        jv::set(out, "labelOn", json!(true));
        take(out, &box_defaults("label"));
        need(BOX_WALLS.contains(&jv::s(out, "labelWall")))?;
    }
    if jv::is_true(f.get("gripOn")) {
        jv::set(out, "gripOn", json!(true));
        take(out, &box_defaults("grip"));
        need(BOX_WALLS.contains(&jv::s(out, "gripWall")))?;
    }
    Ok(())
}

fn poly(loops: &[Vec<[f64; 2]>]) -> CrossSection {
    CrossSection::new(loops, FillRule::Positive)
}
fn extr(cs: &CrossSection, z0: f64, z1: f64) -> Manifold {
    Manifold::extrude(&cs.to_polygons(), z1 - z0, 0, 0.0, [1.0, 1.0]).translate([0.0, 0.0, z0])
}
fn cuboid(x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64) -> Manifold {
    Manifold::cube([x1 - x0, y1 - y0, z1 - z0], false).translate([x0, y0, z0])
}
fn circle_pts(r: f64, from: f64, sweep: f64, count: usize) -> Vec<[f64; 2]> {
    (0..count)
        .map(|i| {
            let a = from + sweep * i as f64 / count as f64;
            [r * js::cos(a), r * js::sin(a)]
        })
        .collect()
}
/// `openboxExtrasSolid(f, plain, { M, T, res, poly })`: the box's solid with its extras, from `plain` (the rectangle box as it always was; none
/// for a cup, built here). `res` = the part's Curves setting.
pub fn openbox_extras_solid(f: &Value, plain: Option<Manifold>, res: usize) -> Result<Manifold, &'static str> {
    const E3: f64 = 1e-3;
    let mut m = plain;
    let (height, wall) = (n(f, "height"), n(f, "wall"));
    if is_round(f) {
        let (rr, a) = (n(f, "boxD") / 2.0, n(f, "boxFlat") / 2.0);
        let mut outline = circle_pts(rr, 0.0, 2.0 * std::f64::consts::PI, res);
        if a > 0.0 {
            let b = js::atan(a / rr);
            let from = std::f64::consts::PI / 2.0 + 2.0 * b;
            let sweep = 2.0 * std::f64::consts::PI - 4.0 * b;
            let cnt = js::max(8.0, (res as f64 * sweep / (2.0 * std::f64::consts::PI)).ceil()) as usize;
            outline = vec![[a, rr], [-a, rr]];
            for i in 0..=cnt {
                let t = from + sweep * i as f64 / cnt as f64;
                outline.push([rr * js::cos(t), rr * js::sin(t)]);
            }
        }
        let z0 = if n(f, "bottom") > 0.0 { n(f, "bottom") } else { -E3 };
        let inner = circle_pts(rr - wall, 0.0, 2.0 * std::f64::consts::PI, res);
        m = Some(extr(&poly(&[outline]), 0.0, height).subtract(&extr(&poly(&[inner]), z0, height + E3)));
    }
    let mut m = m.ok_or("openbox: no plain box")?;
    if jv::is_true(f.get("gripOn")) {
        let (r, _) = notch_geometry(f);
        let w = n(f, "gripW") / 2.0;
        let low = height - n(f, "gripD");
        let cnt = js::max(4.0, js::round(res as f64 / 4.0)) as usize;
        let mut pts: Vec<[f64; 2]> = vec![[w, height + E3], [-w, height + E3]];
        for (cx, a0) in [(-w + r, std::f64::consts::PI), (w - r, 1.5 * std::f64::consts::PI)] {
            for i in 0..=cnt {
                let a = a0 + (std::f64::consts::PI / 2.0) * i as f64 / cnt as f64;
                let p = [cx + r * js::cos(a), low + r + r * js::sin(a)];
                let keep = pts.last().is_none_or(|q| js::hypot2(p[0] - q[0], p[1] - q[1]) > 1e-9);
                if keep {
                    pts.push(p);
                }
            }
        }
        let gw = jv::s(f, "gripWall");
        let at = wall_face(f, gw).at;
        let from = if is_round(f) { 0.0 } else { at - wall - E3 };
        let to = at + E3;
        let prism = Manifold::extrude(&poly(&[pts]).to_polygons(), to - from, 0, 0.0, [1.0, 1.0])
            .rotate(90.0, 0.0, 0.0)
            .translate([0.0, -from, 0.0]);
        m = m.subtract(&prism.rotate(0.0, 0.0, box_wall_turn(gw)));
    }
    if jv::is_true(f.get("labelOn")) {
        let g = label_geometry(f);
        let (at, z0) = (g.at, g.z0);
        let z1 = z0 + g.h;
        let x = g.w / 2.0;
        let mut frame = cuboid(-x, -at - g.d, z0, x, -at + E3, z1);
        frame = frame.subtract(&cuboid(-g.cw / 2.0, -at - g.cd, z0 + LABEL_SIDE, g.cw / 2.0, -at + 2.0 * E3, z1 + E3));
        frame = frame.subtract(&cuboid(-g.ww / 2.0, -at - g.d - E3, z0 + LABEL_SIDE + LABEL_LIP, g.ww / 2.0, -at - g.cd + E3, z1 + E3));
        m = m.add(&frame.rotate(0.0, 0.0, box_wall_turn(jv::s(f, "labelWall"))));
    }
    Ok(m)
}
