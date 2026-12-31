//! walk-hands.js (MW.1599): the maths of walking with other people in Walk: the arm, the legs, the pose between samples,
//! the hand at a door and the small `wk` a walker sends. Coordinates are the viewer's (Y up, plan = x, z).
//!
//! `handlePoint` and `motionOf` need `doorMotion` / `leafMatrix` of walk-doors.js, which are not in this tree yet: the
//! motion a door makes is passed in as a [`Motion`] (what `handleClosed` reads of it).

use std::collections::BTreeSet;

use serde_json::Value as J;

use crate::js::{max, min, round};
use crate::jsv::{get, num, sval};

/// A figure at eye height 1.6 m, in meters.
pub const BODY_EYE: f64 = 1.6;
pub const BODY_HEAD: f64 = 0.11;
pub const BODY_HIP: f64 = 0.88;
pub const BODY_SHOULDER: f64 = 1.38;
pub const BODY_SHOULDER_X: f64 = 0.23;
pub const BODY_HIP_X: f64 = 0.1;
pub const BODY_UPPER: f64 = 0.31;
pub const BODY_FORE: f64 = 0.34;
pub const ARM: f64 = BODY_UPPER + BODY_FORE;
pub const REACH_NEAR: f64 = 0.75;
pub const HANDLE_HIGH: f64 = 1.0;
pub const DELAY: f64 = 150.0;
pub const STALE: f64 = 3000.0;
pub const HEARTBEAT: f64 = 1000.0;
pub const SEND_EVERY: f64 = 120.0;
pub const SEND_USING: f64 = 60.0;
pub const REACH_TIME: f64 = 0.15;
pub const TRIED_HOLD: f64 = 0.25;
pub const BACK_TIME: f64 = 0.2;
pub const STRIDE: f64 = 0.7;
pub const SWING: f64 = 0.55;

type V = [f64; 3];

fn sub(a: &V, b: &V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: &V, b: &V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: &V, k: f64) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn len(a: &V) -> f64 {
    crate::js::hypot3(a[0], a[1], a[2])
}
fn unit(a: &V) -> V {
    let l = len(a);
    if l > 1e-9 { mul(a, 1.0 / l) } else { [0.0, -1.0, 0.0] }
}
fn mix(a: &V, b: &V, k: f64) -> V {
    [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k]
}

/// `armPose`'s answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arm {
    pub elbow: V,
    pub hand: V,
}

/// `armPose(shoulder, target, upper, fore, w, rest)`: the arm from `shoulder` toward `target`: the hand on it when it is
/// within `upper + fore`, else the arm straight at it. `w` (0…1) eases from `rest` (where the hand hangs) to the target.
pub fn arm_pose(shoulder: &V, target: Option<&V>, upper: f64, fore: f64, w: f64, rest: Option<&V>) -> Arm {
    let down = add(shoulder, &[0.0, -(upper + fore), 0.0]);
    let base = rest.copied().unwrap_or(down);
    let want = match target {
        Some(t) => mix(&base, t, max(0.0, min(1.0, w))),
        None => base,
    };
    let dir = unit(&sub(&want, shoulder));
    let d = max((upper - fore).abs() + 1e-6, min(upper + fore, len(&sub(&want, shoulder))));
    let hand = add(shoulder, &mul(&dir, d));
    let a = (upper * upper - fore * fore + d * d) / (2.0 * d);
    let h = max(0.0, upper * upper - a * a).sqrt();
    let mut off = sub(&[0.0, -1.0, 0.0], &mul(&dir, -dir[1]));
    if len(&off) < 1e-6 {
        off = sub(&[0.0, 0.0, 1.0], &mul(&dir, dir[2]));
    }
    Arm { elbow: add(&add(shoulder, &mul(&dir, a)), &mul(&unit(&off), h)), hand }
}

/// The state of `legSwing`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Legs {
    pub phase: f64,
    pub amp: f64,
    pub angle: f64,
}

/// `legSwing(state, moved, speed, dt)`: legs by distance covered; the swing fades out when the walker stands.
pub fn leg_swing(state: Option<Legs>, moved: f64, speed: f64, dt: f64) -> Legs {
    let mut s = state.unwrap_or_default();
    let walking = speed > 0.05;
    let two_pi = std::f64::consts::PI * 2.0;
    if walking {
        s.phase = (s.phase + max(0.0, min(2.0, moved)) * std::f64::consts::PI / STRIDE) % two_pi;
    }
    let to = if walking { SWING } else { 0.0 };
    s.amp += (to - s.amp) * (1.0 - (-max(0.0, dt) / 0.12).exp());
    if !walking && s.amp < 0.005 {
        s.amp = 0.0;
        s.phase = 0.0;
    }
    s.angle = s.phase.sin() * s.amp;
    s
}

