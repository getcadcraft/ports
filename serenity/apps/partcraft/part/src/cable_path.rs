//! cable-path.js (0.17.0): the path of a cable channel that runs along legs and bends (DOM-free; millimetres, degrees, 64-bit). A row is
//! `{ len, angle, radius, dir }`: a straight leg `len` long, then a bend of `angle` degrees at `radius`. `dir` is 'left', 'right', 'up', 'down' or a typed
//! roll angle about the run. The path starts at the origin, heading +x, the opening up (+z), left = +y.

use crate::cable_parts::ChannelPlan;
use crate::js;
use crate::jv;
use serde_json::{Value, json};

pub const CHANNEL_MAX_ROWS: f64 = 40.0;
pub const PATH_DIRS: [&str; 4] = ["left", "right", "up", "down"];
pub const PATH_PLACES: [&str; 2] = ["beside", "on"];
const RAD: f64 = std::f64::consts::PI / 180.0;
type V = [f64; 3];

/// `PATH_DEFAULT`.
pub fn path_default() -> Value {
    json!([{"len": 60, "angle": 90, "radius": 30, "dir": "left"}, {"len": 40, "angle": 90, "radius": 30, "dir": "right"}, {"len": 60, "angle": 0, "radius": 30, "dir": "left"}])
}
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V, k: f64) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn len3(a: V) -> f64 {
    js::hypot3(a[0], a[1], a[2])
}
fn norm(a: V) -> V {
    mul(a, 1.0 / len3(a))
}
/// `v` turned by `ang` (rad) about the unit axis `u`.
fn turn(v: V, u: V, ang: f64) -> V {
    add(add(mul(v, js::cos(ang)), mul(cross(u, v), js::sin(ang))), mul(u, dot(u, v) * (1.0 - js::cos(ang))))
}
fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn r6(x: f64) -> Value {
    jv::num(js::prec_num(x, 6))
}

/// `rollOf(dir)`: the roll angle (°) of a direction word or typed angle (NaN for a word the table lacks).
pub fn roll_of(dir: Option<&Value>) -> f64 {
    match dir {
        Some(Value::Number(x)) => x.as_f64().unwrap_or(f64::NAN),
        Some(Value::String(s)) => match s.as_str() {
            "up" => 0.0,
            "right" => 90.0,
            "down" => 180.0,
            "left" => 270.0,
            _ => f64::NAN,
        },
        _ => f64::NAN,
    }
}

/// `goodRows(rows)`: whether a row list has the shape a file may hold.
pub fn good_rows(rows: Option<&Value>) -> bool {
    let nn = |v: f64| v.is_finite() && (0.0..=1e6).contains(&v);
    let Some(list) = rows.and_then(Value::as_array) else { return false };
    if list.is_empty() || list.len() > 1000 {
        return false;
    }
    list.iter().all(|r| {
        r.is_object()
            && nn(n(r, "len"))
            && nn(n(r, "angle"))
            && nn(n(r, "radius"))
            && (r.get("dir").and_then(Value::as_str).is_some_and(|d| PATH_DIRS.contains(&d))
                || jv::finite(r.get("dir")).is_some_and(|d| (-360.0..=360.0).contains(&d) && r.get("dir").is_some_and(Value::is_number)))
    })
}

