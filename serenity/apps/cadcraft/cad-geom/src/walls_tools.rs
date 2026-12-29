//! walls-tools.js (0.17.0): the wall tool's recipes in CadCraft plan walls: the helpers of its commands that work on wall
//! models and drawing objects: a wall near a point ([`wall_at`]), the straight sides of lines and polylines ([`lines_in`]),
//! the corner nearest a point ([`corner_near`]), the openings of a wall as the rules' ([`openings_of`]), the opening a
//! dimension end lies on ([`opening_at_dim_end`]) and sliding it ([`slide_opening`]), a wall as the rules' row ([`lib_wall`]).
//!
//! Not here: the commands (WALLRECT, WALLSPLIT, WALLDIM, …: prompts, previews, undo steps), `writeParts` and `splitWall`
//! (they cut a wall with walls/cut.js, which has no CadCraft Rust), `styleFits` (walls/joinstyle.js `cornerEnds`, likewise) and
//! `holdId` (a random id; the callers of this tree make their own, see [`crate::walls_joins::new_guid`]).
#![allow(clippy::arithmetic_side_effects, clippy::indexing_slicing)]

use crate::walls_joins::{Pt, Rec, Row, Wall};
use cc_cad::js;
use serde_json::Value;

/// A wall model with its openings (`ops`, objects with `at` and `w`).
#[derive(Clone, Debug, PartialEq)]
pub struct ToolWall {
    pub wall: Wall,
    pub ops: Vec<Value>,
}

fn n(v: &Value, k: &str) -> f64 {
    v.get(k).map_or(f64::NAN, js::to_number)
}

/// `joString(off)`: the wall's `jo` text for the two switches.
pub fn jo_string(a: bool, b: bool) -> &'static str {
    match (a, b) {
        (true, true) => "ab",
        (true, false) => "a",
        (false, true) => "b",
        _ => "",
    }
}

/// `libWall(w, k)`: a wall model as the rules' wall: plan mm (a wall with no id gets `x` and its number).
pub fn lib_wall(w: &Wall, k: f64) -> Row {
    Row {
        guid: if w.g.as_deref().is_some_and(|g| !g.is_empty()) {
            w.g.clone().unwrap_or_default()
        } else {
            format!("x{}", js::num_to_string(w.id))
        },
        a: [w.a.x * k, w.a.y * k],
        b: [w.b.x * k, w.b.y * k],
        t: w.t * k,
        bulge: 0.0,
        join_off: [w.jo.contains('a'), w.jo.contains('b')],
    }
}

/// `wallAt(c, p, reach)`: a wall near a point (within its half thickness plus `reach` units), the nearest → its index.
pub fn wall_at(walls: &[ToolWall], p: Pt, reach: f64) -> Option<usize> {
    let mut best = None;
    let mut bd = f64::INFINITY;
    for (i, h) in walls.iter().enumerate() {
        let w = &h.wall;
        let l = js::hypot(w.b.x - w.a.x, w.b.y - w.a.y);
        if l < 1e-12 {
            continue;
        }
        let u = Pt { x: (w.b.x - w.a.x) / l, y: (w.b.y - w.a.y) / l };
        let s = (p.x - w.a.x) * u.x + (p.y - w.a.y) * u.y;
        let off = (-(p.x - w.a.x) * u.y + (p.y - w.a.y) * u.x).abs();
        if s < -reach || s > l + reach || off > w.t / 2.0 + reach {
            continue;
        }
        if off < bd {
            bd = off;
            best = Some(i);
        }
    }
    best
}

/// A straight side as the rules' line: plan mm, the bulge of the polyline vertex it starts at, the object it comes from.
#[derive(Clone, Debug, PartialEq)]
pub struct LibLine {
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub bulge: f64,
    pub id: Value,
}