fn turn(a: f64, b: f64, k: f64) -> f64 {
    let two_pi = std::f64::consts::PI * 2.0;
    let mut d = (b - a) % two_pi;
    if d > std::f64::consts::PI {
        d -= two_pi;
    }
    if d < -std::f64::consts::PI {
        d += two_pi;
    }
    a + d * k
}

/// What a walker is using: a door's key, the point on it, the state and the arm's weight.
#[derive(Clone, Debug, PartialEq)]
pub struct Use {
    pub d: f64,
    pub p: V,
    pub st: String,
    pub w: f64,
}

/// One sample of a walker: time (ms), feet, heading, speed, eye height, and what it is using.
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub t: f64,
    pub f: V,
    pub h: f64,
    pub s: f64,
    pub e: f64,
    pub u: Option<Use>,
}

/// `sampleAt(samples, t)`: the pose at time `t` between the two samples round it, the ends held. None for no samples.
pub fn sample_at(samples: &[Sample], t: f64) -> Option<Sample> {
    let n = samples.len();
    let first = samples.first()?;
    let last = samples.last()?;
    if t <= first.t {
        return Some(first.clone());
    }
    if t >= last.t {
        return Some(last.clone());
    }
    let mut i = n.saturating_sub(2);
    while i > 0 && samples.get(i).is_some_and(|s| s.t > t) {
        i -= 1;
    }
    let (a, b) = (samples.get(i)?, samples.get(i + 1)?);
    let k = if b.t > a.t { (t - a.t) / (b.t - a.t) } else { 1.0 };
    let u = match (&a.u, &b.u) {
        (Some(ua), Some(ub)) => Some(Use { p: mix(&ua.p, &ub.p, k), w: ua.w + (ub.w - ua.w) * k, ..ub.clone() }),
        (Some(ua), None) => Some(Use { w: ua.w * (1.0 - k), ..ua.clone() }),
        (None, Some(ub)) => Some(Use { w: ub.w * k, ..ub.clone() }),
        (None, None) => None,
    };
    Some(Sample { t, f: mix(&a.f, &b.f, k), h: turn(a.h, b.h, k), s: a.s + (b.s - a.s) * k, e: a.e + (b.e - a.e) * k, u })
}

/// A door as walk-hands reads it: `walk-doors.js`'s record (the part used here).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Door {
    pub key: f64,
    pub cx: f64,
    pub cz: f64,
    pub ux: f64,
    pub uz: f64,
    pub len: f64,
    pub thick: f64,
    pub y0: f64,
    /// `door.s`: the state (`p` the opening 0…1, `want` whether it is being opened), when it has one
    pub s: Option<DoorState>,
}

/// `door.s`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DoorState {
    pub p: f64,
    pub want: bool,
}

fn left(d: &Door) -> [f64; 2] {
    [d.uz, -d.ux]
}

/// `sideOf(door, x, z)`: which face of the door (x, z) is on: +1 = its left, −1 = its right.
pub fn side_of(door: &Door, x: f64, z: f64) -> f64 {
    let n = left(door);
    if (x - door.cx) * n[0] + (z - door.cz) * n[1] >= 0.0 { 1.0 } else { -1.0 }
}
/// `alongOf(door, x, z)`: where (x, z) is along the door's width.
pub fn along_of(door: &Door, x: f64, z: f64) -> f64 {
    (x - door.cx) * door.ux + (z - door.cz) * door.uz
}
/// `acrossOf(door, x, z)`: how far (x, z) is across the door (positive on its left).
pub fn across_of(door: &Door, x: f64, z: f64) -> f64 {
    let n = left(door);
    (x - door.cx) * n[0] + (z - door.cz) * n[1]
}

