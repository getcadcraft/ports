//! fanplate.js (0.17.0): three kinds of Printed hardware (DOM-free): a fan mount cut into a face, a fan blank (the space a fan takes) and a monitor
//! plate. Tables, defaults, the fan and plate sizes, the closed-form volumes and the refusals. The solids are `fanplate-mesh.js`. Millimetres.

use crate::js;
use crate::jv;
use serde_json::{Value, json};

/// `FAN_FRAMES`: frame size, screw spacing, screw clearance hole, air opening.
pub const FAN_FRAMES: [(f64, f64, f64, f64); 8] = [
    (40.0, 32.0, 3.4, 37.0),
    (50.0, 40.0, 4.3, 47.0),
    (60.0, 50.0, 4.3, 57.0),
    (70.0, 60.0, 4.3, 67.0),
    (80.0, 71.5, 4.3, 76.0),
    (92.0, 82.5, 4.3, 87.0),
    (120.0, 105.0, 4.3, 115.0),
    (140.0, 124.5, 4.3, 134.0),
];
pub const FAN_GRILLES: [&str; 4] = ["round", "rings", "bars", "hex"];
pub const PLATE_SQUARES: [&str; 3] = ["75", "100", "both"];
pub const FANPLATE_KINDS: [&str; 3] = ["fanmount", "fanblank", "monitorplate"];
pub const MONITOR_HOLE: f64 = 4.5;
pub const GUARD_MAX: f64 = 6.0;

/// `FAN_SIZES`.
pub fn fan_sizes_list() -> Vec<f64> {
    FAN_FRAMES.iter().map(|r| r.0).collect()
}
/// `FANPLATE_DEFAULTS[kind]`.
pub fn fanplate_defaults(kind: &str) -> Option<Value> {
    Some(match kind {
        "fanmount" => {
            json!({"op": "cut", "frame": 80, "fanPitch": 0, "holeD": 0, "openD": 0, "grille": "round", "rib": 1.6, "air": 5, "cell": 8, "guard": 0, "depth": 0})
        }
        "fanblank" => json!({"op": "new", "frame": 80, "fanPitch": 0, "holeD": 0, "openD": 0, "height": 25}),
        "monitorplate" => {
            json!({"op": "new", "length": 120, "width": 120, "thick": 5, "radius": 5, "holeD": MONITOR_HOLE, "squares": "both"})
        }
        _ => return None,
    })
}
/// `FANPLATE_FIELDS[kind]`.
pub fn fanplate_fields(kind: &str) -> Option<Vec<&'static str>> {
    Some(match kind {
        "fanmount" => vec!["fanPitch", "holeD", "openD", "rib", "air", "cell", "guard", "depth", "wall"],
        "fanblank" => vec!["height", "fanPitch", "holeD", "openD"],
        "monitorplate" => vec!["length", "width", "thick", "radius", "holeD", "wall"],
        _ => return None,
    })
}

fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn nv(x: f64) -> Value {
    jv::num(x)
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

/// `fanplateShows(f, k)`: whether Properties lists a fan mount field now.
pub fn fanplate_shows(f: &Value, k: &str) -> bool {
    if jv::s(f, "kind") != "fanmount" {
        return true;
    }
    let grille = jv::s(f, "grille");
    match k {
        "rib" => grille != "round" || n(f, "guard") > 0.0,
        "air" => grille == "rings" || grille == "bars",
        "cell" => grille == "hex",
        _ => true,
    }
}

/// A fan's sizes (mm).
#[derive(Clone, Copy, Debug)]
pub struct FanSizes {
    pub size: f64,
    pub spacing: f64,
    pub hole: f64,
    pub open: f64,
}
impl FanSizes {
    fn pairs(&self) -> Vec<(&'static str, Value)> {
        vec![("size", nv(self.size)), ("spacing", nv(self.spacing)), ("hole", nv(self.hole)), ("open", nv(self.open))]
    }
}
/// `fanSizes(f)`: the table's sizes or the typed spacing, hole and opening; none for a frame size the table lacks.
pub fn fan_sizes(f: &Value) -> Option<FanSizes> {
    let frame = n(f, "frame");
    let row = FAN_FRAMES.iter().find(|r| r.0 == frame)?;
    let pick = |typed: f64, table: f64| if typed > 0.0 { typed } else { table };
    Some(FanSizes {
        size: frame,
        spacing: pick(n(f, "fanPitch"), row.1),
        hole: pick(n(f, "holeD"), row.2),
        open: pick(n(f, "openD"), row.3),
    })
}
/// `fanHoles(s)`: the four screw hole centres.
pub fn fan_holes(s: f64) -> Vec<[f64; 2]> {
    [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]].iter().map(|[a, b]| [a * s / 2.0, b * s / 2.0]).collect()
}
/// The fan blank's own shape numbers (`fanblankGeometry(f)`), none for a frame size the table lacks.
#[derive(Clone, Copy, Debug)]
pub struct BlankGeom {
    pub s: FanSizes,
    pub corner: f64,
    pub hub: f64,
    pub recess: f64,
}
pub fn fanblank_geometry(f: &Value) -> Option<BlankGeom> {
    let s = fan_sizes(f)?;
    Some(BlankGeom { s, corner: js::max(0.0, (s.size - s.spacing) / 2.0), hub: 0.4 * s.size, recess: js::min(5.0, n(f, "height") / 2.0) })
}
impl BlankGeom {
    pub fn to_json(&self) -> Value {
        let mut o = jv::obj(self.s.pairs());
        jv::set(&mut o, "corner", nv(self.corner));
        jv::set(&mut o, "hub", nv(self.hub));
        jv::set(&mut o, "recess", nv(self.recess));
        o
    }
}
/// `fanblankFacts(f)`: the geometry and the closed-form volume (mm³).
pub fn fanblank_facts(f: &Value) -> Option<Value> {
    let g = fanblank_geometry(f)?;
    let h = n(f, "height");
    let pi = std::f64::consts::PI;
    let volume = (g.s.size * g.s.size - (4.0 - pi) * g.corner * g.corner) * h
        - pi * g.s.hole * g.s.hole * h
        - pi / 4.0 * (g.s.open * g.s.open - g.hub * g.hub) * g.recess;
    let mut o = g.to_json();
    jv::set(&mut o, "volume", nv(volume));
    Some(o)
}
/// `plateHole(f)`.
pub fn plate_hole(f: &Value) -> f64 {
    if n(f, "holeD") > 0.0 { n(f, "holeD") } else { MONITOR_HOLE }
}
/// `plateSquares(f)`: the squares (side, mm) a monitor plate is drilled for.
pub fn plate_squares(f: &Value) -> Vec<f64> {
    if jv::s(f, "squares") == "both" {
        return vec![75.0, 100.0];
    }
    // `Number(f.squares)`
    vec![match f.get("squares") {
        Some(Value::String(t)) => {
            let t = t.trim();
            if t.is_empty() { 0.0 } else { t.parse::<f64>().unwrap_or(f64::NAN) }
        }
        Some(x) => x.as_f64().unwrap_or(f64::NAN),
        None => f64::NAN,
    }]
}
/// `plateHoles(f)`: the hole centres, the smaller square first.
pub fn plate_holes(f: &Value) -> Vec<[f64; 2]> {
    plate_squares(f).into_iter().flat_map(fan_holes).collect()
}
/// `monitorFacts(f)`: the holes, the hole size and the closed-form volume (mm³).
pub fn monitor_facts(f: &Value) -> Value {
    let holes = plate_holes(f);
    let d = plate_hole(f);
    let pi = std::f64::consts::PI;
    let volume = (n(f, "length") * n(f, "width") - (4.0 - pi) * n(f, "radius") * n(f, "radius") - holes.len() as f64 * pi / 4.0 * d * d)
        * n(f, "thick");
    json!({"holes": holes.iter().map(|p| json!([nv(p[0]), nv(p[1])])).collect::<Vec<_>>(), "hole": nv(d), "volume": nv(volume)})
}

