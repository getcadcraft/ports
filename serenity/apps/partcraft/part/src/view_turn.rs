//! view-turn.js (0.14 MW.185, 0.17.0): how PartCraft's 3D view turns: the stored choices, the turning maths and the sets of mouse
//! buttons. No DOM. Quaternions are `[x, y, z, w]`; screen axes are x right, y up, z towards the viewer.
//!
//! The choices (`cleanView`, `mouseMap`, `describe`, `padStep`) are JSON, as the app stores them in its settings.

use crate::{js, jv};
use serde_json::Value;

type V3 = [f64; 3];
type Q = [f64; 4];

pub const SETS: [&str; 7] = ["partcraft", "right", "middle", "both", "click", "own", "touchpad"];
pub const ACTIONS: [&str; 4] = ["orbit", "pan", "zoom", "none"];
pub const STEPS: [f64; 7] = [0.0, 5.0, 10.0, 15.0, 30.0, 45.0, 90.0];
pub const ROLL_STEPS: [f64; 6] = [5.0, 10.0, 15.0, 30.0, 45.0, 90.0];
pub const SPEED_MIN: f64 = 0.25;
pub const SPEED_MAX: f64 = 4.0;
/// `LEVEL_KEY`: Shift and Alt, held while turning freely, keep the view level.
pub const LEVEL_KEY: (bool, bool) = (true, true);
pub const PAD_COUNT: usize = 3;
pub const PAD_WITHIN: f64 = 2000.0;
pub const SWIPE_GAP: f64 = 150.0;
pub const MOUSE_STEP: f64 = 50.0;
/// The rim of the virtual ball, as fractions of half the view's smaller side: turning inside the first, rolling outside the second.
pub const RIM_FROM: f64 = 0.65;
pub const RIM_TO: f64 = 0.85;

/// `levelKey(ev)`: the keys of LEVEL_KEY are down and no Ctrl or Meta (None = no event).
pub fn level_key(ev: Option<(bool, bool, bool, bool)>) -> bool {
    ev.is_some_and(|(shift, alt, ctrl, meta)| shift == LEVEL_KEY.0 && alt == LEVEL_KEY.1 && !ctrl && !meta)
}

/// `VIEW_DEFAULTS`.
pub fn view_defaults() -> Value {
    jv::obj(vec![
        ("turnStyle", "upright".into()),
        ("turnSpeed", jv::unum(1)),
        ("panSpeed", jv::unum(1)),
        ("zoomSpeed", jv::unum(1)),
        ("mouseSet", "partcraft".into()),
        ("ownButtons", jv::obj(vec![("left", "orbit".into()), ("middle", "pan".into()), ("right", "pan".into())])),
        ("touchTwo", "pan".into()),
        ("turnStep", jv::unum(15)),
        ("rollStep", jv::unum(15)),
        ("aboutSel", Value::Bool(false)),
        ("fineStep", jv::unum(1)),
        ("autoPad", Value::Bool(false)),
    ])
}

fn in_list(v: Option<&Value>, list: &[f64]) -> bool {
    jv::as_num(v).is_some_and(|x| list.contains(&x))
}

