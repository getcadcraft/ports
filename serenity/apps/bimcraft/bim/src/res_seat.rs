//! res-seat.js (MW.1482, the JavaScript 0.17.0 `app/res-seat.js`), the pure part: where a placed part or a run is seated on the walls
//! of one chosen linked model. A PART has a footprint in plan (a box in its own axes); its back goes on the wall face, or `gap` off it
//! ([`seat_spot`]). A straight RUN within 5 degrees of a wall face is made parallel and moved until its outside (insulation included)
//! is `clearance` off the face ([`run_line`]); runs joined to it keep their own line and get longer or shorter ([`follows`]); a riser
//! is seated like a part ([`follows_riser`]).
//!
//! What stays in the JavaScript: reading the model's seatable parts, the planning over a whole selection and the one write for all of
//! it (they need `res-elec.js` `planSeat`/`writeSeatedDevicesIn`, the MEP equipment builder and `model-move.js`, which have no 0.17
//! counterpart here).

#![allow(clippy::arithmetic_side_effects)]

use serde_json::Value as J;

use crate::js;
use crate::jsv::{get, num};

const D2R: f64 = std::f64::consts::PI / 180.0;
/// degrees: a run this close to a wall face's direction is made parallel
pub const PARALLEL: f64 = 5.0;
type V2 = [f64; 2];
type V3 = [f64; 3];

/// `SEAT_GAP`
pub const SEAT_GAP: (f64, f64, f64) = (0.0, 1000.0, 0.0);
/// `SEAT_CLEARANCE`: min, max, pipe, duct
pub const SEAT_CLEARANCE: (f64, f64, f64, f64) = (0.0, 1000.0, 25.0, 50.0);

fn r3(v: f64) -> f64 {
    js::round(v * 1000.0) / 1000.0
}
/// `clamp(v, lo, hi, dflt)`: the number a setting reads as, kept in range; the default for blank or not a number
pub fn clamp(v: Option<&J>, lo: f64, hi: f64, dflt: f64) -> f64 {
    let blank = matches!(v, None | Some(J::Null)) || matches!(v, Some(J::String(s)) if s.is_empty());
    let n = num(v);
    if n.is_finite() && !blank { js::min(hi, js::max(lo, n)) } else { dflt }
}
fn d2(a: &[f64], b: &[f64]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn turn(deg: f64) -> f64 {
    ((((deg + 180.0) % 360.0) + 360.0) % 360.0) - 180.0
}

/// A wall of the linked model: guid, the two ends of its axis, its thickness.
#[derive(Clone, Debug, PartialEq)]
pub struct Wall {
    pub guid: String,
    pub a: V2,
    pub b: V2,
    pub t: f64,
}
/// `okWall(h)`: a wall record that can be used (a guid, two finite ends, a thickness above 0); from its JSON
pub fn ok_wall(h: &J) -> Option<Wall> {
    let guid = h.get("guid")?.as_str().filter(|s| !s.is_empty())?.to_string();
    let end = |k: &str| -> Option<V2> {
        let a = h.get(k)?.as_array()?;
        if a.len() != 2 {
            return None;
        }
        let f = |v: &J| v.as_f64().filter(|x| x.is_finite());
        Some([f(&a[0])?, f(&a[1])?])
    };
    let (a, b) = (end("a")?, end("b")?);
    let t = num(get(h, "t"));
    if t > 0.0 { Some(Wall { guid, a, b, t }) } else { None }
}

/// `ITEM_KIND(cls)`: the seat kind of a placed item by its IFC class
pub fn item_kind(cls: &str) -> &'static str {
    let c = cls.to_ascii_uppercase();
    if c.contains("SANITARYTERMINAL") {
        "fixture"
    } else if c.contains("FURNITURE") || c.contains("FURNISHING") {
        "furniture"
    } else if c.contains("SPACEHEATER") {
        "radiator"
    } else if c.contains("AIRTERMINAL") {
        "terminal"
    } else {
        "part"
    }
}
/// `eqKind(k)`: the seat kind of a piece of equipment by its kind
pub fn eq_kind(k: &str) -> &'static str {
    if k == "radiator" || k == "convector" {
        "radiator"
    } else if k.starts_with("diffuser") || k.starts_with("grille") || k.starts_with("terminal") {
        "terminal"
    } else {
        "equipment"
    }
}

