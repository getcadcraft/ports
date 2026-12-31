//! walk-drive-model.js (BimCraft 0.17.0, MW.1600): driving a vehicle in Walk. The maths, with no DOM and no three.js.
//!
//! Viewer coordinates, metres: y up, plan = x, z. Heading `h` as in Walk: forward = (-sin h, -cos h), right = (cos h, -sin h). A
//! vehicle's state is kept at the middle of its REAR axle: `State { x, z, y (floor under the rear axle), yf (floor under the front
//! axle), h, v (m/s, negative = reversing), steer (radians, positive = to the right), turn (wheel roll, radians) }`. In the vehicle's
//! own measures `u` runs forward from the rear axle and `w` to the right.
//!
//! `dims_of`, `create_state`, `step`, `driver_seat`, `exit_spot`, `vehicle_gap`, `point_of`, `advance`, `keep_transform`, `moved_from`,
//! and what a driver sends in presence (`pose_body`, `read_pose`, `dr_body`, `read_dr`).
//!
//! One difference from the JavaScript: a `dt` that would take more than a million sixtieths of a second is stopped there (the JavaScript
//! would loop for as long as the number is big).

use serde_json::Value as J;

use crate::js;
use crate::jsv::{self, jnum, jobj, jstr};

pub struct Drive {
    pub accel: f64,
    pub brake: f64,
    pub coast: f64,
    pub fwd: f64,
    pub fast: f64,
    pub back: f64,
    pub steer_max: f64,
    pub steer_rate: f64,
    pub steer_back: f64,
    pub climb: f64,
    pub step: f64,
    pub person: f64,
    pub stop_short: f64,
    pub inset: f64,
    pub bumper: f64,
    pub out_at: f64,
    pub eye: f64,
}

const PI: f64 = std::f64::consts::PI;
pub const DRIVE: Drive = Drive {
    accel: 2.0,
    brake: 6.0,
    coast: 1.2,
    fwd: 5.0,
    fast: 10.0,
    back: 2.0,
    steer_max: 32.0 * PI / 180.0,
    steer_rate: 60.0 * PI / 180.0,
    steer_back: 90.0 * PI / 180.0,
    climb: 0.2,
    step: 0.15,
    person: 0.5,
    stop_short: 0.05,
    inset: 0.35,
    bumper: 0.45,
    out_at: 0.5,
    eye: 1.2,
};