/// `handleOnMesh(door, vertices, side)`: handle hardware found in the door's own triangles (flat `x, y, z, …`).
pub fn handle_on_mesh(door: &Door, vertices: &[f64], side: f64) -> Option<V> {
    let n = left(door);
    let h = door.len / 2.0;
    let mut hit: Vec<V> = Vec::new();
    for c in vertices.as_chunks::<3>().0 {
        let (x, y, z) = (c[0], c[1], c[2]);
        let up = y - door.y0;
        if up < 0.8 || up > 1.2 {
            continue;
        }
        let u = (x - door.cx) * door.ux + (z - door.cz) * door.uz;
        let v = ((x - door.cx) * n[0] + (z - door.cz) * n[1]) * side;
        if u.abs() > h - 0.02 || v <= 0.005 {
            continue;
        }
        hit.push([u, v, up]);
    }
    if hit.len() < 3 {
        return None;
    }
    let range = |k: usize| hit.iter().fold([f64::INFINITY, f64::NEG_INFINITY], |r, p| [min(r[0], p[k]), max(r[1], p[k])]);
    let [u0, u1] = range(0);
    let [y0, y1] = range(2);
    let v1 = range(1)[1];
    let mu = (u0 + u1) / 2.0;
    if u1 - u0 > 0.3 || y1 - y0 > 0.3 || h - mu.abs() > 0.3 {
        return None;
    }
    let my = (y0 + y1) / 2.0;
    Some([door.cx + door.ux * mu + n[0] * side * v1, door.y0 + my, door.cz + door.uz * mu + n[1] * side * v1])
}

/// What `handleClosed` reads of `doorMotion`'s answer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Motion {
    /// a swing door: where the first leaf's hinge is (`leaves[0].hx`, `hz`); None if the door has no leaf
    Swing(Option<[f64; 2]>),
    Double,
    /// a sliding door: the way it moves (`slide.dx`, `dz`)
    Slide([f64; 2]),
    Fade,
}

/// `handleClosed`'s answer: the point on the shut door and the leaf it rides on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Closed {
    pub point: V,
    pub leaf: usize,
}

/// JS `Math.sign(x) || fallback`.
fn sign_or(x: f64, fallback: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        fallback
    }
}

/// `handleClosed(door, motion, side, along, hw)`: the point on the shut door the hand goes to. `along` = where the walker is
/// along the width.
pub fn handle_closed(door: &Door, motion: &Motion, side: f64, along: f64, hw: Option<&V>) -> Closed {
    let h = door.len / 2.0;
    let inset = min(0.08, door.len / 6.0);
    let n = left(door);
    let mut u = h - inset;
    let mut leaf = 0usize;
    match motion {
        Motion::Swing(Some(hinge)) => {
            let e = sign_or(along_of(door, hinge[0], hinge[1]), -1.0);
            u = -e * (h - inset);
        }
        Motion::Double => {
            leaf = usize::from(along > 0.0);
            u = if leaf == 1 { inset * 0.75 } else { -inset * 0.75 };
        }
        Motion::Slide(d) => u = -sign_or(d[0] * door.ux + d[1] * door.uz, 1.0) * (h - inset),
        _ => {}
    }
    if let Some(hw) = hw {
        if matches!(motion, Motion::Double) {
            leaf = usize::from(along_of(door, hw[0], hw[2]) > 0.0);
        }
        return Closed { point: *hw, leaf };
    }
    let v = side * (min(door.thick / 2.0, 0.1) + 0.03);
    Closed { point: [door.cx + door.ux * u + n[0] * v, door.y0 + HANDLE_HIGH, door.cz + door.uz * u + n[1] * v], leaf }
}

/// A walker's hand at a door.
#[derive(Clone, Debug, PartialEq)]
pub struct Hand {
    pub key: Option<f64>,
    pub st: Option<&'static str>,
    pub w: f64,
    pub t: f64,
    pub side: f64,
    pub along: f64,
    pub locked: bool,
    pub done: BTreeSet<u64>,
}

/// `createHand()`.
pub fn create_hand() -> Hand {
    Hand { key: None, st: None, w: 0.0, t: 0.0, side: 1.0, along: 0.0, locked: false, done: BTreeSet::new() }
}

/// `useDoor(hand, door, x, z, locked)`: start reaching for the door; false when there is nothing to take hold of or the hand
/// is already busy with it.
pub fn use_door(hand: &mut Hand, door: &Door, x: f64, z: f64, locked: bool) -> bool {
    if !locked && door.s.map_or(0.0, |s| s.p) >= 1.0 {
        return false;
    }
    if hand.key == Some(door.key) && hand.st.is_some_and(|s| s != "back") {
        return false;
    }
    hand.key = Some(door.key);
    hand.st = Some("reach");
    hand.t = 0.0;
    hand.locked = locked;
    hand.side = side_of(door, x, z);
    hand.along = along_of(door, x, z);
    if hand.w >= 1.0 {
        hand.w = 0.0;
    }
    hand.done.insert(cc_io_ifc::model::id_key(door.key));
    true
}

