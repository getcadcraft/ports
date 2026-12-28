//! slot.js — slotted holes: a round hole drawn out along a line. No DOM. Millimeters, degrees.
//!
//! A hole is `{ face, x, y, d }`; a slotted one also has `slot: { run, a }`
//!   run  from the center of one round end to the other's, so the slot is run + d long and d wide; x, y is its middle
//!   a    the way it runs on its face: 0 along the part, 90 across it (counter-clockwise from x toward y, 0 to 180)
//!
//! A hole in the side (face `web`) of a rectangular tube goes through both its walls; with `wall` -1 or 1 only through
//! the one at -u (the front) or at +u.

use crate::bolt_limits::en_min;
use crate::i18n::F;
use crate::js::{cos, fixed_num, hypot, max, min, num_to_string, round, sign, sin, to_number};
use crate::notes::Note;
use crate::profiles::Profile;
use serde_json::Value;
use std::f64::consts::{PI, SQRT_2};

type V2 = [f64; 2];
/// A plate-loop point: x, y, bulge of the edge that follows.
pub type Pt = [f64; 3];

/// `{ run, a }`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub run: f64,
    pub a: f64,
}
/// A hole as slot.js reads it.
#[derive(Clone, Debug)]
pub struct SlotHole {
    pub x: f64,
    pub y: f64,
    pub d: f64,
    pub slot: Option<Slot>,
    /// -1, 0 (none) or 1
    pub wall: f64,
    /// `h.sh`: the hole belongs to a connection's shop part
    pub sh: bool,
}

fn r1(v: f64) -> String {
    num_to_string(round(v * 10.0) / 10.0 + 0.0)
}