/// `forward(h)`.
pub fn forward(h: f64) -> [f64; 2] {
    [-h.sin(), -h.cos()]
}
/// `right(h)`.
pub fn right(h: f64) -> [f64; 2] {
    [h.cos(), -h.sin()]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dims {
    pub l: f64,
    pub w: f64,
    pub h: f64,
    pub wb: f64,
    pub wr: f64,
    pub rear: f64,
    pub front: f64,
}

/// `dimsOf({ L, W, H = 1.5, wb = L * 0.6, wr })`: the vehicle's measures (the wheelbase 0.6 of the length, the wheel radius from the height).
pub fn dims_of(l: f64, w: f64, h: Option<f64>, wb: Option<f64>, wr: Option<f64>) -> Dims {
    let h = h.unwrap_or(1.5);
    let wb = wb.unwrap_or(l * 0.6);
    let wr = wr.unwrap_or_else(|| 0.45_f64.min(0.2_f64.max(h * 0.23)));
    let rear = (l - wb) / 2.0;
    Dims { l, w, h, wb, wr, rear, front: wb + rear }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    pub x: f64,
    pub z: f64,
    pub y: f64,
    pub yf: f64,
    pub h: f64,
    pub v: f64,
    pub steer: f64,
    pub turn: f64,
}

impl State {
    pub fn to_json(&self) -> J {
        jobj(vec![
            ("x", jnum(self.x)),
            ("z", jnum(self.z)),
            ("y", jnum(self.y)),
            ("yf", jnum(self.yf)),
            ("h", jnum(self.h)),
            ("v", jnum(self.v)),
            ("steer", jnum(self.steer)),
            ("turn", jnum(self.turn)),
        ])
    }
}

/// `createState({ x, z, y, yf = y, h, v, steer, turn })`: every field 0 unless given; `yf` follows `y`.
pub fn create_state(
    x: Option<f64>,
    z: Option<f64>,
    y: Option<f64>,
    yf: Option<f64>,
    h: Option<f64>,
    v: Option<f64>,
    steer: Option<f64>,
    turn: Option<f64>,
) -> State {
    let y = y.unwrap_or(0.0);
    State {
        x: x.unwrap_or(0.0),
        z: z.unwrap_or(0.0),
        y,
        yf: yf.unwrap_or(y),
        h: h.unwrap_or(0.0),
        v: v.unwrap_or(0.0),
        steer: steer.unwrap_or(0.0),
        turn: turn.unwrap_or(0.0),
    }
}

/// What the vehicle drives through: a ray (the distance to the first solid within `far`), the floor under a plan point, the people about.
pub trait World {
    /// `ray(from, dir (unit), far)` → distance | None
    fn ray(&self, from: [f64; 3], dir: [f64; 3], far: f64) -> Option<f64>;
    /// `floor(x, z, fromY)` → y | None
    fn floor(&self, x: f64, z: f64, from_y: f64) -> Option<f64>;
    /// `people()` → the feet of each
    fn people(&self) -> Vec<[f64; 3]> {
        Vec::new()
    }
}

/// `pointOf(s, d, u, w, up)`: a point of the vehicle in the world: u forward of the rear axle, w to the right, `up` over the floor there.
pub fn point_of(s: &State, d: &Dims, u: f64, w: f64, up: f64) -> [f64; 3] {
    let (f, r) = (forward(s.h), right(s.h));
    [s.x + f[0] * u + r[0] * w, s.y + (s.yf - s.y) * (u / d.wb) + up, s.z + f[1] * u + r[1] * w]
}

/// `vehicleGap(s, d, x, z)`: where the vehicle's plan rectangle is from a point (0 inside it).
pub fn vehicle_gap(s: &State, d: &Dims, x: f64, z: f64) -> f64 {
    let (f, r) = (forward(s.h), right(s.h));
    let (dx, dz) = (x - s.x, z - s.z);
    let u = dx * f[0] + dz * f[1];
    let w = dx * r[0] + dz * r[1];
    cc_io_ifc::jsmath::hypot2(js_max3(0.0, -d.rear - u, u - d.front), js_max2(0.0, w.abs() - d.w / 2.0))
}

fn js_max2(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.max(b) }
}
fn js_max3(a: f64, b: f64, c: f64) -> f64 {
    js_max2(js_max2(a, b), c)
}
fn js_min2(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { a.min(b) }
}

/// `advance(s, d, ds)`: the pose after `ds` metres with the wheel held: the rear axle runs on a circle of radius wb / tan(steer).
pub fn advance(s: &State, d: &Dims, ds: f64) -> State {
    let k = -s.steer.tan() / d.wb;
    let h = s.h + k * ds;
    let mut p = *s;
    p.h = h;
    if k.abs() < 1e-9 {
        let f = forward(s.h);
        p.x += f[0] * ds;
        p.z += f[1] * ds;
    } else {
        p.x += (h.cos() - s.h.cos()) / k;
        p.z -= (h.sin() - s.h.sin()) / k;
    }
    p
}

/// `toward(a, b, by)`: a moved toward b by at most `by`.
pub fn toward(a: f64, b: f64, by: f64) -> f64 {
    if a < b { js_min2(b, a + by) } else { js_max2(b, a - by) }
}

/// What the driver asks for in one frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    pub fwd: bool,
    pub back: bool,
    pub left: bool,
    pub right: bool,
    pub fast: bool,
    pub brake: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Go {
    pub v: f64,
    pub ds: f64,
}