/// `linesIn(c, k, walls)`: the straight sides of the lines and polylines in the drawing (and, with `walls`, the walls' centre
/// lines) as the rules' lines, in mm. `space` is the objects that are visible, in drawing order; `wall_model` gives the model of
/// an object that is a wall.
pub fn lines_in(space: &[Value], k: f64, walls: bool, wall_model: &dyn Fn(&Value) -> Option<Wall>) -> Vec<LibLine> {
    let mut out = Vec::new();
    let id = |e: &Value| e.get("id").cloned().unwrap_or(Value::Null);
    for e in space {
        match e.get("type").and_then(Value::as_str) {
            Some("line") => {
                out.push(LibLine { a: [n(e, "x1") * k, n(e, "y1") * k], b: [n(e, "x2") * k, n(e, "y2") * k], bulge: 0.0, id: id(e) })
            }
            Some("poly") if e.get("pts").is_some_and(Value::is_array) => {
                let pts = e["pts"].as_array().map_or(&[][..], Vec::as_slice);
                let len = pts.len();
                let m = if js::truthy(e.get("closed")) { len } else { len.saturating_sub(1) };
                for i in 0..m {
                    let (p, q) = (&pts[i], &pts[(i + 1) % len]);
                    let bulge = if js::truthy(p.get("b")) { n(p, "b") } else { 0.0 };
                    out.push(LibLine { a: [n(p, "x") * k, n(p, "y") * k], b: [n(q, "x") * k, n(q, "y") * k], bulge, id: id(e) });
                }
            }
            _ if walls => {
                if let Some(w) = wall_model(e) {
                    out.push(LibLine { a: [w.a.x * k, w.a.y * k], b: [w.b.x * k, w.b.y * k], bulge: 0.0, id: id(e) });
                }
            }
            _ => {}
        }
    }
    out
}

/// One opening as the rules' (`openingsOf(w, k)`): its index, offset and width in mm from the wall's start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LibOpening {
    pub guid: usize,
    pub offset: f64,
    pub width: f64,
}

/// `openingsOf(w, k)`
pub fn openings_of(w: &ToolWall, k: f64) -> Vec<LibOpening> {
    w.ops
        .iter()
        .enumerate()
        .map(|(i, o)| LibOpening { guid: i, offset: (n(o, "at") - n(o, "w") / 2.0) * k, width: n(o, "w") * k })
        .collect()
}

/// The corner `cornerNear` found: the wall and its end, the other wall and its end, and the record.
#[derive(Clone, Debug, PartialEq)]
pub struct Corner {
    pub w: usize,
    pub end: char,
    pub o: usize,
    pub oend: char,
    pub rec: Rec,
}

/// `cornerNear(c, p)`: the corner of two walls that meet end to end nearest `p`, or the text key of why there is none.
pub fn corner_near(walls: &[ToolWall], p: Pt) -> Result<Corner, &'static str> {
    let mut best: Option<(usize, char)> = None;
    let mut bd = f64::INFINITY;
    for (i, h) in walls.iter().enumerate() {
        let w = &h.wall;
        for end in ['a', 'b'] {
            let q = if end == 'a' { w.a } else { w.b };
            let d = js::hypot(q.x - p.x, q.y - p.y);
            if d <= js::max(w.t * 2.0, 1e-9) && d < bd {
                bd = d;
                best = Some((i, end));
            }
        }
    }
    let Some((wi, end)) = best else { return Err("plan2d.tool.joinstyle.none") };
    let w = &walls[wi].wall;
    let pos = if end == 'a' { "start" } else { "end" };
    let here: Vec<&Rec> = w.jn.iter().filter(|r| r.me == pos).collect();
    if here.iter().any(|r| r.ot == "mid") {
        return Err("plan2d.tool.joinstyle.t");
    }
    if here.is_empty() {
        return Err("plan2d.tool.joinstyle.none");
    }
    if here.len() > 1 {
        return Err("plan2d.tool.joinstyle.many");
    }
    let rec = here[0];
    let Some(oi) = walls.iter().position(|x| x.wall.g.as_deref().unwrap_or("") == rec.o) else { return Err("plan2d.tool.joinstyle.none") };
    let oend = if rec.ot == "start" { 'a' } else { 'b' };
    if walls[oi].wall.jn.iter().filter(|r| r.me == rec.ot).count() != 1 {
        return Err("plan2d.tool.joinstyle.many");
    }
    Ok(Corner { w: wi, end, o: oi, oend, rec: rec.clone() })
}