/// `fanplateProblem(f, pos, nn)`: `[message key, values]` when the sizes cannot be made, else none.
pub fn fanplate_problem(f: &Value) -> Option<Value> {
    if jv::s(f, "kind") == "monitorplate" {
        return plate_problem(f);
    }
    let Some(s) = fan_sizes(f) else { return pair("hardware.err.fan_frame", None) };
    if !(nn(n(f, "fanPitch")) && nn(n(f, "holeD")) && nn(n(f, "openD"))) {
        return pair("hardware.err.positive", None);
    }
    let wall = n(f, "wall");
    if s.spacing + s.hole > s.size + 1e-9 {
        return pair("hardware.err.fan_spacing_wide", Some(json!({"max": r6(js::max(s.size - s.hole, 0.0)), "size": s.size})));
    }
    if s.spacing < s.hole + wall - 1e-9 {
        return pair("hardware.err.fan_spacing_small", Some(json!({"min": r6(s.hole + wall)})));
    }
    if s.open > s.size + 1e-9 {
        return pair("hardware.err.fan_open_big", Some(json!({"max": s.size})));
    }
    let room = 2.0 * (s.spacing * std::f64::consts::FRAC_1_SQRT_2 - s.hole / 2.0 - wall);
    if s.open > room + 1e-9 {
        return pair("hardware.err.fan_open_holes", Some(json!({"max": r6(js::max(room, 0.0))})));
    }
    let op = jv::s(f, "op");
    if jv::s(f, "kind") == "fanblank" {
        if op == "cut" {
            return pair("hardware.err.blank_cut", None);
        }
        if !pos(n(f, "height")) {
            return pair("hardware.err.positive", None);
        }
        if s.open < 0.4 * s.size + 2.0 {
            return pair("hardware.err.blank_open", Some(json!({"min": r6(0.4 * s.size + 2.0)})));
        }
        return None;
    }
    if op != "cut" {
        return pair("hardware.err.fan_cut", None);
    }
    if !FAN_GRILLES.contains(&jv::s(f, "grille")) {
        return pair("hardware.err.kind", None);
    }
    if !(pos(n(f, "rib")) && pos(n(f, "air")) && pos(n(f, "cell")) && nn(n(f, "depth"))) {
        return pair("hardware.err.positive", None);
    }
    let guard = n(f, "guard");
    if !(js::is_integer(guard) && guard >= 0.0 && guard <= GUARD_MAX) {
        return pair("hardware.err.fan_guard", Some(json!({"max": GUARD_MAX})));
    }
    None
}

fn plate_problem(f: &Value) -> Option<Value> {
    if !PLATE_SQUARES.contains(&jv::s(f, "squares")) {
        return pair("hardware.err.kind", None);
    }
    if jv::s(f, "op") == "cut" {
        return pair("hardware.err.plate_cut", None);
    }
    let (length, width, radius, wall) = (n(f, "length"), n(f, "width"), n(f, "radius"), n(f, "wall"));
    if !(pos(length) && pos(width) && pos(n(f, "thick")) && nn(radius) && nn(n(f, "holeD"))) {
        return pair("hardware.err.positive", None);
    }
    let d = plate_hole(f);
    let max = js::min(length, width) / 2.0;
    if radius > max + 1e-9 {
        return pair("hardware.err.plate_radius", Some(json!({"max": r6(max)})));
    }
    for s in plate_squares(f) {
        let need = s + d + 2.0 * wall;
        if need > js::min(length, width) + 1e-9 {
            return pair("hardware.err.plate_room", Some(json!({"square": s, "need": r6(need)})));
        }
        let (cx, cy, h) = (length / 2.0 - radius, width / 2.0 - radius, s / 2.0);
        if h > cx && h > cy && js::hypot2(h - cx, h - cy) + d / 2.0 + wall > radius + 1e-9 {
            return pair("hardware.err.plate_corner", Some(json!({"square": s})));
        }
    }
    if jv::s(f, "squares") == "both" && d + wall > 12.5 * std::f64::consts::SQRT_2 + 1e-9 {
        return pair("hardware.err.plate_hole_big", Some(json!({"max": r6(js::max(12.5 * std::f64::consts::SQRT_2 - wall, 0.0))})));
    }
    None
}
