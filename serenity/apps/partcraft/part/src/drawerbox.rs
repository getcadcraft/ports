//! drawerbox.js (0.16 MW.1596, 0.17.0): the Printed hardware kind Drawer box, DOM-free: a box open at the front with a drawer on rails, front styles
//! and pulls. Millimetres, 64-bit. The tables, which numbers Properties lists, the derived sizes, the refusals and the reader of a file's drawer box.
//! The solid (drawerbox-mesh.js) needs the Manifold kernel and the English text table `DRAWER_EN` is UI words: neither is ported here.

use crate::js;
use crate::jv;
use serde_json::{Value, json};
use std::f64::consts::SQRT_2;

/// `DRAWER_RAILS`.
pub const DRAWER_RAILS: [&str; 2] = ["under", "sides"];
/// `DRAWER_FRONTS`.
pub const DRAWER_FRONTS: [&str; 3] = ["flat", "bevel", "frame"];
/// `DRAWER_PULLS`.
pub const DRAWER_PULLS: [&str; 6] = ["none", "knob", "bar", "bow", "cup", "notch"];
/// `DRAWER_SHOWS`.
pub const DRAWER_SHOWS: [&str; 4] = ["both", "box", "drawer", "inplace"];
/// `RAIL_MIN`, `RAIL_MAX`.
pub const RAIL_MIN: f64 = 2.0;
pub const RAIL_MAX: f64 = 10.0;
/// `SKIN`: mm of wall left behind a groove.
pub const SKIN: f64 = 0.8;
/// `STOP_CATCH`.
pub const STOP_CATCH: f64 = 0.3;
pub const BAR_T: f64 = 5.0;
pub const BAR_H: f64 = 6.0;
pub const BOW_T: f64 = 4.0;
pub const BOW_H: f64 = 6.0;
pub const BRIDGE_MAX: f64 = 60.0;
pub const CUP_SKIN: f64 = 1.2;
pub const FIELD_SKIN: f64 = 0.8;
/// `DRAWER_NUMBERS` (and `DRAWER_FIELDS`).
pub const DRAWER_NUMBERS: [&str; 24] = [
    "length",
    "width",
    "height",
    "wall",
    "bottom",
    "topT",
    "radius",
    "clearance",
    "drWall",
    "drFloor",
    "railW",
    "frontT",
    "overlap",
    "bevelW",
    "frameW",
    "frameD",
    "pullZ",
    "knobD",
    "pullLen",
    "pullClear",
    "cupW",
    "cupDepth",
    "notchW",
    "notchD",
];
const E: f64 = 1e-9;