/// `speedStep(v, input, dt)`: the new speed after `dt` and the distance covered (exact while the speed changes at a constant rate, then holds).
pub fn speed_step(v: f64, input: &Input, dt: f64) -> Go {
    let (mut target, mut rate) = (0.0, DRIVE.coast);
    if input.fwd && !input.back {
        if v < 0.0 {
            target = 0.0;
            rate = DRIVE.brake;
        } else {
            target = if input.fast { DRIVE.fast } else { DRIVE.fwd };
            rate = if v > target { DRIVE.coast } else { DRIVE.accel };
        }
    } else if input.back && !input.fwd {
        if v > 0.0 {
            target = 0.0;
            rate = DRIVE.brake;
        } else {
            target = -DRIVE.back;
            rate = DRIVE.accel;
        }
    }
    if input.brake {
        target = 0.0;
        rate = DRIVE.brake;
    }
    let need = (target - v).abs() / rate;
    let t = js_min2(dt, need);
    let end = toward(v, target, rate * dt);
    let mid = if need <= dt { target } else { end };
    Go { v: end, ds: (v + mid) / 2.0 * t + mid * (dt - t) }
}

/// `onFloor(from, p, d, world)`: floors under both axles of a pose → the pose with y, yf, or None where the vehicle cannot go.
fn on_floor(from: &State, p: &State, d: &Dims, world: &dyn World) -> Option<State> {
    let f = forward(p.h);
    let y = world.floor(p.x, p.z, from.y + 0.6);
    let yf = world.floor(p.x + f[0] * d.wb, p.z + f[1] * d.wb, from.yf + 0.6);
    let (y, yf) = (y?, yf?);
    if (y - from.y).abs() > DRIVE.step || (yf - from.yf).abs() > DRIVE.step {
        return None;
    }
    let tilt = (yf - y).abs() / d.wb;
    let was = (from.yf - from.y).abs() / d.wb;
    if tilt > DRIVE.climb + 0.002 && tilt > was + 1e-9 {
        return None;
    }
    Some(State { y, yf, ..*p })
}

/// `clearShare(a, b, d, dirSign, world)`: the share (0…1) of the move from `a` to `b` that the leading end can make before it would hit something.
pub fn clear_share(a: &State, b: &State, d: &Dims, dir_sign: f64, world: &dyn World) -> f64 {
    let u = if dir_sign >= 0.0 { d.front } else { -d.rear };
    let mut share = 1.0;
    for w in [-d.w / 2.0, -d.w / 4.0, 0.0, d.w / 4.0, d.w / 2.0] {
        for up in [DRIVE.bumper, js_max2(DRIVE.bumper + 0.2, d.h - 0.08)] {
            let p = point_of(a, d, u, w, up);
            let q = point_of(b, d, u, w, up);
            let m = [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
            let len = js::hypot3(m[0], m[1], m[2]);
            if len < 1e-7 {
                continue;
            }
            let n = [m[0] / len, m[1] / len, m[2] / len];
            let from = [p[0] - n[0] * DRIVE.inset, p[1] - n[1] * DRIVE.inset, p[2] - n[2] * DRIVE.inset];
            if let Some(hit) = world.ray(from, n, DRIVE.inset + len + DRIVE.stop_short) {
                share = js_min2(share, js_max2(0.0, hit - DRIVE.inset - DRIVE.stop_short) / len);
            }
        }
    }
    share
}

/// `nearPerson(a, b, d, people)`: would moving from `a` to `b` bring the vehicle within reach of a person it was moving toward?
pub fn near_person(a: &State, b: &State, d: &Dims, people: &[[f64; 3]]) -> bool {
    for p in people {
        if (p[1] - a.y).abs() > 2.0 {
            continue;
        }
        let gap = vehicle_gap(b, d, p[0], p[2]);
        if gap < DRIVE.person && gap < vehicle_gap(a, d, p[0], p[2]) - 1e-9 {
            return true;
        }
    }
    false
}

/// Why a step could not go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// something solid ahead
    Wall,
    /// a floor it cannot take
    Step,
    Person,
}

