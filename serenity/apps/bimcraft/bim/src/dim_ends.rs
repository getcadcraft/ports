//! dim-ends.js (BimCraft 0.17.0, MW.1687): the end of a dimension line and the dash lengths of the drawing's line kinds, one place for
//! both. The project's choice is read from the file by the drawing standard and set with [`Active::set_drawing`]; a project with no
//! choice keeps the tick of 1 mm and the dashes of the line kinds.

#![allow(clippy::arithmetic_side_effects)]

use serde_json::{Value as J, json};

use crate::js::round;
use crate::jsv::{get, sval, truthy};

pub const END_KINDS: [&str; 4] = ["tick", "arrow", "open", "dot"];

/// A dimension end: its kind and its size (mm on paper).
#[derive(Debug, Clone, PartialEq)]
pub struct Ends {
    pub kind: &'static str,
    pub size: f64,
}

/// The default size of an end of this kind (`END_SIZE`).
pub fn end_size(kind: &str) -> f64 {
    match kind {
        "arrow" | "open" => 2.5,
        "dot" => 1.2,
        _ => 1.0,
    }
}

pub const DEFAULT_ENDS: Ends = Ends { kind: "tick", size: 1.0 };

/// `cleanEnds(e)`: a kind of [`END_KINDS`] (else the tick) and a size of 0.3 to 10 mm (else the kind's own).
pub fn clean_ends(e: Option<&J>) -> Ends {
    let kind: &'static str = match e.and_then(|x| get(x, "kind")).and_then(J::as_str) {
        Some(k) => END_KINDS.iter().copied().find(|x| *x == k).unwrap_or("tick"),
        None => "tick",
    };
    let v = match e.and_then(|x| get(x, "size")) {
        Some(s) => cc_cad::js::to_number(s),
        None => f64::NAN,
    };
    Ends { kind, size: if v > 0.0 { 0.3_f64.max(10.0_f64.min(round(v * 100.0) / 100.0)) } else { end_size(kind) } }
}

/// The drawing choice in force (`active`): the ends, and the dash of each line kind the project names.
#[derive(Debug, Clone, PartialEq)]
pub struct Active {
    pub ends: Ends,
    pub dashes: J,
}

impl Default for Active {
    fn default() -> Self {
        Active { ends: DEFAULT_ENDS, dashes: json!({}) }
    }
}

fn own<'a>(dashes: &'a J, kind: &str) -> Option<&'a J> {
    dashes.as_object().and_then(|o| o.get(kind))
}

impl Active {
    /// `setActiveDrawing(d)`.
    pub fn set_drawing(&mut self, d: Option<&J>) {
        let ends = d.and_then(|x| get(x, "ends"));
        self.ends = if truthy(ends) { clean_ends(ends) } else { DEFAULT_ENDS };
        let dashes = d.and_then(|x| get(x, "dashes"));
        self.dashes = if truthy(dashes) { dashes.cloned().unwrap_or(json!({})) } else { json!({}) };
    }
    /// `activeEnds()`.
    pub fn ends(&self) -> &Ends {
        &self.ends
    }
    /// `dashFor(kind, fallback)`: the project's dash (mm on paper) of a line kind, else `fallback` (today's).
    pub fn dash_for(&self, kind: &str, fallback: &J) -> J {
        match own(&self.dashes, kind) {
            Some(v) if truthy(Some(v)) => v.clone(),
            _ => fallback.clone(),
        }
    }
    /// `hasDash(kind)`.
    pub fn has_dash(&self, kind: &str) -> bool {
        truthy(own(&self.dashes, kind))
    }
    /// `applyDashes(items)`: the dashed lines of a kind the project's line types name take its dash (a pen that made a line solid keeps it).
    pub fn apply_dashes(&self, items: &mut [J]) {
        for it in items.iter_mut() {
            let ok = get(it, "t").and_then(J::as_str) == Some("line")
                && truthy(get(it, "lk"))
                && truthy(get(it, "dash"))
                && !truthy(get(it, "ownDash"));
            if !ok {
                continue;
            }
            let lk = sval(get(it, "lk"));
            if let Some(d) = own(&self.dashes, &lk).filter(|d| truthy(Some(*d))).cloned()
                && let Some(o) = it.as_object_mut()
            {
                o.insert("dash".into(), d);
            }
        }
    }
}

/// What an end draws: strokes (two points each) and filled polygons.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EndShape {
    pub lines: Vec<[[f64; 2]; 2]>,
    pub fills: Vec<Vec<[f64; 2]>>,
}

const HALF: f64 = 1.0 / 6.0;
const DOT_SIDES: usize = 20;

/// `endShape(kind, size, q, u, n, into, unit)`: `kind` is `tick`, `arrow` (filled), `open` or `dot`; `size` in mm on paper (tick: the offset
/// each way; arrow: its length; dot: its diameter); `q` the end point, `u` the unit vector along the dimension line, `n` the unit normal,
/// `into` +1 for the first end and -1 for the second (an arrow's tip sits on `q` and its body lies toward the other end); `unit` = drawing
/// units per paper mm. Any other kind is the 45 degree tick BimCraft has always drawn.
pub fn end_shape(kind: &str, size: f64, q: [f64; 2], u: [f64; 2], n: [f64; 2], into: f64, unit: f64) -> EndShape {
    let s = size * unit;
    let mut out = EndShape::default();
    if kind == "arrow" || kind == "open" {
        let back = [q[0] + u[0] * s * into, q[1] + u[1] * s * into];
        let h = s * HALF;
        let a = [back[0] + n[0] * h, back[1] + n[1] * h];
        let b = [back[0] - n[0] * h, back[1] - n[1] * h];
        if kind == "arrow" {
            out.fills.push(vec![[q[0], q[1]], a, b]);
        } else {
            out.lines.push([a, [q[0], q[1]]]);
            out.lines.push([[q[0], q[1]], b]);
        }
    } else if kind == "dot" {
        out.fills.push(
            (0..DOT_SIDES)
                .map(|i| {
                    let t = (i as f64 / DOT_SIDES as f64) * std::f64::consts::PI * 2.0;
                    [q[0] + t.cos() * s / 2.0, q[1] + t.sin() * s / 2.0]
                })
                .collect(),
        );
    } else {
        let t = [(u[0] - n[0]) * s, (u[1] - n[1]) * s];
        out.lines.push([[q[0] - t[0], q[1] - t[1]], [q[0] + t[0], q[1] + t[1]]]);
    }
    out
}