/// Where `openingAtDimEnd` found an opening: the wall (index), the opening's index and the station matched (-1 start jamb,
/// 0 centre, 1 end jamb).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpeningHit {
    pub wall: usize,
    pub i: usize,
    pub s: i32,
}

/// `openingAtDimEnd(walls, p, dir, reach)`: a dimension end on a door or window of a wall that runs along the dimension. The
/// end counts when it lies at one of the opening's jambs or its centre (along the wall) and no farther from the wall's centre
/// line than half the wall plus the opening's width; the nearest wall wins.
pub fn opening_at_dim_end(walls: &[ToolWall], p: Pt, dir: Pt, reach: f64) -> Option<OpeningHit> {
    let mut best = None;
    let mut bd = f64::INFINITY;
    for (wi, h) in walls.iter().enumerate() {
        let w = &h.wall;
        if h.ops.is_empty() {
            continue;
        }
        let l = js::hypot(w.b.x - w.a.x, w.b.y - w.a.y);
        if l < 1e-12 {
            continue;
        }
        let u = Pt { x: (w.b.x - w.a.x) / l, y: (w.b.y - w.a.y) / l };
        if (u.x * dir.x + u.y * dir.y).abs() < 1.0 - 1e-6 {
            continue;
        }
        let q = Pt { x: p.x - w.a.x, y: p.y - w.a.y };
        let st = q.x * u.x + q.y * u.y;
        let off = (-q.x * u.y + q.y * u.x).abs();
        for (i, o) in h.ops.iter().enumerate() {
            let (at, ow) = (n(o, "at"), n(o, "w"));
            if off > w.t / 2.0 + ow + reach {
                continue;
            }
            for s in [-1, 0, 1] {
                let dd = (st - (at + f64::from(s) * ow / 2.0)).abs();
                if dd <= reach && off < bd {
                    bd = off;
                    best = Some(OpeningHit { wall: wi, i, s });
                }
            }
        }
    }
    best
}

/// `slideOpening(w, i, dir, shift)`: slide one opening along its wall so the dimension end on it moves `shift` (drawing units)
/// along `dir` → the new openings, or the text key of the refusal.
pub fn slide_opening(w: &ToolWall, i: usize, dir: Pt, shift: f64) -> Result<Vec<Value>, &'static str> {
    let ww = &w.wall;
    let l0 = js::hypot(ww.b.x - ww.a.x, ww.b.y - ww.a.y);
    let l = if l0 == 0.0 || l0.is_nan() { 1.0 } else { l0 };
    let u = Pt { x: (ww.b.x - ww.a.x) / l, y: (ww.b.y - ww.a.y) / l };
    let o = w.ops.get(i).cloned().unwrap_or(Value::Null);
    let (ow, oat) = (n(&o, "w"), n(&o, "at"));
    let at = oat + shift * (u.x * dir.x + u.y * dir.y);
    if at - ow / 2.0 < -1e-9 || at + ow / 2.0 > l + 1e-9 {
        return Err("plan2d.tool.dim.opoff");
    }
    for (k, other) in w.ops.iter().enumerate() {
        if k != i && (n(other, "at") - at).abs() < (n(other, "w") + ow) / 2.0 - 1e-9 {
            return Err("plan2d.tool.dim.opover");
        }
    }
    let mut ops = w.ops.clone();
    if let Some(slot) = ops.get_mut(i)
        && let Some(m) = slot.as_object_mut() {
            m.insert("at".into(), serde_json::Number::from_f64(at).map_or(Value::Null, Value::Number));
        }
    Ok(ops)
}