impl Why {
    pub fn word(self) -> &'static str {
        match self {
            Why::Wall => "wall",
            Why::Step => "step",
            Why::Person => "person",
        }
    }
}

fn sign(x: f64) -> f64 {
    if x.is_nan() || x == 0.0 {
        x
    } else if x > 0.0 {
        1.0
    } else {
        -1.0
    }
}

/// `step(s, input, dt, world, d)`: one frame; changes `s` in place → None, or why it could not go on.
pub fn step(s: &mut State, input: &Input, dt: f64, world: &dyn World, d: &Dims) -> Option<Why> {
    let mut why = None;
    let people = world.people();
    let mut left = dt;
    let mut rounds = 0u32;
    while left > 1e-9 && rounds < 1_000_000 {
        rounds += 1;
        let h = js_min2(left, 1.0 / 60.0);
        left -= h;
        let steer_to = (if input.right { DRIVE.steer_max } else { 0.0 }) - (if input.left { DRIVE.steer_max } else { 0.0 });
        s.steer = toward(s.steer, steer_to, (if steer_to != 0.0 { DRIVE.steer_rate } else { DRIVE.steer_back }) * h);
        let mut go = speed_step(s.v, input, h);
        // someone within the distance it takes to stop: brake now
        let sg = if sign(go.ds) != 0.0 && !sign(go.ds).is_nan() { sign(go.ds) } else { sign(s.v) };
        if sg != 0.0 && !sg.is_nan() && !people.is_empty() {
            let ahead = advance(s, d, sg * (go.ds.abs() + go.v * go.v / (2.0 * DRIVE.brake) + 0.05));
            if near_person(s, &ahead, d, &people) {
                go = speed_step(s.v, &Input { brake: true, ..Input::default() }, h);
                why = Some(Why::Person);
            }
        }
        s.v = go.v;
        let mut ds = go.ds;
        if ds.abs() < 1e-9 {
            continue;
        }
        let p = advance(s, d, ds);
        if near_person(s, &p, d, &people) {
            s.v = 0.0;
            why = Some(Why::Person);
            continue;
        }
        let Some(mut to) = on_floor(s, &p, d, world) else {
            s.v = 0.0;
            why = Some(Why::Step);
            continue;
        };
        let share = clear_share(s, &to, d, ds, world);
        if share < 1.0 {
            why = Some(Why::Wall);
            ds *= share;
            let again = if ds.abs() > 1e-6 { on_floor(s, &advance(s, d, ds), d, world) } else { None };
            s.v = 0.0;
            match again {
                Some(t) => to = t,
                None => continue,
            }
        }
        s.x = to.x;
        s.z = to.z;
        s.y = to.y;
        s.yf = to.yf;
        s.h = to.h;
        s.turn += ds / d.wr;
    }
    why
}

/// `driverSeat(s, d)`: the driver's place: a third of the width left of the middle, a quarter of the length behind the front, 1.2 m up.
pub fn driver_seat(s: &State, d: &Dims) -> [f64; 3] {
    point_of(s, d, d.front - d.l / 4.0, -d.w / 3.0, DRIVE.eye)
}