/// `cleanView(v, base)`: the view choices of a stored object, anything missing or wrong taken from `base` (`VIEW_DEFAULTS`).
pub fn clean_view(v: Option<&Value>, base: &Value) -> Value {
    let o = v.filter(|v| jv::truthy(Some(v)) && jv::is_obj_like(Some(v))).cloned().unwrap_or_else(|| jv::obj(vec![]));
    let speed = |k: &str| match jv::finite(o.get(k)) {
        Some(x) => jv::num(js::min(SPEED_MAX, js::max(SPEED_MIN, x))),
        None => base.get(k).cloned().unwrap_or(Value::Null),
    };
    let own = o.get("ownButtons").filter(|b| jv::truthy(Some(b)) && jv::is_obj_like(Some(b))).cloned().unwrap_or_else(|| jv::obj(vec![]));
    let act = |k: &str| match own.get(k).and_then(Value::as_str).filter(|a| ACTIONS.contains(a)) {
        Some(a) => Value::String(a.into()),
        None => base.get("ownButtons").and_then(|b| b.get(k)).cloned().unwrap_or(Value::Null),
    };
    let pick = |k: &str, ok: &dyn Fn(&Value) -> bool| match o.get(k).filter(|x| ok(x)) {
        Some(x) => x.clone(),
        None => base.get(k).cloned().unwrap_or(Value::Null),
    };
    let one_of = |list: &'static [&'static str]| move |x: &Value| x.as_str().is_some_and(|s| list.contains(&s));
    let boolean = |x: &Value| x.is_boolean();
    let fine = |x: &Value| jv::as_num(Some(x)).is_some_and(|n| (0.1..=5.0).contains(&n));
    jv::obj(vec![
        ("turnStyle", pick("turnStyle", &one_of(&["free", "upright"]))),
        ("turnSpeed", speed("turnSpeed")),
        ("panSpeed", speed("panSpeed")),
        ("zoomSpeed", speed("zoomSpeed")),
        ("mouseSet", pick("mouseSet", &one_of(&SETS))),
        ("ownButtons", jv::obj(vec![("left", act("left")), ("middle", act("middle")), ("right", act("right"))])),
        ("touchTwo", pick("touchTwo", &one_of(&["turn", "pan"]))),
        ("turnStep", pick("turnStep", &|x| in_list(Some(x), &STEPS))),
        ("rollStep", pick("rollStep", &|x| in_list(Some(x), &ROLL_STEPS))),
        ("aboutSel", pick("aboutSel", &boolean)),
        ("fineStep", pick("fineStep", &fine)),
        ("autoPad", pick("autoPad", &boolean)),
    ])
}

fn buttons(l: &str, m: &str, r: &str) -> Value {
    jv::obj(vec![("left", l.into()), ("middle", m.into()), ("right", r.into())])
}
fn word<'a>(o: &'a Value, k: &str) -> &'a str {
    o.get(k).and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("none")
}

/// `mouseMap(prefs, profileOrbit3d, orbitButton)`: `{ orbit3d { left, middle, right }, chords { 'middle+right': action ... }, middleClick,
/// shiftPan, pad }`, the same shape as the mouse profile's orbit3d with chords and clicks added.
pub fn mouse_map(prefs: Option<&Value>, profile_orbit3d: Option<&Value>, orbit_button: &str) -> Value {
    let set = prefs.and_then(|p| p.get("mouseSet")).and_then(Value::as_str).filter(|s| SETS.contains(s)).unwrap_or("partcraft");
    // (orbit3d, chords, middleClick, shiftPan)
    let (orbit3d, chords, middle_click, shift_pan): (Value, Vec<(&str, &str)>, Option<&str>, Option<&str>) = match set {
        "own" => (prefs.and_then(|p| p.get("ownButtons")).cloned().unwrap_or(Value::Null), vec![], None, None),
        "right" => (buttons("none", "pan", "orbit"), vec![], None, None),
        "middle" => (buttons("none", "orbit", "pan"), vec![], None, Some("middle")),
        "both" => (buttons("none", "pan", "pan"), vec![("middle+right", "orbit"), ("left+middle", "pan")], None, None),
        "click" => (buttons("none", "pan", "orbit"), vec![], Some("center"), None),
        _ => match profile_orbit3d.filter(|p| jv::truthy(Some(p))) {
            Some(p) => (p.clone(), vec![], None, None),
            None if orbit_button == "middle" => (buttons("none", "orbit", "pan"), vec![], None, Some("middle")),
            None => (buttons("orbit", "pan", "pan"), vec![], None, None),
        },
    };
    let o = if jv::truthy(Some(&orbit3d)) { orbit3d } else { jv::obj(vec![]) };
    let mut ch = jv::obj(vec![]);
    for (k, a) in chords {
        jv::set(&mut ch, k, (*a).into());
    }
    jv::obj(vec![
        ("orbit3d", buttons(word(&o, "left"), word(&o, "middle"), word(&o, "right"))),
        ("chords", ch),
        ("middleClick", middle_click.unwrap_or("none").into()),
        ("shiftPan", shift_pan.map_or(Value::Null, Into::into)),
        ("pad", Value::Bool(set == "touchpad")),
    ])
}

