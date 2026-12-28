//! edge-weld.js — FX.1358: a fillet weld along one edge of a plate, from a distance, over a length. No DOM. Millimeters.
//!
//!   state.edgeWelds = [{ id 'e<n>', on: <plate member id>, edge, from, length (0 = to the end of the edge), size, side 'near'|'far' }]
//!
//! `edge` counts the outer loop of the plate's outline as prep.js does (pts[edge] to pts[edge + 1]); a rectangular plate has the
//! four edges of rectOutline. Because the record names the plate and its edge, the weld goes where the plate goes.

use crate::geom::{Frame, V3, to_world};
use crate::js::{cos, hypot, max, min, round, sin, to_number};
use crate::plate_shape::{arc_of, outline_of};
use serde_json::Value;

pub const MAX_EDGE_WELDS: usize = 5000;
fn r1(v: f64) -> f64 {
    round(v * 10.0) / 10.0 + 0.0
}
/// A stored edge weld (without its id).
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeWeld {
    pub on: String,
    pub edge: f64,
    pub from: f64,
    pub length: f64,
    pub size: f64,
    pub side: &'static str,
}
fn or0(v: Option<&Value>) -> f64 {
    match v {
        None => 0.0,
        Some(x) => {
            let n = to_number(x);
            // `Number(w.from || 0)`: a falsy value is 0
            if n == 0.0 || n.is_nan() && matches!(x, Value::Null) { 0.0 } else { n }
        }
    }
}
/// `cleanEdgeWeld(w)`: one stored weld from an untrusted value (without its id); None when it is not one.
pub fn clean_edge_weld(w: &Value) -> Option<EdgeWeld> {
    let o = w.as_object()?;
    let on = match o.get("on") {
        Some(Value::String(s)) => s.clone(),
        Some(v) => crate::js::to_js_string(v),
        None => "undefined".to_string(),
    };
    let ok = on.len() > 1 && on.starts_with('m') && on[1..].bytes().all(|c| c.is_ascii_digit());
    if !ok {
        return None;
    }
    let edge = o.get("edge").map_or(f64::NAN, to_number);
    let from = or0(o.get("from"));
    let length = or0(o.get("length"));
    let size = o.get("size").map_or(f64::NAN, to_number);
    if !(edge.is_finite() && edge.fract() == 0.0)
        || edge < 0.0
        || edge > 2000.0
        || !(from >= 0.0 && from <= 1e5)
        || !(length >= 0.0 && length <= 1e5)
        || !(size >= 1.0 && size <= 50.0)
    {
        return None;
    }
    Some(EdgeWeld {
        on,
        edge,
        from: r1(from),
        length: r1(length),
        size: r1(size),
        side: if o.get("side").and_then(Value::as_str) == Some("far") { "far" } else { "near" },
    })
}
/// What edge-weld reads of a built plate: its outline (as the part's `outline` value, or None for the rectangle of `length` and
/// `b`), the profile's `b` and thickness `t`, its frame and voff.
pub struct PlateRef<'a> {
    pub outline: Option<&'a Value>,
    pub length: f64,
    pub b: f64,
    pub t: f64,
    pub frame: &'a Frame,
    pub voff: f64,
    /// `part.type === 'plate'`
    pub is_plate: bool,
}
fn part_value(p: &PlateRef) -> Value {
    serde_json::json!({ "outline": p.outline.cloned().unwrap_or(Value::Null), "length": p.length, "profile": { "b": p.b } })
}
fn loop_of(p: &PlateRef) -> Vec<[f64; 3]> {
    let o = outline_of(&part_value(p));
    o.get("pts")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .map(|q| {
                    let q = q.as_array().cloned().unwrap_or_default();
                    let g = |i: usize| q.get(i).map_or(0.0, to_number);
                    [
                        g(0),
                        g(1),
                        q.get(2).map_or(0.0, |v| {
                            let n = to_number(v);
                            if n.is_nan() { 0.0 } else { n }
                        }),
                    ]
                })
                .collect()
        })
        .unwrap_or_default()
}
/// `edgeLine(part, edge)`: the points `[x, y]` along one edge of a built plate (arcs in small steps), or None when the plate has no
/// such edge.
pub fn edge_line(p: &PlateRef, edge: f64) -> Option<Vec<[f64; 2]>> {
    let lp = loop_of(p);
    if edge >= lp.len() as f64 || edge < 0.0 {
        return None;
    }
    let e = edge as usize;
    let a = lp[e];
    let b = lp[(e + 1) % lp.len()];
    let g = arc_of([a[0], a[1]], [b[0], b[1]], a[2]);
    let mut out = vec![[a[0], a[1]]];
    if let Some(g) = g {
        let n = max(2.0, (g.sweep.abs() / (std::f64::consts::PI / 36.0)).ceil());
        let mut i = 1.0;
        while i < n {
            let t = g.a0 + g.sweep * i / n;
            out.push([g.c[0] + g.r * cos(t), g.c[1] + g.r * sin(t)]);
            i += 1.0;
        }
    }
    out.push([b[0], b[1]]);
    Some(out)
}
fn length_of(line: &[[f64; 2]]) -> f64 {
    line.iter().enumerate().fold(0.0, |s, (i, p)| if i > 0 { s + hypot(p[0] - line[i - 1][0], p[1] - line[i - 1][1]) } else { 0.0 })
}
/// `edgeLength(part, edge)`.
pub fn edge_length(p: &PlateRef, edge: f64) -> f64 {
    edge_line(p, edge).map_or(0.0, |l| length_of(&l))
}
/// What `edgeWeldPath` gives: `{ pts, length, mid }`.
#[derive(Clone, Debug)]
pub struct WeldPath {
    pub pts: Vec<V3>,
    pub length: f64,
    pub mid: V3,
}
/// `edgeWeldPath(part, w)`: where a weld lies on its built plate, or None when the edge is gone or the weld starts past its end.
pub fn edge_weld_path(p: &PlateRef, w: &EdgeWeld) -> Option<WeldPath> {
    let line = if p.is_plate { edge_line(p, w.edge)? } else { return None };
    let total = length_of(&line);
    let from = w.from;
    let to = if w.length > 0.0 { min(total, from + w.length) } else { total };
    if !(to - from > 0.5) {
        return None;
    }
    let at = |mut s: f64| -> [f64; 2] {
        for i in 1..line.len() {
            let d = hypot(line[i][0] - line[i - 1][0], line[i][1] - line[i - 1][1]);
            if s <= d || i == line.len() - 1 {
                let k = if d != 0.0 { min(1.0, s / d) } else { 0.0 };
                return [line[i - 1][0] + (line[i][0] - line[i - 1][0]) * k, line[i - 1][1] + (line[i][1] - line[i - 1][1]) * k];
            }
            s -= d;
        }
        line[0]
    };
    let mut flat = vec![at(from)];
    let mut s = 0.0;
    for i in 1..line.len().saturating_sub(1) {
        s += hypot(line[i][0] - line[i - 1][0], line[i][1] - line[i - 1][1]);
        if s > from && s < to {
            flat.push(line[i]);
        }
    }
    flat.push(at(to));
    let v = (if w.side == "far" { -1.0 } else { 1.0 }) * p.t / 2.0;
    let world = |q: [f64; 2]| to_world(p.frame, q[0], q[1], v, p.voff);
    Some(WeldPath { pts: flat.iter().map(|q| world(*q)).collect(), length: r1(to - from), mid: world(at((from + to) / 2.0)) })
}
/// What `mirrorEdgeWeld` gives: the edge number, the new distance and length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mirrored {
    pub edge: f64,
    pub from: f64,
    pub length: f64,
}
/// `mirrorEdgeWeld(w, part)`: the welds of a mirrored plate member: its outline is walked the other way round, so the edge number
/// changes and the distance is counted from the other end. `part` is the plate before the mirror.
pub fn mirror_edge_weld(w: &EdgeWeld, p: &PlateRef) -> Mirrored {
    let n = loop_of(p).len() as f64;
    let k = if p.outline.is_some() { 1.0 } else { 2.0 };
    let total = edge_length(p, w.edge);
    let len = if w.length > 0.0 { min(w.length, total - w.from) } else { total - w.from };
    Mirrored {
        edge: (((n - k - w.edge) % n) + n) % n,
        from: r1(max(0.0, total - w.from - len)),
        length: if w.length > 0.0 {
            r1(len)
        } else if w.from > 0.0 {
            r1(len)
        } else {
            0.0
        },
    }
}