/// `exitSpot(s, d, world, radius)`: where the driver stands after getting out: beside their side, else the other; None when neither has
/// room → (feet, side).
pub fn exit_spot(s: &State, d: &Dims, world: &dyn World, radius: f64) -> Option<([f64; 3], f64)> {
    let u = d.front - d.l / 4.0;
    let people = world.people();
    for side in [-1.0, 1.0] {
        let w = side * (d.w / 2.0 + radius + 0.2);
        let p = point_of(s, d, u, w, 0.0);
        let Some(y) = world.floor(p[0], p[2], p[1] + 0.6) else { continue };
        if (y - p[1]).abs() > 0.5 {
            continue;
        }
        if people.iter().any(|q| (q[1] - y).abs() < 2.0 && cc_io_ifc::jsmath::hypot2(q[0] - p[0], q[2] - p[2]) < 2.0 * radius) {
            continue;
        }
        let mut free = true;
        for up in [0.45, 1.5] {
            // from the door to the spot, and round the spot
            let a = point_of(s, d, u, side * d.w / 2.0 * 0.98, up);
            let (dx, dz) = (p[0] - a[0], p[2] - a[2]);
            let l = cc_io_ifc::jsmath::hypot2(dx, dz);
            if world.ray([a[0], y + up, a[2]], [dx / l, 0.0, dz / l], l + radius).is_some() {
                free = false;
            }
            let f = forward(s.h);
            for dir in [[f[0], 0.0, f[1]], [-f[0], 0.0, -f[1]]] {
                if world.ray([p[0], y + up, p[2]], dir, radius).is_some() {
                    free = false;
                }
            }
        }
        if free {
            return Some(([p[0], y, p[2]], side));
        }
    }
    None
}

/// `keepTransform(home, to, place)`: the plan transform that takes a vehicle from where the file has it (`home`) to where it was left
/// (`to`): a turn of `deg` about `centre` (the rear axle), then a move by (`dx`, `dy`); `dz` in mm. `place([x, y, z] mm, z up, model
/// plan)` → viewer [x, y, z].
#[derive(Clone, Debug)]
pub struct Keep {
    o: [f64; 3],
    a: [f64; 2],
    b: [f64; 2],
    det: f64,
    home: State,
    to: State,
    c: f64,
    sn: f64,
    pub deg: f64,
    pub centre: [f64; 2],
    pub dx: f64,
    pub dy: f64,
    pub dz: f64,
}

impl Keep {
    fn to_plan(&self, x: f64, z: f64) -> [f64; 2] {
        [(x * self.b[1] - z * self.b[0]) / self.det, (self.a[0] * z - self.a[1] * x) / self.det]
    }
    fn turn(&self, x: f64, z: f64) -> [f64; 2] {
        [x * self.c + z * self.sn, -x * self.sn + z * self.c]
    }
    /// `pt([x, y])`: the whole of the move for one plan point.
    pub fn pt(&self, p: [f64; 2]) -> [f64; 2] {
        let q = self.turn(
            self.o[0] + self.a[0] * p[0] + self.b[0] * p[1] - self.home.x,
            self.o[2] + self.a[1] * p[0] + self.b[1] * p[1] - self.home.z,
        );
        self.to_plan(q[0] + self.to.x - self.o[0], q[1] + self.to.z - self.o[2])
    }
}

pub fn keep_transform(home: &State, to: &State, place: &dyn Fn([f64; 3]) -> [f64; 3]) -> Keep {
    let o = place([0.0, 0.0, 0.0]);
    let ex = place([1000.0, 0.0, 0.0]);
    let ey = place([0.0, 1000.0, 0.0]);
    let ez = place([0.0, 0.0, 1000.0]);
    let a = [(ex[0] - o[0]) / 1000.0, (ex[2] - o[2]) / 1000.0];
    let b = [(ey[0] - o[0]) / 1000.0, (ey[2] - o[2]) / 1000.0];
    let det = a[0] * b[1] - a[1] * b[0];
    let dh = to.h - home.h;
    let mut k =
        Keep { o, a, b, det, home: *home, to: *to, c: dh.cos(), sn: dh.sin(), deg: 0.0, centre: [0.0; 2], dx: 0.0, dy: 0.0, dz: 0.0 };
    let t = k.turn(a[0], a[1]);
    let dir = k.to_plan(t[0], t[1]);
    let mut deg = dir[1].atan2(dir[0]) * 180.0 / PI;
    if deg.abs() < 0.01 {
        deg = 0.0;
    }
    let up = (ez[1] - o[1]) / 1000.0;
    let dz = ((to.y + to.yf) - (home.y + home.yf)) / 2.0 / up;
    let centre = k.to_plan(home.x - o[0], home.z - o[2]);
    let at = k.pt(centre);
    k.deg = deg;
    k.centre = centre;
    k.dx = at[0] - centre[0];
    k.dy = at[1] - centre[1];
    k.dz = if dz.abs() < 5.0 { 0.0 } else { dz };
    k
}