/// `chordAction(map, buttons)`: the action for the buttons held (`PointerEvent.buttons`: left 1, right 2, middle 4): a chord of the set,
/// else the single button's; several without a chord, the first.
pub fn chord_action(map: &Value, buttons: i32) -> String {
    let held: Vec<&str> =
        [("left", 1), ("middle", 4), ("right", 2)].iter().filter(|(_, bit)| buttons & bit != 0).map(|(n, _)| *n).collect();
    let Some(first) = held.first() else { return "none".into() };
    if held.len() > 1
        && let Some(hit) = map.get("chords").and_then(|c| c.get(held.join("+"))).and_then(Value::as_str).filter(|s| !s.is_empty())
    {
        return hit.into();
    }
    map.get("orbit3d").and_then(|o| o.get(*first)).and_then(Value::as_str).filter(|s| !s.is_empty()).unwrap_or("none").into()
}

/// `describe(map)`: `{ turn: [parts], pan: [parts], zoom: [parts], middleClick }`; the words are the app's.
pub fn describe(map: &Value) -> Value {
    let (mut turn, mut pan, mut zoom): (Vec<String>, Vec<String>, Vec<String>) = (vec![], vec![], vec!["wheel".into()]);
    let slot = |a: &str| match a {
        "orbit" => Some(0),
        "pan" => Some(1),
        "zoom" => Some(2),
        _ => None,
    };
    let put = |at: usize, s: String, t: &mut Vec<String>, p: &mut Vec<String>, z: &mut Vec<String>| match at {
        0 => t.push(s),
        1 => p.push(s),
        _ => z.push(s),
    };
    for b in ["left", "middle", "right"] {
        if let Some(at) = map.get("orbit3d").and_then(|o| o.get(b)).and_then(Value::as_str).and_then(slot) {
            put(at, b.into(), &mut turn, &mut pan, &mut zoom);
        }
    }
    if let Some(sp) = map.get("shiftPan").filter(|s| jv::truthy(Some(s))) {
        pan.push(format!("shift+{}", js::str_of(Some(sp))));
    }
    if jv::truthy(map.get("pad")) {
        turn.push("swipe".into());
        pan.push("shift+swipe".into());
        zoom = vec!["pinch".into()];
    }
    if let Some(c) = map.get("chords").and_then(Value::as_object) {
        for (name, a) in c {
            if let Some(at) = a.as_str().and_then(slot) {
                put(at, name.clone(), &mut turn, &mut pan, &mut zoom);
            }
        }
    }
    let mut out = jv::obj(vec![("turn", jv::strs(&turn)), ("pan", jv::strs(&pan)), ("zoom", jv::strs(&zoom))]);
    if let Some(m) = map.get("middleClick") {
        jv::set(&mut out, "middleClick", m.clone());
    }
    out
}

fn num_of(v: Option<&Value>) -> f64 {
    jv::as_num(v).or_else(|| v.and_then(jv::nonfinite)).unwrap_or(f64::NAN)
}

/// `padStart()`: the state of the touchpad-or-mouse rule before anything was seen.
pub fn pad_start() -> Value {
    jv::obj(vec![
        ("on", Value::Bool(false)),
        ("want", Value::Bool(false)),
        ("times", Value::Array(vec![])),
        ("padAt", jv::num(f64::NEG_INFINITY)),
    ])
}

/// `mouseWheelLike(e)`: a wheel event that is clearly a mouse wheel: lines or pages, or one large whole step straight up or down.
pub fn mouse_wheel_like(e: &Value) -> bool {
    if !jv::strict_eq(e.get("deltaMode"), Some(&jv::unum(0))) {
        return true;
    }
    let dy = jv::as_num(e.get("deltaY"));
    jv::strict_eq(e.get("deltaX"), Some(&jv::unum(0))) && dy.is_some_and(|y| js::is_integer(y) && js::abs(y) >= MOUSE_STEP)
}