/// `stepHand(hand, dt, door, x, z)`: one frame (`door` = the record of `hand.key`, None: gone). True while the arm is out.
pub fn step_hand(hand: &mut Hand, dt: f64, door: Option<&Door>, x: f64, z: f64) -> bool {
    let Some(st) = hand.st else { return false };
    hand.t += dt;
    let past = door.is_some_and(|d| across_of(d, x, z) * hand.side < -0.1);
    let gone = door.is_none_or(|d| crate::js::hypot3(x - d.cx, z - d.cz, 0.0) > 2.2);
    match st {
        "reach" => {
            hand.w = min(1.0, hand.w + dt / REACH_TIME);
            if gone || (!hand.locked && past) {
                hand.st = Some("back");
            } else if hand.w >= 1.0 {
                hand.st = Some(if hand.locked { "tried" } else { "hold" });
                hand.t = 0.0;
            }
        }
        "hold" => {
            let s = door.and_then(|d| d.s);
            if gone || past || s.is_none_or(|s| s.p >= 1.0 || (!s.want && hand.t > 0.3)) {
                hand.st = Some("back");
            }
        }
        "tried" => {
            if gone || hand.t >= TRIED_HOLD {
                hand.st = Some("back");
            }
        }
        _ => {
            hand.w -= dt / BACK_TIME;
            if hand.w <= 0.0 {
                hand.w = 0.0;
                hand.st = None;
                hand.key = None;
            }
        }
    }
    hand.st.is_some()
}

fn fin(v: Option<&J>) -> bool {
    matches!(v, Some(J::Number(n)) if n.as_f64().is_some_and(f64::is_finite))
}
fn r3(v: f64) -> f64 {
    round(v * 1000.0) / 1000.0
}
/// `p3(p)`: an array of three finite numbers, each rounded to 1/1000.
fn p3(p: Option<&J>) -> Option<V> {
    match p {
        Some(J::Array(a)) if a.len() == 3 && a.iter().all(|x| fin(Some(x))) => {
            let g = |i: usize| a.get(i).and_then(J::as_f64).map_or(f64::NAN, r3);
            Some([g(0), g(1), g(2)])
        }
        _ => None,
    }
}

/// `wkBody`'s answer (the `wk` a walker sends).
#[derive(Clone, Debug, PartialEq)]
pub struct Wk {
    pub k: f64,
    pub f: Option<V>,
    pub h: f64,
    pub s: f64,
    pub e: f64,
    pub u: Option<WkUse>,
}

/// What a walker is using, as sent.
#[derive(Clone, Debug, PartialEq)]
pub struct WkUse {
    pub d: f64,
    pub p: V,
    pub st: String,
    pub w: f64,
}

/// `wkBody({ k, feet, yaw, speed, eye, use })`. `feet` and `use.point` are the person's arrays (checked: three finite numbers).
pub fn wk_body(k: f64, feet: Option<&J>, yaw: f64, speed: f64, eye: f64, used: Option<(&J, &str, f64, f64)>) -> Wk {
    let u = used.and_then(|(point, st, key, w)| p3(Some(point)).map(|p| WkUse { d: key, p, st: st.to_string(), w: r3(w) }));
    Wk { k, f: p3(feet), h: r3(yaw), s: r3(speed), e: r3(eye), u }
}

/// `readWk(w)`: someone else's `wk` (it comes over the network) → the same shape, or None.
pub fn read_wk(w: &J) -> Option<Wk> {
    if !matches!(w, J::Object(_)) {
        return None;
    }
    let f = p3(get(w, "f"))?;
    let (h, e) = (get(w, "h"), get(w, "e"));
    if !fin(h) || !fin(e) {
        return None;
    }
    let e = num(e);
    if !(e > 0.2 && e < 10.0) {
        return None;
    }
    let mut u = None;
    if let Some(wu @ J::Object(_)) = get(w, "u")
        && let Some(p) = p3(get(wu, "p"))
    {
        let st = sval(get(wu, "st"));
        let st = if ["reach", "hold", "tried", "back"].contains(&st.as_str()) { st } else { "reach".to_string() };
        let d = num(get(wu, "d"));
        u = Some(WkUse {
            d: if d.is_nan() || d == 0.0 { 0.0 } else { d },
            p,
            st,
            w: if fin(get(wu, "w")) { max(0.0, min(1.0, num(get(wu, "w")))) } else { 1.0 },
        });
    }
    Some(Wk {
        k: if fin(get(w, "k")) { num(get(w, "k")) } else { 0.0 },
        f: Some(f),
        h: num(h),
        s: if fin(get(w, "s")) { max(0.0, min(50.0, num(get(w, "s")))) } else { 0.0 },
        e,
        u,
    })
}