/// `DRAWER_DEFAULTS`.
pub fn drawer_defaults() -> Value {
    json!({"op": "new", "length": 80, "width": 90, "height": 45, "wall": 2, "bottom": 2, "topT": 2, "radius": 3, "clearance": 0.2, "drWall": 4, "drFloor": 4,
        "rails": "under", "railW": 4, "drStop": true, "frontStyle": "flat", "frontT": 3, "overlap": 2, "bevelW": 1.5, "frameW": 6, "frameD": 1,
        "pull": "knob", "pullZ": 0, "knobD": 12, "pullLen": 40, "pullClear": 12, "cupW": 30, "cupDepth": 4, "notchW": 25, "notchD": 10, "dbShow": "both", "gap": 10})
}
fn f(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn r6(v: f64) -> f64 {
    js::prec_num(v, 6)
}
fn pos(v: f64) -> bool {
    v.is_finite() && v > 0.0
}
fn nn(v: f64) -> bool {
    v.is_finite() && v >= 0.0
}
fn is_in(v: &Value, k: &str, list: &[&str]) -> bool {
    jv::as_str(v.get(k)).is_some_and(|s| list.contains(&s))
}
fn is_s(v: &Value, k: &str, s: &str) -> bool {
    jv::is_str(v.get(k), s)
}

/// `drawerShows(f, k)`: whether Properties lists a drawer box number now.
pub fn drawer_shows(v: &Value, k: &str) -> bool {
    let pull = |l: &[&str]| l.iter().any(|s| is_s(v, "pull", s));
    match k {
        "bevelW" => is_s(v, "frontStyle", "bevel"),
        "frameW" | "frameD" => is_s(v, "frontStyle", "frame"),
        "pullZ" => pull(&["knob", "bar", "bow", "cup"]),
        "knobD" => pull(&["knob"]),
        "pullLen" | "pullClear" => pull(&["bar", "bow"]),
        "cupW" | "cupDepth" => pull(&["cup"]),
        "notchW" | "notchD" => pull(&["notch"]),
        _ => true,
    }
}

/// `knobShape(f)`: the knob tilted 45 degrees up and out.
#[derive(Clone, Copy, Debug)]
pub struct KnobShape {
    pub rh: f64,
    pub rn: f64,
    pub ln: f64,
    pub ht: f64,
    pub root: f64,
    pub lo: f64,
    pub hi: f64,
    pub reach: f64,
}
impl KnobShape {
    pub fn to_json(self) -> Value {
        jv::obj(vec![
            ("rh", jv::num(self.rh)),
            ("rn", jv::num(self.rn)),
            ("ln", jv::num(self.ln)),
            ("ht", jv::num(self.ht)),
            ("root", jv::num(self.root)),
            ("lo", jv::num(self.lo)),
            ("hi", jv::num(self.hi)),
            ("reach", jv::num(self.reach)),
        ])
    }
}
pub fn knob_shape(v: &Value) -> KnobShape {
    let kd = f(v, "knobD");
    let (rh, rn, ln) = (kd / 2.0, kd * 0.28, kd * 0.55);
    let ht = js::max(3.0, kd * 0.3);
    let root = rn + 0.2;
    let c = std::f64::consts::FRAC_1_SQRT_2;
    KnobShape {
        rh,
        rn,
        ln,
        ht,
        root,
        lo: js::min((-root - rn) * c, ln * c - rh * c),
        hi: (ln + ht) * c + rh * c,
        reach: (ln + ht) * c + rh * c,
    }
}

/// The front plate, the tray, the rails and the stops of `drawerGeometry`.
#[derive(Clone, Debug)]
pub struct DrawerGeom {
    pub c: f64,
    pub w: f64,
    pub d: f64,
    pub h: f64,
    pub in_w: f64,
    pub in_h: f64,
    pub in_d: f64,
    pub inset: bool,
    /// y0, y1, x, z0, z1
    pub front: [f64; 5],
    /// x, z0, z1, y0, y1, h, len
    pub tray: [f64; 7],
    /// h, depthGroove, depthNotch, y0, y1, xs (under: +-tray.x/2), z (sides)
    pub rail: [f64; 5],
    pub rail_xs: Option<[f64; 2]>,
    pub rail_z: Option<f64>,
    /// s, bh, ya, yb, travel
    pub stop: Option<[f64; 5]>,
    pub field_depth: f64,
    pub face_y: f64,
    pub front_h: f64,
}
impl DrawerGeom {
    pub fn to_json(&self) -> Value {
        let front = jv::obj(vec![
            ("y0", jv::num(self.front[0])),
            ("y1", jv::num(self.front[1])),
            ("x", jv::num(self.front[2])),
            ("z0", jv::num(self.front[3])),
            ("z1", jv::num(self.front[4])),
        ]);
        let t = &self.tray;
        let tray = jv::obj(vec![
            ("x", jv::num(t[0])),
            ("z0", jv::num(t[1])),
            ("z1", jv::num(t[2])),
            ("y0", jv::num(t[3])),
            ("y1", jv::num(t[4])),
            ("h", jv::num(t[5])),
            ("len", jv::num(t[6])),
        ]);
        let r = &self.rail;
        let rail = jv::obj(vec![
            ("h", jv::num(r[0])),
            ("depthGroove", jv::num(r[1])),
            ("depthNotch", jv::num(r[2])),
            ("y0", jv::num(r[3])),
            ("y1", jv::num(r[4])),
            ("xs", self.rail_xs.map_or(Value::Null, |x| jv::nums(&x))),
            ("z", self.rail_z.map_or(Value::Null, jv::num)),
        ]);
        let stop = self.stop.map_or(Value::Null, |s| {
            jv::obj(vec![
                ("s", jv::num(s[0])),
                ("bh", jv::num(s[1])),
                ("ya", jv::num(s[2])),
                ("yb", jv::num(s[3])),
                ("travel", jv::num(s[4])),
            ])
        });
        jv::obj(vec![
            ("c", jv::num(self.c)),
            ("W", jv::num(self.w)),
            ("D", jv::num(self.d)),
            ("H", jv::num(self.h)),
            ("inW", jv::num(self.in_w)),
            ("inH", jv::num(self.in_h)),
            ("inD", jv::num(self.in_d)),
            ("inset", Value::Bool(self.inset)),
            ("front", front),
            ("tray", tray),
            ("rail", rail),
            ("stop", stop),
            ("fieldDepth", jv::num(self.field_depth)),
            ("faceY", jv::num(self.face_y)),
            ("frontH", jv::num(self.front_h)),
        ])
    }
}

/// `drawerGeometry(f)`: every derived size (mm).
pub fn drawer_geometry(v: &Value) -> DrawerGeom {
    let c = f(v, "clearance");
    let (w, d, h) = (f(v, "length"), f(v, "width"), f(v, "height"));
    let (wall, bottom, top_t, frame_t, overlap) = (f(v, "wall"), f(v, "bottom"), f(v, "topT"), f(v, "frontT"), f(v, "overlap"));
    let in_w = w - 2.0 * wall;
    let in_h = h - bottom - top_t;
    let in_d = d - wall;
    let inset = !(overlap > 0.0);
    let rh = f(v, "railW") / 2.0;
    let depth_groove = rh + c * (SQRT_2 - 1.0);
    let bh = c * SQRT_2 + STOP_CATCH;
    let stop_on = jv::truthy(v.get("drStop"));
    let depth_notch = if stop_on { depth_groove + bh } else { depth_groove };
    let front = [
        if inset { -d / 2.0 } else { -d / 2.0 - c - frame_t },
        if inset { -d / 2.0 + frame_t } else { -d / 2.0 - c },
        if inset { in_w / 2.0 - c } else { in_w / 2.0 + overlap },
        bottom + c,
        if inset { h - top_t - c } else { h - top_t + overlap },
    ];
    let tx = in_w / 2.0 - c;
    let (tz0, tz1, ty0, ty1) = (bottom + c, h - top_t - c, front[1], d / 2.0 - wall - c);
    let tray = [tx, tz0, tz1, ty0, ty1, tz1 - tz0, ty1 - ty0];
    let under = is_s(v, "rails", "under");
    let rail = [rh, depth_groove, depth_notch, front[1] + c, d / 2.0 - wall];
    let rail_xs = if under { Some([-tx / 2.0, tx / 2.0]) } else { None };
    let rail_z = if is_s(v, "rails", "sides") { Some(tz0 + tray[5] / 2.0) } else { None };
    let s = bh + 0.6;
    let (ya, yb) = (rail[3] + s + 1.0, ty1 - s - 2.0);
    let stop = if stop_on { Some([s, bh, ya, yb, yb - ya]) } else { None };
    let field = if is_s(v, "frontStyle", "frame") { f(v, "frameD") } else { 0.0 };
    DrawerGeom {
        c,
        w,
        d,
        h,
        in_w,
        in_h,
        in_d,
        inset,
        front,
        tray,
        rail,
        rail_xs,
        rail_z,
        stop,
        field_depth: field,
        face_y: front[0] + field,
        front_h: front[4] - front[3],
    }
}

/// `pullRoom(f, g)`: the drawer's front face area a pull sits on: `[half width, z0, z1]`.
pub fn pull_room(v: &Value, g: &DrawerGeom) -> [f64; 3] {
    let inner = if is_s(v, "frontStyle", "frame") {
        f(v, "frameW")
    } else if is_s(v, "frontStyle", "bevel") {
        js::min(f(v, "bevelW"), f(v, "frontT"))
    } else {
        0.0
    };
    [g.front[2] - inner, g.front[3] + inner, g.front[4] - inner]
}

/// `pullPlace(f, g)`: the pull's place, as `{ root, lo, hi, half, out, height?, span? }` (null for no pull).
pub fn pull_place(v: &Value, g: &DrawerGeom) -> Value {
    let room = pull_room(v, g);
    let pz = jv::as_num(v.get("pullZ")).filter(|x| *x != 0.0 && !x.is_nan()).unwrap_or(0.0);
    let mid = (room[1] + room[2]) / 2.0 + pz;
    if is_s(v, "pull", "knob") {
        let k = knob_shape(v);
        let root = mid - (k.lo + k.hi) / 2.0;
        return jv::obj(vec![
            ("root", jv::num(root)),
            ("lo", jv::num(root + k.lo)),
            ("hi", jv::num(root + k.hi)),
            ("half", jv::num(k.rh)),
            ("out", jv::num(k.reach)),
        ]);
    }
    if is_s(v, "pull", "bar") || is_s(v, "pull", "bow") {
        let bow = is_s(v, "pull", "bow");
        let hb = if bow { BOW_H } else { BAR_H };
        let out = f(v, "pullClear") + if bow { BOW_T } else { BAR_T };
        let root = mid - (out + hb) / 2.0;
        let pl = f(v, "pullLen");
        return jv::obj(vec![
            ("root", jv::num(root)),
            ("lo", jv::num(root)),
            ("hi", jv::num(root + out + hb)),
            ("half", jv::num(pl / 2.0)),
            ("out", jv::num(out)),
            ("height", jv::num(hb)),
            ("span", jv::num(if bow { 0.0 } else { pl - 2.0 * BAR_T })),
        ]);
    }
    if is_s(v, "pull", "cup") {
        let r = f(v, "cupW") / 2.0;
        let root = mid + r / 2.0;
        return jv::obj(vec![
            ("root", jv::num(root)),
            ("lo", jv::num(root - r)),
            ("hi", jv::num(root)),
            ("half", jv::num(r)),
            ("out", jv::num(-f(v, "cupDepth"))),
        ]);
    }
    if is_s(v, "pull", "notch") {
        return jv::obj(vec![
            ("root", jv::num(g.front[4])),
            ("lo", jv::num(g.front[4] - f(v, "notchD"))),
            ("hi", jv::num(g.front[4])),
            ("half", jv::num(f(v, "notchW") / 2.0)),
            ("out", jv::num(0.0)),
        ]);
    }
    Value::Null
}

fn up2(x: f64) -> f64 {
    (x * 100.0).ceil() / 100.0
}
fn fix2(x: f64) -> f64 {
    js::to_fixed(x, 2).parse::<f64>().unwrap_or(f64::NAN)
}
fn pv(k: &'static str, vars: Value) -> Option<(&'static str, Value)> {
    Some((k, vars))
}
fn pk(k: &'static str) -> Option<(&'static str, Value)> {
    Some((k, Value::Null))
}
fn n6(x: f64) -> Value {
    jv::num(r6(x))
}

/// `drawerProblem(f)`: the message key and its values when the drawer box cannot be made, else none.
pub fn drawer_problem(v: &Value) -> Option<(&'static str, Value)> {
    let bad_enum = !is_in(v, "rails", &DRAWER_RAILS)
        || !is_in(v, "frontStyle", &DRAWER_FRONTS)
        || !is_in(v, "pull", &DRAWER_PULLS)
        || !is_in(v, "dbShow", &DRAWER_SHOWS);
    if bad_enum {
        return pk("hardware.err.kind");
    }
    let (clearance, radius, overlap, gap, rail_w) = (f(v, "clearance"), f(v, "radius"), f(v, "overlap"), f(v, "gap"), f(v, "railW"));
    let all = pos(f(v, "length"))
        && pos(f(v, "width"))
        && pos(f(v, "height"))
        && pos(f(v, "wall"))
        && pos(f(v, "bottom"))
        && pos(f(v, "topT"))
        && pos(f(v, "drWall"))
        && pos(f(v, "drFloor"))
        && pos(f(v, "frontT"))
        && nn(clearance)
        && nn(radius)
        && nn(overlap)
        && nn(gap)
        && f(v, "pullZ").is_finite();
    if !all {
        return pk("hardware.err.positive");
    }
    if !(rail_w >= RAIL_MIN - E && rail_w <= RAIL_MAX + E) {
        return pv("hardware.err.drawerbox_rail", json!({"w": n6(rail_w), "min": RAIL_MIN, "max": RAIL_MAX}));
    }
    if clearance < 0.05 - E {
        return pv("hardware.err.drawerbox_clearance", json!({"min": 0.05}));
    }
    if overlap > 20.0 + E {
        return pv("hardware.err.drawerbox_overlap", json!({"max": 20}));
    }
    let g = drawer_geometry(v);
    let (dr_wall, dr_floor, wall, bottom, top_t) = (f(v, "drWall"), f(v, "drFloor"), f(v, "wall"), f(v, "bottom"), f(v, "topT"));
    if !(g.tray[0] > dr_wall + 0.5 && g.tray[5] > dr_floor + 2.0 && g.tray[6] > 2.0 * dr_wall + 2.0) {
        return pk("hardware.err.drawerbox_small");
    }
    if radius > 0.0 {
        let check = |a: f64, b: f64| {
            if radius <= js::min(a, b) { true } else { js::hypot2(js::max(0.0, radius - a), js::max(0.0, radius - b)) <= radius - 0.4 }
        };
        if radius > js::min(f(v, "length"), f(v, "height")) / 2.0 || !check(wall, bottom) || !check(wall, top_t) {
            return pv("hardware.err.drawerbox_radius", json!({"r": n6(radius)}));
        }
    }
    if overlap > 0.0 && !g.inset && overlap < 0.2 {
        return pk("hardware.err.drawerbox_overlap_small");
    }
    let need = g.rail[2] + SKIN;
    if is_s(v, "rails", "under") {
        if dr_floor < need - E {
            return pv("hardware.err.drawerbox_floor", json!({"w": n6(rail_w), "need": n6(up2(need)), "has": n6(dr_floor)}));
        }
        let groove = rail_w + 2.0 * g.c * SQRT_2;
        if g.tray[0] < groove + 1.0 - E {
            let m = js::max(0.0, ((g.tray[0] - 1.0 - 2.0 * g.c * SQRT_2) * 10.0).floor() / 10.0);
            return pv("hardware.err.drawerbox_rail_wide", json!({"w": n6(rail_w), "max": n6(m)}));
        }
    } else {
        if dr_wall < need - E {
            return pv("hardware.err.drawerbox_drwall", json!({"w": n6(rail_w), "need": n6(up2(need)), "has": n6(dr_wall)}));
        }
        let half = g.rail[0] + g.c * SQRT_2;
        if half + SKIN > g.tray[5] / 2.0 + E {
            return pv(
                "hardware.err.drawerbox_rail_high",
                json!({"w": n6(rail_w), "need": n6(up2(2.0 * (half + SKIN))), "has": n6(g.tray[5])}),
            );
        }
    }
    if let Some(s) = g.stop {
        if is_stop_on(v) && s[4] < 2.0 * s[0] + 2.0 {
            return pk("hardware.err.drawerbox_stop_short");
        }
    }
    let front_t = f(v, "frontT");
    if is_s(v, "frontStyle", "bevel") {
        let bw = f(v, "bevelW");
        if !pos(bw) {
            return pk("hardware.err.positive");
        }
        if bw > front_t - 0.4 + E {
            return pv("hardware.err.drawerbox_bevel", json!({"max": n6(js::max(0.0, front_t - 0.4))}));
        }
    }
    if is_s(v, "frontStyle", "frame") {
        let (fw, fd) = (f(v, "frameW"), f(v, "frameD"));
        if !(pos(fw) && pos(fd)) {
            return pk("hardware.err.positive");
        }
        if fd > front_t - FIELD_SKIN + E {
            return pv("hardware.err.drawerbox_field_deep", json!({"max": n6(js::max(0.0, front_t - FIELD_SKIN))}));
        }
        let lim = js::min(2.0 * g.front[2], g.front_h);
        if 2.0 * fw + 2.0 * fd + 2.0 > lim + E {
            let m = js::max(0.0, ((lim - 2.0 * fd - 2.0) * 5.0).floor() / 10.0);
            return pv("hardware.err.drawerbox_frame_wide", json!({"max": n6(m)}));
        }
    }
    if is_s(v, "pull", "none") {
        return None;
    }
    if is_s(v, "pull", "notch") {
        let (nw, nd) = (f(v, "notchW"), f(v, "notchD"));
        if !(pos(nw) && pos(nd)) {
            return pk("hardware.err.positive");
        }
        let wmax = 2.0 * g.tray[0] - 2.0 * dr_wall - 1.0;
        if nw > wmax + E {
            return pv("hardware.err.drawerbox_notch_wide", json!({"max": n6(js::max(0.0, wmax))}));
        }
        let max = g.front[4] - g.tray[1] - dr_floor - 1.0;
        if nd > max + E {
            return pv("hardware.err.drawerbox_notch_deep", json!({"max": n6(js::max(0.0, max))}));
        }
        return None;
    }
    if is_s(v, "pull", "knob") && !(pos(f(v, "knobD")) && f(v, "knobD") >= 6.0) {
        return pv("hardware.err.drawerbox_knob_small", json!({"min": 6}));
    }
    if is_s(v, "pull", "bar") || is_s(v, "pull", "bow") {
        let (pl, pc) = (f(v, "pullLen"), f(v, "pullClear"));
        if !(pos(pl) && pos(pc)) {
            return pk("hardware.err.positive");
        }
        let bar = is_s(v, "pull", "bar");
        let t = if bar { BAR_T } else { BOW_T };
        if pc < 6.0 - E {
            return pv("hardware.err.drawerbox_fingers", json!({"min": 6}));
        }
        if pl < 2.0 * t + 10.0 - E {
            return pv("hardware.err.drawerbox_pull_short", json!({"min": n6(2.0 * t + 10.0)}));
        }
        if bar && pl - 2.0 * BAR_T > BRIDGE_MAX + E {
            return pv("hardware.err.drawerbox_bar_long", json!({"max": n6(BRIDGE_MAX + 2.0 * BAR_T)}));
        }
        if !bar && pc + BOW_T >= pl / 2.0 - E {
            return pv("hardware.err.drawerbox_bow_deep", json!({"max": n6(js::max(0.0, pl / 2.0 - BOW_T - 0.5))}));
        }
    }
    if is_s(v, "pull", "cup") {
        let (cw, cd) = (f(v, "cupW"), f(v, "cupDepth"));
        if !(pos(cw) && pos(cd)) {
            return pk("hardware.err.positive");
        }
        let need_t = cd + CUP_SKIN + g.field_depth;
        if front_t < need_t - E {
            return pv("hardware.err.drawerbox_cup_thin", json!({"has": n6(front_t), "need": n6(need_t), "depth": n6(cd)}));
        }
        if cw / 2.0 < cd + 2.0 - E {
            return pv("hardware.err.drawerbox_cup_small", json!({"min": n6(2.0 * cd + 4.0)}));
        }
    }
    let p = pull_place(v, &g);
    let room = pull_room(v, &g);
    let pf = |k: &str| jv::n(&p, k);
    let (half, lo, hi) = (pf("half"), pf("lo"), pf("hi"));
    if half > room[0] + E {
        return pv("hardware.err.drawerbox_pull_wide", json!({"need": n6(2.0 * half), "max": n6(js::max(0.0, 2.0 * room[0]))}));
    }
    if lo < room[1] - E || hi > room[2] + E {
        return pv(
            "hardware.err.drawerbox_pull_high",
            json!({"need": n6(fix2(hi - lo)), "lo": n6(fix2(lo)), "hi": n6(fix2(hi)), "min": n6(fix2(room[1])), "max": n6(fix2(room[2]))}),
        );
    }
    None
}
fn is_stop_on(v: &Value) -> bool {
    jv::truthy(v.get("drStop"))
}

/// `readDrawer(f, out, need, num)`: read a file's drawer box into `out` (untrusted input). `num(v)` = a finite size in range; `None` where the JS's
/// `need(ok)` throws.
pub fn read_drawer(v: &Value, out: &mut Value, num: &dyn Fn(Option<&Value>) -> bool) -> Option<()> {
    let need = |ok: bool| ok.then_some(());
    for k in DRAWER_NUMBERS {
        if k == "pullZ" {
            need(v.get(k).is_none() || jv::finite(v.get(k)).is_some_and(|x| x.abs() <= 1e6))?;
        } else {
            need(v.get(k).is_none() || num(v.get(k)))?;
        }
    }
    need(v.get("drStop").is_none() || matches!(v.get("drStop"), Some(Value::Bool(_))))?;
    for (k, list) in
        [("rails", &DRAWER_RAILS[..]), ("frontStyle", &DRAWER_FRONTS[..]), ("pull", &DRAWER_PULLS[..]), ("dbShow", &DRAWER_SHOWS[..])]
    {
        need(v.get(k).is_none() || is_in(v, k, list))?;
    }
    let d = drawer_defaults();
    for k in DRAWER_NUMBERS.iter().copied().chain(["drStop", "rails", "frontStyle", "pull", "dbShow"]) {
        jv::set(out, k, v.get(k).cloned().unwrap_or_else(|| d[k].clone()));
    }
    Some(())
}
/// `usesDrawerbox(part)`: an older PartCraft does not know the kind.
pub fn uses_drawerbox(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(|x| jv::is_str(x.get("type"), "hardware") && jv::is_str(x.get("kind"), "drawerbox"))
}