struct Frame {
    a: V2,
    t: f64,
    guid: String,
    l: f64,
    u: V2,
    n: V2,
}
fn frame(h: &Wall) -> Frame {
    let l = d2(&h.a, &h.b);
    let dv = if l == 0.0 || l.is_nan() { 1.0 } else { l };
    let u = [(h.b[0] - h.a[0]) / dv, (h.b[1] - h.a[1]) / dv];
    Frame { a: h.a, t: h.t, guid: h.guid.clone(), l, u, n: [-u[1], u[0]] }
}
fn rotate(p: V2, deg: f64) -> V2 {
    let (c, s) = ((deg * D2R).cos(), (deg * D2R).sin());
    [p[0] * c - p[1] * s, p[0] * s + p[1] * c]
}
fn corners(b: [f64; 4]) -> [V2; 4] {
    [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]]
}
fn fmin(v: impl Iterator<Item = f64>) -> f64 {
    v.fold(f64::INFINITY, js::min)
}
fn fmax(v: impl Iterator<Item = f64>) -> f64 {
    v.fold(f64::NEG_INFINITY, js::max)
}

/// A part's footprint: where it stands, its rotation (degrees), the box in its own axes `[x0, y0, x1, y1]` (mm) and where its back is
/// (degrees of the outward normal, or `None`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub at: V2,
    pub rot: f64,
    pub bx: [f64; 4],
    pub back: Option<f64>,
}
/// Where a part goes on the nearest wall face within reach.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub at: V2,
    pub rot: f64,
    pub wall: String,
    pub side: f64,
    pub along: f64,
    pub dist: f64,
    pub turn: f64,
}
/// `seatSpot(walls, sh, { reach, gap })`: the nearest wall face within `reach`, or `None`
pub fn seat_spot(walls: &[Wall], sh: &Shape, reach: f64, gap: f64) -> Option<Spot> {
    let c = rotate([(sh.bx[0] + sh.bx[2]) / 2.0, (sh.bx[1] + sh.bx[3]) / 2.0], sh.rot);
    let centre = [sh.at[0] + c[0], sh.at[1] + c[1]];
    let now: Vec<V2> = corners(sh.bx)
        .iter()
        .map(|p| {
            let q = rotate(*p, sh.rot);
            [sh.at[0] + q[0], sh.at[1] + q[1]]
        })
        .collect();
    struct Best {
        f: Frame,
        side: f64,
        dist: f64,
        u: f64,
    }
    let mut best: Option<Best> = None;
    for h in walls {
        let f = frame(h);
        if f.l < 1.0 {
            continue;
        }
        let rel = |p: V2| [(p[0] - f.a[0]) * f.u[0] + (p[1] - f.a[1]) * f.u[1], (p[0] - f.a[0]) * f.n[0] + (p[1] - f.a[1]) * f.n[1]];
        let side = if rel(centre)[1] >= 0.0 { 1.0 } else { -1.0 };
        let r: Vec<V2> = now.iter().map(|p| rel(*p)).collect();
        let lo = fmin(r.iter().map(|p| p[0]));
        let hi = fmax(r.iter().map(|p| p[0]));
        if hi <= -f.t / 2.0 || lo >= f.l + f.t / 2.0 {
            continue;
        }
        let dist = fmin(r.iter().map(|p| side * p[1])) - f.t / 2.0;
        if dist.abs() > reach + 1e-6 {
            continue;
        }
        if best.as_ref().is_none_or(|b| dist.abs() < b.dist.abs()) {
            let u = rel(centre)[0];
            best = Some(Best { f, side, dist, u });
        }
    }
    let b = best?;
    let (f, side) = (b.f, b.side);
    let out = [f.n[0] * side, f.n[1] * side];
    let face = out[1].atan2(out[0]) / D2R;
    let mut rot = match sh.back {
        Some(back) => face + 180.0 - back,
        None => sh.rot + ((((face - sh.rot) % 90.0) + 135.0) % 90.0) - 45.0,
    };
    rot = turn(rot);
    if (rot - js::round(rot)).abs() < 1e-6 {
        rot = js::round(rot);
    }
    let rc: Vec<V2> = corners(sh.bx).iter().map(|p| rotate(*p, rot)).collect();
    let depth = fmin(rc.iter().map(|p| p[0] * out[0] + p[1] * out[1]));
    let mid = rotate([(sh.bx[0] + sh.bx[2]) / 2.0, (sh.bx[1] + sh.bx[3]) / 2.0], rot);
    let along = b.u - (mid[0] * f.u[0] + mid[1] * f.u[1]);
    let off = f.t / 2.0 + gap - depth;
    let at = [r3(f.a[0] + f.u[0] * along + out[0] * off), r3(f.a[1] + f.u[1] * along + out[1] * off)];
    Some(Spot { at, rot: r3(rot), wall: f.guid, side, along: r3(along), dist: r3(off - f.t / 2.0), turn: r3(turn(rot - face)) })
}