/// A segment of the path.
#[derive(Clone, Debug)]
pub struct Seg {
    pub line: bool,
    pub s0: f64,
    pub len: f64,
    pub p: V,
    pub t: V,
    pub u: V,
    pub s: V,
    pub row: usize,
    pub axis: V,
    pub angle: f64,
    pub radius: f64,
    pub centre: V,
    pub roll: f64,
}
/// A point and frame on the path: position, tangent, up, left, and the length from the start.
#[derive(Clone, Copy, Debug)]
pub struct At {
    pub p: V,
    pub t: V,
    pub u: V,
    pub s: V,
    pub at: f64,
}
/// `pathOf(rows)`: the segments, the whole length and the end frame.
#[derive(Clone, Debug)]
pub struct PathOf {
    pub segs: Vec<Seg>,
    pub total: f64,
    pub end: At,
}
pub fn path_of(rows: &[Value]) -> PathOf {
    let (mut p, mut t, mut u, mut s) = ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], 0.0);
    let mut segs: Vec<Seg> = Vec::new();
    let zero = [0.0; 3];
    for (row, r) in rows.iter().enumerate() {
        let side = |t: V, u: V| cross(u, t);
        let len = n(r, "len");
        if len > 1e-9 {
            segs.push(Seg {
                line: true,
                s0: s,
                len,
                p,
                t,
                u,
                s: side(t, u),
                row,
                axis: zero,
                angle: 0.0,
                radius: 0.0,
                centre: zero,
                roll: 0.0,
            });
            p = add(p, mul(t, len));
            s += len;
        }
        let angle = n(r, "angle");
        if angle > 1e-9 {
            let roll = roll_of(r.get("dir")) * RAD;
            let right = mul(side(t, u), -1.0);
            let d = norm(add(mul(u, js::cos(roll)), mul(right, js::sin(roll))));
            let axis = norm(cross(t, d));
            let a = angle * RAD;
            let radius = n(r, "radius");
            let centre = add(p, mul(d, radius));
            let seg = Seg { line: false, s0: s, len: radius * a, p, t, u, s: side(t, u), row, axis, angle: a, radius, centre, roll };
            p = add(centre, turn(sub(p, centre), axis, a));
            t = norm(turn(t, axis, a));
            u = norm(turn(u, axis, a));
            s += seg.len;
            segs.push(seg);
        }
    }
    PathOf { segs, total: s, end: At { p, t, u, s: cross(u, t), at: 0.0 } }
}
impl Seg {
    /// `onSeg(g, d)`: the point and frame on one segment, `d` mm from its start.
    fn on(&self, d: f64) -> At {
        if self.line {
            return At { p: add(self.p, mul(self.t, d)), t: self.t, u: self.u, s: self.s, at: 0.0 };
        }
        let a = d / self.radius;
        At {
            p: add(self.centre, turn(sub(self.p, self.centre), self.axis, a)),
            t: turn(self.t, self.axis, a),
            u: turn(self.u, self.axis, a),
            s: turn(self.s, self.axis, a),
            at: 0.0,
        }
    }
}
/// `pathAt(P, s)`: the frame `s` mm along the path.
pub fn path_at(pp: &PathOf, s: f64) -> At {
    if s >= pp.total - 1e-9 {
        return At { at: pp.total, ..pp.end };
    }
    let g = pp.segs.iter().find(|x| s < x.s0 + x.len - 1e-9).or(pp.segs.last());
    match g {
        Some(g) => At { at: s, ..g.on(js::max(0.0, s - g.s0)) },
        None => At { at: s, ..pp.end },
    }
}
/// `pathStations(P, a, b, step, breaks)`: stations from a to b along the path: a bend is cut into pieces of at most `step` rad, and every value in
/// `breaks` is a station.
pub fn path_stations(pp: &PathOf, a: f64, b: f64, step: f64, breaks: &[f64]) -> Vec<At> {
    let mut at: Vec<f64> = vec![a];
    let push = |v: &mut Vec<f64>, x: f64| {
        if !v.iter().any(|y| *y == x || (x.is_nan() && y.is_nan())) {
            v.push(x);
        }
    };
    push(&mut at, b);
    for g in &pp.segs {
        let cnt = if g.line { 1.0 } else { js::max(2.0, (g.angle / step - 1e-9).ceil()) };
        let mut i = 0.0;
        while i <= cnt {
            let s = g.s0 + g.len * i / cnt;
            if s > a && s < b {
                push(&mut at, s);
            }
            i += 1.0;
        }
    }
    for &s in breaks {
        if s > a && s < b {
            push(&mut at, s);
        }
    }
    at.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    let last = at.len().saturating_sub(1);
    let mut list: Vec<f64> =
        at.iter().enumerate().filter(|(i, s)| *i == 0 || *i == last || **s - at[*i - 1] > 1e-6).map(|(_, s)| *s).collect();
    if list.len() > 2 && list[list.len() - 1] - list[list.len() - 2] <= 1e-6 {
        list.remove(list.len() - 2);
    }
    list.iter().map(|&s| path_at(pp, s)).collect()
}
/// `pathRoom(f, plan)`: the half width and the height a bend has to clear.
pub fn path_room(f: &Value, plan: &ChannelPlan) -> (f64, f64) {
    let lid = !matches!(f.get("lid"), Some(Value::Bool(false)));
    (if lid { plan.hw_o } else { plan.wo / 2.0 }, plan.top + if lid { n(f, "thick") } else { 0.0 })
}
/// `leastRadius(f, plan, dir)`: the least radius of a bend in this direction (mm).
pub fn least_radius(f: &Value, plan: &ChannelPlan, dir: Option<&Value>) -> f64 {
    let (side, height) = path_room(f, plan);
    let a = roll_of(dir) * RAD;
    ((js::abs(js::sin(a)) * side + js::abs(js::cos(a)) * height + 0.5) * 10.0 - 1e-6).ceil() / 10.0
}
fn crossing(f: &Value, plan: &ChannelPlan, pp: &PathOf) -> Option<(At, At)> {
    let (side, height) = path_room(f, plan);
    let ds = js::max(1.0, pp.total / 2000.0);
    let mut list: Vec<At> = Vec::new();
    for g in &pp.segs {
        let cnt = js::max(1.0, (g.len / ds).ceil());
        let mut i = 0.0;
        while i < cnt {
            list.push(At { at: g.s0 + g.len * i / cnt, ..g.on(g.len * i / cnt) });
            i += 1.0;
        }
    }
    list.push(At { at: pp.total, ..pp.end });
    let apart = 3.0 * js::min(side, height);
    let reach = 2.0 * js::max(side, height) + ds;
    for a in &list {
        for b in &list {
            if b.at - a.at <= apart {
                continue;
            }
            let d = sub(b.p, a.p);
            if js::abs(d[0]) > reach || js::abs(d[1]) > reach || js::abs(d[2]) > reach {
                continue;
            }
            if js::abs(dot(d, a.t)) <= js::max(ds, side * 0.5)
                && js::abs(dot(d, a.s)) < 2.0 * side - 1e-6
                && js::abs(dot(d, a.u)) < height - 1e-6
            {
                return Some((*a, *b));
            }
        }
    }
    None
}
/// `pathProblem(f, plan)`: `[message key, values?]` when the rows cannot make a channel, else none.
pub fn path_problem(f: &Value, plan: &ChannelPlan) -> Option<Value> {
    let e = |k: &str, v: Option<Value>| Some(v.map_or_else(|| json!([k]), |v| json!([k, v])));
    let rows_v = f.get("path");
    let rows = jv::arr(rows_v);
    if rows_v.and_then(Value::as_array).is_none_or(Vec::is_empty) {
        return e("hardware.err.cable_path_empty", None);
    }
    if rows.len() as f64 > CHANNEL_MAX_ROWS {
        return e("hardware.err.cable_path_rows", Some(json!({"max": CHANNEL_MAX_ROWS})));
    }
    if !good_rows(rows_v) {
        return e("hardware.err.positive", None);
    }
    for (i, r) in rows.iter().enumerate() {
        if !(n(r, "angle") > 1e-9) {
            continue;
        }
        if n(r, "angle") > 270.0 {
            return e("hardware.err.cable_path_angle", Some(json!({"n": i + 1})));
        }
        let min = least_radius(f, plan, r.get("dir"));
        if !(n(r, "radius") > 0.0) {
            return e("hardware.err.cable_path_radius0", Some(json!({"n": i + 1, "min": r6(min)})));
        }
        if n(r, "radius") < min - 1e-9 {
            return e("hardware.err.cable_path_tight", Some(json!({"n": i + 1, "min": r6(min)})));
        }
    }
    let pp = path_of(rows);
    if !(pp.total >= 1.0) {
        return e("hardware.err.cable_path_empty", None);
    }
    if pp.total > 1e5 {
        return e("hardware.err.cable_path_long", None);
    }
    if let Some((a, b)) = crossing(f, plan, &pp) {
        return e("hardware.err.cable_path_crosses", Some(json!({"a": r6(js::fixed_num(a.at, 1)), "b": r6(js::fixed_num(b.at, 1))})));
    }
    let cut = path_pieces(f, plan, &pp);
    if cut.list.len() > 40 {
        return e("hardware.err.cable_many", Some(json!({"max": 40})));
    }
    None
}
/// `pathPlanar(P)`: whether every point of the path lies in one plane.
pub fn path_planar(pp: &PathOf) -> bool {
    let pts: Vec<V> = path_stations(pp, 0.0, pp.total, 10.0 * RAD, &[]).iter().map(|q| q.p).collect();
    let Some(&p0) = pts.first() else { return true };
    let (mut far, mut u): (f64, Option<V>) = (0.0, None);
    for &q in &pts {
        let d = len3(sub(q, p0));
        if d > far {
            far = d;
            u = Some(norm(sub(q, p0)));
        }
    }
    let Some(u) = u else { return true };
    let (mut out, mut nn): (f64, Option<V>) = (0.0, None);
    for &q in &pts {
        let c = cross(u, sub(q, p0));
        let d = len3(c);
        if d > out {
            out = d;
            nn = Some(norm(c));
        }
    }
    if out < 1e-6 * js::max(1.0, far) {
        return true;
    }
    let nn = nn.unwrap_or([f64::NAN; 3]);
    pts.iter().all(|&q| js::abs(dot(nn, sub(q, p0))) < 1e-6 * js::max(1.0, far))
}
/// `pathSpan(P, a, b, half, extra)`: the x and y extent of the part of the path from a to b as laid on the bed.
pub fn path_span(pp: &PathOf, a: f64, b: f64, half: f64, extra: f64) -> [f64; 2] {
    let o = path_at(pp, a);
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for q in path_stations(pp, a, b, 5.0 * RAD, &[]) {
        for k in [-half, half] {
            let d = sub(add(q.p, mul(q.s, k)), o.p);
            let xy = [dot(d, o.t), dot(d, o.s)];
            for i in 0..2 {
                lo[i] = js::min(lo[i], xy[i]);
                hi[i] = js::max(hi[i], xy[i]);
            }
        }
    }
    [hi[0] - lo[0] + extra, hi[1] - lo[1]]
}