/// `cleanSlot(s)`: `{ run, a }` from a file or a form, or None (no slot).
pub fn clean_slot(s: Option<&Value>) -> Option<Slot> {
    let s = s?;
    if !s.is_object() {
        return None;
    }
    let run = s.get("run").map_or(f64::NAN, to_number);
    let a = match s.get("a") {
        None | Some(Value::Null) => 0.0,
        Some(v) => to_number(v),
    };
    if !(run > 0.0 && run <= 500.0) || !a.is_finite() {
        return None;
    }
    Some(Slot { run: round(run * 1000.0) / 1000.0, a: round((((a % 180.0) + 180.0) % 180.0) * 1000.0) / 1000.0 % 180.0 })
}
/// `slotDir(h)`: the unit vector it runs along, on its face.
pub fn slot_dir(s: Slot) -> V2 {
    let a = s.a * PI / 180.0;
    [cos(a), sin(a)]
}
/// `slotEnds(h)`: the centers of its two round ends (a round hole: its center twice).
pub fn slot_ends(h: &SlotHole) -> [V2; 2] {
    match h.slot {
        None => [[h.x, h.y], [h.x, h.y]],
        Some(s) => {
            let [c, sn] = slot_dir(s);
            let k = s.run / 2.0;
            [[h.x - c * k, h.y - sn * k], [h.x + c * k, h.y + sn * k]]
        }
    }
}
/// `slotLoop(h)`: the slot's outline as a plate loop (plate.js): `[x, y, bulge of the edge that follows]`. A round hole has none
/// (the JS reads `h.slot.a` of it and fails; None here).
pub fn slot_loop(h: &SlotHole) -> Option<[Pt; 4]> {
    let s = h.slot?;
    let [a, b] = slot_ends(h);
    let [c, sn] = slot_dir(s);
    let r = h.d / 2.0;
    let n = [-sn * r, c * r];
    Some([
        [a[0] - n[0], a[1] - n[1], 0.0],
        [b[0] - n[0], b[1] - n[1], 1.0],
        [b[0] + n[0], b[1] + n[1], 0.0],
        [a[0] + n[0], a[1] + n[1], 1.0],
    ])
}
/// `slotRing(c, r, half, dir, n)`: points round a slot (or a circle) about c: half its length between centers along dir (a unit
/// vector), radius r. The JS default for `n` is 8.
pub fn slot_ring(c: V2, r: f64, half: f64, dir: V2, n: usize) -> Vec<V2> {
    let a0 = crate::js::atan2(dir[1], dir[0]);
    let mut out = Vec::with_capacity(2 * (n + 1));
    for sg in [1.0, -1.0] {
        for i in 0..=n {
            let a = a0 + (if sg > 0.0 { -PI / 2.0 } else { PI / 2.0 }) + (i as f64) * PI / (n as f64);
            out.push([c[0] + sg * half * dir[0] + r * cos(a), c[1] + sg * half * dir[1] + r * sin(a)]);
        }
    }
    out
}
/// The default `round` of `holeSize`: `String(+Number(v).toFixed(4))`.
pub fn round4(v: f64) -> String {
    num_to_string(fixed_num(v, 4))
}
/// `holeSize(h, round)`: its size as drawings write it after Ø: "22", or width and overall length for a slot (as a [`Note`], the
/// text of key `hole.slotted`).
pub enum HoleSize {
    Round(String),
    Slotted(Note),
}
impl HoleSize {
    pub fn text(&self) -> String {
        match self {
            HoleSize::Round(s) => s.clone(),
            HoleSize::Slotted(n) => n.text(),
        }
    }
}
pub fn hole_size_with(h: &SlotHole, round_f: &dyn Fn(f64) -> String) -> HoleSize {
    match h.slot {
        Some(s) => HoleSize::Slotted(Note::new(
            "hole.slotted",
            vec![("d", F::S(round_f(h.d))), ("l", F::S(round_f(crate::js::str_to_number(&r1(s.run + h.d)))))],
        )),
        None => HoleSize::Round(round_f(h.d)),
    }
}
/// `holeSize(h)` with the default `round`.
pub fn hole_size(h: &SlotHole) -> HoleSize {
    hole_size_with(h, &round4)
}
/// `slotForm(h, round)`: what a slot adds to a list that names a hole's form; nothing for a round hole, so what was written
/// before stays as it was.
pub fn slot_form(h: &SlotHole, round_f: &dyn Fn(f64) -> f64) -> Vec<Value> {
    let mut out = Vec::new();
    if let Some(s) = h.slot {
        out.push(serde_json::json!(round_f(s.run)));
        out.push(serde_json::json!(round(s.a)));
    }
    if h.wall != 0.0 && !h.wall.is_nan() {
        out.push(Value::String(format!("wall{}", num_to_string(h.wall))));
    }
    out
}
/// `slantNotes(part, size)`: slots of a connection (conn-slots.js) that run neither along the piece nor across it: at what angle,
/// as its own drawing shows it. `holes` are the part's holes; `size` is the drawing's way to write a number.
pub fn slant_notes(holes: &[SlotHole], size: &dyn Fn(f64) -> String) -> Vec<Note> {
    slant_notes_with(holes, &|h| hole_size_with(h, size).text())
}
/// [`slant_notes`] with the way a slotted hole's size is written given whole (the parity tests give the stub's text here).
pub fn slant_notes_with(holes: &[SlotHole], hole_text: &dyn Fn(&SlotHole) -> String) -> Vec<Note> {
    let mut by: Vec<(String, f64)> = Vec::new();
    for h in holes {
        let Some(s) = h.slot else { continue };
        if !(h.sh && min(s.a % 90.0, 90.0 - s.a % 90.0) > 0.05) {
            continue;
        }
        let ang = if s.a > 90.0 { 180.0 - s.a } else { s.a };
        let mut a = crate::js::to_fixed(ang, 1);
        if a.ends_with(".0") {
            a.truncate(a.len() - 2);
        }
        let k = format!("{}|{}|{}", hole_text(h), a, if s.a > 90.0 { "down" } else { "up" });
        match by.iter_mut().find(|(q, _)| *q == k) {
            Some(e) => e.1 += 1.0,
            None => by.push((k, 1.0)),
        }
    }
    by.into_iter()
        .map(|(k, n)| {
            let mut it = k.rsplitn(3, '|');
            let way = it.next().unwrap_or("").to_string();
            let a = it.next().unwrap_or("").to_string();
            let d = it.next().unwrap_or("").to_string();
            Note::new(&format!("slot.note.slant.{way}"), vec![("n", F::N(n)), ("d", F::S(d)), ("a", F::S(a))])
        })
        .collect()
}
/// `slotReach(h)`: half of what a slot adds to the hole's reach along x on its face.
pub fn slot_reach(h: &SlotHole) -> f64 {
    match h.slot {
        Some(s) => s.run / 2.0 * slot_dir(s)[0].abs(),
        None => 0.0,
    }
}
fn bulge(p: &Pt) -> f64 {
    if p[2].is_nan() { 0.0 } else { p[2] }
}
/// `halves(loop)`: two quarter circles one after the other as the half circle they are: a file's curve gives a half circle that
/// way when its rounded numbers make it a hair more than half.
pub fn halves(lp: &[Pt]) -> Vec<Pt> {
    let n = lp.len();
    let sq = SQRT_2 - 1.0;
    let quarter = |p: &Pt| (bulge(p).abs() - sq).abs() < 1e-3;
    let Some(from) = (0..n).find(|&i| quarter(&lp[i]) && !quarter(&lp[(i + n - 1) % n])) else { return lp.to_vec() };
    let mut out = Vec::new();
    let mut k = 0;
    while k < n {
        let p = lp[(from + k) % n];
        let q = lp[(from + k + 1) % n];
        if k + 1 < n && quarter(&p) && quarter(&q) && p[2] * q[2] > 0.0 {
            out.push([p[0], p[1], sign(p[2])]);
            k += 1;
        } else {
            out.push(p);
        }
        k += 1;
    }
    out
}
/// What `slotOfLoop` finds: `{ c, r, run, dir }`.
#[derive(Clone, Copy, Debug)]
pub struct LoopSlot {
    pub c: V2,
    pub r: f64,
    pub run: f64,
    pub dir: V2,
}
/// `slotOfLoop(loop)`: a loop `[[x, y, bulge]]` that is a slot, in the loop's units, or None.
pub fn slot_of_loop(lp: &[Pt]) -> Option<LoopSlot> {
    let owned;
    let lp = if lp.len() > 4 && lp.len() < 7 {
        owned = halves(lp);
        &owned[..]
    } else {
        lp
    };
    if lp.len() != 4 {
        return None;
    }
    let i = (0..4).find(|&k| bulge(&lp[k]).abs() < 1e-6 && (bulge(&lp[(k + 1) % 4]).abs() - 1.0).abs() < 1e-3)?;
    let [a, b, c, d] = [0, 1, 2, 3].map(|k| lp[(i + k) % 4]);
    let run = hypot(b[0] - a[0], b[1] - a[1]);
    let w = hypot(c[0] - b[0], c[1] - b[1]);
    if !(run > 0.0)
        || !(w > 0.0)
        || bulge(&c).abs() > 1e-6
        || (bulge(&d) - b[2]).abs() > 1e-3
        || hypot(a[0] + c[0] - b[0] - d[0], a[1] + c[1] - b[1] - d[1]) > 1e-3 * w
    {
        return None;
    }
    Some(LoopSlot { c: [(a[0] + c[0]) / 2.0, (a[1] + c[1]) / 2.0], r: w / 2.0, run, dir: [(b[0] - a[0]) / run, (b[1] - a[1]) / run] })
}
/// `wallOf(p, h)`: how much of a web hole's host it goes through, and where its middle is across it: a tube's one wall, or
/// everything. `{ u, t }`.
pub fn wall_of(p: &Profile, wall: f64) -> Option<(f64, f64)> {
    if wall != 0.0 && !wall.is_nan() && p.kind == "RHS" { Some((wall * (p.b() / 2.0 - p.t() / 2.0), p.t())) } else { None }
}