// ------------------------------------------------------------------------------------------------------------ runs
/// A run as the seating reads it: what it is, the level it is on, its points `[x, y, z]`, its fall, whether each end is fixed to
/// something, and its half-width (the section plus insulation).
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub kind: String,
    pub storey: String,
    pub points: Vec<V3>,
    pub slope: f64,
    pub ends: [bool; 2],
    pub half: f64,
}
/// `planLen(pts)`: the farthest any point is from the first, in plan
pub fn plan_len(pts: &[V3]) -> f64 {
    match pts.first() {
        Some(p0) => fmax(pts.iter().map(|p| d2(p, p0)).chain(std::iter::once(0.0))),
        None => 0.0,
    }
}
/// `isRiser(r)`
pub fn is_riser(r: &Run) -> bool {
    plan_len(&r.points) < 2.0
}
/// A straight run in plan: its two far points (the ends), its length and direction; `None` when it has corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Straight {
    pub a: V3,
    pub b: V3,
    pub l: f64,
    pub u: V2,
}
/// `straight(r)`
pub fn straight(r: &Run) -> Option<Straight> {
    let p = &r.points;
    let (a, b) = (*p.first()?, *p.last()?);
    let l = d2(&a, &b);
    if l < 100.0 {
        return None;
    }
    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let mut last = -1.0;
    for q in p {
        let s = (q[0] - a[0]) * u[0] + (q[1] - a[1]) * u[1];
        let off = ((q[0] - a[0]) * -u[1] + (q[1] - a[1]) * u[0]).abs();
        if off > 2.0 || s < last - 2.0 {
            return None;
        }
        last = s;
    }
    Some(Straight { a, b, l, u })
}
/// The wall a straight run goes along and the line it moves to.
#[derive(Clone, Debug, PartialEq)]
pub enum RunLine {
    /// `{ f, side, wall, off, u, o }`
    Line { side: f64, wall: String, off: f64, u: V2, o: V2 },
    /// `{ why }`: `bent`, `angle` or `reach`
    Why(&'static str),
}
/// `runLine(walls, r, { reach, clearance })`
pub fn run_line(walls: &[Wall], r: &Run, reach: f64, clearance: f64) -> RunLine {
    let Some(g) = straight(r) else { return RunLine::Why("bent") };
    let half = r.half;
    let m = [(g.a[0] + g.b[0]) / 2.0, (g.a[1] + g.b[1]) / 2.0];
    struct Best {
        f: Frame,
        dist: f64,
        side: f64,
    }
    let mut best: Option<Best> = None;
    let mut near = false;
    for h in walls {
        let f = frame(h);
        if f.l < 1.0 {
            continue;
        }
        let s = |p: &V3| (p[0] - f.a[0]) * f.u[0] + (p[1] - f.a[1]) * f.u[1];
        let off = (m[0] - f.a[0]) * f.n[0] + (m[1] - f.a[1]) * f.n[1];
        let (lo, hi) = (js::min(s(&g.a), s(&g.b)), js::max(s(&g.a), s(&g.b)));
        if hi < -f.t || lo > f.l + f.t {
            continue;
        }
        let dist = off.abs() - f.t / 2.0 - half;
        if dist.abs() > reach + 1e-6 {
            continue;
        }
        near = true;
        let c = (g.u[0] * f.u[0] + g.u[1] * f.u[1]).abs();
        if c < (PARALLEL * D2R).cos() - 1e-9 || js::min(hi, f.l) - js::max(lo, 0.0) < js::min(200.0, g.l / 2.0) {
            continue;
        }
        if best.as_ref().is_none_or(|b| dist.abs() < b.dist.abs()) {
            best = Some(Best { f, dist, side: if off >= 0.0 { 1.0 } else { -1.0 } });
        }
    }
    let Some(b) = best else { return RunLine::Why(if near { "angle" } else { "reach" }) };
    let (f, side) = (b.f, b.side);
    let k = f.t / 2.0 + clearance + half;
    let sign = if g.u[0] * f.u[0] + g.u[1] * f.u[1] >= 0.0 { 1.0 } else { -1.0 };
    RunLine::Line {
        side,
        wall: f.guid.clone(),
        off: k,
        u: [f.u[0] * sign, f.u[1] * sign],
        o: [f.a[0] + f.n[0] * side * k, f.a[1] + f.n[1] * side * k],
    }
}
fn cross2(a: V2, b: V2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
/// `crossing(o, u, p, q)`: where the line (o, u) crosses the line of the leg p→q in plan; `None` when they are nearly parallel
pub fn crossing(o: V2, u: V2, p: &[f64], q: &[f64]) -> Option<V2> {
    let l = d2(p, q);
    if l < 1.0 {
        return None;
    }
    let v = [(q[0] - p[0]) / l, (q[1] - p[1]) / l];
    let k = cross2(u, v);
    if k.abs() < (20.0 * D2R).sin() {
        return None;
    }
    let t = cross2([p[0] - o[0], p[1] - o[1]], v) / k;
    Some([o[0] + u[0] * t, o[1] + u[1] * t])
}
/// `onLeg(a, b, q, sloped, ends = 1)`: is point q on the leg a→b, away from its ends? (a sloped run is stored level: its fall is added when drawn)
pub fn on_leg(a: &[f64], b: &[f64], q: &[f64], sloped: bool, ends: f64) -> bool {
    let l = d2(a, b);
    if l < 1.0 {
        return false;
    }
    let u = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    let s = (q[0] - a[0]) * u[0] + (q[1] - a[1]) * u[1];
    if !(s > ends && s < l - ends) || cross2([q[0] - a[0], q[1] - a[1]], u).abs() > 3.0 {
        return false;
    }
    let z = a.get(2).copied().unwrap_or(f64::NAN) + (b.get(2).copied().unwrap_or(f64::NAN) - a.get(2).copied().unwrap_or(f64::NAN)) * s / l;
    (nz(q.get(2).copied()) - z).abs() <= if sloped { 300.0 } else { 3.0 }
}
/// `p[2] || 0`
fn nz(v: Option<f64>) -> f64 {
    match v {
        Some(x) if x != 0.0 && !x.is_nan() => x,
        _ => 0.0,
    }
}
/// `same(p, q, sloped)`
pub fn same(p: &[f64], q: &[f64], sloped: bool) -> bool {
    d2(p, q) <= 3.0 && (nz(p.get(2).copied()) - nz(q.get(2).copied())).abs() <= if sloped { 300.0 } else { 3.0 }
}

/// The new points of the runs a move changes: `(run number in the set, points)`, in the order the JavaScript's Map holds them.
pub type Next = Vec<(usize, Vec<V3>)>;
fn set_next(next: &mut Next, k: usize, pts: Vec<V3>) {
    match next.iter_mut().find(|(i, _)| *i == k) {
        Some(e) => e.1 = pts,
        None => next.push((k, pts)),
    }
}
fn get_next(next: &Next, k: usize) -> Option<&Vec<V3>> {
    next.iter().find(|(i, _)| *i == k).map(|(_, p)| p)
}
fn end_of(x: &Run, k: usize) -> usize {
    if k == 1 { x.points.len().wrapping_sub(1) } else { 0 }
}
fn pt(x: &Run, i: usize) -> V3 {
    x.points.get(i).copied().unwrap_or([f64::NAN; 3])
}
/// The run's line: the point it passes through and its direction, for [`follows`].
#[derive(Clone, Copy, Debug)]
pub struct Line {
    pub o: V2,
    pub u: V2,
}

/// `follows(set, R, line, ports)`: the points run `set[r]` (and what is joined to it) takes when it goes to `line`. `set` = every run of
/// the level, `ports` = `(storey, point)` of the equipment ports. `None` = something would come apart. A joined run keeps its own line:
/// its end slides along it to where that line crosses the run's new one.
pub fn follows(set: &[Run], r: usize, line: &Line, ports: &[(String, V3)]) -> Option<Next> {
    let rr = set.get(r)?;
    let project = |p: &V3| -> V3 {
        let s = (p[0] - line.o[0]) * line.u[0] + (p[1] - line.o[1]) * line.u[1];
        [r3(line.o[0] + line.u[0] * s), r3(line.o[1] + line.u[1] * s), nz(Some(p[2]))]
    };
    let mut next: Next = Vec::new();
    let p = &rr.points;
    let n = p.len();
    let mut out: Vec<V3> = p.iter().map(project).collect();
    let others: Vec<usize> = (0..set.len()).filter(|&i| i != r && set[i].kind == rr.kind && set[i].storey == rr.storey).collect();
    let moved = |a: &[f64], b: &[f64]| d2(a, b) > 0.5;
    let sloped = |x: &Run| x.slope > 0.0 || rr.slope > 0.0;
    // end k of x slides along its own last leg to q
    let slide = |next: &mut Next, xi: usize, k: usize, q: V2| -> bool {
        let x = &set[xi];
        let qq = &x.points;
        let i = end_of(x, k);
        let j = if k == 1 { i.wrapping_sub(1) } else { 1 };
        if x.ends[k] {
            return false;
        }
        let (Some(old), Some(keep)) = (qq.get(i).copied(), qq.get(j).copied()) else { return false };
        if d2(&old, &keep) < 1.0 {
            // a vertical last leg: only a run that is all riser, held by nothing else, is carried along
            let far = pt(x, end_of(x, 1 - k));
            if !is_riser(x)
                || x.ends[1 - k]
                || others
                    .iter()
                    .any(|&oi| oi != xi && [0usize, 1].iter().any(|&e| same(&pt(&set[oi], end_of(&set[oi], e)), &far, sloped(&set[oi]))))
            {
                return false;
            }
            set_next(next, xi, qq.iter().map(|pp| [q[0], q[1], nz(Some(pp[2]))]).collect());
            return true;
        }
        if (q[0] - keep[0]) * (old[0] - keep[0]) + (q[1] - keep[1]) * (old[1] - keep[1]) <= 0.0 || d2(&q, &keep) < 50.0 {
            return false;
        }
        let mut m = get_next(next, xi).cloned().unwrap_or_else(|| x.points.clone());
        let Some(slot) = m.get_mut(i) else { return false };
        *slot = [r3(q[0]), r3(q[1]), nz(Some(old[2]))];
        let mi = *slot;
        // nothing that stands on the leg may be left behind
        for &oi in &others {
            if oi != xi {
                for e in [0usize, 1] {
                    let pp = pt(&set[oi], end_of(&set[oi], e));
                    if on_leg(&keep, &old, &pp, sloped(x), 1.0) && !on_leg(&keep, &mi, &pp, sloped(x), 0.0) {
                        return false;
                    }
                }
            }
        }
        set_next(next, xi, m);
        true
    };
    for k in [0usize, 1] {
        let i = if k == 1 { n.wrapping_sub(1) } else { 0 };
        let e_pt = *p.get(i)?;
        struct Joint {
            x: usize,
            e: usize,
            leg: [V3; 2],
            host: bool,
        }
        let mut joints: Vec<Joint> = Vec::new();
        for &xi in &others {
            let x = &set[xi];
            for e in [0usize, 1] {
                if same(&pt(x, end_of(x, e)), &e_pt, sloped(x)) {
                    let a = pt(x, end_of(x, e));
                    let b = pt(x, if e == 1 { x.points.len().wrapping_sub(2) } else { 1 });
                    joints.push(Joint { x: xi, e, leg: [b, a], host: false });
                }
            }
            for j in 0..x.points.len().saturating_sub(1) {
                if on_leg(&x.points[j], &x.points[j + 1], &e_pt, sloped(x), 1.0) {
                    joints.push(Joint { x: xi, e: 0, leg: [x.points[j], x.points[j + 1]], host: true });
                }
            }
        }
        for (ci, c) in joints.iter().enumerate() {
            let q: V2;
            if d2(&c.leg[0], &c.leg[1]) < 1.0 {
                // joined by a vertical leg
                let pr = project(&e_pt);
                q = [pr[0], pr[1]];
                if moved(&q, &e_pt) && (c.host || !slide(&mut next, c.x, c.e, q)) {
                    return None;
                }
            } else {
                let cr = crossing(line.o, line.u, &c.leg[0], &c.leg[1]);
                q = match cr {
                    Some(v) => v,
                    None => {
                        let pr = project(&e_pt);
                        if moved(&pr, &e_pt) {
                            return None;
                        }
                        [pr[0], pr[1]]
                    }
                };
                if c.host {
                    if !on_leg(&c.leg[0], &c.leg[1], &[q[0], q[1], nz(Some(e_pt[2]))], sloped(&set[c.x]), 50.0) && moved(&q, &e_pt) {
                        return None;
                    }
                } else if moved(&q, &e_pt) && !slide(&mut next, c.x, c.e, q) {
                    return None;
                }
            }
            if joints.len() > 1 && ci != 0 && d2(&q, &out[i]) > 1.0 {
                return None;
            }
            out[i] = [r3(q[0]), r3(q[1]), nz(Some(e_pt[2]))];
        }
        if moved(&out[i], &e_pt) && (rr.ends[k] || ports.iter().any(|pp| pp.0 == rr.storey && d2(&pp.1, &e_pt) <= 3.0)) {
            return None;
        }
    }
    // branches that end on a leg of R slide along their own line to R's new one
    for &xi in &others {
        let x = &set[xi];
        for e in [0usize, 1] {
            let q0 = pt(x, end_of(x, e));
            let mut leg: Option<usize> = None;
            for j in 0..n.saturating_sub(1) {
                if on_leg(&p[j], &p[j + 1], &q0, sloped(x), 1.0) {
                    leg = Some(j);
                }
            }
            if leg.is_none() {
                continue;
            }
            let inner = pt(x, if e == 1 { x.points.len().wrapping_sub(2) } else { 1 });
            let q: V2 = if d2(&inner, &q0) < 1.0 {
                let pr = project(&q0);
                [pr[0], pr[1]]
            } else {
                crossing(line.o, line.u, &inner, &q0)?
            };
            if moved(&q, &q0) && !slide(&mut next, xi, e, q) {
                return None;
            }
            if !on_leg(&out[0], &out[n - 1], &[q[0], q[1], nz(Some(q0[2]))], true, 20.0) {
                return None;
            }
        }
    }
    if d2(&out[0], &out[n - 1]) < 100.0
        || (out[n - 1][0] - out[0][0]) * (p[n - 1][0] - p[0][0]) + (out[n - 1][1] - out[0][1]) * (p[n - 1][1] - p[0][1]) <= 0.0
    {
        return None;
    }
    set_next(&mut next, r, out);
    Some(next)
}
/// `followsRiser(set, R, at, ports)`: a riser moved as a whole to `at`: the runs joined to its ends must be able to reach it along their own line
pub fn follows_riser(set: &[Run], r: usize, at: V2, ports: &[(String, V3)]) -> Option<Next> {
    let rr = set.get(r)?;
    let p0 = *rr.points.first()?;
    let d = [at[0] - p0[0], at[1] - p0[1]];
    let mut next: Next = vec![(r, rr.points.iter().map(|p| [r3(p[0] + d[0]), r3(p[1] + d[1]), nz(Some(p[2]))]).collect())];
    if d[0].hypot(d[1]) <= 0.5 {
        return Some(next);
    }
    if rr.ends[0] || rr.ends[1] {
        return None;
    }
    let last = *rr.points.last()?;
    for e_pt in [p0, last] {
        if ports.iter().any(|pp| pp.0 == rr.storey && d2(&pp.1, &e_pt) <= 3.0) {
            return None;
        }
        for (xi, x) in set.iter().enumerate() {
            if xi == r || x.kind != rr.kind || x.storey != rr.storey {
                continue;
            }
            for j in 0..x.points.len().saturating_sub(1) {
                if on_leg(&x.points[j], &x.points[j + 1], &e_pt, x.slope > 0.0, 1.0) {
                    return None;
                }
            }
            for e in [0usize, 1] {
                let i = if e == 1 { x.points.len().wrapping_sub(1) } else { 0 };
                let q0 = pt(x, i);
                if !same(&q0, &e_pt, x.slope > 0.0) {
                    continue;
                }
                let inner = pt(x, if e == 1 { i.wrapping_sub(1) } else { 1 });
                let q = [q0[0] + d[0], q0[1] + d[1], nz(Some(q0[2]))];
                let l = d2(&inner, &q0);
                if x.ends[e]
                    || l < 1.0
                    || cross2([q[0] - q0[0], q[1] - q0[1]], [(q0[0] - inner[0]) / l, (q0[1] - inner[1]) / l]).abs() > 1.0
                    || (q[0] - inner[0]) * (q0[0] - inner[0]) + (q[1] - inner[1]) * (q0[1] - inner[1]) <= 0.0
                {
                    return None;
                }
                let mut m = get_next(&next, xi).cloned().unwrap_or_else(|| x.points.clone());
                *m.get_mut(i)? = q;
                set_next(&mut next, xi, m);
            }
        }
    }
    Some(next)
}