/// `padStep(state, ev)`: the switch rule. `ev` is `{ type: 'wheel', t (ms), down, pad, deltaX, deltaY, deltaMode }` | `{ type: 'middle', t,
/// down }` | `{ type: 'up', t, down }`. The next state, plus `mouse` when the event was a mouse's. `on` changes only while nothing is down.
pub fn pad_step(state: &Value, ev: &Value) -> Value {
    let mut want = jv::truthy(state.get("want"));
    let mut times: Vec<f64> = jv::arr(state.get("times")).iter().map(|x| num_of(Some(x))).collect();
    let mut pad_at = num_of(state.get("padAt"));
    let mut mouse = false;
    let t = num_of(ev.get("t"));
    let kind = ev.get("type").and_then(Value::as_str);
    let moved = |k: &str| jv::as_num(ev.get(k)).is_some_and(|x| x != 0.0 && !x.is_nan());
    if kind == Some("middle") {
        mouse = true;
    } else if kind == Some("wheel") && (moved("deltaX") || moved("deltaY")) {
        if mouse_wheel_like(ev) {
            if jv::strict_eq(ev.get("deltaMode"), Some(&jv::unum(0))) && t - pad_at < SWIPE_GAP {
                pad_at = t;
            } else {
                mouse = true;
            }
        } else if jv::truthy(ev.get("pad")) {
            pad_at = t;
            times.retain(|x| t - x <= PAD_WITHIN);
            times.push(t);
            if times.len() > PAD_COUNT {
                times.drain(0..times.len() - PAD_COUNT);
            }
            if times.len() >= PAD_COUNT {
                want = true;
            }
        }
    }
    if mouse {
        want = false;
        times.clear();
        pad_at = f64::NEG_INFINITY;
    }
    let on = if jv::truthy(ev.get("down")) { state.get("on").cloned().unwrap_or(Value::Null) } else { Value::Bool(want) };
    jv::obj(vec![
        ("on", on),
        ("want", Value::Bool(want)),
        ("times", jv::nums(&times)),
        ("padAt", jv::num(pad_at)),
        ("mouse", Value::Bool(mouse)),
    ])
}

fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = js::min(1.0, js::max(0.0, (x - a) / (b - a)));
    t * t * (3.0 - 2.0 * t)
}

/// `dragTurn(prev, next, size, speed)`: free turning: one pointer step, a rotation vector in screen axes (the length is the angle in
/// radians, applied to the model). `size` is `(w, h)`.
pub fn drag_turn(prev: [f64; 2], next: [f64; 2], size: (f64, f64), speed: f64) -> V3 {
    let (w_, h_) = size;
    let r_ball = js::max(1.0, js::min(w_, h_) / 2.0);
    let h = js::max(1.0, h_);
    let a = [prev[0] - w_ / 2.0, h_ / 2.0 - prev[1]];
    let b = [next[0] - w_ / 2.0, h_ / 2.0 - next[1]];
    let (mut dx, mut dy, mut roll) = (b[0] - a[0], b[1] - a[1], 0.0);
    let (mx, my) = ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
    let r = js::hypot2(mx, my);
    let w = smooth(RIM_FROM, RIM_TO, r / r_ball);
    if w > 0.0 {
        let (tx, ty) = (-my / r, mx / r);
        let along = dx * tx + dy * ty;
        dx -= w * along * tx;
        dy -= w * along * ty;
        roll = w * js::atan2(a[0] * b[1] - a[1] * b[0], a[0] * b[0] + a[1] * b[1]);
    }
    let k = 2.0 * std::f64::consts::PI / h * speed;
    [-dy * k, dx * k, roll * speed]
}

/// `qFromVector(v)`: the quaternion of a rotation vector.
pub fn q_from_vector(v: V3) -> Q {
    let a = js::hypot3(v[0], v[1], v[2]);
    if a < 1e-15 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let s = js::sin(a / 2.0) / a;
    [v[0] * s, v[1] * s, v[2] * s, js::cos(a / 2.0)]
}

/// `qMul(p, q)`: p after q (q is applied first), normalised.
pub fn q_mul(p: Q, q: Q) -> Q {
    let [ax, ay, az, aw] = p;
    let [bx, by, bz, bw] = q;
    let r = [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ];
    let l = js::hypot(&r);
    [r[0] / l, r[1] / l, r[2] / l, r[3] / l]
}