/// What `slotCheck` returns: `{ run, warn: [[i18n key, fills]…] }`.
#[derive(Clone, Debug)]
pub struct SlotCheck {
    pub run: f64,
    pub warn: Vec<Note>,
}
/// `slotCheck(slot, d, bolt, along, across, num)`: a connection's slotted holes: `slot` their overall length as typed (0 = round),
/// d the hole, bolt the bolt's diameter; along: the room from the hole's middle to the edge the slot runs toward, across: to the
/// nearest edge beside it. `run` is how much longer than wide the holes are (0: they stay round); the edges by EN 1993-1-8
/// Table 3.3 (e3, e4: 1.5 d0 from the slot's axis and round ends).
pub fn slot_check(slot: f64, d: f64, bolt: f64, along: f64, across: f64, num: &dyn Fn(f64) -> String) -> SlotCheck {
    if !(slot > 0.0) {
        return SlotCheck { run: 0.0, warn: vec![] };
    }
    if slot <= d {
        return SlotCheck { run: 0.0, warn: vec![Note::new("conn.warn.slot-short", vec![("l", F::S(num(slot))), ("d", F::S(num(d)))])] };
    }
    let run = slot - d;
    let e = min(along - run / 2.0, across);
    let mut warn = Vec::new();
    if e < en_min(1.5, d) - 1e-9 {
        warn.push(Note::new("conn.warn.slot-edge", vec![("e", F::S(num(e))), ("min", F::S(num(1.5 * d)))]));
    }
    if slot > 2.5 * bolt + 1e-6 {
        warn.push(Note::new("conn.warn.slot-long", vec![("l", F::S(num(slot))), ("max", F::S(num(2.5 * bolt)))]));
    }
    SlotCheck { run, warn }
}
/// `ringDash(dash, r)`: a dash pattern that goes round a circle of radius r a whole number of times, four at least: a small
/// hidden hole is still a ring, not half of one.
pub fn ring_dash(dash: Option<&[f64]>, r: f64) -> Option<Vec<f64>> {
    let dash = dash?;
    let rnd = 2.0 * PI * r;
    let one: f64 = dash.iter().fold(0.0, |a, v| a + v);
    let k = rnd / (max(4.0, round(rnd / one)) * one);
    Some(dash.iter().map(|v| round(v * k * 1000.0) / 1000.0).collect())
}