/// One piece of a run.
#[derive(Clone, Debug)]
pub struct PathPiece {
    pub a: f64,
    pub b: f64,
    pub socket: bool,
    pub tongue: bool,
    pub holes: Vec<f64>,
}
/// `pathPieces(f, plan, P)`'s answer.
#[derive(Clone, Debug)]
pub struct PathPieces {
    pub list: Vec<PathPiece>,
    pub head: f64,
    pub tail: f64,
    pub need: f64,
    pub socket: bool,
    pub tongue: bool,
    pub big: Option<[f64; 2]>,
}
impl PathPieces {
    pub fn to_json(&self) -> Value {
        let v = jv::num;
        json!({"list": self.list.iter().map(|c| json!({"a": v(c.a), "b": v(c.b), "socket": c.socket, "tongue": c.tongue, "holes": c.holes.iter().map(|h| v(*h)).collect::<Vec<_>>()})).collect::<Vec<_>>(),
            "head": v(self.head), "tail": v(self.tail), "need": v(self.need), "socket": self.socket, "tongue": self.tongue, "big": self.big.map_or(Value::Null, |b| json!([v(b[0]), v(b[1])]))})
    }
}
/// `pathPieces(f, plan, P)`: the pieces the run prints in.
pub fn path_pieces(f: &Value, plan: &ChannelPlan, pp: &PathOf) -> PathPieces {
    let rows = jv::arr(f.get("path"));
    let screws = jv::s(f, "baseStyle") == "screw";
    let need = plan.e + if screws { n(f, "hole") + 2.0 } else { 1.0 };
    let straight = pp.segs.iter().all(|g| g.line);
    let last_angle = rows.last().map_or(f64::NAN, |r| n(r, "angle"));
    let head = if straight {
        pp.total
    } else if pp.segs.first().is_some_and(|g| g.line) {
        pp.segs[0].len
    } else {
        0.0
    };
    let tail = if straight {
        pp.total
    } else if last_angle > 1e-9 {
        0.0
    } else if pp.segs.last().is_some_and(|g| g.line) {
        pp.segs.last().map_or(0.0, |g| g.len)
    } else {
        0.0
    };
    let socket = head >= need - 1e-9;
    let tongue = tail >= need - 1e-9;
    let (bed, tongue_l, piece_len) = (n(f, "bed"), n(f, "tongue"), n(f, "pieceLen"));
    let lmax = js::max(plan.min_straight, js::min(bed - tongue_l, if piece_len > 0.0 { piece_len } else { f64::INFINITY }));
    let half = path_room(f, plan).0;
    let fits = |a: f64, b: f64| {
        let s = path_span(pp, a, b, half, tongue_l);
        js::max(s[0], s[1]) <= bed + 1e-9 && (!(piece_len > 0.0) || !straight || b - a <= piece_len + 1e-9)
    };
    let mut cuts: Vec<f64> = Vec::new();
    if straight {
        let cnt = js::max(1.0, (pp.total / lmax - 1e-9).ceil());
        let mut i = 1.0;
        while i < cnt {
            cuts.push(pp.total * i / cnt);
            i += 1.0;
        }
    } else if !fits(0.0, pp.total) || (piece_len > 0.0 && pp.total > piece_len + 1e-9) {
        for end in [false, true] {
            let off = (if end { tail } else { head }) - need;
            if off < plan.min_straight - 1e-9 {
                continue;
            }
            let cnt = js::max(1.0, (off / lmax - 1e-9).ceil());
            let mut i = 1.0;
            while i <= cnt {
                cuts.push(if end { pp.total - off * i / cnt } else { off * i / cnt });
                i += 1.0;
            }
        }
        cuts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    }
    let mut ends = vec![0.0];
    ends.extend(&cuts);
    ends.push(pp.total);
    let mut list: Vec<PathPiece> = Vec::new();
    for i in 0..ends.len() - 1 {
        let (a, b) = (ends[i], ends[i + 1]);
        let mut pc = PathPiece { a, b, socket: i > 0 || socket, tongue: i + 2 < ends.len() || tongue, holes: Vec::new() };
        if screws {
            let hole = n(f, "hole");
            let inset = plan.e + hole / 2.0 + 1.0;
            let head_room = i > 0 || head >= need - 1e-9;
            let tail_room = i + 2 < ends.len() || tail >= need - 1e-9;
            if head_room && b - a >= inset + 1e-9 {
                pc.holes.push(a + inset);
            }
            if tail_room && b - a >= inset + 1e-9 && b - inset > pc.holes.first().copied().unwrap_or(f64::NEG_INFINITY) + hole + 0.5 {
                pc.holes.push(b - inset);
            }
        }
        list.push(pc);
    }
    let big = list
        .iter()
        .map(|c| path_span(pp, c.a, c.b, half, if c.tongue { tongue_l } else { 0.0 }))
        .find(|s| js::max(s[0], s[1]) > bed + 1e-9);
    PathPieces { list, head, tail, need, socket, tongue, big }
}