/// `qRotate(q, v)`.
pub fn q_rotate(q: Q, v: V3) -> V3 {
    let [x, y, z, w] = q;
    let (tx, ty, tz) = (2.0 * (y * v[2] - z * v[1]), 2.0 * (z * v[0] - x * v[2]), 2.0 * (x * v[1] - y * v[0]));
    [v[0] + w * tx + y * tz - z * ty, v[1] + w * ty + z * tx - x * tz, v[2] + w * tz + x * ty - y * tx]
}

/// `snapAngle(a, stepDeg)`: `a` (radians) to the nearest multiple of the step; step 0 = as it is.
pub fn snap_angle(a: f64, step_deg: f64) -> f64 {
    if !(step_deg > 0.0) {
        return a;
    }
    let s = step_deg * std::f64::consts::PI / 180.0;
    js::round(a / s) * s
}

/// `qSnap(q, stepDeg)`: the turn `q` with its angle snapped to the step, about the same axis.
pub fn q_snap(q: Q, step_deg: f64) -> Q {
    if !(step_deg > 0.0) {
        return q;
    }
    let sign = if q[3] < 0.0 { -1.0 } else { 1.0 };
    let v = [q[0] * sign, q[1] * sign, q[2] * sign];
    let s = js::hypot3(v[0], v[1], v[2]);
    if s < 1e-15 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let a = snap_angle(2.0 * js::atan2(s, q[3] * sign), step_deg);
    q_from_vector([v[0] / s * a, v[1] / s * a, v[2] / s * a])
}

fn unit(v: V3) -> V3 {
    let l = js::hypot3(v[0], v[1], v[2]);
    [v[0] / l, v[1] / l, v[2] / l]
}
fn flat(v: V3, d: V3) -> V3 {
    let k = v[0] * d[0] + v[1] * d[1] + v[2] * d[2];
    [v[0] - k * d[0], v[1] - k * d[1], v[2] - k * d[2]]
}

/// `rollUp(dir, up, deg)`: the screen's up after rolling the picture by `deg` about the line of sight; positive = the picture turns
/// clockwise. `dir` is from the eye towards the model.
pub fn roll_up(dir: V3, up: V3, deg: f64) -> V3 {
    let d = unit(dir);
    let u = unit(flat(up, d));
    let r = [d[1] * u[2] - d[2] * u[1], d[2] * u[0] - d[0] * u[2], d[0] * u[1] - d[1] * u[0]];
    let a = deg * std::f64::consts::PI / 180.0;
    let (c, s) = (js::cos(a), js::sin(a));
    unit([u[0] * c - r[0] * s, u[1] * c - r[1] * s, u[2] * c - r[2] * s])
}

/// `levelUp(dir, modelUp)`: upright: the model's up (+Y) seen square to the line of sight, or None when looking straight down or up
/// along it (within 0.86 degrees).
pub fn level_up(dir: V3, model_up: V3) -> Option<V3> {
    let d = unit(dir);
    let u = flat(unit(model_up), d);
    if js::hypot3(u[0], u[1], u[2]) < 0.015 { None } else { Some(unit(u)) }
}

/// A camera for [`hold_shift`]: its position and its unit `right` and `up`.
#[derive(Clone, Copy, Debug)]
pub struct Cam {
    pub pos: V3,
    pub right: V3,
    pub up: V3,
}

/// `holdShift(P, c0, c1)`: orthographic view turning about a point `p` that is not the view's target: the camera moved from `c0` to `c1`
/// turning about its own target; the world vector to move it by so that the point stays where it was on screen.
pub fn hold_shift(p: V3, c0: &Cam, c1: &Cam) -> V3 {
    let loc = |c: &Cam| {
        let d = [p[0] - c.pos[0], p[1] - c.pos[1], p[2] - c.pos[2]];
        [d[0] * c.right[0] + d[1] * c.right[1] + d[2] * c.right[2], d[0] * c.up[0] + d[1] * c.up[1] + d[2] * c.up[2]]
    };
    let (a, b) = (loc(c0), loc(c1));
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    [c1.right[0] * dx + c1.up[0] * dy, c1.right[1] * dx + c1.up[1] * dy, c1.right[2] * dx + c1.up[2] * dy]
}