/// `movedFrom(home, s)`.
pub fn moved_from(home: &State, s: &State) -> bool {
    cc_io_ifc::jsmath::hypot2(s.x - home.x, s.z - home.z) > 0.01 || (s.h - home.h).abs() > 0.002
}

// ---- presence

const KEYS: [&str; 8] = ["x", "y", "yf", "z", "h", "v", "steer", "turn"];

fn fin(v: Option<&J>) -> bool {
    matches!(v, Some(J::Number(n)) if n.as_f64().is_some_and(f64::is_finite))
}

fn r4(v: f64) -> f64 {
    js::round(v * 1e4) / 1e4
}

/// `poseBody(g, s, n)`: what a driver sends in presence for one vehicle.
pub fn pose_body(g: &str, s: &State, n: f64) -> J {
    let vals = [("x", s.x), ("y", s.y), ("yf", s.yf), ("z", s.z), ("h", s.h), ("v", s.v), ("steer", s.steer), ("turn", s.turn)];
    let mut pairs = vec![("g", jstr(g)), ("n", jnum(n))];
    for (k, v) in vals {
        pairs.push((k, jnum(r4(v))));
    }
    jobj(pairs)
}

/// `readPose(p)`: a pose from presence, checked: a name up to 64 long and every figure a number under 1e7; None otherwise.
pub fn read_pose(p: &J) -> Option<J> {
    let g = jsv::get(p, "g")?.as_str()?;
    if g.is_empty() || js::len16(g) > 64 || !KEYS.iter().all(|k| fin(jsv::get(p, k)) && jsv::num(jsv::get(p, k)).abs() < 1e7) {
        return None;
    }
    let n = if fin(jsv::get(p, "n")) { jsv::get(p, "n").cloned().unwrap_or(J::Null) } else { J::from(0) };
    let mut pairs = vec![("g", jstr(g)), ("n", n)];
    for k in KEYS {
        pairs.push((k, jsv::get(p, k).cloned().unwrap_or(J::Null)));
    }
    Some(jobj(pairs))
}

/// `drBody({ k, driving, parked })`: `{ k sequence, d: the vehicle being driven or null, p: vehicles left away from their place }`.
pub fn dr_body(k: f64, driving: Option<&J>, parked: &[J]) -> J {
    jobj(vec![("k", jnum(k)), ("d", driving.cloned().unwrap_or(J::Null)), ("p", J::Array(parked.iter().take(16).cloned().collect()))])
}

/// `readDr(dr)`: `{ k, d, p }` read back and checked, or None when there is nothing in it.
pub fn read_dr(dr: &J) -> Option<J> {
    if !dr.is_object() {
        return None;
    }
    let d = jsv::get(dr, "d").and_then(read_pose);
    let p: Vec<J> = jsv::get(dr, "p").and_then(J::as_array).map(|a| a.iter().take(16).filter_map(read_pose).collect()).unwrap_or_default();
    if d.is_some() || !p.is_empty() {
        let k = if fin(jsv::get(dr, "k")) { jsv::get(dr, "k").cloned().unwrap_or(J::Null) } else { J::from(0) };
        Some(jobj(vec![("k", k), ("d", d.unwrap_or(J::Null)), ("p", J::Array(p))]))
    } else {
        None
    }
}