impl At {
    /// As the JS object `{ p, T, U, S, s }`.
    pub fn to_json(&self) -> Value {
        json!({"p": jv::pt3(self.p), "T": jv::pt3(self.t), "U": jv::pt3(self.u), "S": jv::pt3(self.s), "s": jv::num(self.at)})
    }
}
impl PathOf {
    /// As the JS object `{ segs, total, end }`.
    pub fn to_json(&self) -> Value {
        let segs: Vec<Value> = self
            .segs
            .iter()
            .map(|g| {
                let mut o = json!({"kind": if g.line { "line" } else { "arc" }, "s0": jv::num(g.s0), "len": jv::num(g.len), "p": jv::pt3(g.p), "T": jv::pt3(g.t), "U": jv::pt3(g.u), "S": jv::pt3(g.s), "row": g.row});
                if !g.line {
                    jv::set(&mut o, "axis", jv::pt3(g.axis));
                    jv::set(&mut o, "angle", jv::num(g.angle));
                    jv::set(&mut o, "radius", jv::num(g.radius));
                    jv::set(&mut o, "centre", jv::pt3(g.centre));
                    jv::set(&mut o, "roll", jv::num(g.roll));
                }
                o
            })
            .collect();
        json!({"segs": segs, "total": jv::num(self.total), "end": {"p": jv::pt3(self.end.p), "T": jv::pt3(self.end.t), "U": jv::pt3(self.end.u), "S": jv::pt3(self.end.s)}})
    }
}
